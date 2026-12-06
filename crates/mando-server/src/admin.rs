//! The read-only live channel the admin panel watches.
//!
//! `GET /api/clients` answers a question about this instant, so a panel that
//! polls it shows state two seconds late and never sees a short press at all.
//! `/ws/admin` replaces that for the live preview with three messages: one
//! snapshot when the panel connects, one update per change, and one notice when a
//! pad goes away.
//!
//! The channel is deliberately asymmetric. The phone's path publishes into a
//! fixed-size ring that never blocks and never grows, while each panel decides on
//! its own how often it sends: axis motion is coalesced to
//! [`AXIS_COALESCE_INTERVAL`] per subscriber, and a button edge is sent as soon as
//! it happens. Nothing here accepts input — a frame from a panel is dropped —
//! because a panel that could press buttons would be a second phone with no owner.

use crate::{Shared, lock};
use axum::extract::ws::{Message, WebSocket};
use futures_util::stream::SplitSink;
use futures_util::{SinkExt, StreamExt};
use mando_core::{ClientMessage, PadAxis, PadInput, axis_input, is_dpad_axis};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;
use tokio::sync::broadcast;
use tokio::sync::broadcast::error::RecvError;
use tokio::time::MissedTickBehavior;

/// How often coalesced axis motion may reach one panel.
///
/// A phone produces an axis event per pointer move — hundreds per second on a
/// moving stick — and no preview needs that. Thirty messages per second is above
/// what an eye resolves and well below what the phone emits; 34 ms keeps the
/// channel under the ceiling instead of exactly on it (30 messages per second
/// would be 33.3 ms).
pub const AXIS_COALESCE_INTERVAL: Duration = Duration::from_millis(34);

/// How many events a panel may fall behind before it is resynchronised.
///
/// The ring is what keeps the phone's path free: a panel that stops reading is cut
/// off at this size and receives a fresh snapshot, instead of an unbounded queue
/// growing inside the input path.
const EVENT_BUFFER: usize = 256;

/// One change in what a pad shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadEvent {
    /// Buttons, settings or the name of the device: sent as soon as it happens,
    /// because a tap must not wait for the axis window.
    Now {
        /// The pad that changed.
        player_id: u8,
    },
    /// Axis motion: coalesced per panel to [`AXIS_COALESCE_INTERVAL`].
    Axes {
        /// The pad that moved.
        player_id: u8,
    },
    /// The pad is gone and its card must leave the panel.
    Gone {
        /// The pad that disconnected.
        player_id: u8,
    },
}

impl PadEvent {
    /// The event one client message implies for the panels.
    ///
    /// A D-pad reading is a button edge even though it arrives as an axis: the
    /// shipped `dpad` mode sends `dpadVert`/`dpadHorz`, and those two names resolve
    /// to the four directions. They are sent immediately, because coalescing them
    /// with analog motion would let a tap shorter than the window collapse into
    /// nothing — the defect the button path no longer has, reachable again through
    /// the axis one.
    #[must_use]
    pub fn for_message(player_id: u8, message: &ClientMessage) -> Self {
        match message {
            ClientMessage::Axis { axis, .. }
                if axis.as_deref().is_none_or(|name| !is_dpad_axis(name)) =>
            {
                Self::Axes { player_id }
            }
            _ => Self::Now { player_id },
        }
    }
}

/// The six axes of one pad, in the browser's names and domain.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AxesView {
    /// Left stick, `-1.0..=1.0`, positive to the right.
    pub left_x: f32,
    /// Left stick, `-1.0..=1.0`, positive up.
    pub left_y: f32,
    /// Right stick, `-1.0..=1.0`, positive to the right.
    pub right_x: f32,
    /// Right stick, `-1.0..=1.0`, positive up.
    pub right_y: f32,
    /// Left trigger, `0.0..=1.0`.
    pub left_trigger: f32,
    /// Right trigger, `0.0..=1.0`.
    pub right_trigger: f32,
}

impl AxesView {
    /// Reads the six known axes out of the map a session keeps.
    ///
    /// [`axis_input`] is the same translation the pad uses, so a name this server
    /// cannot honour is left out here too, and a value the browser sent out of
    /// range is shown clamped exactly as the kernel will receive it.
    #[must_use]
    pub fn from_names(axes: &BTreeMap<String, f32>) -> Self {
        let mut view = Self::default();
        for (name, value) in axes {
            let Some(PadInput::Axis { axis, value }) = axis_input(name, *value) else {
                continue;
            };
            match axis {
                PadAxis::LeftX => view.left_x = value,
                PadAxis::LeftY => view.left_y = value,
                PadAxis::RightX => view.right_x = value,
                PadAxis::RightY => view.right_y = value,
                PadAxis::LeftTrigger => view.left_trigger = value,
                PadAxis::RightTrigger => view.right_trigger = value,
            }
        }
        view
    }
}

/// Everything the panel shows about one pad.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PadView {
    /// 1-based position in the roster, contiguous by construction.
    ///
    /// The panel numbers and colours the card with this value. It is derived from
    /// where the pad sits now, so a pad moves up when one ahead of it disconnects;
    /// `player_id` remains the identity the stream and the settings calls use.
    pub number: u8,
    /// Identifier the pad was assigned, recycled after it disconnects.
    pub player_id: u8,
    /// Short name: what the browser reported, or `Mando N`.
    pub label: String,
    /// Layout codes currently held, sorted.
    pub buttons: Vec<String>,
    /// Every axis, neutral when the browser has not moved it.
    pub axes: AxesView,
    /// Whether this client wants key feedback sounds.
    pub sound_enabled: bool,
    /// Whether this client wants haptic feedback.
    pub vibration_enabled: bool,
    /// Layout identifier this client is using.
    pub layout: String,
    /// Custom name the panel gave this device, or [`None`] while it uses the
    /// automatic label. The card needs it to pre-fill the rename field, because
    /// `label` may be the reported platform instead.
    pub name: Option<String>,
}

/// A message the admin channel sends.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum AdminMessage {
    /// Every connected pad, sent once when a panel connects.
    Pads {
        /// The pads, ordered by player id.
        pads: Vec<PadView>,
    },
    /// One pad changed: the same object the snapshot holds, without the wrapper.
    Pad(PadView),
    /// One pad disconnected.
    Gone {
        /// The pad that left.
        player_id: u8,
    },
}

impl AdminMessage {
    /// Serializes to the exact wire form.
    ///
    /// # Panics
    ///
    /// Cannot panic: every field is a plain JSON-compatible scalar, list or map.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("AdminMessage is always serializable")
    }
}

/// Fan-out of [`PadEvent`]s from the input path to every connected panel.
///
/// Cloning is cheap and shares the ring, which is what lets a handler publish
/// after releasing the state lock instead of holding it across a send.
#[derive(Debug, Clone)]
pub struct AdminChannel {
    events: broadcast::Sender<PadEvent>,
}

impl Default for AdminChannel {
    fn default() -> Self {
        Self::new()
    }
}

impl AdminChannel {
    /// Builds a channel with no subscriber.
    #[must_use]
    pub fn new() -> Self {
        let (events, _receiver) = broadcast::channel(EVENT_BUFFER);
        Self { events }
    }

    /// Subscribes one panel to every event published from now on.
    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<PadEvent> {
        self.events.subscribe()
    }

    /// Publishes one event without ever waiting for a panel.
    ///
    /// This is the whole cost the input path pays: one write into a fixed-size
    /// ring. A panel that is not connected is not an error, and a panel that stops
    /// reading loses the oldest events instead of making this call wait.
    pub fn publish(&self, event: PadEvent) {
        let _no_subscribers = self.events.send(event);
    }
}

/// The socket a panel is served on: a place to write, nothing to read.
type PanelSender = SplitSink<WebSocket, Message>;

/// Serves one panel until it disconnects.
///
/// The first message is always the snapshot, so a panel that connects to a busy
/// server draws every pad without asking for anything. Afterwards each change is
/// compared against what this panel already received, so a pad the panel already
/// knows is only mentioned when it really moved.
pub async fn serve(socket: WebSocket, shared: Shared) {
    let (mut sender, mut receiver) = socket.split();

    // Subscribed before the snapshot is read: an event published in between must
    // reach this panel, and the duplicate it may cause is filtered by the
    // comparison below.
    let mut events = lock(&shared).admin.subscribe();

    let initial = views(&shared);
    if !send(
        &mut sender,
        &AdminMessage::Pads {
            pads: initial.clone(),
        },
    )
    .await
    {
        return;
    }
    let mut sent = index(initial);
    let mut dirty: BTreeSet<u8> = BTreeSet::new();

    let mut ticker = tokio::time::interval(AXIS_COALESCE_INTERVAL);
    // A slow tick must not be paid back as a burst of catch-up ticks: axis motion
    // has no history worth replaying, only a current position.
    ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            incoming = receiver.next() => match incoming {
                // Read-only: the frame is dropped, whatever it says. Closing the
                // socket over one would take the panel offline for a stray write.
                Some(Ok(Message::Close(_)) | Err(_)) | None => break,
                Some(Ok(_)) => {}
            },
            event = events.recv() => match event {
                Ok(PadEvent::Now { player_id }) => {
                    dirty.remove(&player_id);
                    if !flush(&mut sender, &shared, player_id, &mut sent).await {
                        break;
                    }
                }
                Ok(PadEvent::Axes { player_id }) => {
                    dirty.insert(player_id);
                }
                Ok(PadEvent::Gone { player_id }) => {
                    dirty.remove(&player_id);
                    sent.remove(&player_id);
                    if !send(&mut sender, &AdminMessage::Gone { player_id }).await {
                        break;
                    }
                    // The hole closes: every pad behind it moves up one number, so
                    // the cards already on screen would keep stale numbers. The
                    // resync comparison is keyed by player id and compares the whole
                    // view, `number` included, so it sends a `pad` for exactly the
                    // pads that moved. Re-sending every remaining pad is accepted by
                    // the panel too, but the comparison already knows which ones
                    // changed and reuses one path instead of a second rule.
                    if !resync(&mut sender, &shared, &mut sent).await {
                        break;
                    }
                }
                Err(RecvError::Lagged(_)) => {
                    // This panel fell behind far enough that changes were dropped,
                    // and a missed `gone` would leave a card that never leaves. It
                    // is resynchronised with the current picture, in the same three
                    // messages it already understands, so nothing learns a second
                    // protocol for being slow.
                    dirty.clear();
                    if !resync(&mut sender, &shared, &mut sent).await {
                        break;
                    }
                }
                Err(RecvError::Closed) => break,
            },
            _ = ticker.tick() => {
                for player_id in std::mem::take(&mut dirty) {
                    if !flush(&mut sender, &shared, player_id, &mut sent).await {
                        return;
                    }
                }
            }
        }
    }
}

/// Brings a panel that fell behind back in line with the server.
///
/// Sends `gone` for every card the panel still holds that no longer exists, and a
/// `pad` for every pad whose state differs from what it last received. Nothing is
/// sent for a pad that did not change.
///
async fn resync(
    sender: &mut PanelSender,
    shared: &Shared,
    sent: &mut BTreeMap<u8, PadView>,
) -> bool {
    let current = views(shared);
    let present: BTreeSet<u8> = current.iter().map(|pad| pad.player_id).collect();
    let missing: Vec<u8> = sent
        .keys()
        .copied()
        .filter(|player_id| !present.contains(player_id))
        .collect();
    for player_id in missing {
        sent.remove(&player_id);
        if !send(sender, &AdminMessage::Gone { player_id }).await {
            return false;
        }
    }
    for view in current {
        if sent.get(&view.player_id) == Some(&view) {
            continue;
        }
        if !send(sender, &AdminMessage::Pad(view.clone())).await {
            return false;
        }
        sent.insert(view.player_id, view);
    }
    true
}

/// Reads every pad the server is serving, ordered by player id.
fn views(shared: &Shared) -> Vec<PadView> {
    lock(shared).sessions.views()
}

/// Indexes a snapshot by player id, which is what the comparison is keyed on.
fn index(pads: Vec<PadView>) -> BTreeMap<u8, PadView> {
    pads.into_iter().map(|pad| (pad.player_id, pad)).collect()
}

/// Sends the current view of one pad when it differs from what this panel has.
///
/// Returns `false` when the panel is gone.
async fn flush(
    sender: &mut PanelSender,
    shared: &Shared,
    player_id: u8,
    sent: &mut BTreeMap<u8, PadView>,
) -> bool {
    let view = lock(shared).sessions.view_of(player_id);
    let Some(view) = view else {
        // The pad left between the event and this read; its `gone` follows, and it
        // is not this subscriber's job to invent one.
        return true;
    };
    if sent.get(&player_id) == Some(&view) {
        // Nothing the panel can see has changed: a press held down produces no
        // traffic, and the axis window stays silent while the stick rests.
        return true;
    }
    if !send(sender, &AdminMessage::Pad(view.clone())).await {
        return false;
    }
    sent.insert(player_id, view);
    true
}

/// Writes one message, reporting whether the panel is still there.
async fn send(sender: &mut PanelSender, message: &AdminMessage) -> bool {
    sender
        .send(Message::Text(message.to_json().into()))
        .await
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn axis(name: Option<&str>) -> ClientMessage {
        ClientMessage::Axis {
            axis: name.map(str::to_owned),
            value: 1.0,
        }
    }

    #[test]
    fn a_dpad_reading_is_a_discrete_change_and_a_stick_is_motion() {
        // Red when a D-pad reading is classified as analog motion: its two edges
        // then wait for the 34 ms window, and a tap shorter than the window is
        // coalesced into nothing — the defect the button path no longer has.
        for name in ["dpadVert", "dpadHorz"] {
            assert_eq!(
                PadEvent::for_message(1, &axis(Some(name))),
                PadEvent::Now { player_id: 1 },
                "{name} is a button edge, not motion"
            );
        }
        for name in [
            "leftX",
            "leftY",
            "rightX",
            "rightY",
            "leftTrigger",
            "rightTrigger",
            "tilt",
        ] {
            assert_eq!(
                PadEvent::for_message(1, &axis(Some(name))),
                PadEvent::Axes { player_id: 1 },
                "{name} is analog motion"
            );
        }
        assert_eq!(
            PadEvent::for_message(1, &axis(None)),
            PadEvent::Axes { player_id: 1 },
            "an axis frame with no name changes nothing and is not discrete"
        );
        // Everything that is not an axis is a change the panel needs at once.
        assert_eq!(
            PadEvent::for_message(
                2,
                &ClientMessage::ButtonDown {
                    button: Some("BA".to_owned()),
                },
            ),
            PadEvent::Now { player_id: 2 }
        );
        assert_eq!(
            PadEvent::for_message(
                3,
                &ClientMessage::Unknown {
                    kind: "rumble".to_owned(),
                },
            ),
            PadEvent::Now { player_id: 3 }
        );
    }
}

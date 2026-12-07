//! Who is connected, what they are pressing, and how to let go cleanly.
//!
//! The session layer is pure: it records state and returns the pad events a
//! backend should emit. It holds no sockets beyond an outbound channel, so all
//! of it is unit-testable without a network.

use crate::admin::{AxesView, PadView};
use crate::config::Defaults;
use crate::messages::{Locale, Message};
use mando_core::{ClientMessage, PadInput, ServerMessage, axis_input, button_input, dpad_edges};
use mando_input::{NullFactory, NullPad, PadFactory, RumbleSink, VirtualPad};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedSender;

/// Longest custom device name accepted from the panel, in characters.
///
/// Twenty-four is enough for a room or a person and short enough that the card
/// header never has to wrap: the name is drawn in one line beside the pencil.
pub const MAX_NAME_LEN: usize = 24;

/// Why a name typed in the panel was refused.
///
/// Both arms have a message because the panel shows it verbatim: a name this server
/// will not store is answered with a `400` and the reason, never silently truncated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameError {
    /// Longer than [`MAX_NAME_LEN`] characters once trimmed.
    TooLong,
    /// Carries a control character, which a browser has no use for.
    ControlCharacters,
    /// Nothing in it would draw a pixel on the card once trimmed.
    Invisible,
}

impl NameError {
    /// The sentence this refusal is answered with.
    #[must_use]
    pub fn notice(self) -> Message {
        match self {
            Self::TooLong => Message::NameTooLong,
            Self::ControlCharacters => Message::NameWithControlCharacters,
            Self::Invisible => Message::NameInvisible,
        }
    }

    /// The message the panel shows, in `locale`.
    #[must_use]
    pub fn message(self, locale: Locale) -> String {
        self.notice().text(locale)
    }
}

/// Whether `character` takes no visible room on the card.
///
/// Whitespace, control characters and the format characters draw nothing: a
/// zero-width space, a zero-width joiner, a bidi mark, the byte-order mark and the
/// variation selectors are all part of a name only as decoration. A name made of
/// nothing but these would leave the card blank while the file claims it remembers
/// a name, so it is refused instead.
fn is_invisible(character: char) -> bool {
    character.is_control()
        || character.is_whitespace()
        || matches!(
            character,
            '\u{00AD}'
                | '\u{061C}'
                | '\u{180E}'
                | '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2060}'..='\u{2064}'
                | '\u{2066}'..='\u{206F}'
                | '\u{FE00}'..='\u{FE0F}'
                | '\u{FEFF}'
        )
}

/// Cleans a device name coming from the panel.
///
/// The string comes from a browser, so it is not trusted: it is trimmed, control
/// characters are refused instead of stored, and anything past [`MAX_NAME_LEN`]
/// characters is a rejection rather than a silent cut — the owner typed a name and
/// has to know which one was saved. A name that would draw nothing (only spaces,
/// zero-width spaces or joiners) is refused too: storing it would leave the card
/// blank while the config file says the device has a name.
///
/// Only a genuinely empty string means "forget the custom name": the panel clears
/// the field to fall back to the automatic label. A field the browser filled with
/// blanks is a mistake, not a clear.
///
/// # Errors
///
/// Returns [`NameError`] when the name is too long, carries a control character or
/// has nothing visible in it.
pub fn clean_name(raw: &str) -> Result<Option<String>, NameError> {
    if raw.is_empty() {
        return Ok(None);
    }
    if raw.chars().any(char::is_control) {
        return Err(NameError::ControlCharacters);
    }
    let trimmed = raw.trim();
    if trimmed.chars().all(is_invisible) {
        return Err(NameError::Invisible);
    }
    if trimmed.chars().count() > MAX_NAME_LEN {
        return Err(NameError::TooLong);
    }
    Ok(Some(trimmed.to_owned()))
}

/// What the browser reported about itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    /// Full user agent string.
    pub user_agent: String,
    /// Platform reported by the browser.
    pub platform: String,
    /// Touch capacity, used to tell an iPad from a Mac.
    pub max_touch_points: Option<u32>,
    /// Whether this is an iOS or iPadOS device.
    pub is_ios: bool,
}

/// One row of `GET /api/clients`, shaped as the admin panel already expects.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientSummary {
    /// 1-based position in the roster, contiguous by construction.
    ///
    /// Derived from where the client sits in the ordered roster, never stored:
    /// a disconnect closes its hole and every client after it moves up one. It is
    /// what a person reads; `player_id` stays the identity.
    pub number: u8,
    /// Stable per-connection identifier, recycled after disconnect.
    pub player_id: u8,
    /// Peer address, or `desconocida` when the transport did not expose one.
    pub remote_address: String,
    /// Number of layout buttons currently held.
    pub buttons_count: usize,
    /// Number of axes currently non-neutral.
    pub axes_count: usize,
    /// Whether this client wants key feedback sounds.
    pub sound_enabled: bool,
    /// Whether this client wants haptic feedback.
    pub vibration_enabled: bool,
    /// Layout identifier this client is using.
    pub layout: String,
    /// Custom name the panel stored for this device, when it has one.
    pub name: Option<String>,
    /// Device details, once the browser has reported them.
    pub device_info: Option<DeviceInfo>,
}

impl DeviceInfo {
    /// Stable identifier of this device across reconnects.
    ///
    /// Built from the three fields the browser reports and nothing else, so the
    /// same phone is recognised after a reload. [`fingerprint`] explains why it
    /// is hashed.
    #[must_use]
    pub fn fingerprint(&self) -> String {
        fingerprint(&self.user_agent, &self.platform, self.max_touch_points)
    }
}

/// Builds the short, stable fingerprint of a device.
///
/// The three reported fields are the identity; they are hashed with FNV-1a and
/// rendered as sixteen hex digits because the fingerprint is what the config
/// file stores. Persisting the raw user agent would turn a preferences file into
/// a record of who connected, and it is not needed to recognise a phone.
///
/// The parts are separated inside the hash so `("ab", "c")` and `("a", "bc")`
/// stay distinct, and an absent touch count has its own marker so a device that
/// reports no `maxTouchPoints` is not confused with one reporting `0`.
#[must_use]
pub fn fingerprint(user_agent: &str, platform: &str, max_touch_points: Option<u32>) -> String {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    const SEPARATOR: u8 = 0xff;

    let touch = max_touch_points.map_or_else(|| "-".to_owned(), |points| points.to_string());
    let mut hash = OFFSET;
    for part in [user_agent, platform, touch.as_str()] {
        for byte in part.bytes().chain(std::iter::once(SEPARATOR)) {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(PRIME);
        }
    }
    format!("{hash:016x}")
}

/// One connected client: its state, its pad and where to send it messages.
pub struct Session {
    player_id: u8,
    remote_address: String,
    buttons: BTreeSet<String>,
    axes: BTreeMap<String, f32>,
    sound_enabled: bool,
    vibration_enabled: bool,
    layout: String,
    name: Option<String>,
    device_info: Option<DeviceInfo>,
    fingerprint: Option<String>,
    pad: Box<dyn VirtualPad>,
}

impl Session {
    /// Builds a session over a specific backend.
    ///
    /// [`SessionManager::assign`] takes the pad from its factory and hands it
    /// here; tests use it to pin a backend they control. `defaults` is what the
    /// device receives when it remembers nothing of its own: the layout it renders
    /// and the two feedbacks. They are read once, here, so changing a global
    /// default never reaches a pad that is already on screen.
    #[must_use]
    pub fn with_pad(
        player_id: u8,
        remote_address: String,
        defaults: &Defaults,
        pad: Box<dyn VirtualPad>,
    ) -> Self {
        Self {
            player_id,
            remote_address,
            buttons: BTreeSet::new(),
            axes: BTreeMap::new(),
            sound_enabled: defaults.sound_enabled,
            vibration_enabled: defaults.vibration_enabled,
            layout: defaults.layout.clone(),
            name: None,
            device_info: None,
            fingerprint: None,
            pad,
        }
    }

    /// Identifier of this client.
    #[must_use]
    pub const fn player_id(&self) -> u8 {
        self.player_id
    }

    /// Layout this client is using.
    #[must_use]
    pub fn layout(&self) -> &str {
        &self.layout
    }

    /// Replaces the layout identifier.
    pub fn set_layout(&mut self, layout: String) {
        self.layout = layout;
    }

    /// The custom name the panel gave this device, if any.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Replaces the custom name, or forgets it when it is [`None`].
    pub fn set_name(&mut self, name: Option<String>) {
        self.name = name;
    }

    /// Fingerprint of the device this client reported, once it has.
    ///
    /// [`None`] until the browser sends `device_info`: the server then has no
    /// way to know which device is behind the socket.
    #[must_use]
    pub fn fingerprint(&self) -> Option<&str> {
        self.fingerprint.as_deref()
    }

    /// Whether key feedback sounds are enabled.
    #[must_use]
    pub const fn sound_enabled(&self) -> bool {
        self.sound_enabled
    }

    /// Enables or disables key feedback sounds.
    pub const fn set_sound_enabled(&mut self, enabled: bool) {
        self.sound_enabled = enabled;
    }

    /// Whether haptic feedback is enabled.
    #[must_use]
    pub const fn vibration_enabled(&self) -> bool {
        self.vibration_enabled
    }

    /// Enables or disables haptic feedback.
    pub const fn set_vibration_enabled(&mut self, enabled: bool) {
        self.vibration_enabled = enabled;
    }

    /// The greeting sent as soon as the socket opens.
    ///
    /// `number` is the pad's position in the roster at this moment. A pad that
    /// later moves up because another one disconnected keeps this sentence as it
    /// was: the phone shows nothing else about its number, so re-announcing it
    /// would need a message type for a change the phone does not act on.
    ///
    /// `locale` is the language the server stored, read at the moment the socket
    /// opens: the phone app reads that same setting, so the greeting and the words
    /// around it speak the same language.
    #[must_use]
    pub fn hello(&self, number: u8, locale: Locale) -> ServerMessage {
        ServerMessage::Hello {
            player_id: self.player_id,
            sound_enabled: self.sound_enabled,
            vibration_enabled: self.vibration_enabled,
            layout: self.layout.clone(),
            message: Message::Greeting(number).text(locale),
        }
    }

    /// The message sent after the admin panel changes this client's settings.
    #[must_use]
    pub fn settings(&self) -> ServerMessage {
        ServerMessage::Settings {
            sound_enabled: self.sound_enabled,
            vibration_enabled: self.vibration_enabled,
            layout: self.layout.clone(),
        }
    }

    /// Records one client message and returns the pad events it implies.
    ///
    /// Unknown codes and malformed fields are recorded as far as possible and
    /// emit nothing: a bad message must never break a live pad.
    pub fn apply(&mut self, message: ClientMessage) -> Vec<PadInput> {
        match message {
            ClientMessage::ButtonDown { button } => self.press_button(button.as_deref(), true),
            ClientMessage::ButtonUp { button } => self.press_button(button.as_deref(), false),
            ClientMessage::Axis { axis, value } => self.set_axis(axis.as_deref(), value),
            ClientMessage::DeviceInfo {
                user_agent,
                platform,
                max_touch_points,
                is_ios,
                layout,
            } => {
                let info = DeviceInfo {
                    user_agent,
                    platform,
                    max_touch_points,
                    is_ios,
                };
                self.fingerprint = Some(info.fingerprint());
                self.device_info = Some(info);
                if let Some(layout) = layout {
                    self.layout = layout;
                }
                Vec::new()
            }
            ClientMessage::Unknown { .. } => Vec::new(),
        }
    }

    fn press_button(&mut self, code: Option<&str>, pressed: bool) -> Vec<PadInput> {
        let Some(code) = code else {
            return Vec::new();
        };
        if pressed {
            self.buttons.insert(code.to_owned());
        } else {
            self.buttons.remove(code);
        }
        button_input(code, pressed).map_or_else(Vec::new, |input| vec![input])
    }

    fn set_axis(&mut self, name: Option<&str>, value: f64) -> Vec<PadInput> {
        let Some(name) = name else {
            return Vec::new();
        };
        // The browser sends a normalized f64 and `axis_input` clamps the value
        // to the axis domain immediately, so narrowing to f32 loses no range.
        #[allow(clippy::cast_possible_truncation)]
        let value = value as f32;

        // A D-pad direction arrives as an absolute axis, and each reading is a
        // pair of edges. They take the button path on purpose: the direction lands
        // in `buttons`, which is where the panel lights it from, and `release_all`
        // then lets it go when the phone disconnects. Storing the reading as an
        // axis instead would leave both without anything to see.
        if let Some(edges) = dpad_edges(name, value) {
            let mut events = Vec::with_capacity(edges.len());
            for (button, pressed) in edges {
                // For the four directions the pad's name is the layout code the
                // browser uses (`UP`, `DOWN`, `LEFT`, `RIGHT`).
                events.extend(self.press_button(Some(button.as_x360_name()), pressed));
            }
            return events;
        }

        self.axes.insert(name.to_owned(), value);
        axis_input(name, value).map_or_else(Vec::new, |input| vec![input])
    }

    /// Forgets every held input and returns the events that neutralise the pad.
    ///
    /// This is what runs on disconnect: the pad cannot keep a button pressed
    /// once its owner is gone.
    pub fn release_all(&mut self) -> Vec<PadInput> {
        let mut events = Vec::new();
        for code in std::mem::take(&mut self.buttons) {
            if let Some(input) = button_input(&code, false) {
                events.push(input);
            }
        }
        for name in std::mem::take(&mut self.axes).into_keys() {
            if let Some(input) = axis_input(&name, 0.0) {
                events.push(input);
            }
        }
        events
    }

    /// Sends the given events to the backend, logging instead of failing.
    pub fn emit(&mut self, events: &[PadInput]) {
        for input in events {
            let result = match *input {
                PadInput::Button { button, pressed } => self.pad.set_button(button, pressed),
                PadInput::Axis { axis, value } => self.pad.set_axis(axis, value),
            };
            if let Err(error) = result {
                tracing::warn!(player_id = self.player_id, %error, "no se pudo emitir al mando virtual");
            }
        }
    }

    /// Short name the admin panel shows for this pad.
    ///
    /// The custom name the owner typed wins, because that is the one they chose;
    /// then what the browser reported, which is what its user recognises; then
    /// `Mando N`, so two pads on the same panel are never two identical rows.
    ///
    /// The name is stored already trimmed and validated ([`clean_name`]), so an
    /// empty one never reaches here and cannot blank the card.
    #[must_use]
    pub fn label(&self) -> String {
        if let Some(name) = self.name.as_deref() {
            return name.to_owned();
        }
        let platform = self
            .device_info
            .as_ref()
            .map(|info| info.platform.trim())
            .unwrap_or_default();
        if !platform.is_empty() {
            return platform.to_owned();
        }
        if self.device_info.as_ref().is_some_and(|info| info.is_ios) {
            return "iOS".to_owned();
        }
        format!("Mando {}", self.player_id)
    }

    /// Everything `/ws/admin` reports about this pad.
    ///
    /// Built from the state the session already keeps, never from the wire: what
    /// the panel shows is what the pad was told, which is the only reading that
    /// cannot disagree with the controller in the kernel. `number` comes from the
    /// roster, because a session has no way to know who is ahead of it.
    #[must_use]
    pub fn view(&self, number: u8) -> PadView {
        PadView {
            number,
            player_id: self.player_id,
            label: self.label(),
            buttons: self.buttons.iter().cloned().collect(),
            axes: AxesView::from_names(&self.axes),
            sound_enabled: self.sound_enabled,
            vibration_enabled: self.vibration_enabled,
            layout: self.layout.clone(),
            name: self.name.clone(),
        }
    }

    /// Snapshot for `GET /api/clients`.
    #[must_use]
    pub fn summary(&self, number: u8) -> ClientSummary {
        ClientSummary {
            number,
            player_id: self.player_id,
            remote_address: self.remote_address.clone(),
            buttons_count: self.buttons.len(),
            axes_count: self.axes.len(),
            sound_enabled: self.sound_enabled,
            vibration_enabled: self.vibration_enabled,
            layout: self.layout.clone(),
            name: self.name.clone(),
            device_info: self.device_info.clone(),
        }
    }
}

/// The 1-based number the panel shows for the entry at `index`.
///
/// The roster cannot hold more entries than the 255 identifiers a `u8` can
/// address, so the conversion fits; the saturated fallback exists only so this
/// function cannot panic.
fn display_number(index: usize) -> u8 {
    u8::try_from(index + 1).unwrap_or(u8::MAX)
}

struct Entry {
    session: Session,
    outbound: UnboundedSender<ServerMessage>,
}

/// Every connected client, keyed by player id.
pub struct SessionManager {
    next_player_id: u8,
    free_player_ids: Vec<u8>,
    entries: BTreeMap<u8, Entry>,
    pads: Arc<dyn PadFactory>,
}

impl std::fmt::Debug for SessionManager {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SessionManager")
            .field("clients", &self.entries.len())
            .field("next_player_id", &self.next_player_id)
            .field("free_player_ids", &self.free_player_ids)
            .field("pads", &self.pads)
            .finish()
    }
}

impl Default for SessionManager {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionManager {
    /// Builds an empty manager whose clients get no real pad.
    #[must_use]
    pub fn new() -> Self {
        Self::with_factory(Arc::new(NullFactory))
    }

    /// Builds an empty manager whose clients get their pad from `pads`.
    #[must_use]
    pub fn with_factory(pads: Arc<dyn PadFactory>) -> Self {
        Self {
            next_player_id: 1,
            free_player_ids: Vec::new(),
            entries: BTreeMap::new(),
            pads,
        }
    }

    /// Registers a new client, recycling the lowest free identifier.
    ///
    /// The new session asks the factory for its pad. A factory failure is not a
    /// reason to refuse the client: it connects with a [`NullPad`], so the panel
    /// still sees it, and the failure is logged once for that client.
    ///
    /// `defaults` is what the device receives when the config remembers nothing for
    /// it: the layout and the two feedbacks. It is passed in at this moment instead
    /// of being read from a field, which is what keeps a global default from
    /// reaching a pad that is already connected.
    ///
    /// The pad is also wired to this client's outbound channel, which is how a
    /// backend reports force feedback: one [`ServerMessage::Rumble`] per request
    /// reaches the socket the caller passed. The channel lives exactly as long as
    /// the connection, so a pad that reports after the client is gone writes into
    /// a closed channel and the request is dropped instead of reaching anyone
    /// else's socket.
    ///
    /// Returns `None` when every identifier is taken.
    pub fn assign(
        &mut self,
        defaults: &Defaults,
        remote_address: String,
        outbound: UnboundedSender<ServerMessage>,
    ) -> Option<u8> {
        let player_id = self.take_player_id()?;
        let mut pad = match self.pads.create() {
            Ok(pad) => pad,
            Err(error) => {
                tracing::warn!(player_id, %error, "sin mando virtual para este cliente");
                Box::new(NullPad)
            }
        };
        let socket = outbound.clone();
        pad.attach_rumble(RumbleSink::new(move |value| {
            // A closed socket is not an error here: the client is gone and the
            // session that owned the pad is already being released.
            let _dropped = socket.send(ServerMessage::rumble(value));
        }));
        let session = Session::with_pad(player_id, remote_address, defaults, pad);
        self.entries.insert(player_id, Entry { session, outbound });
        Some(player_id)
    }

    fn take_player_id(&mut self) -> Option<u8> {
        if !self.free_player_ids.is_empty() {
            return Some(self.free_player_ids.remove(0));
        }
        let player_id = self.next_player_id;
        self.next_player_id = self.next_player_id.checked_add(1)?;
        Some(player_id)
    }

    /// Removes a client, neutralising its pad first.
    ///
    /// Returns the events emitted, so the caller can log what was released.
    pub fn release(&mut self, player_id: u8) -> Option<Vec<PadInput>> {
        let mut entry = self.entries.remove(&player_id)?;
        let events = entry.session.release_all();
        entry.session.emit(&events);
        if !self.free_player_ids.contains(&player_id) {
            self.free_player_ids.push(player_id);
            self.free_player_ids.sort_unstable();
        }
        Some(events)
    }

    /// Borrows one session.
    #[must_use]
    pub fn get(&self, player_id: u8) -> Option<&Session> {
        self.entries.get(&player_id).map(|entry| &entry.session)
    }

    /// Borrows one session mutably.
    pub fn get_mut(&mut self, player_id: u8) -> Option<&mut Session> {
        self.entries
            .get_mut(&player_id)
            .map(|entry| &mut entry.session)
    }

    /// Pushes the current settings of one session to its socket.
    ///
    /// Returns `false` when the client is gone or its socket is closed.
    pub fn send_settings(&self, player_id: u8) -> bool {
        self.entries
            .get(&player_id)
            .is_some_and(|entry| entry.outbound.send(entry.session.settings()).is_ok())
    }

    /// Snapshot of every client, ordered by player id and numbered by position.
    #[must_use]
    pub fn summaries(&self) -> Vec<ClientSummary> {
        self.entries
            .values()
            .enumerate()
            .map(|(index, entry)| entry.session.summary(display_number(index)))
            .collect()
    }

    /// Every client as the admin panel shows it, ordered by player id and
    /// numbered by position.
    #[must_use]
    pub fn views(&self) -> Vec<PadView> {
        self.entries
            .values()
            .enumerate()
            .map(|(index, entry)| entry.session.view(display_number(index)))
            .collect()
    }

    /// One client as the admin panel shows it, with the number it has right now.
    ///
    /// Used by the panel's incremental updates: a pad that moved up after a
    /// disconnect must be repainted with the number that follows from the roster,
    /// not the one it had when it joined.
    #[must_use]
    pub fn view_of(&self, player_id: u8) -> Option<PadView> {
        let number = self.number_of(player_id)?;
        self.get(player_id).map(|session| session.view(number))
    }

    /// One client as `GET /api/clients` would report it right now, with the
    /// number it has at this moment.
    #[must_use]
    pub fn summary_of(&self, player_id: u8) -> Option<ClientSummary> {
        let number = self.number_of(player_id)?;
        self.get(player_id).map(|session| session.summary(number))
    }

    /// The number `player_id` displays right now, if it is connected.
    #[must_use]
    pub fn number_of(&self, player_id: u8) -> Option<u8> {
        self.entries
            .keys()
            .position(|key| *key == player_id)
            .map(display_number)
    }

    /// How many clients are connected.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether no client is connected.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mando_core::{PadAxis, PadButton};
    use mando_input::{PadError, PadResult, VirtualPad};
    use std::sync::{Arc, Mutex as StdMutex};
    use tokio::sync::mpsc;

    /// Records what a session actually forwards to its backend.
    #[derive(Debug, Clone, Default)]
    struct SharedRecorder {
        events: Arc<StdMutex<Vec<String>>>,
    }

    impl VirtualPad for SharedRecorder {
        fn set_button(&mut self, button: PadButton, pressed: bool) -> PadResult<()> {
            self.events
                .lock()
                .unwrap()
                .push(format!("{button:?}:{pressed}"));
            Ok(())
        }

        fn set_axis(&mut self, axis: PadAxis, value: f32) -> PadResult<()> {
            self.events
                .lock()
                .unwrap()
                .push(format!("{axis:?}:{value}"));
            Ok(())
        }

        fn reset(&mut self) -> PadResult<()> {
            Ok(())
        }
    }

    /// A factory that hands out recording pads, so a test can see which pad a
    /// session actually received.
    #[derive(Debug, Default, Clone)]
    struct SharedFactory {
        pads: Arc<StdMutex<Vec<SharedRecorder>>>,
    }

    impl PadFactory for SharedFactory {
        fn create(&self) -> PadResult<Box<dyn VirtualPad>> {
            let recorder = SharedRecorder::default();
            self.pads.lock().unwrap().push(recorder.clone());
            Ok(Box::new(recorder))
        }
    }

    /// A factory with no device behind it, like a machine without `/dev/uinput`.
    #[derive(Debug, Clone, Copy)]
    struct UnavailableFactory;

    impl PadFactory for UnavailableFactory {
        fn create(&self) -> PadResult<Box<dyn VirtualPad>> {
            Err(PadError::Unavailable("sin /dev/uinput".to_owned()))
        }
    }

    /// A pad that keeps the sink its session attached, so a test can play the
    /// part of the kernel and ask for rumble.
    #[derive(Debug, Default, Clone)]
    struct RumbleablePad {
        sink: Arc<StdMutex<Option<RumbleSink>>>,
    }

    impl RumbleablePad {
        /// Reports one request, as the kernel would.
        fn report(&self, value: f32) {
            self.sink
                .lock()
                .unwrap()
                .as_ref()
                .expect("the session must wire a rumble sink")
                .report(value);
        }
    }

    impl VirtualPad for RumbleablePad {
        fn set_button(&mut self, _button: PadButton, _pressed: bool) -> PadResult<()> {
            Ok(())
        }

        fn set_axis(&mut self, _axis: PadAxis, _value: f32) -> PadResult<()> {
            Ok(())
        }

        fn reset(&mut self) -> PadResult<()> {
            Ok(())
        }

        fn attach_rumble(&mut self, sink: RumbleSink) {
            *self.sink.lock().unwrap() = Some(sink);
        }
    }

    /// A factory whose pads report their own rumble requests.
    #[derive(Debug, Default, Clone)]
    struct RumbleableFactory {
        pads: Arc<StdMutex<Vec<RumbleablePad>>>,
    }

    impl PadFactory for RumbleableFactory {
        fn create(&self) -> PadResult<Box<dyn VirtualPad>> {
            let pad = RumbleablePad::default();
            self.pads.lock().unwrap().push(pad.clone());
            Ok(Box::new(pad))
        }
    }

    fn down(button: &str) -> ClientMessage {
        ClientMessage::ButtonDown {
            button: Some(button.to_owned()),
        }
    }

    fn up(button: &str) -> ClientMessage {
        ClientMessage::ButtonUp {
            button: Some(button.to_owned()),
        }
    }

    fn axis(name: &str, value: f64) -> ClientMessage {
        ClientMessage::Axis {
            axis: Some(name.to_owned()),
            value,
        }
    }

    fn manager_with_one_client() -> SessionManager {
        let mut manager = SessionManager::new();
        let (outbound, _rx) = mpsc::unbounded_channel();
        manager.assign(
            &Defaults::with_layout("default"),
            "127.0.0.1:1234".to_owned(),
            outbound,
        );
        manager
    }

    /// One client whose pad records what it is asked to emit, in order.
    fn manager_with_recorder() -> (SessionManager, SharedFactory) {
        let factory = SharedFactory::default();
        let mut manager = SessionManager::with_factory(Arc::new(factory.clone()));
        let (outbound, _rx) = mpsc::unbounded_channel();
        manager.assign(
            &Defaults::with_layout("default"),
            "127.0.0.1:1234".to_owned(),
            outbound,
        );
        (manager, factory)
    }

    /// Everything the single pad of `factory` was asked to emit.
    fn emitted(factory: &SharedFactory) -> Vec<String> {
        let pads = factory.pads.lock().unwrap();
        assert_eq!(pads.len(), 1, "one client, one pad");
        pads[0].events.lock().unwrap().clone()
    }

    #[test]
    fn a_session_gets_the_pad_its_factory_creates() {
        // Red when `assign` builds a `NullPad` instead of asking the factory,
        // which would silently drop every event of a real client.
        let factory = SharedFactory::default();
        let mut manager = SessionManager::with_factory(Arc::new(factory.clone()));
        let (outbound, _rx) = mpsc::unbounded_channel();
        manager.assign(&Defaults::with_layout("default"), "a".to_owned(), outbound);

        let events = manager.get_mut(1).unwrap().apply(down("BA"));
        manager.get_mut(1).unwrap().emit(&events);

        let pads = factory.pads.lock().unwrap();
        assert_eq!(pads.len(), 1, "one client, one pad");
        assert_eq!(pads[0].events.lock().unwrap().as_slice(), ["A:true"]);
    }

    #[test]
    fn a_dpad_axis_becomes_the_direction_it_points_at() {
        // Red when `set_axis` keeps `dpadVert`/`dpadHorz` as unknown axes: the
        // session's button set stays empty, so the preview lights nothing and the
        // pad receives no direction — which is exactly what a phone in `dpad`
        // mode sends.
        let (mut manager, factory) = manager_with_recorder();

        let events = manager.get_mut(1).unwrap().apply(axis("dpadVert", 1.0));
        manager.get_mut(1).unwrap().emit(&events);
        assert_eq!(manager.get(1).unwrap().view(1).buttons, ["UP"]);
        assert_eq!(emitted(&factory), ["Up:true", "Down:false"]);

        // The reading is absolute: pointing down releases up in the same event.
        let events = manager.get_mut(1).unwrap().apply(axis("dpadVert", -1.0));
        manager.get_mut(1).unwrap().emit(&events);
        assert_eq!(manager.get(1).unwrap().view(1).buttons, ["DOWN"]);
        assert_eq!(emitted(&factory)[2..], ["Down:true", "Up:false"]);

        // A neutral reading releases both directions, held or not, so the kernel
        // cannot be left with a direction the browser no longer reports.
        let events = manager.get_mut(1).unwrap().apply(axis("dpadVert", 0.0));
        manager.get_mut(1).unwrap().emit(&events);
        assert!(
            manager.get(1).unwrap().view(1).buttons.is_empty(),
            "a neutral reading holds no direction"
        );
        assert_eq!(emitted(&factory)[4..], ["Up:false", "Down:false"]);

        // The horizontal axis is its own pair of buttons.
        let events = manager.get_mut(1).unwrap().apply(axis("dpadHorz", 1.0));
        manager.get_mut(1).unwrap().emit(&events);
        assert_eq!(manager.get(1).unwrap().view(1).buttons, ["RIGHT"]);
        assert_eq!(emitted(&factory)[6..], ["Right:true", "Left:false"]);
    }

    #[test]
    fn a_direction_held_by_a_dpad_axis_is_released_on_disconnect() {
        // Red when the D-pad edges bypass the session's button set: `release_all`
        // then has nothing to release, and the kernel keeps the direction pressed
        // after the phone is gone, which is the stuck button ADR 0002 forbids.
        let (mut manager, factory) = manager_with_recorder();

        let events = manager.get_mut(1).unwrap().apply(axis("dpadHorz", -1.0));
        manager.get_mut(1).unwrap().emit(&events);
        assert_eq!(emitted(&factory), ["Left:true", "Right:false"]);

        let released = manager.release(1).expect("the client is gone");
        assert_eq!(
            released.len(),
            1,
            "the held direction is the only thing left to release"
        );
        assert_eq!(emitted(&factory)[2..], ["Left:false"]);
    }

    #[test]
    fn a_factory_failure_keeps_the_session_alive() {
        // Red when a missing pad backend refuses the client or panics: the
        // panel must still see it and the socket must stay open.
        let mut manager = SessionManager::with_factory(Arc::new(UnavailableFactory));
        let (outbound, _rx) = mpsc::unbounded_channel();

        assert_eq!(
            manager.assign(&Defaults::with_layout("default"), "a".to_owned(), outbound),
            Some(1)
        );
        assert_eq!(manager.get_mut(1).unwrap().apply(down("BA")).len(), 1);
        assert_eq!(manager.len(), 1);
        assert!(manager.release(1).is_some());
    }

    #[test]
    fn players_get_consecutive_ids_starting_at_one() {
        let mut manager = SessionManager::new();
        let (tx1, _rx1) = mpsc::unbounded_channel();
        let (tx2, _rx2) = mpsc::unbounded_channel();
        assert_eq!(
            manager.assign(&Defaults::with_layout("default"), "a".to_owned(), tx1),
            Some(1)
        );
        assert_eq!(
            manager.assign(&Defaults::with_layout("default"), "b".to_owned(), tx2),
            Some(2)
        );
        assert_eq!(manager.len(), 2);
    }

    #[test]
    fn released_ids_are_recycled_lowest_first() {
        let mut manager = SessionManager::new();
        let (tx1, _rx1) = mpsc::unbounded_channel();
        let (tx2, _rx2) = mpsc::unbounded_channel();
        let (tx3, _rx3) = mpsc::unbounded_channel();
        manager.assign(&Defaults::with_layout("default"), "a".to_owned(), tx1);
        manager.assign(&Defaults::with_layout("default"), "b".to_owned(), tx2);
        manager.release(1);
        assert_eq!(
            manager.assign(&Defaults::with_layout("default"), "c".to_owned(), tx3),
            Some(1)
        );
    }

    #[test]
    fn hello_announces_the_player_and_its_settings() {
        let manager = manager_with_one_client();
        let hello = manager.get(1).unwrap().hello(1, Locale::Spanish);
        assert_eq!(
            hello,
            ServerMessage::Hello {
                player_id: 1,
                sound_enabled: true,
                vibration_enabled: true,
                layout: "default".to_owned(),
                message: "Conectado como Mando 1".to_owned(),
            }
        );
    }

    #[test]
    fn hello_speaks_the_language_it_is_given() {
        // Red environment: format the greeting where the session is built and an
        // English panel greets its pad in a language nobody chose.
        let manager = manager_with_one_client();
        let hello = manager.get(1).unwrap().hello(1, Locale::English);
        assert_eq!(
            hello,
            ServerMessage::Hello {
                player_id: 1,
                sound_enabled: true,
                vibration_enabled: true,
                layout: "default".to_owned(),
                message: "Connected as Mando 1".to_owned(),
            }
        );
    }

    #[test]
    fn pressing_and_releasing_a_button_emits_both_edges() {
        let mut manager = manager_with_one_client();
        let session = manager.get_mut(1).unwrap();
        assert_eq!(
            session.apply(down("BA")),
            vec![PadInput::Button {
                button: PadButton::A,
                pressed: true
            }]
        );
        assert_eq!(
            session.apply(up("BA")),
            vec![PadInput::Button {
                button: PadButton::A,
                pressed: false
            }]
        );
        assert_eq!(session.summary(1).buttons_count, 0);
    }

    #[test]
    fn a_layout_trigger_reports_as_an_axis() {
        let mut manager = manager_with_one_client();
        let session = manager.get_mut(1).unwrap();
        assert_eq!(
            session.apply(down("LT")),
            vec![PadInput::Axis {
                axis: PadAxis::LeftTrigger,
                value: 1.0
            }]
        );
    }

    #[test]
    fn unknown_button_codes_are_tracked_but_emit_nothing() {
        let mut manager = manager_with_one_client();
        let session = manager.get_mut(1).unwrap();
        assert_eq!(session.apply(down("ZZ")), Vec::new());
        assert_eq!(session.summary(1).buttons_count, 1);
    }

    #[test]
    fn a_message_without_a_button_is_ignored() {
        let mut manager = manager_with_one_client();
        let session = manager.get_mut(1).unwrap();
        assert_eq!(
            session.apply(ClientMessage::ButtonDown { button: None }),
            Vec::new()
        );
        assert_eq!(session.summary(1).buttons_count, 0);
    }

    #[test]
    fn axes_are_tracked_and_clamped() {
        let mut manager = manager_with_one_client();
        let session = manager.get_mut(1).unwrap();
        assert_eq!(
            session.apply(axis("leftX", 0.25)),
            vec![PadInput::Axis {
                axis: PadAxis::LeftX,
                value: 0.25
            }]
        );
        assert_eq!(
            session.apply(axis("rightY", 9.0)),
            vec![PadInput::Axis {
                axis: PadAxis::RightY,
                value: 1.0
            }]
        );
        assert_eq!(session.summary(1).axes_count, 2);
    }

    #[test]
    fn disconnect_releases_every_button_and_zeroes_every_axis() {
        let mut manager = manager_with_one_client();
        let session = manager.get_mut(1).unwrap();
        session.apply(down("BA"));
        session.apply(down("ST"));
        session.apply(axis("leftX", 0.9));

        let released = manager.release(1).unwrap();

        assert!(released.contains(&PadInput::Button {
            button: PadButton::A,
            pressed: false
        }));
        assert!(released.contains(&PadInput::Button {
            button: PadButton::Start,
            pressed: false
        }));
        assert!(released.contains(&PadInput::Axis {
            axis: PadAxis::LeftX,
            value: 0.0
        }));
        assert!(manager.get(1).is_none());
        assert_eq!(manager.len(), 0);
    }

    #[test]
    fn emit_forwards_events_to_the_backend() {
        let recorder = SharedRecorder::default();
        let mut session = Session::with_pad(
            1,
            "a".to_owned(),
            &Defaults::with_layout("default"),
            Box::new(recorder.clone()),
        );
        let events = session.apply(down("BA"));
        session.emit(&events);
        assert_eq!(recorder.events.lock().unwrap().as_slice(), ["A:true"]);
    }

    #[test]
    fn disconnect_emits_the_release_to_the_backend() {
        let recorder = SharedRecorder::default();
        let mut manager = SessionManager::new();
        let (tx, _rx) = mpsc::unbounded_channel();
        manager.entries.insert(
            1,
            Entry {
                session: Session::with_pad(
                    1,
                    "a".to_owned(),
                    &Defaults::with_layout("default"),
                    Box::new(recorder.clone()),
                ),
                outbound: tx,
            },
        );

        // Same order as the socket loop: record, forward, then release.
        let events = manager.get_mut(1).unwrap().apply(down("BA"));
        manager.get_mut(1).unwrap().emit(&events);
        manager.release(1);

        assert_eq!(
            recorder.events.lock().unwrap().as_slice(),
            ["A:true", "A:false"]
        );
        assert_eq!(manager.len(), 0);
    }

    #[test]
    fn a_device_fingerprint_is_stable_short_and_hex() {
        // Red environment: key the config on the raw user agent and this test's
        // `hashes` are the strings the browser sent, not sixteen hex digits.
        let iphone = fingerprint("Mozilla/5.0 (iPhone)", "iPhone", Some(5));
        assert_eq!(
            iphone,
            fingerprint("Mozilla/5.0 (iPhone)", "iPhone", Some(5))
        );
        assert_eq!(iphone.len(), 16, "{iphone}");
        assert!(
            iphone
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
            "{iphone}"
        );

        // Each of the three fields is part of the identity, and an absent touch
        // count is not the same as zero.
        assert_ne!(iphone, fingerprint("Mozilla/5.0 (iPad)", "iPhone", Some(5)));
        assert_ne!(iphone, fingerprint("Mozilla/5.0 (iPhone)", "iPad", Some(5)));
        assert_ne!(
            iphone,
            fingerprint("Mozilla/5.0 (iPhone)", "iPhone", Some(1))
        );
        assert_ne!(fingerprint("u", "p", None), fingerprint("u", "p", Some(0)));
        // The parts are separated, so two devices cannot collide by shifting a
        // character across the boundary.
        assert_ne!(fingerprint("ab", "c", None), fingerprint("a", "bc", None));
    }

    #[test]
    fn device_info_is_recorded_and_can_override_the_layout() {
        let mut manager = manager_with_one_client();
        let session = manager.get_mut(1).unwrap();
        session.apply(ClientMessage::DeviceInfo {
            user_agent: "Mozilla".to_owned(),
            platform: "iPhone".to_owned(),
            max_touch_points: Some(5),
            is_ios: true,
            layout: Some("racing".to_owned()),
        });

        let summary = session.summary(1);
        assert_eq!(summary.layout, "racing");
        let info = summary.device_info.unwrap();
        assert_eq!(info.platform, "iPhone");
        assert_eq!(info.max_touch_points, Some(5));
        assert!(info.is_ios);
    }

    #[test]
    fn a_name_is_trimmed_capped_and_emptied() {
        // Red environment: store the string as the browser sent it and an empty
        // value blanks the card, a 300-character one is written into the file, and
        // a control character reaches JSON and the panel. Red as well while a name
        // made only of invisible characters is accepted: the card shows nothing
        // although the device has a name.
        assert_eq!(clean_name("  Salón  "), Ok(Some("Salón".to_owned())));
        assert_eq!(clean_name(""), Ok(None));

        // Nothing visible is not a name. A blank field is a mistake, not a clear:
        // only the empty string forgets the custom name.
        for invisible in [
            "   ",
            "\u{200B}",
            "\u{200B}\u{200D}",
            "\u{200B} \u{200D}",
            "\u{FEFF}",
        ] {
            assert_eq!(
                clean_name(invisible),
                Err(NameError::Invisible),
                "{invisible:?}"
            );
        }

        // Visible glyphs of any script, emoji included, are accepted.
        assert_eq!(clean_name("🎮🎮"), Ok(Some("🎮🎮".to_owned())));

        // The cap counts characters, not bytes: twenty-four accented vowels are
        // twenty-four, however many bytes they take.
        let longest = "á".repeat(MAX_NAME_LEN);
        assert_eq!(clean_name(&longest), Ok(Some(longest.clone())));
        assert_eq!(
            clean_name(&"á".repeat(MAX_NAME_LEN + 1)),
            Err(NameError::TooLong)
        );
        assert_eq!(
            clean_name(&"x".repeat(MAX_NAME_LEN + 1)),
            Err(NameError::TooLong)
        );

        for control in ["Sa\u{7}lón", "Salón\n", "\tSalón", "Sal\u{0}ón"] {
            assert_eq!(clean_name(control), Err(NameError::ControlCharacters));
        }
        assert_eq!(
            NameError::TooLong.message(Locale::Spanish),
            "El nombre no puede tener más de 24 caracteres"
        );
        assert_eq!(
            NameError::ControlCharacters.message(Locale::Spanish),
            "El nombre contiene caracteres no válidos"
        );
        assert_eq!(
            NameError::Invisible.message(Locale::Spanish),
            "El nombre no puede quedar vacío"
        );
        assert_eq!(
            NameError::TooLong.message(Locale::English),
            "The name cannot be longer than 24 characters"
        );
    }

    #[test]
    fn the_label_prefers_the_custom_name_then_the_report_then_the_id() {
        // Red environment: keep using the reported platform and a device its owner
        // renamed keeps showing `iPhone`, which is the whole point of the rename.
        let mut manager = manager_with_one_client();
        let session = manager.get_mut(1).unwrap();
        assert_eq!(session.label(), "Mando 1");

        session.apply(ClientMessage::DeviceInfo {
            user_agent: "Mozilla".to_owned(),
            platform: "iPhone".to_owned(),
            max_touch_points: Some(5),
            is_ios: true,
            layout: None,
        });
        assert_eq!(session.label(), "iPhone");

        session.set_name(Some("Salón".to_owned()));
        assert_eq!(session.label(), "Salón");
        assert_eq!(session.name(), Some("Salón"));
        assert_eq!(session.view(1).label, "Salón");
        assert_eq!(session.view(1).name.as_deref(), Some("Salón"));
        assert_eq!(session.summary(1).name.as_deref(), Some("Salón"));

        // Forgetting it falls back to what the device reported, never to a blank.
        session.set_name(None);
        assert_eq!(session.label(), "iPhone");
        assert_eq!(session.view(1).name, None);
    }

    #[test]
    fn unknown_messages_are_ignored() {
        let mut manager = manager_with_one_client();
        let session = manager.get_mut(1).unwrap();
        assert_eq!(
            session.apply(ClientMessage::Unknown {
                kind: "rumble".to_owned()
            }),
            Vec::new()
        );
    }

    #[test]
    fn a_pads_rumble_reaches_only_its_own_client() {
        // Red environment: stop calling `attach_rumble` in `assign` and the pad
        // has no sink (`the session must wire a rumble sink`), or wire every pad
        // to the same channel and the second client hears the first one's game.
        let factory = RumbleableFactory::default();
        let mut manager = SessionManager::with_factory(Arc::new(factory.clone()));
        let (first, mut first_rx) = mpsc::unbounded_channel();
        let (second, mut second_rx) = mpsc::unbounded_channel();
        manager.assign(&Defaults::with_layout("default"), "a".to_owned(), first);
        manager.assign(&Defaults::with_layout("default"), "b".to_owned(), second);

        let pads = factory.pads.lock().unwrap();
        pads[0].report(0.25);
        assert_eq!(
            first_rx.try_recv().unwrap(),
            ServerMessage::Rumble { value: 0.25 }
        );
        assert!(
            second_rx.try_recv().is_err(),
            "the other client's socket must stay silent"
        );

        // The clamp is the wire message's, so a pad cannot put 7.0 on it.
        pads[1].report(7.0);
        assert_eq!(
            second_rx.try_recv().unwrap(),
            ServerMessage::Rumble { value: 1.0 }
        );
    }

    #[test]
    fn settings_are_pushed_to_the_client_socket() {
        let mut manager = SessionManager::new();
        let (outbound, mut rx) = mpsc::unbounded_channel();
        manager.assign(&Defaults::with_layout("default"), "a".to_owned(), outbound);
        manager.get_mut(1).unwrap().set_sound_enabled(false);

        assert!(manager.send_settings(1));
        assert_eq!(
            rx.try_recv().unwrap(),
            ServerMessage::Settings {
                sound_enabled: false,
                vibration_enabled: true,
                layout: "default".to_owned(),
            }
        );
        assert!(!manager.send_settings(42));
    }

    #[test]
    fn summaries_are_ordered_and_count_state() {
        let mut manager = SessionManager::new();
        for address in ["a", "b"] {
            let (tx, _rx) = mpsc::unbounded_channel();
            manager.assign(&Defaults::with_layout("default"), address.to_owned(), tx);
        }
        manager.get_mut(2).unwrap().apply(down("SE"));

        let summaries = manager.summaries();
        assert_eq!(summaries.len(), 2);
        assert_eq!(summaries[0].player_id, 1);
        assert_eq!(summaries[1].player_id, 2);
        assert_eq!(summaries[1].buttons_count, 1);
        assert_eq!(summaries[1].remote_address, "b");
    }

    #[test]
    fn the_roster_numbers_pads_by_position_and_keeps_their_ids() {
        // Red environment: return the stored player id as the number and a hole in
        // the roster reads as 1, 2, 3, 5 instead of 1, 2, 3, 4. Red as well if the
        // number were stored on the session: it would keep the value it had when
        // the client joined and never move up after a disconnect.
        let mut manager = SessionManager::new();
        for address in ["a", "b", "c", "d", "e"] {
            let (tx, _rx) = mpsc::unbounded_channel();
            manager.assign(&Defaults::with_layout("default"), address.to_owned(), tx);
        }
        // The fourth leaves, so the roster is 1, 2, 3 and 5: the identifiers are
        // stable, the numbers are positions and have no hole.
        manager.release(4);

        let summaries = manager.summaries();
        assert_eq!(
            summaries
                .iter()
                .map(|row| row.player_id)
                .collect::<Vec<_>>(),
            [1, 2, 3, 5],
            "the identifiers keep their values"
        );
        assert_eq!(
            summaries.iter().map(|row| row.number).collect::<Vec<_>>(),
            [1, 2, 3, 4],
            "the numbers are positions in the roster"
        );

        let views = manager.views();
        assert_eq!(
            views.iter().map(|pad| pad.player_id).collect::<Vec<_>>(),
            [1, 2, 3, 5],
            "the live channel carries the same stable identifiers"
        );
        assert_eq!(
            views.iter().map(|pad| pad.number).collect::<Vec<_>>(),
            [1, 2, 3, 4],
            "the live channel numbers by position too"
        );

        // One pad read on its own agrees with the roster it is in.
        assert_eq!(manager.number_of(5), Some(4));
        assert_eq!(manager.view_of(5).map(|pad| pad.number), Some(4));
        assert_eq!(manager.summary_of(5).map(|row| row.number), Some(4));
        assert_eq!(manager.number_of(4), None, "the released id is not there");
    }
}

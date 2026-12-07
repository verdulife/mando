//! The desktop tray icon: a `StatusNotifierItem`, no toolkit and no display stack.
//!
//! `ksni` speaks the KDE/freedesktop protocol over D-Bus (through `zbus`, which the
//! discovery code already uses), so nothing here links GTK or Qt and the static
//! musl binary stays static.
//!
//! The icon is an addition, never a requirement: a session with no bus, a bare
//! window manager or a GNOME without the `AppIndicator` extension gets one `WARN` or
//! `INFO` line and the server keeps serving. `/health` is what proves the server,
//! and it never depends on this module.

use crate::local;
use ksni::TrayMethods;
use ksni::menu::{MenuItem, StandardItem};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tokio::sync::Notify;
use tracing::{debug, info, warn};

/// How often the tray re-reads the pad count from the server it lives in.
///
/// The menu is a property of the D-Bus item, not a callback: it is drawn from what
/// the tray holds, so the count has to be kept current. One loopback request every
/// two seconds costs nothing and the label only changes when the number does.
const REFRESH: Duration = Duration::from_secs(2);

/// The freedesktop icon name for a game controller, which most themes ship.
const ICON_NAME: &str = "input-gaming";

/// The item the desktop draws, and the two things its menu does.
pub struct Tray {
    /// Port the panel is reachable on: the button opens `http://localhost:{port}/admin`.
    port: u16,
    /// Pads connected right now, as `/api/status` reports them.
    pads: Arc<AtomicUsize>,
    /// The one way this item stops the server. A notification, not a channel,
    /// because the server must keep waiting when this item never exists: dropping
    /// a channel's sender would end the wait and stop a server nobody asked to
    /// stop.
    quit: Arc<Notify>,
}

/// Shows the tray icon while the server runs.
///
/// Returns `false` when the session could not hold an item at all — no session bus,
/// or a bus that refused it — and the caller carries on regardless. A session that
/// has a bus but no `org.kde.StatusNotifierWatcher` yields `true`: the item is
/// registered as soon as a watcher appears, and [`ksni::Tray::watcher_offline`]
/// reports the gap.
pub async fn start(port: u16, quit: Arc<Notify>) -> bool {
    let tray = Tray {
        port,
        pads: Arc::new(AtomicUsize::new(0)),
        quit,
    };
    let pads = Arc::clone(&tray.pads);
    // `assume_sni_available(true)` keeps the item alive on a desktop that has not
    // finished starting yet: the shell's watcher usually appears a second after
    // the login session does, and a server started at login is exactly that early.
    match tray.assume_sni_available(true).spawn().await {
        Ok(handle) => {
            info!("bandeja del escritorio disponible");
            tokio::spawn(watch_pads(port, pads, handle));
            true
        }
        Err(error) => {
            warn!(%error, "sin bandeja del escritorio: el servidor sigue sirviendo sin icono");
            false
        }
    }
}

/// Keeps the "Estado" line in step with the pads the server reports.
///
/// The count comes from `/api/status`, the same document the panel reads, so the
/// tray cannot disagree with the admin panel. A failed read is silent on purpose:
/// the server is closing, or busy, and the next tick tries again.
async fn watch_pads(port: u16, pads: Arc<AtomicUsize>, handle: ksni::Handle<Tray>) {
    loop {
        if let Ok(count) = local::pads(port).await
            && pads.swap(count, Ordering::Relaxed) != count
        {
            let _ = handle.update(|_| ()).await;
        }
        tokio::time::sleep(REFRESH).await;
    }
}

impl ksni::Tray for Tray {
    fn id(&self) -> String {
        "mando".to_owned()
    }

    fn title(&self) -> String {
        "Mando".to_owned()
    }

    fn icon_name(&self) -> String {
        ICON_NAME.to_owned()
    }

    /// A plain accent square for themes that do not ship [`ICON_NAME`]: a host that
    /// cannot resolve the name would otherwise draw a broken icon.
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        vec![fallback_icon()]
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let port = self.port;
        let quit = Arc::clone(&self.quit);
        let pads = Arc::clone(&self.pads);
        vec![
            StandardItem {
                label: "Abrir el panel".to_owned(),
                activate: Box::new(move |_| open_panel(port)),
                ..StandardItem::default()
            }
            .into(),
            StandardItem {
                label: pads_label(pads.load(Ordering::Relaxed)),
                enabled: false,
                ..StandardItem::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Salir".to_owned(),
                activate: Box::new(move |_| stop_server(&quit)),
                ..StandardItem::default()
            }
            .into(),
        ]
    }

    fn watcher_online(&self) {
        info!("bandeja del escritorio en marcha: la sesión ya tiene StatusNotifierWatcher");
    }

    /// The session has no `org.kde.StatusNotifierWatcher`, or it just went away.
    ///
    /// Returning `true` keeps the item waiting for one: enabling the `AppIndicator`
    /// extension, restarting the shell or starting the watcher later is enough for
    /// the icon to appear, and the server never learns the difference.
    fn watcher_offline(&self, reason: ksni::OfflineReason) -> bool {
        info!(
            ?reason,
            "sin bandeja: la sesión no tiene org.kde.StatusNotifierWatcher; el servidor sigue \
             sirviendo sin icono"
        );
        true
    }
}

/// What the "Estado" line says: the connected pads, or that there are none.
fn pads_label(pads: usize) -> String {
    match pads {
        0 => "Estado: ningún mando conectado".to_owned(),
        1 => "Estado: 1 mando conectado".to_owned(),
        pads => format!("Estado: {pads} mandos conectados"),
    }
}

/// Opens the admin panel in whatever browser the desktop names.
///
/// A session with no `xdg-open` — a bare TTY, a remote shell, a minimal WM — is
/// normal, so the failure is one debug line and nothing else: the same address is
/// printed at startup and in the panel's own QR code.
fn open_panel(port: u16) {
    let url = format!("http://localhost:{port}/admin");
    match std::process::Command::new("xdg-open")
        .arg(&url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(_) => debug!(%url, "panel abierto en el navegador del escritorio"),
        Err(error) => debug!(%error, %url, "sin xdg-open: abre el panel a mano en esa dirección"),
    }
}

/// Asks the server to stop. It exits 0, the same way `SIGTERM` from the service
/// manager does, and the tray goes with it.
fn stop_server(quit: &Arc<Notify>) {
    info!("saliendo por la bandeja");
    // One permit is enough: the server's shutdown future completes on the first
    // notification and a second click finds it already done.
    quit.notify_one();
}

/// A 22×22 rounded square in the accent colour, as ARGB32 in network byte order.
///
/// Generated instead of loaded: no image decoder and no asset belongs in the
/// binary for one flat shape.
fn fallback_icon() -> ksni::Icon {
    /// Accent steel, the same colour the panel's badge uses.
    const ACCENT: (u8, u8, u8) = (0x9a, 0xb0, 0xc8);
    /// Side of the square, in pixels.
    const SIDE: usize = 22;
    /// Radius of the rounded corners, in pixels.
    const RADIUS: usize = 5;

    let mut data = Vec::with_capacity(SIDE * SIDE * 4);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let far_x = x.min(SIDE - 1 - x);
            let far_y = y.min(SIDE - 1 - y);
            let inside = if far_x >= RADIUS || far_y >= RADIUS {
                true
            } else {
                let (dx, dy) = (RADIUS - far_x, RADIUS - far_y);
                dx * dx + dy * dy <= RADIUS * RADIUS
            };
            let (alpha, red, green, blue) = if inside {
                (0xff, ACCENT.0, ACCENT.1, ACCENT.2)
            } else {
                (0x00, 0x00, 0x00, 0x00)
            };
            data.extend_from_slice(&[alpha, red, green, blue]);
        }
    }
    ksni::Icon {
        width: 22,
        height: 22,
        data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ksni::Tray as _;

    #[test]
    fn the_status_line_counts_the_pads_it_has() {
        // Red if the line says "1 mandos" or counts nothing when there are no
        // pads: the whole point of the item is stating that the server is up and
        // how many phones it is driving.
        assert_eq!(pads_label(0), "Estado: ningún mando conectado");
        assert_eq!(pads_label(1), "Estado: 1 mando conectado");
        assert_eq!(pads_label(4), "Estado: 4 mandos conectados");
    }

    #[tokio::test]
    async fn quitting_reaches_the_server_and_twice_is_harmless() {
        // Red if the click does not notify the shutdown the server is waiting on
        // (a channel whose sender is dropped instead makes the server stop as soon
        // as the tray fails to start, and a tray that never notifies leaves no way
        // out), or if a second click panics.
        let quit = Arc::new(Notify::new());
        stop_server(&quit);
        stop_server(&quit);
        tokio::time::timeout(Duration::from_millis(500), quit.notified())
            .await
            .expect("one click on «Salir» must reach the server's shutdown");
    }

    #[test]
    fn the_fallback_icon_is_a_full_argb_square() {
        // Red if the pixel buffer stops matching its declared size: a host reads
        // `width * height * 4` bytes and shows a corrupted icon (or refuses it)
        // when the buffer is short.
        let icon = fallback_icon();
        assert_eq!(icon.width, 22);
        assert_eq!(icon.height, 22);
        assert_eq!(icon.data.len(), 22 * 22 * 4);
        assert_eq!(
            &icon.data[..4],
            &[0x00, 0x00, 0x00, 0x00],
            "corners are transparent"
        );
    }

    #[test]
    fn the_menu_offers_the_three_entries_the_desktop_needs() {
        // Red if an entry disappears or changes what it does: the panel cannot be
        // opened, the pad count is gone or the server cannot be stopped without a
        // terminal.
        let tray = Tray {
            port: 7355,
            pads: Arc::new(AtomicUsize::new(2)),
            quit: Arc::new(Notify::new()),
        };
        let labels: Vec<String> = tray
            .menu()
            .into_iter()
            .filter_map(|item| match item {
                MenuItem::Standard(item) => Some(item.label),
                _ => None,
            })
            .collect();
        assert_eq!(
            labels,
            ["Abrir el panel", "Estado: 2 mandos conectados", "Salir"]
        );
    }
}

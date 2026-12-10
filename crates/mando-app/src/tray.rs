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
//!
//! # The icon, and the two things a bar can do with it
//!
//! `org.kde.StatusNotifierItem` has no light/dark switch: the host decides, and
//! hosts disagree. Measured on this machine (Omarchy, whose bar is Quickshell's
//! `SystemTray` in `/usr/share/omarchy/shell/plugins/bar/widgets/Tray.qml`), the
//! item's `Icon` is `image://icon/<IconName>` when `IconName` is set and
//! `image://qspixmap/<handle>` when only `IconPixmap` is, so **the name wins**. The
//! bar then does two different things with it:
//!
//! * a name that ends in `-symbolic` is drawn as a *mask*: the bar paints its own
//!   `foreground` through the icon's alpha, so the helmet follows the bar's colour
//!   and its theme swaps without the server knowing;
//! * anything else — a pixel map, or a name it cannot resolve — is drawn as it
//!   comes: black stays black and disappears on a dark bar.
//!
//! So both are provided. The monochrome drawing is published as
//! `mando-symbolic.svg` in the user's `hicolor` theme ([`publish_symbolic`]), which
//! makes [`ksni::Tray::icon_name`] resolve for every host that looks names up in a
//! theme; `?path=` on the icon URL is **not** understood by the Quickshell installed
//! here (it logs `Could not load icon "mando-symbolic?path=…"`), which is why the
//! file goes to the theme directory instead of riding on `IconThemePath`. The pixel
//! maps ([`SIZES`], generated from `web/logo.svg` by
//! `scripts/generate-tray-icons.sh`) are always there as well, coloured for the bar
//! the [`Hint`] reports, so a host that ignores names still draws a legible helmet.

use crate::local;
use ksni::TrayMethods;
use ksni::menu::{CheckmarkItem, MenuItem, StandardItem, SubMenu};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::sync::Notify;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tracing::{debug, info, warn};

/// How often the tray re-reads the server and the bar's tint.
///
/// The menu is a property of the D-Bus item, not a callback: it is drawn from what
/// the tray holds, so the pads have to be kept current. Two loopback requests every
/// two seconds cost nothing and the item is only updated when the answer differs.
const REFRESH: Duration = Duration::from_secs(2);

/// The name the monochrome drawing is published under.
///
/// The `-symbolic` suffix is not decoration: it is the freedesktop convention that
/// tells a host the icon is a single-colour mask meant to be recoloured, and it is
/// exactly what Omarchy's bar tests before tinting.
/// One name per ink: a single name whose file changed colour is exactly what an icon
/// cache cannot see, and the bar kept drawing the white helmet after the file on disk
/// had turned black. Two inks are two files with two names.
/// Whether the item advertises a themed icon name at all.
///
/// Measured on the Omarchy bar this ships for: it resolves the name through the icon
/// theme and, when the name is not in its index yet, draws **nothing** — it does not
/// fall back to the pixmaps that are right there. A name that has to exist in someone
/// else's cache before it can be seen is not an improvement over pixel maps we control,
/// so the maps are the whole mechanism now. The name is kept behind this switch because
/// a host that tints symbolic icons is a real case, just not this one.
const ANNOUNCE_ICON_NAME: bool = false;

const ICON_NAME_INK_BLACK: &str = "mando-ink-black-symbolic";
const ICON_NAME_INK_WHITE: &str = "mando-ink-white-symbolic";

/// The name that matches an ink: dark ink for a light bar, light ink for a dark one.
const fn icon_name_for(luma: Luma) -> &'static str {
    match luma {
        Luma::Light => ICON_NAME_INK_BLACK,
        Luma::Dark => ICON_NAME_INK_WHITE,
    }
}

/// The drawing in the ink that luma needs.
fn symbolic_for(luma: Luma) -> String {
    match luma {
        Luma::Light => SYMBOLIC.to_owned(),
        Luma::Dark => SYMBOLIC.replace("#000000", "#ffffff"),
    }
}

/// The monochrome drawing, published to the icon theme so the name resolves.
const SYMBOLIC: &str = include_str!("../assets/mando-symbolic.svg");

/// Side of each embedded pixmap, ascending: what a bar can ask for.
///
/// 16 and 22 are a thin bar's slot (22 is what the old flat fallback used), 24 is
/// GNOME's and Plasma's panel, and 32, 48 and 64 are those same slots at 2x. Past
/// 64 the helmet would be drawn larger than any bar slot and only cost bytes.
const SIZES: [usize; 6] = [16, 22, 24, 32, 48, 64];

/// The light helmet, for a bar that is dark under it.
const ON_DARK: [&[u8]; 6] = [
    include_bytes!("../assets/tray/16-on-dark.argb"),
    include_bytes!("../assets/tray/22-on-dark.argb"),
    include_bytes!("../assets/tray/24-on-dark.argb"),
    include_bytes!("../assets/tray/32-on-dark.argb"),
    include_bytes!("../assets/tray/48-on-dark.argb"),
    include_bytes!("../assets/tray/64-on-dark.argb"),
];

/// The dark helmet, for a light bar.
const ON_LIGHT: [&[u8]; 6] = [
    include_bytes!("../assets/tray/16-on-light.argb"),
    include_bytes!("../assets/tray/22-on-light.argb"),
    include_bytes!("../assets/tray/24-on-light.argb"),
    include_bytes!("../assets/tray/32-on-light.argb"),
    include_bytes!("../assets/tray/48-on-light.argb"),
    include_bytes!("../assets/tray/64-on-light.argb"),
];

/// The tones the panel paints the pad number with, in its own order, and the word
/// the menu calls each one.
///
/// Copied from `web/styles-input.css` (`--color-pad-1..8`) because a menu row cannot
/// be painted: the colour travels as a word, and a test keeps the words and the
/// sheet from drifting apart. The montage is the panel's: the four face-button
/// colours of the artwork first, then four relatives.
const PAD_COLOURS: [(&str, &str); 8] = [
    ("verde", "#8fdfa4"),
    ("rojo", "#f6a3a3"),
    ("azul", "#9dc7f5"),
    ("amarillo", "#f2dd92"),
    ("lila", "#c6b0ec"),
    ("turquesa", "#8ddcd6"),
    ("naranja", "#f7bd8f"),
    ("rosa", "#f2a9cf"),
];

/// Which colour a bar wants an icon in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Luma {
    /// A dark bar: the icon has to be light to be visible.
    #[default]
    Dark,
    /// A light bar: the icon has to be dark.
    Light,
}

/// Where the tray learns what the bar under it looks like.
///
/// The trait exists so a test can hand the menu a bar that does not exist, instead
/// of writing an Omarchy theme into the real home directory.
pub trait Hint: Send + Sync {
    /// The tint the bar asks of its icons.
    fn luma(&self) -> Luma;
}

/// The desktop this binary was started on.
///
/// Omarchy's bar takes its `foreground` from the theme it generates in
/// `~/.local/state/omarchy/current/theme/colors.toml` (see `Commons/Color.qml` in
/// `/usr/share/omarchy/shell`), so that file is the bar's own answer and not a
/// guess. Everywhere else the answer is a dark bar, which is what every mainstream
/// bar is out of the box, and the named icon is tinted by the bar itself when the
/// host supports it.
pub struct Desktop;

impl Hint for Desktop {
    fn luma(&self) -> Luma {
        xdg_state_home()
            .as_deref()
            .and_then(|state| {
                let config = xdg_config_home();
                omarchy_luma(state, config.as_deref())
            })
            .unwrap_or_default()
    }
}

/// One pad the tray lists, built from the server's answer.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Pad {
    /// Position in the roster: the number the user reads.
    number: u8,
    /// Identity the settings routes take.
    player_id: u8,
    /// Everything the row says: number, colour and, when it has one, its name.
    label: String,
    /// Whether key feedback sounds are on.
    sound: bool,
    /// Whether haptics are on.
    vibration: bool,
    /// Layout identifier this pad is holding.
    layout: String,
}

impl From<&local::Client> for Pad {
    fn from(client: &local::Client) -> Self {
        Self {
            number: client.number,
            player_id: client.player_id,
            label: pad_label(client.number, client.name.as_deref()),
            sound: client.sound_enabled,
            vibration: client.vibration_enabled,
            layout: client.layout.clone(),
        }
    }
}

impl Pad {
    /// The entries this pad contributes: its heading, its two switches and its
    /// layout picker.
    fn menu_items(
        &self,
        layouts: &[local::Layout],
        commands: &UnboundedSender<Command>,
    ) -> Vec<MenuItem<Tray>> {
        let heading = StandardItem {
            label: self.label.clone(),
            enabled: false,
            ..StandardItem::default()
        };

        let sound = {
            let commands = commands.clone();
            let (player_id, next) = (self.player_id, !self.sound);
            CheckmarkItem {
                label: "Sonido".to_owned(),
                checked: self.sound,
                activate: Box::new(move |_| {
                    let _ = commands.send(Command::Sound {
                        player_id,
                        enabled: next,
                    });
                }),
                ..CheckmarkItem::default()
            }
        };

        let vibration = {
            let commands = commands.clone();
            let (player_id, next) = (self.player_id, !self.vibration);
            CheckmarkItem {
                label: "Vibración".to_owned(),
                checked: self.vibration,
                activate: Box::new(move |_| {
                    let _ = commands.send(Command::Vibration {
                        player_id,
                        enabled: next,
                    });
                }),
                ..CheckmarkItem::default()
            }
        };

        let layout = SubMenu {
            label: "Layout".to_owned(),
            submenu: layouts
                .iter()
                .map(|candidate| {
                    let commands = commands.clone();
                    let (player_id, id) = (self.player_id, candidate.id.clone());
                    CheckmarkItem {
                        label: candidate.name.clone(),
                        checked: candidate.id == self.layout,
                        activate: Box::new(move |_| {
                            let _ = commands.send(Command::Layout {
                                player_id,
                                layout: id.clone(),
                            });
                        }),
                        ..CheckmarkItem::default()
                    }
                    .into()
                })
                .collect(),
            ..SubMenu::default()
        };

        vec![
            heading.into(),
            sound.into(),
            vibration.into(),
            layout.into(),
        ]
    }
}

/// What one menu row asks the server to change.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Command {
    /// Turn this pad's key feedback sounds on or off.
    Sound { player_id: u8, enabled: bool },
    /// Turn this pad's haptics on or off.
    Vibration { player_id: u8, enabled: bool },
    /// Hand this pad another layout of the catalogue.
    Layout { player_id: u8, layout: String },
}

/// Everything the menu draws, kept in one place so an update is one comparison.
#[derive(Clone, Debug, Default, PartialEq)]
struct Board {
    /// Whether the server answered the last refresh.
    online: bool,
    /// The tint the bar asked of its icons.
    luma: Luma,
    /// Pads the server is driving, in roster order.
    pads: Vec<Pad>,
    /// The layout catalogue the submenus offer.
    layouts: Vec<local::Layout>,
}

/// The item the desktop draws, and everything its menu does.
pub struct Tray {
    /// Port the panel and the API are reachable on.
    port: u16,
    /// Version the header shows, so the mark and the build agree.
    version: &'static str,
    /// What the menu draws right now.
    board: Arc<Mutex<Board>>,
    /// Whether [`ICON_NAME`] was published and may be advertised. Flipped once the
    /// session has accepted the item, which is when the file is written.
    named: Arc<AtomicBool>,
    /// Where a row hands the work it cannot do itself: it may not await.
    commands: UnboundedSender<Command>,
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
pub async fn start(port: u16, version: &'static str, quit: Arc<Notify>) -> bool {
    let named = Arc::new(AtomicBool::new(false));
    let (commands, receiver) = unbounded_channel();
    let board = Arc::new(Mutex::new(Board {
        luma: Desktop.luma(),
        ..Board::default()
    }));
    let tray = Tray {
        port,
        version,
        board: Arc::clone(&board),
        named: Arc::clone(&named),
        commands,
        quit,
    };
    // `assume_sni_available(true)` keeps the item alive on a desktop that has not
    // finished starting yet: the shell's watcher usually appears a second after
    // the login session does, and a server started at login is exactly that early.
    match tray.assume_sni_available(true).spawn().await {
        Ok(handle) => {
            info!("bandeja del escritorio disponible");
            // The drawing is published only now, and only while the item exists: a
            // session that never accepted the item must not leave a file in the
            // user's home for an icon nothing can draw.
            if announce(true, xdg_data_home().as_deref(), lock(&board).luma) {
                named.store(true, Ordering::Relaxed);
                let _ = handle.update(|_| ()).await;
            }
            tokio::spawn(watch(port, Arc::clone(&board), handle.clone()));
            tokio::spawn(serve(port, receiver, board, handle));
            true
        }
        Err(error) => {
            warn!(%error, "sin bandeja del escritorio: el servidor sigue sirviendo sin icono");
            false
        }
    }
}

/// Keeps the menu in step with the server and with the bar's tint.
async fn watch(port: u16, board: Arc<Mutex<Board>>, handle: ksni::Handle<Tray>) {
    loop {
        if refresh(port, &board, &Desktop).await {
            let _ = handle.update(|_| ()).await;
        }
        tokio::time::sleep(REFRESH).await;
    }
}

/// Re-reads the pads, the catalogue and the bar's tint.
///
/// Returns whether anything the menu shows changed, so a quiet server costs no
/// D-Bus traffic. A failed read keeps the pads it had and only marks the server
/// offline: a blip must not empty a list the user is reading, and a stale pad with
/// "sin conexión" over it is more honest than a lie by omission.
async fn refresh(port: u16, board: &Mutex<Board>, hint: &dyn Hint) -> bool {
    let luma = hint.luma();
    let clients = local::clients(port).await;
    let layouts = local::layouts(port).await;

    let mut next = lock(board).clone();
    next.luma = luma;
    match clients {
        Ok(clients) => {
            next.online = true;
            next.pads = clients.iter().map(Pad::from).collect();
        }
        Err(_) => next.online = false,
    }
    if let Ok(layouts) = layouts {
        next.layouts = layouts;
    }

    let mut current = lock(board);
    if *current == next {
        return false;
    }
    *current = next;
    true
}

/// Runs the rows that were clicked.
///
/// Each one is one request, then a repaint from the server's own answer: the menu
/// never shows a switch as flipped because it was clicked, only because the server
/// says it is. A server that refuses the change therefore leaves the row as it was,
/// which is the truth.
async fn serve(
    port: u16,
    mut commands: UnboundedReceiver<Command>,
    board: Arc<Mutex<Board>>,
    handle: ksni::Handle<Tray>,
) {
    while let Some(command) = commands.recv().await {
        if let Err(error) = apply(port, &command).await {
            warn!(%error, "la bandeja no pudo cambiar el ajuste de un mando");
        }
        if refresh(port, &board, &Desktop).await {
            let _ = handle.update(|_| ()).await;
        }
    }
}

/// Sends one row's change to the server.
async fn apply(port: u16, command: &Command) -> anyhow::Result<()> {
    let (player_id, patch) = match command {
        Command::Sound { player_id, enabled } => (
            *player_id,
            local::Patch {
                sound_enabled: Some(*enabled),
                ..local::Patch::default()
            },
        ),
        Command::Vibration { player_id, enabled } => (
            *player_id,
            local::Patch {
                vibration_enabled: Some(*enabled),
                ..local::Patch::default()
            },
        ),
        Command::Layout { player_id, layout } => (
            *player_id,
            local::Patch {
                layout: Some(layout.clone()),
                ..local::Patch::default()
            },
        ),
    };
    local::set_client(port, player_id, &patch).await
}

impl ksni::Tray for Tray {
    /// A left click opens the menu instead of calling `Activate`.
    ///
    /// The pads live in the menu, so a left click has to reach it: this is the
    /// `ItemIsMenu` property Omarchy's bar reads as `onlyMenu`, and it also removes
    /// `Activate` from the interface, which is what hosts that ignore the property
    /// look for before deciding to wait out a double click. A right click opens the
    /// same menu, which is what it did before this constant existed.
    const MENU_ON_ACTIVATE: bool = false;

    fn id(&self) -> String {
        "mando".to_owned()
    }

    fn title(&self) -> String {
        "Mando".to_owned()
    }

    /// The monochrome helmet, when it could be published, so the bar can tint it
    /// with its own foreground instead of drawing a colour that fights the theme.
    ///
    /// Empty when the file could not be written: a host that prefers `IconName`
    /// would otherwise ask for a name that is not there and draw nothing, which is
    /// worse than a pixel map that is always correct.
    fn icon_name(&self) -> String {
        if self.named.load(Ordering::Relaxed) {
            icon_name_for(lock(&self.board).luma).to_owned()
        } else {
            String::new()
        }
    }

    /// The helmet, coloured for the bar: always present, so a host that ignores
    /// icon names, or cannot resolve them, still draws something recognisable.
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        pixmaps(lock(&self.board).luma)
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        let board = lock(&self.board);
        ksni::ToolTip {
            icon_name: self.icon_name(),
            icon_pixmap: pixmaps(board.luma),
            title: format!("Mando {}", self.version),
            description: if board.online {
                pads_label(board.pads.len())
            } else {
                server_label(false).to_owned()
            },
        }
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let board = lock(&self.board).clone();
        let commands = self.commands.clone();
        let port = self.port;
        let quit = Arc::clone(&self.quit);

        let mut items: Vec<MenuItem<Self>> = vec![
            StandardItem {
                label: format!("Mando {}", self.version),
                enabled: false,
                ..StandardItem::default()
            }
            .into(),
            StandardItem {
                label: server_label(board.online).to_owned(),
                enabled: false,
                ..StandardItem::default()
            }
            .into(),
            MenuItem::Separator,
        ];

        if board.pads.is_empty() {
            items.push(
                StandardItem {
                    label: "Ningún mando conectado".to_owned(),
                    enabled: false,
                    ..StandardItem::default()
                }
                .into(),
            );
        } else {
            for pad in &board.pads {
                items.extend(pad.menu_items(&board.layouts, &commands));
            }
        }

        items.push(MenuItem::Separator);
        let page = panel_url(port, false);
        items.push(
            StandardItem {
                label: "Abrir el panel".to_owned(),
                activate: Box::new(move |_| open_panel(&page)),
                ..StandardItem::default()
            }
            .into(),
        );
        let connect = panel_url(port, true);
        items.push(
            StandardItem {
                label: "Añadir un mando".to_owned(),
                activate: Box::new(move |_| open_panel(&connect)),
                ..StandardItem::default()
            }
            .into(),
        );
        items.push(MenuItem::Separator);
        items.push(
            StandardItem {
                label: "Salir".to_owned(),
                activate: Box::new(move |_| stop_server(&quit)),
                ..StandardItem::default()
            }
            .into(),
        );
        items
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

/// The pixmaps a host can pick from, coloured for the bar it asked about.
fn pixmaps(luma: Luma) -> Vec<ksni::Icon> {
    let data = match luma {
        Luma::Dark => ON_DARK,
        Luma::Light => ON_LIGHT,
    };
    SIZES
        .iter()
        .zip(data)
        .map(|(&side, bytes)| ksni::Icon {
            width: i32::try_from(side).unwrap_or(i32::MAX),
            height: i32::try_from(side).unwrap_or(i32::MAX),
            data: bytes.to_vec(),
        })
        .collect()
}

/// What the header says about the server.
fn server_label(online: bool) -> &'static str {
    if online {
        "Servidor en línea"
    } else {
        "Servidor sin conexión"
    }
}

/// What the tooltip says: the connected pads, or that there are none.
fn pads_label(pads: usize) -> String {
    match pads {
        0 => "Estado: ningún mando conectado".to_owned(),
        1 => "Estado: 1 mando conectado".to_owned(),
        pads => format!("Estado: {pads} mandos conectados"),
    }
}

/// One pad's row: its number, the colour the panel gives that number, and the name
/// when the server has one.
fn pad_label(number: u8, name: Option<&str>) -> String {
    let index = usize::from(number.max(1) - 1) % PAD_COLOURS.len();
    let colour = PAD_COLOURS.get(index).map_or("verde", |(word, _)| *word);
    let mut label = format!("Mando {number} · {colour}");
    if let Some(name) = name.map(str::trim).filter(|name| !name.is_empty()) {
        label.push_str(" — ");
        label.push_str(name);
    }
    label
}

/// Whether the name may be announced, publishing it when it may.
///
/// Two gates, in this order: the session has to have accepted the item, so a
/// machine with no bus or a bus that refused it leaves nothing behind in the
/// user's home, and the home has to take the file. Anything else turns the name
/// off and leaves the pixel maps doing the work.
fn announce(spawned: bool, data_home: Option<&Path>, luma: Luma) -> bool {
    if !spawned || !ANNOUNCE_ICON_NAME {
        return false;
    }
    data_home.is_some_and(|home| publish_symbolic(home, luma))
}

/// Writes the monochrome drawing where an icon theme lookup finds it.
///
/// `$XDG_DATA_HOME/icons/hicolor/scalable/apps` is the standard user directory and
/// the theme every other theme inherits from, so a host that resolves `IconName`
/// through the icon theme finds the name with no help from the item. Measured on
/// this machine: with the file there `image://icon/mando-symbolic` loads and the bar
/// tints it, and without it Quickshell logs `Could not load icon` and draws nothing.
///
/// Returns whether the name may be advertised. A home that cannot take the file
/// turns the name off and leaves the pixel maps doing the work, because an
/// unresolvable name is worse than no name: it hides the icon entirely.
fn publish_symbolic(data_home: &Path, luma: Luma) -> bool {
    let directory = data_home.join("icons/hicolor/scalable/apps");
    let file = directory.join(format!("{}.svg", icon_name_for(luma)));
    let drawing = symbolic_for(luma);
    if std::fs::read_to_string(&file).is_ok_and(|current| current == drawing) {
        return true;
    }
    let written =
        std::fs::create_dir_all(&directory).and_then(|()| std::fs::write(&file, drawing.as_str()));
    match written {
        Ok(()) => {
            debug!(path = %file.display(), "icono simbólico instalado en el tema de iconos");
            true
        }
        Err(error) => {
            warn!(
                %error,
                path = %directory.display(),
                "sin icono con nombre: la bandeja usará el mapa de bits"
            );
            false
        }
    }
}

/// The tint Omarchy's bar gives its icons, from the theme Omarchy generated.
///
/// `colors.toml` is what `Commons/Color.qml` reads for `foreground`, so `mode` and
/// that token are the same decision the bar itself makes. `None` when the file is
/// not there or says neither, and the caller falls back to a dark bar.
fn omarchy_luma(state_home: &Path, config_home: Option<&Path>) -> Option<Luma> {
    let theme = state_home.join("omarchy/current/theme/colors.toml");
    let text = std::fs::read_to_string(theme).ok()?;
    let transparent = config_home.is_some_and(bar_is_transparent);
    luma_from_theme(&text, transparent)
}

/// The bar's tint from the text of an Omarchy `colors.toml`.
///
/// A bar with a surface of its own draws its icons in the theme's `foreground`. A
/// **transparent** bar (`bar.background = "none"` in `shell.json`) draws them in the
/// theme's `background` instead, because the surface behind them is the wallpaper:
/// reading `foreground` there gave the inverse answer and a white icon on a bar whose
/// every other icon is black.
fn luma_from_theme(text: &str, transparent_bar: bool) -> Option<Luma> {
    let mut mode = None;
    let mut foreground = None;
    let mut background = None;
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        match key.trim() {
            "mode" => {
                mode = match value {
                    "dark" => Some(Luma::Dark),
                    "light" => Some(Luma::Light),
                    _ => None,
                };
            }
            "foreground" => foreground = luma_of_foreground(value),
            "background" => background = luma_of_foreground(value),
            _ => {}
        }
    }
    if transparent_bar {
        return background.or(foreground);
    }
    mode.or(foreground)
}

/// Whether the bar has no surface of its own, which is what `shell.json` says when
/// `bar.background` is `"none"`.
fn bar_is_transparent(config_home: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(config_home.join("omarchy/shell.json")) else {
        return false;
    };
    let Ok(document) = serde_json::from_str::<serde_json::Value>(&text) else {
        return false;
    };
    document
        .get("bar")
        .and_then(|bar| bar.get("background"))
        .and_then(|value| value.as_str())
        .is_some_and(|value| value == "none")
}

/// Whether a bar whose foreground is this `#RRGGBB` is a dark or a light bar.
///
/// A bright foreground means the bar paints bright icons, which means the bar is
/// dark: this is the icon's correct tint, not the bar's own colour.
fn luma_of_foreground(token: &str) -> Option<Luma> {
    let hex = token.strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    let channel = |at: usize| u32::from_str_radix(hex.get(at..at + 2)?, 16).ok();
    let (red, green, blue) = (channel(0)?, channel(2)?, channel(4)?);
    // Rec. 601 brightness, the usual cheap approximation.
    let brightness = (red * 299 + green * 587 + blue * 114) / 1000;
    Some(if brightness >= 0x80 {
        Luma::Dark
    } else {
        Luma::Light
    })
}

/// `$XDG_DATA_HOME`, or the `~/.local/share` the spec falls back to.
fn xdg_data_home() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
}

/// `$XDG_STATE_HOME`, or the `~/.local/state` the spec falls back to.
fn xdg_config_home() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
}

fn xdg_state_home() -> Option<PathBuf> {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")))
}

/// The board, never poisoned: a panic in another thread must not take the tray's
/// only state down with it.
fn lock(board: &Mutex<Board>) -> MutexGuard<'_, Board> {
    board
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The two panel destinations.
///
/// `connect` asks the panel to open the connect dialog it already has, once: the
/// page reads the parameter, drops it from the address and never opens a modal on a
/// later load. Without it the row and «Abrir el panel» would be two names for one
/// page.
fn panel_url(port: u16, connect: bool) -> String {
    if connect {
        format!("http://localhost:{port}/admin?connect=1")
    } else {
        format!("http://localhost:{port}/admin")
    }
}

/// Opens a panel address in whatever browser the desktop names.
///
/// A session with no `xdg-open` — a bare TTY, a remote shell, a minimal WM — is
/// normal, so the failure is one debug line and nothing else: the same address is
/// printed at startup and in the panel's own QR code.
fn open_panel(url: &str) {
    match std::process::Command::new("xdg-open")
        .arg(url)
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

#[cfg(test)]
mod tests {
    use super::*;
    use ksni::Tray as _;
    use std::net::Ipv4Addr;
    use std::sync::atomic::Ordering;

    /// A bar that is not there: the tests hand the tray the tint they want instead
    /// of asking the real desktop.
    struct Stub(Luma);

    impl Hint for Stub {
        fn luma(&self) -> Luma {
            self.0
        }
    }

    /// A loopback server the tray can talk to, with one answer per route.
    ///
    /// Each route is a body the test can rewrite while the server runs, so a test
    /// can make the server answer differently before and after a write — which is
    /// the only way to tell a repaint from the server's answer and a repaint from
    /// the click.
    struct Fake {
        port: u16,
        stop: Arc<AtomicBool>,
        requests: Arc<Mutex<Vec<String>>>,
    }

    impl Fake {
        fn new(label: &str, routes: Vec<(&'static str, Arc<Mutex<String>>)>) -> Self {
            let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
                .unwrap_or_else(|error| panic!("{label}: {error}"));
            listener
                .set_nonblocking(true)
                .expect("poll the fake server");
            let port = listener.local_addr().expect("the bound address").port();
            let stop = Arc::new(AtomicBool::new(true));
            let requests = Arc::new(Mutex::new(Vec::new()));
            let keep_serving = Arc::clone(&stop);
            let seen = Arc::clone(&requests);
            std::thread::spawn(move || {
                while keep_serving.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let request = read_request(&mut stream);
                            let head = request.lines().next().unwrap_or_default().to_owned();
                            let answer = routes
                                .iter()
                                .find(|(path, _)| head.contains(path))
                                .map(|(_, body)| body.clone());
                            let body = answer
                                .and_then(|body| body.lock().ok().map(|body| body.clone()))
                                .unwrap_or_else(|| r#"{"error":"no"}"#.to_owned());
                            let code = if head.is_empty() {
                                "400 Bad Request"
                            } else {
                                "200 OK"
                            };
                            let response = format!(
                                "HTTP/1.1 {code}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                                body.len()
                            );
                            let _ = std::io::Write::write_all(&mut stream, response.as_bytes());
                            if let Ok(mut seen) = seen.lock() {
                                seen.push(request);
                            }
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(_) => break,
                    }
                }
            });
            Self {
                port,
                stop,
                requests,
            }
        }

        fn requests(&self) -> Vec<String> {
            self.requests
                .lock()
                .map(|seen| seen.clone())
                .unwrap_or_default()
        }
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            self.stop.store(false, Ordering::Relaxed);
            // Wakes the accept loop so the thread notices the flag.
            let _ = std::net::TcpStream::connect((Ipv4Addr::LOCALHOST, self.port));
        }
    }

    /// Reads one whole request — headers and body — off the fake connection.
    fn read_request(stream: &mut std::net::TcpStream) -> String {
        use std::io::{Read, Write};

        let mut raw = Vec::new();
        let mut chunk = [0_u8; 2048];
        let mut expected = None;
        loop {
            match stream.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(read) => {
                    raw.extend_from_slice(&chunk[..read]);
                    let text = String::from_utf8_lossy(&raw).into_owned();
                    if let Some(separator) = text.find("\r\n\r\n") {
                        let length = text[..separator]
                            .lines()
                            .find_map(|line| {
                                let (name, value) = line.split_once(':')?;
                                name.eq_ignore_ascii_case("content-length")
                                    .then(|| value.trim().parse::<usize>().ok())?
                            })
                            .unwrap_or(0);
                        expected = Some(separator + 4 + length);
                    }
                    if expected.is_some_and(|expected| raw.len() >= expected) {
                        break;
                    }
                }
            }
        }
        if raw.is_empty() {
            return String::new();
        }
        let _ = stream.flush();
        String::from_utf8_lossy(&raw).into_owned()
    }

    /// A route body a test can rewrite while the fake server runs.
    fn route(body: &str) -> Arc<Mutex<String>> {
        Arc::new(Mutex::new(body.to_owned()))
    }

    /// `/api/clients` with `sound` on for one pad numbered 1.
    fn clients_body(sound: bool) -> String {
        format!(
            r#"[{{"number":1,"playerId":1,"soundEnabled":{sound},"vibrationEnabled":false,"layout":"default","name":null}}]"#
        )
    }

    const LAYOUTS: &str =
        r#"[{"id":"default","name":"Predeterminado"},{"id":"racing","name":"Carreras"}]"#;

    /// One pad as the server describes it, so the tests go through the same
    /// mapping the tray uses instead of a shape assembled by hand.
    fn pad(number: u8, player_id: u8) -> Pad {
        Pad::from(&client(number, player_id, None))
    }

    fn client(number: u8, player_id: u8, name: Option<&str>) -> local::Client {
        local::Client {
            number,
            player_id,
            sound_enabled: true,
            vibration_enabled: false,
            layout: "default".to_owned(),
            name: name.map(str::to_owned),
        }
    }

    fn board(pads: Vec<Pad>) -> Board {
        Board {
            online: true,
            luma: Luma::Dark,
            pads,
            layouts: vec![
                local::Layout {
                    id: "default".to_owned(),
                    name: "Predeterminado".to_owned(),
                },
                local::Layout {
                    id: "racing".to_owned(),
                    name: "Carreras".to_owned(),
                },
            ],
        }
    }

    /// Builds the item and hands back the channel its rows write into.
    fn item(board: Board, named: bool) -> (Tray, UnboundedReceiver<Command>) {
        let (tray, receiver, _state) = shared(board, named);
        (tray, receiver)
    }

    /// The item and the board it draws, sharing one lock: a test drives `refresh`
    /// and reads the menu, so it needs the handle `refresh` writes through.
    fn shared(board: Board, named: bool) -> (Tray, UnboundedReceiver<Command>, Arc<Mutex<Board>>) {
        let (commands, receiver) = unbounded_channel();
        let state = Arc::new(Mutex::new(board));
        (
            Tray {
                port: 7355,
                version: "0.1.0",
                board: Arc::clone(&state),
                named: Arc::new(AtomicBool::new(named)),
                commands,
                quit: Arc::new(Notify::new()),
            },
            receiver,
            state,
        )
    }

    /// Every label in the menu, in order, with the depth of the submenu it sits in.
    fn labels(items: &[MenuItem<Tray>], depth: usize, out: &mut Vec<(usize, String)>) {
        for item in items {
            match item {
                MenuItem::Standard(item) => out.push((depth, item.label.clone())),
                MenuItem::Checkmark(item) => out.push((depth, item.label.clone())),
                MenuItem::RadioGroup(item) => {
                    for option in &item.options {
                        out.push((depth + 1, option.label.clone()));
                    }
                }
                MenuItem::SubMenu(item) => {
                    out.push((depth, item.label.clone()));
                    labels(&item.submenu, depth + 1, out);
                }
                MenuItem::Separator => {}
            }
        }
    }

    fn menu_labels(items: &[MenuItem<Tray>]) -> Vec<(usize, String)> {
        let mut out = Vec::new();
        labels(items, 0, &mut out);
        out
    }

    /// The checkable row `label` under the pad heading `heading`, at the pad's own
    /// level or inside its layout submenu.
    fn checkmark<'a>(
        items: &'a [MenuItem<Tray>],
        heading: &str,
        label: &str,
    ) -> &'a CheckmarkItem<Tray> {
        fn find<'a>(items: &'a [MenuItem<Tray>], label: &str) -> Option<&'a CheckmarkItem<Tray>> {
            items.iter().find_map(|item| match item {
                MenuItem::Checkmark(item) if item.label == label => Some(item),
                MenuItem::SubMenu(item) => find(&item.submenu, label),
                _ => None,
            })
        }
        fn is_heading(item: &MenuItem<Tray>) -> bool {
            matches!(item, MenuItem::Standard(item) if item.label.starts_with("Mando ") && item.label.contains(" · "))
        }

        let start = items
            .iter()
            .position(|item| matches!(item, MenuItem::Standard(item) if item.label == heading))
            .unwrap_or_else(|| panic!("no heading «{heading}»"));
        items[start + 1..]
            .iter()
            .take_while(|item| !is_heading(item))
            .find_map(|item| match item {
                MenuItem::Checkmark(row) if row.label == label => Some(row),
                MenuItem::SubMenu(row) => find(&row.submenu, label),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no row «{label}» under «{heading}»"))
    }

    /// Whether every pixel with alpha is this tone.
    fn tone_of(icon: &ksni::Icon) -> Option<u8> {
        let mut tone = None;
        for pixel in icon.data.chunks_exact(4) {
            if pixel[0] == 0 {
                continue;
            }
            let value = pixel[1];
            assert_eq!(pixel[2], value, "the helmet is monochrome");
            assert_eq!(pixel[3], value, "the helmet is monochrome");
            assert_eq!(*tone.get_or_insert(value), value, "one tone per icon");
        }
        tone
    }

    #[test]
    fn both_variants_are_embedded_at_every_size_a_bar_can_ask_for() {
        // Red if an asset stops being emitted by `scripts/generate-tray-icons.sh`,
        // or its buffer stops matching the size it declares: a host reads
        // `width * height * 4` bytes and draws a corrupted icon when it is short,
        // and a pixmap-only host would have nothing to draw at all.
        for (luma, expect_opaque) in [(Luma::Dark, true), (Luma::Light, true)] {
            let icons = pixmaps(luma);
            assert_eq!(icons.len(), SIZES.len(), "{luma:?}: one pixmap per size");
            let mut previous = 0;
            for (icon, side) in icons.iter().zip(SIZES) {
                assert_eq!(icon.width, i32::try_from(side).expect("a size that fits"));
                assert_eq!(icon.height, icon.width, "{side}: the canvas is square");
                assert_eq!(icon.data.len(), side * side * 4, "{side}: ARGB32");
                let opaque = icon.data.chunks_exact(4).filter(|p| p[0] > 0).count();
                let clear = icon.data.chunks_exact(4).filter(|p| p[0] == 0).count();
                assert_eq!(opaque > 0, expect_opaque, "{side}: the helmet is drawn");
                assert!(clear > 0, "{side}: the margin stays transparent");
                assert!(icon.width > previous, "sizes ascend so a host can pick");
                previous = icon.width;
            }
        }
    }

    #[test]
    fn a_dark_bar_gets_the_white_helmet_and_a_light_bar_the_black_one() {
        // Red if the two files are wired the wrong way round: the icon would be
        // black on a dark bar and vanish exactly where it is most of the time.
        let white = pixmaps(Luma::Dark);
        let black = pixmaps(Luma::Light);
        assert_eq!(
            tone_of(&white[0]),
            Some(0xff),
            "a dark bar needs a light icon"
        );
        assert_eq!(
            tone_of(&black[0]),
            Some(0x00),
            "a light bar needs a dark icon"
        );
        assert_eq!(
            white[0]
                .data
                .chunks_exact(4)
                .map(|p| p[0])
                .collect::<Vec<_>>(),
            black[0]
                .data
                .chunks_exact(4)
                .map(|p| p[0])
                .collect::<Vec<_>>(),
            "both variants are the same drawing, so only the tone differs"
        );
    }

    #[test]
    fn the_symbolic_icon_is_published_into_the_icon_theme_and_is_left_alone_after() {
        // Red if the drawing is not written where an icon lookup finds it: the host
        // prefers `IconName` over the pixmap, so a missing file means a host that
        // logs «Could not load icon» and draws nothing at all.
        let home = scratch("publish");
        assert!(
            publish_symbolic(&home, Luma::Light),
            "a writable home takes the icon"
        );
        let file = home.join("icons/hicolor/scalable/apps/mando-ink-black-symbolic.svg");
        assert_eq!(
            std::fs::read_to_string(&file).expect("the published icon"),
            SYMBOLIC
        );
        let written_at = std::fs::metadata(&file)
            .and_then(|meta| meta.modified())
            .expect("a timestamp");
        assert!(
            publish_symbolic(&home, Luma::Light),
            "a second run is harmless"
        );
        assert_eq!(
            std::fs::metadata(&file)
                .and_then(|meta| meta.modified())
                .expect("a timestamp"),
            written_at,
            "the file is only rewritten when the drawing changed"
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_drawing_that_cannot_be_published_turns_the_name_off() {
        // Red if a home that refuses the file still advertises the name: the host
        // would prefer a name it cannot resolve and the icon would disappear, the
        // one failure this whole design must not have.
        let home = scratch("unwritable");
        let blocker = home.join("blocked");
        std::fs::write(&blocker, b"not a directory").expect("a file where a directory was wanted");
        assert!(
            !publish_symbolic(&blocker, Luma::Light),
            "the name cannot be advertised"
        );

        let (tray, _commands) = item(board(vec![pad(1, 1)]), false);
        assert_eq!(tray.icon_name(), "", "no name means no name");
        assert!(
            !tray.icon_pixmap().is_empty(),
            "a bar that ignores names still gets a usable pixmap"
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_name_is_advertised_only_when_it_is_on_disk() {
        // The other half of the pair above: with the drawing published, the item
        // names it *and* keeps its pixmaps, so a host that ignores names still has
        // something to draw.
        let (named, _commands) = item(board(Vec::new()), true);
        assert_eq!(named.icon_name(), ICON_NAME_INK_WHITE);
        assert!(
            named.icon_name().ends_with("-symbolic"),
            "the suffix is what tells a host to tint the icon with its own colour"
        );
        assert_eq!(named.icon_pixmap().len(), SIZES.len());
        assert_eq!(named.icon_pixmap()[0].data.len(), SIZES[0] * SIZES[0] * 4);
    }

    #[tokio::test]
    async fn the_hint_decides_which_variant_the_item_draws() {
        // Red if the tray keeps the tint it started with: a theme switch would
        // leave a white icon on a light bar. The stub hands the tray the answer the
        // real bar would give, so no Omarchy theme has to exist for this to run.
        let clients = route(&clients_body(true));
        let layouts = route(LAYOUTS);
        let fake = Fake::new(
            "hint",
            vec![("/api/clients", clients), ("/api/layouts", layouts)],
        );
        let (tray, _commands, state) = shared(Board::default(), true);

        assert!(
            refresh(fake.port, &state, &Stub(Luma::Dark)).await,
            "the first read is always a change"
        );
        assert_eq!(
            tray.icon_pixmap()[0].data[1],
            0xff,
            "a dark bar gets the light helmet"
        );

        assert!(
            refresh(fake.port, &state, &Stub(Luma::Light)).await,
            "the tint changed, so the item must be updated"
        );
        assert_eq!(
            tray.icon_pixmap()[0].data[1],
            0x00,
            "a light bar gets the dark helmet"
        );
    }

    #[test]
    fn a_transparent_bar_takes_its_ink_from_the_background() {
        // The real case this was written for: a transparent Omarchy bar over a light
        // wallpaper paints every icon black, and reading the theme's `foreground`
        // (near white) gave the tray a white helmet among black icons.
        let theme = "background = \"#060603\"\nforeground = \"#EEF5F7\"\n";
        assert_eq!(
            luma_from_theme(theme, true),
            Some(Luma::Light),
            "a transparent bar draws its icons in the theme's background, which is dark here"
        );
        assert_eq!(
            luma_from_theme(theme, false),
            Some(Luma::Dark),
            "the same theme with an opaque bar draws them in its foreground"
        );
        assert_eq!(
            luma_from_theme("mode = \"dark\"\nforeground = \"#EEF5F7\"\n", true),
            Some(Luma::Dark),
            "a transparent theme with no background falls back to its foreground"
        );
    }

    #[test]
    fn the_bar_says_when_it_has_no_surface() {
        let scratch = std::env::temp_dir().join(format!("mando-bar-{}", std::process::id()));
        let omarchy = scratch.join("omarchy");
        std::fs::create_dir_all(&omarchy).expect("the scratch directory");
        let shell = omarchy.join("shell.json");
        std::fs::write(&shell, "{\"bar\": {\"background\": \"none\"}}").expect("the config");
        assert!(bar_is_transparent(&scratch));
        std::fs::write(&shell, "{\"bar\": {\"background\": \"#101010\"}}").expect("the config");
        assert!(!bar_is_transparent(&scratch));
        std::fs::write(&shell, "not json").expect("the config");
        assert!(
            !bar_is_transparent(&scratch),
            "an unreadable config must not claim a transparent bar"
        );
        let _ = std::fs::remove_dir_all(&scratch);
    }

    #[test]
    fn omarchy_state_says_which_tint_the_bar_uses() {
        // Red if the tray guesses instead of reading the bar's own decision: on a
        // light Omarchy theme a pixel-map host would get a white helmet on a white
        // bar. The fixtures are the two shapes the generated `colors.toml` takes.
        assert_eq!(
            luma_from_theme(
                "# Generated by Aether\nmode = \"dark\"\n\nforeground = \"#EEF5F7\"\n",
                false
            ),
            Some(Luma::Dark)
        );
        assert_eq!(
            luma_from_theme("mode = \"light\"\nforeground = \"#060603\"\n", false),
            Some(Luma::Light)
        );
        assert_eq!(
            luma_from_theme("foreground = \"#060603\"\n", false),
            Some(Luma::Light),
            "a dark foreground is a light bar"
        );
        assert_eq!(
            luma_from_theme("foreground = \"#EEF5F7\"\n", false),
            Some(Luma::Dark),
            "a bright foreground is a dark bar"
        );
        assert_eq!(
            luma_from_theme("mode = \"dim\"\n", false),
            None,
            "unknown mode"
        );
        assert_eq!(
            luma_from_theme("", false),
            None,
            "an empty theme says nothing"
        );

        let home = scratch("theme");
        let theme = home.join("omarchy/current/theme");
        std::fs::create_dir_all(&theme).expect("the theme directory");
        std::fs::write(theme.join("colors.toml"), "mode = \"light\"\n").expect("a theme");
        assert_eq!(omarchy_luma(&home, None), Some(Luma::Light));
        assert_eq!(omarchy_luma(&home.join("nowhere"), None), None);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_palette_words_are_the_tones_the_panel_paints() {
        // Red if the panel's palette moves and the menu keeps naming the old tones:
        // two pads that look different in the panel would read the same in the tray.
        // The sheet is `include_str!`d so this breaks at compile time if it moves.
        let sheet = include_str!("../../../web/styles-input.css");
        let mut found = Vec::new();
        for index in 1..=8 {
            let needle = format!("--color-pad-{index}:");
            let line = sheet
                .lines()
                .find(|line| line.trim_start().starts_with(&needle))
                .unwrap_or_else(|| panic!("web/styles-input.css has no {needle}"));
            let value = line
                .split_once(':')
                .and_then(|(_, rest)| rest.split(';').next())
                .map(str::trim)
                .expect("a value");
            found.push(value.to_owned());
        }
        let named: Vec<String> = PAD_COLOURS
            .iter()
            .map(|(_, hex)| (*hex).to_owned())
            .collect();
        assert_eq!(named, found, "the tray names the sheet's tones, in order");
        assert_eq!(
            pad_label(1, None),
            "Mando 1 · verde",
            "the first pad is the first tone"
        );
        assert_eq!(
            pad_label(9, None),
            "Mando 9 · verde",
            "past the eighth pad the palette cycles, as in the panel"
        );
        assert_eq!(
            pad_label(2, Some("iPhone de Ana")),
            "Mando 2 · rojo — iPhone de Ana"
        );
        assert_eq!(
            pad_label(3, Some("   ")),
            "Mando 3 · azul",
            "an empty name adds nothing"
        );
    }

    #[test]
    fn three_pads_read_as_three_headings_with_their_controls_under_them() {
        // Red if a pad is skipped, listed twice or loses a control: the menu is the
        // only place a pad's sound, vibration and layout can be changed away from
        // the panel.
        let (tray, _commands) = item(board(vec![pad(1, 1), pad(2, 2), pad(3, 3)]), true);
        let items = tray.menu();
        let mut headings = Vec::new();
        let mut depth_by_pad = Vec::new();
        for (depth, label) in menu_labels(&items) {
            if label.starts_with("Mando ") && label.contains(" · ") {
                headings.push(label);
                depth_by_pad.push(depth);
            }
        }
        assert_eq!(
            headings,
            ["Mando 1 · verde", "Mando 2 · rojo", "Mando 3 · azul"]
        );
        assert!(
            depth_by_pad.iter().all(|depth| *depth == 0),
            "a pad heading is a row of the menu itself, not of a submenu"
        );

        for (heading, layout_name) in [
            ("Mando 1 · verde", "Predeterminado"),
            ("Mando 3 · azul", "Predeterminado"),
        ] {
            assert!(
                checkmark(&items, heading, "Sonido").checked,
                "{heading}: sound is on, as the server says"
            );
            assert!(
                !checkmark(&items, heading, "Vibración").checked,
                "{heading}: vibration is off, as the server says"
            );
            assert!(
                checkmark(&items, heading, layout_name).checked,
                "{heading}: the layout the server reports is the one ticked"
            );
            assert!(
                !checkmark(&items, heading, "Carreras").checked,
                "{heading}: a layout the pad does not hold is not ticked"
            );
        }
    }

    #[test]
    fn one_pad_reads_as_a_heading_its_two_switches_and_its_layout_picker() {
        // Red if the menu of a single, the commonest, case grows a row it does not
        // need or loses the picker: this is the shape the user sees on the bar.
        let (tray, _commands) = item(board(vec![pad(1, 1)]), true);
        let rows: Vec<String> = menu_labels(&tray.menu())
            .into_iter()
            .map(|(depth, label)| {
                if depth == 0 {
                    label
                } else {
                    format!("{label} (submenu)")
                }
            })
            .collect();
        assert_eq!(
            rows,
            [
                "Mando 0.1.0",
                "Servidor en línea",
                "Mando 1 · verde",
                "Sonido",
                "Vibración",
                "Layout",
                "Predeterminado (submenu)",
                "Carreras (submenu)",
                "Abrir el panel",
                "Añadir un mando",
                "Salir",
            ]
        );
    }

    #[test]
    fn a_pad_named_in_the_panel_reaches_the_heading_with_its_colour() {
        // Red if the name the server stores is dropped on the way to the menu, or
        // the colour is lost when a name is added: with three phones at home the
        // name is how the user tells which row is which.
        let (tray, _commands) = item(
            board(vec![
                Pad::from(&client(1, 1, Some("iPhone de Ana"))),
                Pad::from(&client(2, 2, None)),
            ]),
            true,
        );
        let headings: Vec<String> = menu_labels(&tray.menu())
            .into_iter()
            .map(|(_, label)| label)
            .filter(|label| label.starts_with("Mando ") && label.contains(" · "))
            .collect();
        assert_eq!(
            headings,
            ["Mando 1 · verde — iPhone de Ana", "Mando 2 · rojo"]
        );
    }

    #[test]
    fn an_empty_menu_says_so_instead_of_listing_nothing() {
        // Red if the menu with no pad at all is left blank between two separators:
        // a user with the phone disconnected cannot tell that from a broken tray.
        let (tray, _commands) = item(
            Board {
                online: false,
                ..board(Vec::new())
            },
            true,
        );
        let rows = menu_labels(&tray.menu());
        assert!(
            rows.iter()
                .any(|(_, label)| label == "Ningún mando conectado"),
            "{rows:?}"
        );
        assert!(
            rows.iter()
                .any(|(_, label)| label == "Servidor sin conexión"),
            "the header states the server is not answering: {rows:?}"
        );
    }

    #[test]
    fn the_menu_keeps_the_actions_the_desktop_needed() {
        // Red if an action disappears or changes what it does: the panel cannot be
        // opened, a device cannot be added and the server cannot be stopped without
        // a terminal.
        let (tray, _commands) = item(board(vec![pad(1, 1)]), true);
        let labels: Vec<String> = menu_labels(&tray.menu())
            .into_iter()
            .map(|(_, label)| label)
            .collect();
        for expected in ["Abrir el panel", "Añadir un mando", "Salir"] {
            assert!(
                labels.iter().any(|label| label == expected),
                "«{expected}» is gone: {labels:?}"
            );
        }
    }

    #[test]
    fn every_row_asks_the_server_to_change_the_pad_it_belongs_to() {
        // Red if the closures capture the wrong identity or the wrong field: a click
        // on «Sonido» under «Mando 2» would toggle the vibration of the first pad,
        // which no error message would ever explain.
        let (mut tray, mut commands) = item(board(vec![pad(1, 1), pad(2, 5)]), true);
        let items = tray.menu();

        let sound = checkmark(&items, "Mando 2 · rojo", "Sonido");
        (sound.activate)(&mut tray);
        assert_eq!(
            commands.try_recv(),
            Ok(Command::Sound {
                player_id: 5,
                enabled: false,
            }),
            "sound was on, so the click asks for off, on pad 5"
        );

        let vibration = checkmark(&items, "Mando 2 · rojo", "Vibración");
        (vibration.activate)(&mut tray);
        assert_eq!(
            commands.try_recv(),
            Ok(Command::Vibration {
                player_id: 5,
                enabled: true,
            })
        );

        let racing = checkmark(&items, "Mando 2 · rojo", "Carreras");
        (racing.activate)(&mut tray);
        assert_eq!(
            commands.try_recv(),
            Ok(Command::Layout {
                player_id: 5,
                layout: "racing".to_owned(),
            })
        );

        let first = checkmark(&items, "Mando 1 · verde", "Sonido");
        (first.activate)(&mut tray);
        assert_eq!(
            commands.try_recv(),
            Ok(Command::Sound {
                player_id: 1,
                enabled: false,
            }),
            "the first pad keeps its own identity"
        );
    }

    #[tokio::test]
    async fn a_toggle_is_sent_and_the_row_is_repainted_from_the_servers_answer() {
        // Red two ways: if the row flips because it was clicked, a refused change
        // would show as applied; and if the write never travels, the pad keeps
        // doing what the user turned off. The fake server ignores the first write
        // and stores the second, so both halves are observable.
        let clients = route(&clients_body(true));
        let layouts = route(LAYOUTS);
        let fake = Fake::new(
            "toggle",
            vec![
                ("/api/clients", Arc::clone(&clients)),
                ("/api/layouts", Arc::clone(&layouts)),
                ("/settings", route("{}")),
            ],
        );
        let (tray, _commands, state) = shared(Board::default(), true);
        assert!(
            refresh(fake.port, &state, &Stub(Luma::Dark)).await,
            "the tray starts from the server's answer"
        );
        assert_eq!(lock(&state).pads.len(), 1, "the pad came from the server");

        apply(
            fake.port,
            &Command::Sound {
                player_id: 1,
                enabled: false,
            },
        )
        .await
        .expect("the server accepts the write");
        let posts: Vec<String> = fake
            .requests()
            .into_iter()
            .filter(|request| request.starts_with("POST "))
            .collect();
        assert_eq!(posts.len(), 1, "one click is one write");
        assert!(
            posts[0].starts_with("POST /api/clients/1/settings HTTP/1.1"),
            "{}",
            posts[0]
        );
        assert!(
            posts[0].trim_end().ends_with(r#"{"soundEnabled":false}"#),
            "{}",
            posts[0]
        );

        // The server did not store it: the row must not claim otherwise.
        refresh(fake.port, &state, &Stub(Luma::Dark)).await;
        assert!(
            tray.menu().iter().any(|item| matches!(
                item,
                MenuItem::Checkmark(row) if row.label == "Sonido" && row.checked
            )),
            "a refused change leaves the switch where the server says it is"
        );

        // Now the server stores it, and the row follows the server.
        if let Ok(mut body) = clients.lock() {
            *body = clients_body(false);
        }
        assert!(
            refresh(fake.port, &state, &Stub(Luma::Dark)).await,
            "a stored change is a change the menu has to show"
        );
        assert!(
            tray.menu().iter().any(|item| matches!(
                item,
                MenuItem::Checkmark(row) if row.label == "Sonido" && !row.checked
            )),
            "the switch follows the server, which is the only thing that knows"
        );
    }

    #[tokio::test]
    async fn a_server_that_does_not_answer_keeps_the_pads_and_says_it_is_offline() {
        // Red if a failed read empties the list: the user watching the tray while
        // the server restarts would see every pad disappear and could not tell that
        // from the phones disconnecting.
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a free port");
        let port = listener.local_addr().expect("the bound address").port();
        drop(listener);

        let (tray, _commands, state) = shared(board(vec![pad(1, 1), pad(2, 2)]), true);
        assert!(
            refresh(port, &state, &Stub(Luma::Dark)).await,
            "losing the server is a change the menu has to show"
        );
        assert!(
            !refresh(port, &state, &Stub(Luma::Dark)).await,
            "a second failed read changes nothing"
        );
        let rows = menu_labels(&tray.menu());
        assert!(
            rows.iter()
                .any(|(_, label)| label == "Servidor sin conexión"),
            "the header tells the truth: {rows:?}"
        );
        assert!(
            rows.iter().any(|(_, label)| label == "Mando 2 · rojo"),
            "the pads it knew about stay listed: {rows:?}"
        );
    }

    #[test]
    fn the_menu_belongs_to_the_right_click() {
        // `ItemIsMenu = true` tells the bar that the item *is* a menu, so a left click
        // opens it. That is not what this product wants: the left click is reserved for
        // Omarchy's own bar panel, which the shell draws, and the menu is the context
        // menu of a right click. Red if the constant flips back, which silently takes
        // the left click away from the panel.
        let opens_on_left_click = <Tray as ksni::Tray>::MENU_ON_ACTIVATE;
        assert!(
            !opens_on_left_click,
            "the menu must not answer the left click"
        );
    }

    #[test]
    fn the_light_and_dark_names_of_the_bar_are_the_ones_the_menu_shows() {
        // Red if the header stops naming the server state, which is the only thing
        // in the menu that says whether the pads below it are current.
        assert_eq!(server_label(true), "Servidor en línea");
        assert_eq!(server_label(false), "Servidor sin conexión");
    }

    #[test]
    fn the_tooltip_counts_the_pads_it_has() {
        // Red if the summary says "1 mandos" or counts nothing when there are no
        // pads: the tooltip is the one place the item states how many phones it is
        // driving without opening the menu.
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
    fn the_add_a_device_row_points_at_the_panels_connect_dialog() {
        // Red if the row goes back to the plain page: it would be a second name for
        // «Abrir el panel», and a menu that offers the same thing twice is a menu
        // that lies. The value is pinned here because the page reads exactly it.
        assert_eq!(
            panel_url(7355, true),
            "http://localhost:7355/admin?connect=1"
        );
        assert_eq!(panel_url(7355, false), "http://localhost:7355/admin");
    }

    #[test]
    fn an_item_that_never_started_writes_nothing_into_the_home() {
        // Red if the drawing is published before the session accepted the item: a
        // machine with no bus — a headless server, an `ssh` session — would get a
        // file in the user's home for an icon nothing can draw. Both gates are
        // checked: the item, and a home that can take the file.
        let home = scratch("no-item");
        assert!(
            !announce(false, Some(&home), Luma::Light),
            "no item, no name"
        );
        assert!(
            !home
                .join("icons/hicolor/scalable/apps/mando-symbolic.svg")
                .exists(),
            "an item that never started writes nothing"
        );
        // The name mechanism is off in the shipped build. The bar this ships for
        // resolves a name through its own icon index and draws *nothing* when the name
        // is not there yet, so the pixel maps are the whole mechanism and the user's
        // theme directory is left untouched.
        assert!(
            !announce(true, Some(&home), Luma::Light),
            "with names off, even a running item writes nothing"
        );
        assert!(
            !home.join("icons/hicolor/scalable/apps").exists(),
            "nothing may appear in the user's icon theme"
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A directory of this test's own under the system temp directory.
    fn scratch(label: &str) -> PathBuf {
        let unique = format!(
            "mando-tray-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        );
        let path = std::env::temp_dir().join(unique);
        std::fs::create_dir_all(&path).expect("a scratch directory");
        path
    }
}

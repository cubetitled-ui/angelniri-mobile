//! Types for communicating with niri via IPC.
//!
//! After connecting to the niri socket, you can send [`Request`]s. Niri will process them one by
//! one, in order, and to each request it will respond with a single [`Reply`], which is a `Result`
//! wrapping a [`Response`].
//!
//! If you send a [`Request::EventStream`], niri will *stop* reading subsequent [`Request`]s, and
//! will start continuously writing compositor [`Event`]s to the socket. If you'd like to read an
//! event stream and write more requests at the same time, you need to use two IPC sockets.
//!
//! <div class="warning">
//!
//! Requests are *always* processed separately. Time passes between requests, even when sending
//! multiple requests to the socket at once. For example, sending [`Request::Workspaces`] and
//! [`Request::Windows`] together may not return consistent results (e.g. a window may open on a
//! new workspace in-between the two responses). This goes for actions too: sending
//! [`Action::FocusWindow`] and <code>[Action::CloseWindow] { id: None }</code> together may close
//! the wrong window because a different window got focused in-between these requests.
//!
//! </div>
//!
//! You can use the [`socket::Socket`] helper if you're fine with blocking communication. However,
//! it is a fairly simple helper, so if you need async, or if you're using a different language,
//! you are encouraged to communicate with the socket manually.
//!
//! 1. Read the socket filesystem path from [`socket::SOCKET_PATH_ENV`] (`$NIRI_SOCKET`).
//! 2. Connect to the socket and write a JSON-formatted [`Request`] on a single line. You can follow
//!    up with a line break and a flush, or just flush and shutdown the write end of the socket.
//! 3. Niri will respond with a single line JSON-formatted [`Reply`].
//! 4. You can keep writing [`Request`]s, each on a single line, and read [`Reply`]s, also each on a
//!    separate line.
//! 5. After you request an event stream, niri will keep responding with JSON-formatted [`Event`]s,
//!    on a single line each.
//!
//! ## Backwards compatibility
//!
//! This crate follows the niri version. It is **not** API-stable in terms of the Rust semver. In
//! particular, expect new struct fields and enum variants to be added in patch version bumps.
//!
//! Use an exact version requirement to avoid breaking changes:
//!
//! ```toml
//! [dependencies]
//! niri-ipc = "=26.4.0"
//! ```
//!
//! ## Features
//!
//! This crate defines the following features:
//! - `json-schema`: derives the [schemars](https://lib.rs/crates/schemars) `JsonSchema` trait for
//!   the types.
//! - `clap`: derives the clap CLI parsing traits for some types. Used internally by niri itself.
#![warn(missing_docs)]

use std::collections::HashMap;
use std::str::FromStr;
use std::time::Duration;

use serde::{Deserialize, Serialize};

pub mod socket;
pub mod state;

/// Request from client to niri.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum Request {
    /// Request the version string for the running niri instance.
    Version,
    /// Request information about connected outputs.
    Outputs,
    /// Request information about workspaces.
    Workspaces,
    /// Request information about open windows.
    Windows,
    /// Request information about layer-shell surfaces.
    Layers,
    /// Request information about the configured keyboard layouts.
    KeyboardLayouts,
    /// Request information about the focused output.
    FocusedOutput,
    /// Request information about the focused window.
    FocusedWindow,
    /// Request picking a window and get its information.
    PickWindow,
    /// Request picking a color from the screen.
    PickColor,
    /// Perform an action.
    Action(Action),
    /// Change output configuration temporarily.
    ///
    /// The configuration is changed temporarily and not saved into the config file. If the output
    /// configuration subsequently changes in the config file, these temporary changes will be
    /// forgotten.
    Output {
        /// Output name.
        output: String,
        /// Configuration to apply.
        action: OutputAction,
    },
    /// Start continuously receiving events from the compositor.
    ///
    /// The compositor should reply with `Reply::Ok(Response::Handled)`, then continuously send
    /// [`Event`]s, one per line.
    ///
    /// The event stream will always give you the full current state up-front. For example, the
    /// first workspace-related event you will receive will be [`Event::WorkspacesChanged`]
    /// containing the full current workspaces state. You *do not* need to separately send
    /// [`Request::Workspaces`] when using the event stream.
    ///
    /// Where reasonable, event stream state updates are atomic, though this is not always the
    /// case. For example, a window may end up with a workspace id for a workspace that had already
    /// been removed. This can happen if the corresponding [`Event::WorkspacesChanged`] arrives
    /// before the corresponding [`Event::WindowOpenedOrChanged`].
    EventStream,
    /// Respond with an error (for testing error handling).
    ReturnError,
    /// Request information about the overview.
    OverviewState,
    /// Request information about screencasts.
    Casts,
    /// Request where the pointer is (angel-niri: the shell's angel looks at it).
    PointerPosition,
}

/// Reply from niri to client.
///
/// Every request gets one reply.
///
/// * If an error had occurred, it will be an `Reply::Err`.
/// * If the request does not need any particular response, it will be
///   `Reply::Ok(Response::Handled)`. Kind of like an `Ok(())`.
/// * Otherwise, it will be `Reply::Ok(response)` with one of the other [`Response`] variants.
pub type Reply = Result<Response, String>;

/// Successful response from niri to client.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum Response {
    /// A request that does not need a response was handled successfully.
    Handled,
    /// The version string for the running niri instance.
    Version(String),
    /// Information about connected outputs.
    ///
    /// Map from output name to output info.
    Outputs(HashMap<String, Output>),
    /// Information about workspaces.
    Workspaces(Vec<Workspace>),
    /// Information about open windows.
    Windows(Vec<Window>),
    /// Information about layer-shell surfaces.
    Layers(Vec<LayerSurface>),
    /// Information about the keyboard layout.
    KeyboardLayouts(KeyboardLayouts),
    /// Information about the focused output.
    FocusedOutput(Option<Output>),
    /// Information about the focused window.
    FocusedWindow(Option<Window>),
    /// Information about the picked window.
    PickedWindow(Option<Window>),
    /// Information about the picked color.
    PickedColor(Option<PickedColor>),
    /// Output configuration change result.
    OutputConfigChanged(OutputConfigChanged),
    /// Information about the overview.
    OverviewState(Overview),
    /// Information about screencasts.
    Casts(Vec<Cast>),
    /// Where the pointer is, if over an output.
    PointerPosition(Option<PointerPosition>),
}

/// The pointer's position.
#[derive(Serialize, Deserialize, Debug, Clone)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct PointerPosition {
    /// Name of the output under the pointer.
    pub output: String,
    /// Logical position within that output.
    pub x: f64,
    /// Logical position within that output.
    pub y: f64,
}

/// Overview information.
#[derive(Serialize, Deserialize, Debug, Clone)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct Overview {
    /// Whether the overview is currently open.
    pub is_open: bool,
}

/// Color picked from the screen.
#[derive(Serialize, Deserialize, Debug, Clone)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct PickedColor {
    /// Color values as red, green, blue, each ranging from 0.0 to 1.0.
    pub rgb: [f64; 3],
}

/// Actions that niri can perform.
// Variants in this enum should match the spelling of the ones in niri-config. Most, but not all,
// variants from niri-config should be present here.
#[derive(Serialize, Deserialize, Debug, Clone)]
#[cfg_attr(feature = "clap", derive(clap::Parser))]
#[cfg_attr(feature = "clap", command(subcommand_value_name = "ACTION"))]
#[cfg_attr(feature = "clap", command(subcommand_help_heading = "Actions"))]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum Action {
    /// Exit niri.
    Quit {
        /// Skip the "Press Enter to confirm" prompt.
        #[serde(default)]
        #[cfg_attr(feature = "clap", arg(short, long))]
        skip_confirmation: bool,
    },
    /// Change the virtual terminal.
    ChangeVt {
        /// Virtual terminal to change to.
        #[cfg_attr(feature = "clap", arg(required = true))]
        vt: u8,
    },
    /// Power off all monitors via DPMS.
    PowerOffMonitors {},
    /// Power on all monitors via DPMS.
    PowerOnMonitors {},
    /// Spawn a command.
    Spawn {
        /// Command to spawn.
        #[cfg_attr(feature = "clap", arg(last = true, required = true))]
        command: Vec<String>,
    },
    /// Spawn a command through the shell.
    SpawnSh {
        /// Command to run.
        #[cfg_attr(feature = "clap", arg(last = true, required = true))]
        command: String,
    },
    /// Do a screen transition.
    DoScreenTransition {
        /// Delay in milliseconds for the screen to freeze before starting the transition.
        #[cfg_attr(feature = "clap", arg(short, long))]
        delay_ms: Option<u16>,
    },
    /// Open the screenshot UI.
    Screenshot {
        ///  Whether to show the mouse pointer by default in the screenshot UI.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(short = 'p', long, action = clap::ArgAction::Set, default_value_t = true))]
        show_pointer: bool,

        /// Path to save the screenshot to.
        ///
        /// The path must be absolute, otherwise an error is returned.
        ///
        /// If `None`, the screenshot is saved according to the `screenshot-path` config setting.
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set))]
        path: Option<String>,
    },
    /// Screenshot the focused screen.
    ScreenshotScreen {
        /// Write the screenshot to disk in addition to putting it in your clipboard.
        ///
        /// The screenshot is saved according to the `screenshot-path` config setting.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(short = 'd', long, action = clap::ArgAction::Set, default_value_t = true))]
        write_to_disk: bool,

        /// Whether to include the mouse pointer in the screenshot.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(short = 'p', long, action = clap::ArgAction::Set, default_value_t = true))]
        show_pointer: bool,

        /// Path to save the screenshot to.
        ///
        /// The path must be absolute, otherwise an error is returned.
        ///
        /// If `None`, the screenshot is saved according to the `screenshot-path` config setting.
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set))]
        path: Option<String>,
    },
    /// Screenshot a window.
    #[cfg_attr(feature = "clap", clap(about = "Screenshot the focused window"))]
    ScreenshotWindow {
        /// Id of the window to screenshot.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,
        /// Write the screenshot to disk in addition to putting it in your clipboard.
        ///
        /// The screenshot is saved according to the `screenshot-path` config setting.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(short = 'd', long, action = clap::ArgAction::Set, default_value_t = true))]
        write_to_disk: bool,

        /// Whether to include the mouse pointer in the screenshot.
        ///
        /// The pointer will be included only if the window is currently receiving pointer input
        /// (usually this means the pointer is on top of the window).
        #[serde(default)]
        #[cfg_attr(feature = "clap", arg(short = 'p', long, action = clap::ArgAction::Set, default_value_t = false))]
        show_pointer: bool,

        /// Path to save the screenshot to.
        ///
        /// The path must be absolute, otherwise an error is returned.
        ///
        /// If `None`, the screenshot is saved according to the `screenshot-path` config setting.
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set))]
        path: Option<String>,
    },
    /// Enable or disable the keyboard shortcuts inhibitor (if any) for the focused surface.
    ToggleKeyboardShortcutsInhibit {},
    /// Close a window.
    #[cfg_attr(feature = "clap", clap(about = "Close the focused window"))]
    CloseWindow {
        /// Id of the window to close.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,
    },
    /// Redraw every output but the game's at most this many times a second (angel-niri).
    ///
    /// For a game mode: the game's output keeps its full rate, the rest of the desktop draws less.
    /// 0 turns it off.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Limit the frame rate of background outputs")
    )]
    SetBackgroundFps {
        /// Frames per second; 0 to turn the limit off.
        #[cfg_attr(feature = "clap", arg())]
        fps: u32,
        /// The game's output, kept at its full rate (outputs a screencast shows are kept too).
        ///
        /// If `None`, the active output at the moment of the call.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        output: Option<String>,
    },
    /// Let a fullscreen game's frames tear on its output (angel-niri).
    ///
    /// While a fullscreen window is on top of that output, a frame is shown at once instead of at
    /// the next vblank when nothing but its main buffer changed: less input lag, some tearing.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Let a fullscreen game tear for less lag")
    )]
    SetTearing {
        /// Tearing allowed (`true`, the default) or off.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        on: bool,
        /// The game's output.
        ///
        /// If `None`, the active output at the moment of the call.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        output: Option<String>,
    },
    /// Show screencasts a pause card instead of the screen (angel-niri).
    ///
    /// Every screencast shows the picture centred on the background, without the pointer, until
    /// it is off again; the monitor goes on as it is.
    #[cfg_attr(feature = "clap", clap(about = "Pause what screencasts show"))]
    SetCastPause {
        /// Paused (`true`, the default) or live again.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        on: bool,
        /// A PNG for the card.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        image: Option<String>,
        /// The card's background, #rrggbb or #rrggbbaa (black by default).
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        background: Option<String>,
    },
    /// Play the window close animation when a window is minimized (angel-niri).
    ///
    /// For a shell that draws nothing of its own then (no flight into a dock): the window goes the
    /// way a closing one does, and comes back with the open animation as always.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Play the close animation when a window is minimized")
    )]
    SetMinimizeFade {
        /// Play it (`true`, the default) or not.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        on: bool,
    },
    /// Let programs minimize themselves right after they copy (angel-niri).
    ///
    /// Off, the focused window's own request to be minimized within a second of a new clipboard
    /// (a password manager minimizing on copy) is ignored; an app's own "minimize" button,
    /// taskbars, binds and `minimize-window` still minimize.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Let programs minimize themselves right after they copy")
    )]
    SetMinimizeOnCopy {
        /// Let them (`true`, the default) or not.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        on: bool,
    },
    /// How windows minimize (angel-niri).
    ///
    /// Native: niri itself flies the window into its button on the shell's taskbar
    /// ([`Action::SetMinimizeTargets`]) and back out of it alive, with no
    /// [`Event::WindowMinimizeRequested`] and no wait for the shell. Off (the default), the shell
    /// is told and animates the snapshot itself, as before.
    #[cfg_attr(feature = "clap", clap(about = "Let niri animate minimizing itself"))]
    SetMinimizeStyle {
        /// Native (`true`) or handed to the shell (`false`, the default).
        #[serde(default)]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = false))]
        native: bool,
    },
    /// Where each window minimizes to: its button on the shell's taskbar (angel-niri).
    ///
    /// Replaces the whole set. A window without a target (or with one on another output) flies to
    /// the middle of the bottom edge of its own output.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Set where windows minimize to (their taskbar buttons)")
    )]
    SetMinimizeTargets {
        /// The targets, a JSON array:
        /// `[{"window_id":1,"output":"DP-1","x":10,"y":1040,"width":48,"height":40}]`.
        // (fully qualified, so clap takes the whole array as one value)
        #[cfg_attr(feature = "clap", arg(long = "json", value_parser = parse_minimize_targets))]
        #[serde(default)]
        targets: ::std::vec::Vec<MinimizeTarget>,
    },
    /// The shell has written the title bar icon of an app (angel-niri).
    ///
    /// Title bars of its windows read `$XDG_RUNTIME_DIR/angel-niri/title-icons/<app id>.png`
    /// again now (they look for it only when they are first drawn and after this).
    #[cfg_attr(feature = "clap", clap(about = "Reread the title bar icon of an app"))]
    TitleIconReady {
        /// App id of the windows (the icon's file name without `.png`).
        #[cfg_attr(feature = "clap", arg(long))]
        app_id: String,
    },
    /// Keep a clean desk above the first one, numbered 0 (angel-niri).
    ///
    /// On, every monitor keeps an empty workspace above its first one; a window put there makes
    /// it desk 1 and a new empty one comes above. Workspace indices count the empty top one as 0,
    /// so the desks with windows keep their numbers 1…N.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Keep a clean desk above the first one, numbered 0")
    )]
    SetDeskZero {
        /// Keep it (`true`, the default) or not.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        on: bool,
    },
    /// Let Alt+wheel over a window make it see-through in dots (angel-niri).
    ///
    /// On, the wheel turned down over a window with only Alt held draws less of it — a pixel
    /// Bayer screen door, no blending — and up, more; a fullscreen window stays whole and the
    /// wheel goes to it. Nothing is remembered.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Let Alt+wheel make a window see-through in dots")
    )]
    SetDitherWheel {
        /// On (`true`, the default) or off.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        on: bool,
    },
    /// Make a window see-through in dots (angel-niri).
    ///
    /// `level` is how much of it is drawn, from 0.25 to 1 (whole), in eighths.
    #[cfg_attr(feature = "clap", clap(about = "Make a window see-through in dots"))]
    SetWindowDither {
        /// How much of the window is drawn, 0.25 .. 1.
        #[cfg_attr(feature = "clap", arg())]
        level: f64,
        /// Id of the window; the focused one if not given.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        id: Option<u64>,
    },
    /// Throw windows between desks as stacking starts and ends (angel-niri).
    ///
    /// On, the windows stacking gathers onto a monitor's first workspace fly in one after another
    /// (from further desks they slam into the top edge), and fly back off the bottom when it ends;
    /// each impact is told in [`Event::DesksThrown`].
    #[cfg_attr(
        feature = "clap",
        clap(about = "Throw windows between desks as stacking starts and ends")
    )]
    SetDeskThrow {
        /// Throw them (`true`, the default) or not.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        on: bool,
        /// How hard: 0 calm (they knock, nothing breaks), 1 the usual, 2 wild (longer apart,
        /// trails, a harder shake, a bigger and longer break).
        #[cfg_attr(feature = "clap", arg(long, default_value_t = 1))]
        #[serde(default = "default_desk_throw_strength")]
        strength: u8,
    },
    /// Save how a window looks now to a PNG, quietly (angel-niri).
    ///
    /// For a taskbar's previews: unlike `screenshot-window` nothing goes to the clipboard and no
    /// screenshot event is sent; windows blocked out from screen casts stay blocked out.
    #[cfg_attr(feature = "clap", clap(about = "Save how a window looks now to a PNG"))]
    SnapshotWindow {
        /// Id of the window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: u64,
        /// Where to save it.
        #[cfg_attr(feature = "clap", arg(long))]
        path: String,
    },
    /// Open a new workspace at the end of an output, in front (angel-niri).
    ///
    /// Mission Control's "+" in the stacking mode, where the empty workspace niri keeps at the end
    /// is hidden: the view goes to it, with the window if one is given; left empty, it is hidden
    /// again.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Open a new workspace at the end of an output")
    )]
    OpenSpareWorkspace {
        /// Name of the output (the focused one if not given).
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        output: Option<String>,
        /// Id of a window on that output to take along.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        window: Option<u64>,
    },
    /// Turn the stacking mode on or off (angel-niri).
    ///
    /// On, every column floats where it is on screen and new windows open floating; off, the
    /// columns come back as they were (order, width, workspace) and the windows opened meanwhile
    /// join them at the end. Windows that floated before stay floating. While on, floating windows
    /// that leave their decorations to the compositor get title bars (pixel ones, or smooth in the
    /// Mac look), snap to the edges when dragged there, and Mod+arrows snap the focused one.
    #[cfg_attr(feature = "clap", clap(about = "Turn the stacking mode on or off"))]
    SetStackingMode {
        /// On (`true`, the default) or off.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        on: bool,
        /// Font of the window titles, "Family SIZE" (size in logical pixels); a pixel font is
        /// drawn without antialiasing. Kept as it was if not given.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        title_font: Option<String>,
        /// Look of the title bars: `win98` (the pixel bars: three round buttons on the left, the
        /// icon and title in the middle), `light` (the same for a light theme: the inactive bars
        /// pale) or `mac` (Mac colours on a light grey bar, drawn smooth: round lights, round top
        /// corners). `desktop10-light` and `desktop10-dark` are Windows 11's bars: 32 px, white or dark, the icon and
        /// title on the left, 46 px caption buttons.
        /// Kept as it was if not given.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        title_style: Option<String>,
        /// Side of the title bars' buttons: `left` (like a Mac) or `right` (like Windows). Kept as
        /// it was if not given.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        title_buttons: Option<String>,
        /// What the green button does: `maximize` or `fullscreen` (onto a workspace of its own,
        /// like a Mac). A maximized window keeps its title bar, a fullscreen one drops it. Kept as
        /// it was if not given.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        green: Option<String>,
        /// Room kept free at the top of every monitor for windows snapped or maximized, in logical
        /// pixels (the shell's top bar when it reserves none itself). Kept as it was if not given.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        top_inset: Option<f64>,
        /// Width of the shell's notch in the middle of the top edge (the Halo), in logical pixels,
        /// 0 for none: a window with a title bar of ours goes up to the edge, its title bar split
        /// around the notch, unless its buttons would be under it; the others keep `top-inset`
        /// clear. Kept as it was if not given.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        notch: Option<f64>,
        /// The outputs `top-inset` and `notch` are on, comma-separated; empty for every output.
        /// Kept as it was if not given.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        notch_outputs: Option<String>,
        /// Look of the pixel title bars' buttons: `glyphs` (× _ □ over a shadow, a plate under
        /// the pointer) or `keys` (square keys, close red); of Desktop 10's: `win10`, `win11` or
        /// `angel`. Kept as it was if not given.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        button_look: Option<String>,
        /// Desktop 10: the active title bar in the focus ring's colour (Windows' «Show accent
        /// colour on title bars»), else white or dark. Kept as it was if not given.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        title_accent: Option<bool>,
        /// Gather unnamed workspaces into the first workspace when entering stacking (default true).
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        gather: bool,
    },
    /// Apply a desktop stacking shortcut to the focused or specified window (angel-niri).
    StackingArrow {
        /// The direction of the arrow.
        direction: StackingDirection,
        /// Id of the window; the focused one if not given.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        id: Option<u64>,
    },
    /// Open pinned programs where they are pinned (angel-niri).
    ///
    /// The places are pinned with `set-app-place`; turned off, they are kept but not used.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Open pinned programs where they are pinned")
    )]
    SetRememberWindows {
        /// Use the pins (`true`, the default) or not.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        on: bool,
    },
    /// Keep these exact app ids drawing while minimized or hidden (angel-niri).
    SetBackgroundApps {
        /// The complete allowlist; an empty list restores normal suspension.
        #[cfg_attr(feature = "clap", arg(long, value_delimiter = ','))]
        apps: Vec<String>,
    },
    /// Pin where a program's first window opens, or forget it (angel-niri).
    ///
    /// Its first window opens on that output and workspace, floating or not, and the view goes
    /// there; a second window, dialogs and a missing output open as always. Window rules win.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Pin where a program's first window opens")
    )]
    SetAppPlace {
        /// The program's app-id.
        #[cfg_attr(feature = "clap", arg(long))]
        app_id: String,
        /// The output; without it the program's place is forgotten.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        output: Option<String>,
        /// The workspace's index on the output, from 1.
        #[cfg_attr(feature = "clap", arg(long, default_value_t = 1))]
        #[serde(default)]
        workspace: u8,
        /// The workspace's name (wins over the index).
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        workspace_name: Option<String>,
        /// Open floating.
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = false))]
        #[serde(default)]
        floating: bool,
    },
    /// Keep the pointer on a fullscreen game's output (angel-niri).
    ///
    /// While the fullscreen window on top of that output has the focus, the pointer doesn't leave
    /// the output; holding Mod lets it go.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Keep the pointer on a fullscreen game's output")
    )]
    SetPointerLock {
        /// Locked (`true`, the default) or free.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        on: bool,
        /// The game's output.
        ///
        /// If `None`, the active output at the moment of the call.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        output: Option<String>,
    },
    /// Keep the clipboard after the program it was copied from closes (angel-niri).
    ///
    /// Its text, links, files and one image are read into memory when copied and served once the
    /// program is gone. Password managers' copies are never kept.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Keep the clipboard after its program closes")
    )]
    SetClipboardKeep {
        /// Keep it (`true`, the default) or not.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        on: bool,
    },
    /// Throw floating windows (angel-niri).
    ///
    /// A floating window let go of mid-drag keeps flying with the pointer's speed × `strength`
    /// and slows down inside its output; it bounces off the edges with `bounce` of its speed and
    /// squashes against them by `squash`; while dragged, it lags and sways like jelly by `wobble`.
    /// 0 turns each off.
    #[cfg_attr(feature = "clap", clap(about = "Throw floating windows"))]
    SetWindowThrow {
        /// How far a window flies: 0 off, 0.3 barely slides, 2 crosses the screen.
        #[cfg_attr(feature = "clap", arg(long, default_value_t = 1.))]
        #[serde(default = "default_one")]
        strength: f64,
        /// How much speed a window keeps bouncing off an edge, 0 to 0.95 (0: it stops there).
        #[cfg_attr(feature = "clap", arg(long, default_value_t = 0.5))]
        #[serde(default = "default_throw_bounce")]
        bounce: f64,
        /// How much a window squashes hitting an edge, 0 to 2.
        #[cfg_attr(feature = "clap", arg(long, default_value_t = 1.))]
        #[serde(default = "default_one")]
        squash: f64,
        /// How much a dragged window lags and sways, 0 to 2.
        #[cfg_attr(feature = "clap", arg(long, default_value_t = 1.))]
        #[serde(default = "default_one")]
        wobble: f64,
    },
    /// Dim inactive windows with a sparse grid of dark dots (angel-niri).
    ///
    /// Every window but the focused one gets one dot of `pixel` logical pixels in every two by two,
    /// at opacity `alpha`. 0 turns it off.
    #[cfg_attr(feature = "clap", clap(about = "Dim inactive windows with dots"))]
    SetInactiveDim {
        /// The dots' pixel in logical pixels; 0 to turn it off.
        #[cfg_attr(feature = "clap", arg())]
        pixel: f64,
        /// The dots' opacity, 0 to 1.
        #[cfg_attr(feature = "clap", arg(long, default_value_t = 0.5))]
        #[serde(default = "default_dim_alpha")]
        alpha: f64,
        /// Only on these outputs (repeat it for more); none: on every output.
        #[cfg_attr(feature = "clap", arg(long = "output"))]
        #[serde(default)]
        outputs: Vec<String>,
    },
    /// Draw the overview in pixels (angel-niri).
    ///
    /// Sharp (nearest-filtered) thumbnails and a frame of 2 × `pixel`
    /// logical pixels with notched corners around every workspace, its name over it in `font`.
    /// 0 turns it off.
    #[cfg_attr(feature = "clap", clap(about = "Set the pixel overview"))]
    SetPixelOverview {
        /// The art pixel in logical pixels; 0 to turn it off.
        #[cfg_attr(feature = "clap", arg())]
        pixel: f64,
        /// The workspace names' font, "Family SIZE" (size in logical pixels).
        #[cfg_attr(feature = "clap", arg(long, default_value = ""))]
        #[serde(default)]
        font: String,
    },
    /// Give windows pixel staircase corners (angel-niri).
    ///
    /// A window whose rules ask for square corners (radius 0) gets `steps` steps of `pixel`
    /// logical pixels; corners are drawn with hard edges, the border too. 0 turns it off.
    #[cfg_attr(feature = "clap", clap(about = "Set pixel staircase window corners"))]
    SetPixelCorners {
        /// The staircase's pixel in logical pixels; 0 to turn it off.
        #[cfg_attr(feature = "clap", arg())]
        pixel: f64,
        /// Steps per corner.
        #[cfg_attr(feature = "clap", arg(long, default_value_t = 2))]
        #[serde(default = "default_pixel_steps")]
        steps: u32,
    },
    /// Draw the pointer bigger for a moment (angel-niri).
    ///
    /// The arrow grows to `zoom` times its size (1 = back to normal) over `ms` milliseconds,
    /// scaled by nearest neighbour; the pointer keeps working as usual meanwhile.
    #[cfg_attr(feature = "clap", clap(about = "Draw the pointer bigger"))]
    SetCursorZoom {
        /// How many times bigger, 1 to 8.
        #[cfg_attr(feature = "clap", arg())]
        zoom: f64,
        /// How long the change takes.
        #[cfg_attr(feature = "clap", arg(long, default_value_t = 170))]
        #[serde(default = "default_cursor_zoom_ms")]
        ms: u32,
    },
    /// Make every window spring for a moment (angel-niri).
    ///
    /// The windows grow by `px` logical pixels on each side and back over `ms` milliseconds,
    /// drawn only (the layout doesn't move); fullscreen windows stay as they are.
    #[cfg_attr(feature = "clap", clap(about = "Make the windows spring for a moment"))]
    WindowPulse {
        /// How far they grow on each side, 0 to 8.
        #[cfg_attr(feature = "clap", arg())]
        px: f64,
        /// How long the spring takes.
        #[cfg_attr(feature = "clap", arg(long, default_value_t = 180))]
        #[serde(default = "default_window_pulse_ms")]
        ms: u32,
    },
    /// A living pointer (angel-niri).
    ///
    /// The pointer leans into its motion and swings back when it stops, dips on a click with a
    /// ring spreading from the tip and sits over a hard pixel shadow; `size` (whole numbers)
    /// draws it bigger. The tip itself is never delayed. `false` draws it as before.
    #[cfg_attr(feature = "clap", clap(about = "Animate the pointer"))]
    SetCursorFx {
        /// On or off.
        #[cfg_attr(feature = "clap", arg(action = clap::ArgAction::Set))]
        on: bool,
        /// How many times bigger the pointer is drawn, 1 to 4, in quarters.
        #[cfg_attr(feature = "clap", arg(long, default_value_t = 1.))]
        #[serde(default = "default_cursor_fx_one")]
        size: f64,
        /// Lean into motion, 0 to 3 (1 = normal).
        #[cfg_attr(feature = "clap", arg(long, default_value_t = 1.))]
        #[serde(default = "default_cursor_fx_one")]
        sway: f64,
        /// Smear when fast, 0 to 3 (0 = none, the default).
        #[cfg_attr(feature = "clap", arg(long, default_value_t = 0.))]
        #[serde(default)]
        blur: f64,
        /// Click dip and ring, 0 to 3 (0 = none).
        #[cfg_attr(feature = "clap", arg(long, default_value_t = 1.))]
        #[serde(default = "default_cursor_fx_one")]
        bounce: f64,
        /// Shadow, 0 to 3 (0 = none).
        #[cfg_attr(feature = "clap", arg(long, default_value_t = 1.))]
        #[serde(default = "default_cursor_fx_one")]
        shadow: f64,
        /// How far the shadow falls, 0 to 3 (1 = one art pixel at rest, two when fast).
        #[cfg_attr(feature = "clap", arg(long, default_value_t = 1.))]
        #[serde(default = "default_cursor_fx_one")]
        shadow_dist: f64,
        /// Soft shadow edges, 0 to 4 (0 = a hard pixel silhouette, the default).
        #[cfg_attr(feature = "clap", arg(long, default_value_t = 0.))]
        #[serde(default)]
        shadow_soft: f64,
    },
    /// Make the living pointer hop on a beat of the music (angel-niri cursor_fx): it grows from
    /// its tip and its shadow drops away, then springs back. `strength` 0 to 3; 0 is a probe
    /// (accepted, nothing moves). Only while the living pointer is on.
    #[cfg_attr(feature = "clap", clap(about = "Make the living pointer hop on a beat"))]
    CursorKick {
        /// How high it hops, 0 to 3 (1 = normal).
        #[cfg_attr(feature = "clap", arg(long, default_value_t = 1.))]
        #[serde(default)]
        strength: f64,
    },
    /// Set up the camera that follows the pointer (angel-niri).
    ///
    /// `allowed` false keeps it out (and takes it out); `zoom` is how close it comes, `smooth`
    /// how slowly it glides (1 = as Recordly), `blur` how much a fast pan or the zoom smears.
    #[cfg_attr(feature = "clap", clap(about = "Set up the camera that follows the pointer"))]
    SetCursorCamera {
        /// May it zoom in at all.
        #[cfg_attr(feature = "clap", arg(action = clap::ArgAction::Set))]
        allowed: bool,
        /// How close, 1.1 to 5.
        #[cfg_attr(feature = "clap", arg(long, default_value_t = 1.8))]
        #[serde(default = "default_cursor_camera_zoom")]
        zoom: f64,
        /// How slowly it glides, 0.3 to 3.
        #[cfg_attr(feature = "clap", arg(long, default_value_t = 1.))]
        #[serde(default = "default_cursor_fx_one")]
        smooth: f64,
        /// Smear of fast pans and of the zoom, 0 to 3.
        #[cfg_attr(feature = "clap", arg(long, default_value_t = 1.))]
        #[serde(default = "default_cursor_fx_one")]
        blur: f64,
    },
    /// Zoom the screen in on the pointer and follow it, or back out (angel-niri).
    #[cfg_attr(feature = "clap", clap(about = "Zoom in on the pointer and follow it, or back out"))]
    ToggleCursorCamera {},
    /// Turn on pixel window shadows (angel-niri).
    ///
    /// Windows get the layout's shadow drawn as dithered dots of `pixel` logical pixels instead
    /// of a smooth blur; its colours and softness stay the config's. 0 turns it off.
    #[cfg_attr(feature = "clap", clap(about = "Set pixel dithered window shadows"))]
    SetPixelShadow {
        /// The dots' pixel in logical pixels; 0 to turn it off.
        #[cfg_attr(feature = "clap", arg())]
        pixel: f64,
    },
    /// What a blocked-out window shows in screencasts instead of black (angel-niri).
    ///
    /// `black`; `mosaic`: the window in blocks of `cell` logical pixels, its popups hidden;
    /// `image`: a PNG on `background`, centred and scaled up in whole steps (pixel art), or
    /// filling the window with `cover`; `default` (with `app_id`): back to the common look.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Set what blocked-out windows show in screencasts")
    )]
    SetPrivacyLook {
        /// black, mosaic, image, or (with --app-id) default.
        #[cfg_attr(feature = "clap", arg())]
        look: String,
        /// The app this look is for; none: every blocked-out window without one of its own.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        app_id: Option<String>,
        /// The PNG for `image`.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        image: Option<String>,
        /// The mosaic's block in logical pixels.
        #[cfg_attr(feature = "clap", arg(long, default_value_t = 16.))]
        #[serde(default = "default_privacy_cell")]
        cell: f64,
        /// Fill the window with the image (smooth) instead of centring it.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        cover: bool,
        /// The colour around a centred image, #rrggbb or #rrggbbaa.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        background: Option<String>,
    },
    /// Draw a floating window behind a layered wallpaper's nearer things (angel-niri).
    ///
    /// The window goes under the bottom layer-shell layer, where a shell draws the scene's
    /// nearer layers again; the pointer over it brings it forward. Only while it is floating in
    /// its normal size and the overview is closed.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Put a window behind the wallpaper scene")
    )]
    SetWindowBehindScene {
        /// Id of the window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: u64,
        /// Behind (`true`, the default) or back to normal.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        behind: bool,
    },
    /// Change a floating window's desktop flags while stacking (angel-niri).
    ///
    /// Shaded: only its title bar shows (windows with niri's title bar only). On top: above
    /// every other window, fullscreen ones too. Sticky: on every workspace of its monitor. A
    /// flag not given stays as it is; leaving stacking clears them all.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Shade a window, keep it on top or on every workspace")
    )]
    SetWindowFlags {
        /// Id of the window; the focused one if not given.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        id: Option<u64>,
        /// Rolled up into its title bar.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        shaded: Option<bool>,
        /// Above every other window.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        on_top: Option<bool>,
        /// On every workspace of its monitor.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        sticky: Option<bool>,
    },
    /// Move a floating window with the pointer while a button is held (angel-niri: a handle of
    /// the shell's over it, the mini island's ear, asks on its press): the pointer keeps hold where
    /// it took it, above the window too.
    #[cfg_attr(feature = "clap", clap(about = "Move a window with the held pointer"))]
    MoveWindowWithPointer {
        /// Id of the window; the focused one if not given.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        id: Option<u64>,
    },
    /// Register the input geometry and screencast visibility of a live window crop.
    SetLiveCrop {
        /// The overlay layer-shell namespace, starting with angelos-live-crop-.
        #[cfg_attr(feature = "clap", arg(long))]
        namespace: String,
        /// Source window id. Use 0 to remove the registration.
        #[cfg_attr(feature = "clap", arg(long))]
        window_id: u64,
        /// X,Y,W,H normalized to the window capture buffer.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        crop: Option<String>,
        /// X,Y,W,H of the preview in layer-local logical pixels.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        content: Option<String>,
        /// Include the overlay in portal screencasts.
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = false))]
        #[serde(default)]
        show_in_cast: bool,
    },
    /// Toggle pointer release from a game while live crops are available.
    ToggleLiveCropPointer {},
    /// Make a window see-through, over its window rules' opacity (angel-niri: the shell's mini
    /// island); none or 1 gives the rules' back. Full screen it shows whole, as with the rule.
    #[cfg_attr(feature = "clap", clap(about = "Set a window's opacity over its rules"))]
    SetWindowOpacity {
        /// Id of the window; the focused one if not given.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        id: Option<u64>,
        /// From 0 to 1; none: the window rules' again.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        opacity: Option<f32>,
    },
    /// Ask the shell for a window's menu at its title bar, as a right click there does
    /// (angel-niri, while stacking: [`Event::WindowMenuRequested`]).
    #[cfg_attr(feature = "clap", clap(about = "Ask the shell for a window's menu"))]
    RequestWindowMenu {
        /// Id of the window; the focused one if not given.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        id: Option<u64>,
    },
    /// Show a layer-shell namespace only to screencasts (angel-niri).
    ///
    /// Its surfaces are drawn into screencasts (OBS through the portal) but not on the monitor,
    /// in screenshots or screencopy: overlays for a stream's viewers.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Show a layer namespace only in screencasts")
    )]
    SetCastOnlyLayer {
        /// The layer-shell namespace.
        #[cfg_attr(feature = "clap", arg(long))]
        namespace: String,
        /// Only in screencasts (`true`, the default) or everywhere again.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        on: bool,
    },
    /// Hide an output's windows while a layer-shell namespace is up on it (angel-niri).
    ///
    /// While a surface of that namespace is mapped on an output, the output's windows are not
    /// drawn: a shell's Mission Control shows the desktop under its window cards.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Hide an output's windows while a layer namespace is up on it")
    )]
    SetHideWindowsLayer {
        /// The layer-shell namespace.
        #[cfg_attr(feature = "clap", arg(long))]
        namespace: String,
        /// Hide them (`true`, the default) or not.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        on: bool,
    },
    /// Show the desktop: the windows part to the side edges, or come back (angel-niri).
    ///
    /// As on macOS: the windows of the output's workspace move to the nearer side, a strip of each
    /// left in sight. Again, a click on a window, focusing one, a window opened or closed there or
    /// another workspace bring them back.
    ///
    /// For a key held to peek at the desktop, its release sends this with `release`: parted
    /// by a hold, the windows come back; by a quick tap, they stay parted.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Show the desktop (windows part to the sides)")
    )]
    ShowDesktop {
        /// Name of the output; the focused one if not given, or all outputs with `full`.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        output: Option<String>,
        /// The key that parted them is let go: back if it was held. Applies to the parting mode.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        release: bool,
        /// Hide the windows completely. With no output, toggle all active outputs together.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        full: bool,
    },
    /// Snap a floating window to a part of its output's working area, or back (angel-niri).
    ///
    /// As Windows' Snap Layouts: the window fills that part, raised and focused; without a zone
    /// it gets its own size and place back. Told in [`Event::WindowSnapped`].
    #[cfg_attr(
        feature = "clap",
        clap(about = "Snap a floating window to a part of the screen")
    )]
    SnapWindow {
        /// Id of the window; the focused one if not given.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        id: Option<u64>,
        /// Where; none: its own size and place again.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        zone: Option<SnapZone>,
    },
    /// Peek at a window: the others on its output melt into a sparse dither (angel-niri).
    ///
    /// As Aero Peek on Windows' taskbar: the window alone is seen where it stands, while it is on
    /// its output's workspace in front. Without an id, the others come back.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Peek at a window (the others melt away)")
    )]
    PeekWindow {
        /// Id of the window to peek at; none: stop peeking.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        id: Option<u64>,
    },
    /// Minimize a window: take it out of the layout until it is focused again.
    #[cfg_attr(feature = "clap", clap(about = "Minimize the focused window"))]
    MinimizeWindow {
        /// Id of the window to minimize.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,
        /// Minimize it right away.
        ///
        /// Otherwise, when something listens on the event stream, niri first sends
        /// [`Event::WindowMinimizeRequested`] with a snapshot of the window and minimizes it a
        /// moment later, unless the listener (a shell animating it into its dock) does it first
        /// with `now`.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        now: bool,
    },
    /// Toggle fullscreen on a window.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Toggle fullscreen on the focused window")
    )]
    FullscreenWindow {
        /// Id of the window to toggle fullscreen of.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,
    },
    /// Toggle windowed (fake) fullscreen on a window.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Toggle windowed (fake) fullscreen on the focused window")
    )]
    ToggleWindowedFullscreen {
        /// Id of the window to toggle windowed fullscreen of.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,
    },
    /// Make a window fullscreen.
    #[cfg_attr(feature = "clap", clap(about = "Make the focused window fullscreen"))]
    SetWindowFullscreen {
        /// Id of the window to make fullscreen.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,
    },
    /// Take a window out of fullscreen.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Take the focused window out of fullscreen")
    )]
    UnsetWindowFullscreen {
        /// Id of the window to take out of fullscreen.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,
    },
    /// Maximize a window to the screen edges.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Maximize the focused window to the screen edges")
    )]
    SetWindowMaximizedToEdges {
        /// Id of the window to maximize to edges.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,
    },
    /// Unmaximize a window from the screen edges.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Unmaximize the focused window from the screen edges")
    )]
    UnsetWindowMaximizedToEdges {
        /// Id of the window to unmaximize from edges.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,
    },
    /// Enable windowed (fake) fullscreen on a window.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Enable windowed (fake) fullscreen on the focused window")
    )]
    SetWindowedFullscreen {
        /// Id of the window to enable windowed fullscreen on.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,
    },
    /// Disable windowed (fake) fullscreen on a window.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Disable windowed (fake) fullscreen on the focused window")
    )]
    UnsetWindowedFullscreen {
        /// Id of the window to disable windowed fullscreen on.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,
    },
    /// Focus a window by id.
    FocusWindow {
        /// Id of the window to focus.
        #[cfg_attr(feature = "clap", arg(long))]
        id: u64,
    },
    /// Focus a window in the focused column by index.
    FocusWindowInColumn {
        /// Index of the window in the column.
        ///
        /// The index starts from 1 for the topmost window.
        #[cfg_attr(feature = "clap", arg())]
        index: u8,
    },
    /// Focus the previously focused window.
    FocusWindowPrevious {
        /// Which windows to consider. Defaults to all windows.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        scope: Option<RecentWindowsScope>,
        /// Additional filter for the considered windows.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        filter: Option<RecentWindowsFilter>,
    },
    /// Focus the column to the left.
    FocusColumnLeft {},
    /// Focus the column to the right.
    FocusColumnRight {},
    /// Focus the first column.
    FocusColumnFirst {},
    /// Focus the last column.
    FocusColumnLast {},
    /// Focus the next column to the right, looping if at end.
    FocusColumnRightOrFirst {},
    /// Focus the next column to the left, looping if at start.
    FocusColumnLeftOrLast {},
    /// Focus a column by index.
    FocusColumn {
        /// Index of the column to focus.
        ///
        /// The index starts from 1 for the first column.
        #[cfg_attr(feature = "clap", arg())]
        index: usize,
    },
    /// Focus the window or the monitor above.
    FocusWindowOrMonitorUp {},
    /// Focus the window or the monitor below.
    FocusWindowOrMonitorDown {},
    /// Focus the column or the monitor to the left.
    FocusColumnOrMonitorLeft {},
    /// Focus the column or the monitor to the right.
    FocusColumnOrMonitorRight {},
    /// Focus the window below.
    FocusWindowDown {},
    /// Focus the window above.
    FocusWindowUp {},
    /// Focus the window below or the column to the left.
    FocusWindowDownOrColumnLeft {},
    /// Focus the window below or the column to the right.
    FocusWindowDownOrColumnRight {},
    /// Focus the window above or the column to the left.
    FocusWindowUpOrColumnLeft {},
    /// Focus the window above or the column to the right.
    FocusWindowUpOrColumnRight {},
    /// Focus the window or the workspace below.
    FocusWindowOrWorkspaceDown {},
    /// Focus the window or the workspace above.
    FocusWindowOrWorkspaceUp {},
    /// Focus the topmost window.
    FocusWindowTop {},
    /// Focus the bottommost window.
    FocusWindowBottom {},
    /// Focus the window below or the topmost window.
    FocusWindowDownOrTop {},
    /// Focus the window above or the bottommost window.
    FocusWindowUpOrBottom {},
    /// Move the focused column to the left.
    MoveColumnLeft {
        /// Whether the focus should follow the moved column.
        ///
        /// If `true` (the default), the focus will follow the column to the left.
        /// If `false`, the focus will remain on the original column index.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        focus: bool,
    },
    /// Move the focused column to the right.
    MoveColumnRight {
        /// Whether the focus should follow the moved column.
        ///
        /// If `true` (the default), the focus will follow the column to the right.
        /// If `false`, the focus will remain on the original column index.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        focus: bool,
    },
    /// Move the focused column to the start of the workspace.
    MoveColumnToFirst {
        /// Whether the focus should follow the moved column.
        ///
        /// If `true` (the default), the focus will follow the column to the beginning of the
        /// workspace.
        /// If `false`, the focus will remain on the original column index.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        focus: bool,
    },
    /// Move the focused column to the end of the workspace.
    MoveColumnToLast {
        /// Whether the focus should follow the moved column.
        ///
        /// If `true` (the default), the focus will follow the column to the end of the workspace.
        /// If `false`, the focus will remain on the original column index.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        focus: bool,
    },
    /// Move the focused column to the left or to the monitor to the left.
    MoveColumnLeftOrToMonitorLeft {},
    /// Move the focused column to the right or to the monitor to the right.
    MoveColumnRightOrToMonitorRight {},
    /// Move the focused column to a specific index on its workspace.
    MoveColumnToIndex {
        /// New index for the column.
        ///
        /// The index starts from 1 for the first column.
        #[cfg_attr(feature = "clap", arg())]
        index: usize,
        /// Whether the focus should follow the moved column.
        ///
        /// If `true` (the default), the focus will follow the column to its new index.
        /// If `false`, the focus will remain on the original column index.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        focus: bool,
    },
    /// Move the focused window down in a column.
    MoveWindowDown {
        /// Whether the focus should follow the moved window.
        ///
        /// If `true` (the default), the focus will follow the window down.
        /// If `false`, the focus will remain on the original tile index.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        focus: bool,
    },
    /// Move the focused window up in a column.
    MoveWindowUp {
        /// Whether the focus should follow the moved window.
        ///
        /// If `true` (the default), the focus will follow the window up.
        /// If `false`, the focus will remain on the original tile index.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        focus: bool,
    },
    /// Move the focused window down in a column or to the workspace below.
    MoveWindowDownOrToWorkspaceDown {},
    /// Move the focused window up in a column or to the workspace above.
    MoveWindowUpOrToWorkspaceUp {},
    /// Consume or expel a window left.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Consume or expel the focused window left")
    )]
    ConsumeOrExpelWindowLeft {
        /// Id of the window to consume or expel.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,
    },
    /// Consume or expel a window right.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Consume or expel the focused window right")
    )]
    ConsumeOrExpelWindowRight {
        /// Id of the window to consume or expel.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,
    },
    /// Consume the window to the right into the focused column.
    ConsumeWindowIntoColumn {},
    /// Expel the bottom window from the focused column.
    ExpelWindowFromColumn {},
    /// Swap focused window with one to the right.
    SwapWindowRight {
        /// Whether the focus should follow the currently focused window.
        ///
        /// If `true` (the default), the focus will follow the window to the right.
        /// If `false`, the focus will switch to the window coming from the right.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        focus: bool,
    },
    /// Swap focused window with one to the left.
    SwapWindowLeft {
        /// Whether the focus should follow the currently focused window.
        ///
        /// If `true` (the default), the focus will follow the window to the left.
        /// If `false`, the focus will switch to the window coming from the left.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        focus: bool,
    },
    /// Toggle the focused column between normal and tabbed display.
    ToggleColumnTabbedDisplay {},
    /// Set the display mode of the focused column.
    SetColumnDisplay {
        /// Display mode to set.
        #[cfg_attr(feature = "clap", arg())]
        display: ColumnDisplay,
    },
    /// Center the focused column on the screen.
    CenterColumn {},
    /// Center a window on the screen.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Center the focused window on the screen")
    )]
    CenterWindow {
        /// Id of the window to center.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,
    },
    /// Center all fully visible columns on the screen.
    CenterVisibleColumns {},
    /// Focus the workspace below.
    FocusWorkspaceDown {},
    /// Focus the workspace above.
    FocusWorkspaceUp {},
    /// Focus a workspace by reference (index or name).
    FocusWorkspace {
        /// Reference (index or name) of the workspace to focus.
        #[cfg_attr(feature = "clap", arg())]
        reference: WorkspaceReferenceArg,
    },
    /// Focus the previous workspace.
    FocusWorkspacePrevious {},
    /// Move the focused window to the workspace below.
    MoveWindowToWorkspaceDown {
        /// Whether the focus should follow the target workspace.
        ///
        /// If `true` (the default), the focus will follow the window to the new workspace. If
        /// `false`, the focus will remain on the original workspace.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        focus: bool,
    },
    /// Move the focused window to the workspace above.
    MoveWindowToWorkspaceUp {
        /// Whether the focus should follow the target workspace.
        ///
        /// If `true` (the default), the focus will follow the window to the new workspace. If
        /// `false`, the focus will remain on the original workspace.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        focus: bool,
    },
    /// Move a window to a workspace.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Move the focused window to a workspace by reference (index or name)")
    )]
    MoveWindowToWorkspace {
        /// Id of the window to move.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        window_id: Option<u64>,

        /// Reference (index or name) of the workspace to move the window to.
        #[cfg_attr(feature = "clap", arg())]
        reference: WorkspaceReferenceArg,

        /// Whether the focus should follow the moved window.
        ///
        /// If `true` (the default) and the window to move is focused, the focus will follow the
        /// window to the new workspace. If `false`, the focus will remain on the original
        /// workspace.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        focus: bool,
    },
    /// Move the focused window to a new workspace below a workspace.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Move the focused window to a new workspace below the focused workspace")
    )]
    MoveWindowToNewWorkspaceBelow {
        /// Reference (index or name) of the workspace below which to put the new window.
        ///
        /// If `None`, uses the focused workspace.
        #[cfg_attr(feature = "clap", arg())]
        reference: Option<WorkspaceReferenceArg>,

        /// Whether the focus should follow the moved window.
        ///
        /// If `true` (the default), the focus will follow the window to the new workspace. If
        /// `false`, the focus will remain on the original workspace.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        focus: bool,
    },
    /// Move the focused window to a new workspace above a workspace.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Move the focused window to a new workspace above the focused workspace")
    )]
    MoveWindowToNewWorkspaceAbove {
        /// Reference (index or name) of the workspace above which to put the new window.
        ///
        /// If `None`, uses the focused workspace.
        #[cfg_attr(feature = "clap", arg())]
        reference: Option<WorkspaceReferenceArg>,

        /// Whether the focus should follow the moved window.
        ///
        /// If `true` (the default), the focus will follow the window to the new workspace. If
        /// `false`, the focus will remain on the original workspace.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        focus: bool,
    },
    /// Move the focused column to a new workspace below a workspace.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Move the focused column to a new workspace below the focused workspace")
    )]
    MoveColumnToNewWorkspaceBelow {
        /// Reference (index or name) of the workspace below which to put the new column.
        ///
        /// If `None`, uses the focused workspace.
        #[cfg_attr(feature = "clap", arg())]
        reference: Option<WorkspaceReferenceArg>,

        /// Whether the focus should follow the moved column.
        ///
        /// If `true` (the default), the focus will follow the column to the new workspace. If
        /// `false`, the focus will remain on the original workspace.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        focus: bool,
    },
    /// Move the focused column to a new workspace above a workspace.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Move the focused column to a new workspace above the focused workspace")
    )]
    MoveColumnToNewWorkspaceAbove {
        /// Reference (index or name) of the workspace above which to put the new column.
        ///
        /// If `None`, uses the focused workspace.
        #[cfg_attr(feature = "clap", arg())]
        reference: Option<WorkspaceReferenceArg>,

        /// Whether the focus should follow the moved column.
        ///
        /// If `true` (the default), the focus will follow the column to the new workspace. If
        /// `false`, the focus will remain on the original workspace.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        focus: bool,
    },
    /// Move the focused column to the workspace below.
    MoveColumnToWorkspaceDown {
        /// Whether the focus should follow the target workspace.
        ///
        /// If `true` (the default), the focus will follow the column to the new workspace. If
        /// `false`, the focus will remain on the original workspace.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        focus: bool,
    },
    /// Move the focused column to the workspace above.
    MoveColumnToWorkspaceUp {
        /// Whether the focus should follow the target workspace.
        ///
        /// If `true` (the default), the focus will follow the column to the new workspace. If
        /// `false`, the focus will remain on the original workspace.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        focus: bool,
    },
    /// Move the focused column to a workspace by reference (index or name).
    MoveColumnToWorkspace {
        /// Reference (index or name) of the workspace to move the column to.
        #[cfg_attr(feature = "clap", arg())]
        reference: WorkspaceReferenceArg,

        /// Whether the focus should follow the target workspace.
        ///
        /// If `true` (the default), the focus will follow the column to the new workspace. If
        /// `false`, the focus will remain on the original workspace.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "clap", arg(long, action = clap::ArgAction::Set, default_value_t = true))]
        focus: bool,
    },
    /// Move the focused workspace down.
    MoveWorkspaceDown {},
    /// Move the focused workspace up.
    MoveWorkspaceUp {},
    /// Move a workspace to a specific index on its monitor.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Move the focused workspace to a specific index on its monitor")
    )]
    MoveWorkspaceToIndex {
        /// New index for the workspace.
        #[cfg_attr(feature = "clap", arg())]
        index: usize,

        /// Reference (index or name) of the workspace to move.
        ///
        /// If `None`, uses the focused workspace.
        #[cfg_attr(feature = "clap", arg(long))]
        reference: Option<WorkspaceReferenceArg>,
    },
    /// Set the name of a workspace.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Set the name of the focused workspace")
    )]
    SetWorkspaceName {
        /// New name for the workspace.
        #[cfg_attr(feature = "clap", arg())]
        name: String,

        /// Reference (index or name) of the workspace to name.
        ///
        /// If `None`, uses the focused workspace.
        #[cfg_attr(feature = "clap", arg(long))]
        workspace: Option<WorkspaceReferenceArg>,
    },
    /// Unset the name of a workspace.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Unset the name of the focused workspace")
    )]
    UnsetWorkspaceName {
        /// Reference (index or name) of the workspace to unname.
        ///
        /// If `None`, uses the focused workspace.
        #[cfg_attr(feature = "clap", arg())]
        reference: Option<WorkspaceReferenceArg>,
    },
    /// Focus the monitor to the left.
    FocusMonitorLeft {},
    /// Focus the monitor to the right.
    FocusMonitorRight {},
    /// Focus the monitor below.
    FocusMonitorDown {},
    /// Focus the monitor above.
    FocusMonitorUp {},
    /// Focus the previous monitor.
    FocusMonitorPrevious {},
    /// Focus the next monitor.
    FocusMonitorNext {},
    /// Focus a monitor by name.
    FocusMonitor {
        /// Name of the output to focus.
        #[cfg_attr(feature = "clap", arg())]
        output: String,
    },
    /// Move the focused window to the monitor to the left.
    MoveWindowToMonitorLeft {},
    /// Move the focused window to the monitor to the right.
    MoveWindowToMonitorRight {},
    /// Move the focused window to the monitor below.
    MoveWindowToMonitorDown {},
    /// Move the focused window to the monitor above.
    MoveWindowToMonitorUp {},
    /// Move the focused window to the previous monitor.
    MoveWindowToMonitorPrevious {},
    /// Move the focused window to the next monitor.
    MoveWindowToMonitorNext {},
    /// Move a window to a specific monitor.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Move the focused window to a specific monitor")
    )]
    MoveWindowToMonitor {
        /// Id of the window to move.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,

        /// The target output name.
        #[cfg_attr(feature = "clap", arg())]
        output: String,
    },
    /// Move the focused column to the monitor to the left.
    MoveColumnToMonitorLeft {},
    /// Move the focused column to the monitor to the right.
    MoveColumnToMonitorRight {},
    /// Move the focused column to the monitor below.
    MoveColumnToMonitorDown {},
    /// Move the focused column to the monitor above.
    MoveColumnToMonitorUp {},
    /// Move the focused column to the previous monitor.
    MoveColumnToMonitorPrevious {},
    /// Move the focused column to the next monitor.
    MoveColumnToMonitorNext {},
    /// Move the focused column to a specific monitor.
    MoveColumnToMonitor {
        /// The target output name.
        #[cfg_attr(feature = "clap", arg())]
        output: String,
    },
    /// Change the width of a window.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Change the width of the focused window")
    )]
    SetWindowWidth {
        /// Id of the window whose width to set.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,

        /// How to change the width.
        #[cfg_attr(feature = "clap", arg(allow_hyphen_values = true))]
        change: SizeChange,
    },
    /// Change the height of a window.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Change the height of the focused window")
    )]
    SetWindowHeight {
        /// Id of the window whose height to set.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,

        /// How to change the height.
        #[cfg_attr(feature = "clap", arg(allow_hyphen_values = true))]
        change: SizeChange,
    },
    /// Reset the height of a window back to automatic.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Reset the height of the focused window back to automatic")
    )]
    ResetWindowHeight {
        /// Id of the window whose height to reset.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,
    },
    /// Switch between preset column widths.
    SwitchPresetColumnWidth {},
    /// Switch between preset column widths backwards.
    SwitchPresetColumnWidthBack {},
    /// Switch between preset window widths.
    SwitchPresetWindowWidth {
        /// Id of the window whose width to switch.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,
    },
    /// Switch between preset window widths backwards.
    SwitchPresetWindowWidthBack {
        /// Id of the window whose width to switch.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,
    },
    /// Switch between preset window heights.
    SwitchPresetWindowHeight {
        /// Id of the window whose height to switch.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,
    },
    /// Switch between preset window heights backwards.
    SwitchPresetWindowHeightBack {
        /// Id of the window whose height to switch.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,
    },
    /// Toggle the maximized state of the focused column.
    MaximizeColumn {},
    /// Toggle the maximized-to-edges state of the focused window.
    MaximizeWindowToEdges {
        /// Id of the window to maximize.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,
    },
    /// Change the width of the focused column.
    SetColumnWidth {
        /// How to change the width.
        #[cfg_attr(feature = "clap", arg(allow_hyphen_values = true))]
        change: SizeChange,
    },
    /// Expand the focused column to space not taken up by other fully visible columns.
    ExpandColumnToAvailableWidth {},
    /// Switch between keyboard layouts.
    SwitchLayout {
        /// Layout to switch to.
        #[cfg_attr(feature = "clap", arg())]
        layout: LayoutSwitchTarget,
    },
    /// Show the hotkey overlay.
    ShowHotkeyOverlay {},
    /// Move the focused workspace to the monitor to the left.
    MoveWorkspaceToMonitorLeft {},
    /// Move the focused workspace to the monitor to the right.
    MoveWorkspaceToMonitorRight {},
    /// Move the focused workspace to the monitor below.
    MoveWorkspaceToMonitorDown {},
    /// Move the focused workspace to the monitor above.
    MoveWorkspaceToMonitorUp {},
    /// Move the focused workspace to the previous monitor.
    MoveWorkspaceToMonitorPrevious {},
    /// Move the focused workspace to the next monitor.
    MoveWorkspaceToMonitorNext {},
    /// Move a workspace to a specific monitor.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Move the focused workspace to a specific monitor")
    )]
    MoveWorkspaceToMonitor {
        /// The target output name.
        #[cfg_attr(feature = "clap", arg())]
        output: String,

        // Reference (index or name) of the workspace to move.
        ///
        /// If `None`, uses the focused workspace.
        #[cfg_attr(feature = "clap", arg(long))]
        reference: Option<WorkspaceReferenceArg>,
    },
    /// Toggle a debug tint on windows.
    ToggleDebugTint {},
    /// Toggle visualization of render element opaque regions.
    DebugToggleOpaqueRegions {},
    /// Toggle visualization of output damage.
    DebugToggleDamage {},
    /// Toggle the touchpad on/off at runtime.
    ToggleTouchpad {},
    /// Move the focused window between the floating and the tiling layout.
    ToggleWindowFloating {
        /// Id of the window to move.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,
    },
    /// Move the focused window to the floating layout.
    MoveWindowToFloating {
        /// Id of the window to move.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,
    },
    /// Move the focused window to the tiling layout.
    MoveWindowToTiling {
        /// Id of the window to move.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,
    },
    /// Switches focus to the floating layout.
    FocusFloating {},
    /// Switches focus to the tiling layout.
    FocusTiling {},
    /// Toggles the focus between the floating and the tiling layout.
    SwitchFocusBetweenFloatingAndTiling {},
    /// Move a floating window on screen.
    #[cfg_attr(feature = "clap", clap(about = "Move the floating window on screen"))]
    MoveFloatingWindow {
        /// Id of the window to move.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,

        /// How to change the X position.
        #[serde(default = "default_position_change")]
        #[cfg_attr(
            feature = "clap",
            arg(short, long, default_value = "+0", allow_hyphen_values = true)
        )]
        x: PositionChange,

        /// How to change the Y position.
        #[serde(default = "default_position_change")]
        #[cfg_attr(
            feature = "clap",
            arg(short, long, default_value = "+0", allow_hyphen_values = true)
        )]
        y: PositionChange,
    },
    /// Toggle the opacity of a window.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Toggle the opacity of the focused window")
    )]
    ToggleWindowRuleOpacity {
        /// Id of the window.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,
    },
    /// Set the dynamic cast target to a window.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Set the dynamic cast target to the focused window")
    )]
    SetDynamicCastWindow {
        /// Id of the window to target.
        ///
        /// If `None`, uses the focused window.
        #[cfg_attr(feature = "clap", arg(long))]
        id: Option<u64>,
    },
    /// Set the dynamic cast target to a monitor.
    #[cfg_attr(
        feature = "clap",
        clap(about = "Set the dynamic cast target to the focused monitor")
    )]
    SetDynamicCastMonitor {
        /// Name of the output to target.
        ///
        /// If `None`, uses the focused output.
        #[cfg_attr(feature = "clap", arg())]
        output: Option<String>,
    },
    /// Clear the dynamic cast target, making it show nothing.
    ClearDynamicCastTarget {},
    /// Stop a PipeWire screencast.
    ///
    /// wlr-screencopy screencasts cannot currently be stopped via IPC.
    StopCast {
        /// Session ID of the screencast to stop.
        ///
        /// If the session has multiple screencast streams, this will stop all of them.
        #[cfg_attr(feature = "clap", arg(long))]
        session_id: u64,
    },
    /// Toggle (open/close) the Overview.
    ToggleOverview {},
    /// Open the Overview.
    OpenOverview {},
    /// Close the Overview.
    CloseOverview {},
    /// Mobile navigation: Home (angelOS).
    ///
    /// Closes Overview if open, emits `Event::MobileNav { action: "home" }`, and minimizes the
    /// focused window / switches to a clean desktop view.
    MobileHome {},
    /// Mobile navigation: Back (angelOS).
    ///
    /// Emits `Event::MobileNav { action: "back" }` when event stream listeners are connected, or
    /// falls back to `MobileBackWindow`.
    MobileBack {},
    /// Mobile navigation: Back inside the focused window (angelOS).
    ///
    /// Closes Overview or compositor dialogs if open, otherwise sends `Escape` to the focused
    /// surface.
    MobileBackWindow {},
    /// Mobile navigation: Overview toggle (angelOS).
    ///
    /// Toggles Overview and emits `Event::MobileNav { action: "overview" }`.
    MobileOverview {},
    /// Send a key event by XKB keysym name, character, or `"uXXXX"` codepoint (angelOS).
    SendKey {
        /// Keysym name (e.g. `"a"`, `"A"`, `"Return"`, `"Cyrillic_a"`), single character, or
        /// `"uXXXX"`.
        #[cfg_attr(feature = "clap", arg())]
        keysym: String,
        /// Explicit key state (`true` = press, `false` = release). If omitted, taps press+release.
        #[cfg_attr(feature = "clap", arg(long))]
        #[serde(default)]
        pressed: Option<bool>,
    },
    /// Type UTF-8 text (ASCII, Cyrillic, Unicode) into the focused surface (angelOS).
    TypeText {
        /// Text string to type.
        #[cfg_attr(feature = "clap", arg())]
        text: String,
    },
    /// Inject a synthetic touch event for multitouch and mobile gesture testing (angelOS).
    InjectTouch {
        /// Touch phase: `"down"`, `"motion"`, `"up"`, `"cancel"`, or `"frame"`.
        #[cfg_attr(feature = "clap", arg())]
        action: String,
        /// Touch slot ID (finger index).
        #[cfg_attr(feature = "clap", arg(default_value_t = 0))]
        #[serde(default)]
        slot: u32,
        /// X position in logical output coordinates.
        #[cfg_attr(feature = "clap", arg(default_value_t = 0.0, allow_hyphen_values = true))]
        #[serde(default)]
        x: f64,
        /// Y position in logical output coordinates.
        #[cfg_attr(feature = "clap", arg(default_value_t = 0.0, allow_hyphen_values = true))]
        #[serde(default)]
        y: f64,
    },
    /// Toggle urgent status of a window.
    ToggleWindowUrgent {
        /// Id of the window to toggle urgent.
        #[cfg_attr(feature = "clap", arg(long))]
        id: u64,
    },
    /// Set urgent status of a window.
    SetWindowUrgent {
        /// Id of the window to set urgent.
        #[cfg_attr(feature = "clap", arg(long))]
        id: u64,
    },
    /// Unset urgent status of a window.
    UnsetWindowUrgent {
        /// Id of the window to unset urgent.
        #[cfg_attr(feature = "clap", arg(long))]
        id: u64,
    },
    /// Reload the config file.
    ///
    /// Can be useful for scripts changing the config file, to avoid waiting the small duration for
    /// niri's config file watcher to notice the changes.
    LoadConfigFile {
        /// Path of a new config file to load.
        ///
        /// If unset, reloads the current config file.
        #[cfg_attr(feature = "clap", arg(long))]
        path: Option<String>,
    },
    /// Force-send frame callbacks to all windows.
    ///
    /// Can be useful to get currently-invisible windows to redraw,
    /// e.g. after changing between light and dark style.
    ForceSendFrameCallbacks {},
}

/// Change in window or column size.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum SizeChange {
    /// Set the size in logical pixels.
    SetFixed(i32),
    /// Set the size as a proportion of the working area.
    SetProportion(f64),
    /// Add or subtract to the current size in logical pixels.
    AdjustFixed(i32),
    /// Add or subtract to the current size as a proportion of the working area.
    AdjustProportion(f64),
}

/// Change in floating window position.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum PositionChange {
    /// Set the position in logical pixels.
    SetFixed(f64),
    /// Set the position as a proportion of the working area.
    SetProportion(f64),
    /// Add or subtract to the current position in logical pixels.
    AdjustFixed(f64),
    /// Add or subtract to the current position as a proportion of the working area.
    AdjustProportion(f64),
}

/// Workspace reference (id, index or name) to operate on.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum WorkspaceReferenceArg {
    /// Id of the workspace.
    Id(u64),
    /// Index of the workspace.
    Index(u8),
    /// Name of the workspace.
    Name(String),
}

/// Layout to switch to.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum LayoutSwitchTarget {
    /// The next configured layout.
    Next,
    /// The previous configured layout.
    Prev,
    /// The specific layout by index.
    Index(u8),
}

/// How windows display in a column.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum ColumnDisplay {
    /// Windows are tiled vertically across the working area height.
    Normal,
    /// Windows are in tabs.
    Tabbed,
}

/// Output actions that niri can perform.
// Variants in this enum should match the spelling of the ones in niri-config. Most thigs from
// niri-config should be present here.
#[derive(Serialize, Deserialize, Debug, Clone)]
#[cfg_attr(feature = "clap", derive(clap::Parser))]
#[cfg_attr(feature = "clap", command(subcommand_value_name = "ACTION"))]
#[cfg_attr(feature = "clap", command(subcommand_help_heading = "Actions"))]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum OutputAction {
    /// Turn off the output.
    Off,
    /// Turn on the output.
    On,
    /// Set the output mode.
    Mode {
        /// Mode to set, or "auto" for automatic selection.
        ///
        /// Run `niri msg outputs` to see the available modes.
        #[cfg_attr(feature = "clap", arg())]
        mode: ModeToSet,
    },
    /// Set a custom output mode.
    CustomMode {
        /// Custom mode to set.
        #[cfg_attr(feature = "clap", arg())]
        mode: ConfiguredMode,
    },
    /// Set a custom VESA CVT modeline.
    #[cfg_attr(feature = "clap", arg())]
    Modeline {
        /// The rate at which pixels are drawn in MHz.
        #[cfg_attr(feature = "clap", arg())]
        clock: f64,
        /// Horizontal active pixels.
        #[cfg_attr(feature = "clap", arg())]
        hdisplay: u16,
        /// Horizontal sync pulse start position in pixels.
        #[cfg_attr(feature = "clap", arg())]
        hsync_start: u16,
        /// Horizontal sync pulse end position in pixels.
        #[cfg_attr(feature = "clap", arg())]
        hsync_end: u16,
        /// Total horizontal number of pixels before resetting the horizontal drawing position to
        /// zero.
        #[cfg_attr(feature = "clap", arg())]
        htotal: u16,

        /// Vertical active pixels.
        #[cfg_attr(feature = "clap", arg())]
        vdisplay: u16,
        /// Vertical sync pulse start position in pixels.
        #[cfg_attr(feature = "clap", arg())]
        vsync_start: u16,
        /// Vertical sync pulse end position in pixels.
        #[cfg_attr(feature = "clap", arg())]
        vsync_end: u16,
        /// Total vertical number of pixels before resetting the vertical drawing position to zero.
        #[cfg_attr(feature = "clap", arg())]
        vtotal: u16,
        /// Horizontal sync polarity: "+hsync" or "-hsync".
        #[cfg_attr(feature = "clap", arg(allow_hyphen_values = true))]
        hsync_polarity: HSyncPolarity,
        /// Vertical sync polarity: "+vsync" or "-vsync".
        #[cfg_attr(feature = "clap", arg(allow_hyphen_values = true))]
        vsync_polarity: VSyncPolarity,
    },
    /// Set the output scale.
    Scale {
        /// Scale factor to set, or "auto" for automatic selection.
        #[cfg_attr(feature = "clap", arg())]
        scale: ScaleToSet,
    },
    /// Set the output transform.
    Transform {
        /// Transform to set, counter-clockwise.
        #[cfg_attr(feature = "clap", arg())]
        transform: Transform,
    },
    /// Set the output position.
    Position {
        /// Position to set, or "auto" for automatic selection.
        #[cfg_attr(feature = "clap", command(subcommand))]
        position: PositionToSet,
    },
    /// Set the variable refresh rate mode.
    Vrr {
        /// Variable refresh rate mode to set.
        #[cfg_attr(feature = "clap", command(flatten))]
        vrr: VrrToSet,
    },
    /// Set the maximum bits per channel (bit depth).
    MaxBpc {
        /// Maximum bits per channel to set.
        #[cfg_attr(feature = "clap", arg())]
        max_bpc: MaxBpc,
    },
}

/// Output mode to set.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum ModeToSet {
    /// Niri will pick the mode automatically.
    Automatic,
    /// Specific mode.
    Specific(ConfiguredMode),
}

/// Output mode as set in the config file.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ConfiguredMode {
    /// Width in physical pixels.
    pub width: u16,
    /// Height in physical pixels.
    pub height: u16,
    /// Refresh rate.
    pub refresh: Option<f64>,
}

/// Modeline horizontal syncing polarity.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum HSyncPolarity {
    /// Positive polarity.
    PHSync,
    /// Negative polarity.
    NHSync,
}

/// Modeline vertical syncing polarity.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum VSyncPolarity {
    /// Positive polarity.
    PVSync,
    /// Negative polarity.
    NVSync,
}

/// Output scale to set.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum ScaleToSet {
    /// Niri will pick the scale automatically.
    Automatic,
    /// Specific scale.
    Specific(f64),
}

/// Output position to set.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "clap", derive(clap::Subcommand))]
#[cfg_attr(feature = "clap", command(subcommand_value_name = "POSITION"))]
#[cfg_attr(feature = "clap", command(subcommand_help_heading = "Position Values"))]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum PositionToSet {
    /// Position the output automatically.
    #[cfg_attr(feature = "clap", command(name = "auto"))]
    Automatic,
    /// Set a specific position.
    #[cfg_attr(feature = "clap", command(name = "set"))]
    Specific(ConfiguredPosition),
}

/// Output position as set in the config file.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "clap", derive(clap::Args))]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ConfiguredPosition {
    /// Logical X position.
    pub x: i32,
    /// Logical Y position.
    pub y: i32,
}

/// Output VRR to set.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "clap", derive(clap::Args))]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct VrrToSet {
    /// Whether to enable variable refresh rate.
    #[cfg_attr(
        feature = "clap",
        arg(
            value_name = "ON|OFF",
            action = clap::ArgAction::Set,
            value_parser = clap::builder::BoolishValueParser::new(),
            hide_possible_values = true,
        ),
    )]
    pub vrr: bool,
    /// Only enable when the output shows a window matching the variable-refresh-rate window rule.
    #[serde(default)]
    #[cfg_attr(feature = "clap", arg(long))]
    pub on_demand: bool,
}

/// Connected output.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct Output {
    /// Name of the output.
    pub name: String,
    /// Textual description of the manufacturer.
    pub make: String,
    /// Textual description of the model.
    pub model: String,
    /// Serial of the output, if known.
    pub serial: Option<String>,
    /// Physical width and height of the output in millimeters, if known.
    pub physical_size: Option<(u32, u32)>,
    /// Available modes for the output.
    pub modes: Vec<Mode>,
    /// Index of the current mode in [`Self::modes`].
    ///
    /// `None` if the output is disabled.
    pub current_mode: Option<usize>,
    /// Whether the current_mode is a custom mode.
    pub is_custom_mode: bool,
    /// Whether the output supports variable refresh rate.
    pub vrr_supported: bool,
    /// Whether variable refresh rate is enabled on the output.
    pub vrr_enabled: bool,
    /// Logical output information.
    ///
    /// `None` if the output is not mapped to any logical output (for example, if it is disabled).
    pub logical: Option<LogicalOutput>,
    /// Maximum bits per channel (bit depth), if known.
    pub max_bpc: Option<u8>,
}

/// Output mode.
#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct Mode {
    /// Width in physical pixels.
    pub width: u16,
    /// Height in physical pixels.
    pub height: u16,
    /// Refresh rate in millihertz.
    pub refresh_rate: u32,
    /// Whether this mode is preferred by the monitor.
    pub is_preferred: bool,
}

/// Logical output in the compositor's coordinate space.
#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct LogicalOutput {
    /// Logical X position.
    pub x: i32,
    /// Logical Y position.
    pub y: i32,
    /// Width in logical pixels.
    pub width: u32,
    /// Height in logical pixels.
    pub height: u32,
    /// Scale factor.
    pub scale: f64,
    /// Transform.
    pub transform: Transform,
}

/// The direction of a stacking shortcut (angel-niri).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum StackingDirection {
    /// Left arrow.
    Left,
    /// Right arrow.
    Right,
    /// Up arrow.
    Up,
    /// Down arrow.
    Down,
}

/// A part of an output's working area a floating window can fill while stacking (angel-niri).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum SnapZone {
    /// The whole working area.
    Maximized,
    /// The left half.
    Left,
    /// The right half.
    Right,
    /// The top left quarter.
    TopLeft,
    /// The top right quarter.
    TopRight,
    /// The bottom left quarter.
    BottomLeft,
    /// The bottom right quarter.
    BottomRight,
    /// The top half.
    Top,
    /// The bottom half.
    Bottom,
    /// The left third.
    LeftThird,
    /// The middle third.
    MiddleThird,
    /// The right third.
    RightThird,
    /// The left two thirds.
    LeftTwoThirds,
    /// The right two thirds.
    RightTwoThirds,
}

/// Which windows to consider when picking a recently focused window.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum RecentWindowsScope {
    /// All windows.
    All,
    /// Windows on the active output.
    Output,
    /// Windows on the active workspace.
    Workspace,
}

/// Additional filter for the windows considered when picking a recently focused window.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum RecentWindowsFilter {
    /// All windows.
    All,
    /// Windows with the same app id as the focused window.
    AppId,
}

/// Output transform, which goes counter-clockwise.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum Transform {
    /// Untransformed.
    Normal,
    /// Rotated by 90°.
    #[serde(rename = "90")]
    _90,
    /// Rotated by 180°.
    #[serde(rename = "180")]
    _180,
    /// Rotated by 270°.
    #[serde(rename = "270")]
    _270,
    /// Flipped horizontally.
    Flipped,
    /// Rotated by 90° and flipped horizontally.
    #[cfg_attr(feature = "clap", value(name("flipped-90")))]
    Flipped90,
    /// Flipped vertically.
    #[cfg_attr(feature = "clap", value(name("flipped-180")))]
    Flipped180,
    /// Rotated by 270° and flipped horizontally.
    #[cfg_attr(feature = "clap", value(name("flipped-270")))]
    Flipped270,
}

/// Output maximum bits per channel.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum MaxBpc {
    /// 6-bit.
    #[serde(rename = "6")]
    _6 = 6,
    /// 8-bit.
    #[default]
    #[serde(rename = "8")]
    _8 = 8,
    /// 10-bit.
    #[serde(rename = "10")]
    _10 = 10,
    /// 12-bit.
    #[serde(rename = "12")]
    _12 = 12,
    /// 14-bit.
    #[serde(rename = "14")]
    _14 = 14,
    /// 16-bit.
    #[serde(rename = "16")]
    _16 = 16,
}

/// Toplevel window.
#[derive(Serialize, Deserialize, Debug, Clone)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct Window {
    /// Unique id of this window.
    ///
    /// This id remains constant while this window is open.
    ///
    /// Do not assume that window ids will always increase without wrapping, or start at 1. That is
    /// an implementation detail subject to change. For example, ids may change to be randomly
    /// generated for each new window.
    pub id: u64,
    /// Title, if set.
    pub title: Option<String>,
    /// Application ID, if set.
    pub app_id: Option<String>,
    /// Process ID that created the Wayland connection for this window, if known.
    ///
    /// Currently, windows created by xdg-desktop-portal-gnome will have a `None` PID, but this may
    /// change in the future.
    pub pid: Option<i32>,
    /// Id of the workspace this window is on, if any.
    pub workspace_id: Option<u64>,
    /// Whether this window is currently focused.
    ///
    /// There can be either one focused window or zero (e.g. when a layer-shell surface has focus).
    pub is_focused: bool,
    /// Whether this window is currently floating.
    ///
    /// If the window isn't floating then it is in the tiling layout.
    pub is_floating: bool,
    /// Whether this window requests your attention.
    pub is_urgent: bool,
    /// Whether this window is minimized (angel-niri).
    ///
    /// A minimized window is out of the layout: it has no workspace. Focusing it brings it back.
    #[serde(default)]
    pub is_minimized: bool,
    /// Whether niri hides this window's contents from screencasts.
    #[serde(default)]
    pub block_out_from_screencast: bool,
    /// Whether this window is rolled up into its title bar (angel-niri, stacking).
    #[serde(default)]
    pub is_shaded: bool,
    /// Whether this window stays above the others (angel-niri, stacking).
    #[serde(default)]
    pub is_on_top: bool,
    /// Whether this window is on every workspace of its monitor (angel-niri, stacking).
    #[serde(default)]
    pub is_sticky: bool,
    /// Whether niri draws this window's title bar (angel-niri, stacking): only such a window
    /// can be shaded.
    #[serde(default)]
    pub has_title_bar: bool,
    /// Position- and size-related properties of the window.
    pub layout: WindowLayout,
    /// Timestamp when the window was most recently focused.
    ///
    /// This timestamp is intended for most-recently-used window switchers, i.e. Alt-Tab. It only
    /// updates after some debounce time so that quick window switching doesn't mark intermediate
    /// windows as recently focused.
    ///
    /// The timestamp comes from the monotonic clock.
    pub focus_timestamp: Option<Timestamp>,
}

/// A moment in time.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct Timestamp {
    /// Number of whole seconds.
    pub secs: u64,
    /// Fractional part of the timestamp in nanoseconds (10<sup>-9</sup> seconds).
    pub nanos: u32,
}

/// One window thrown between desks hitting an edge of its output (angel-niri).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct DeskThrow {
    /// Output it is on.
    pub output: String,
    /// Where it hits on that output, in logical pixels.
    pub pos: [f64; 2],
    /// In how many milliseconds from now.
    pub in_ms: u64,
    /// In how many milliseconds from now it sets off (for its whoosh).
    #[serde(default)]
    pub off_ms: u64,
    /// From a desk further than the next one: a hard hit.
    pub far: bool,
    /// The bottom edge (leaving), else the top one (arriving).
    pub bottom: bool,
    /// How hard, 0…1 (the sound's loudness).
    #[serde(default = "full_power")]
    pub power: f64,
    /// The inward normal of the edge it hits.
    #[serde(default)]
    pub normal: [f64; 2],
    /// Not a hit: the window scraping on after its first.
    #[serde(default)]
    pub slide: bool,
    /// The window's first sound: it sets off at `off_ms` (its whoosh then).
    #[serde(default)]
    pub launch: bool,
}

fn full_power() -> f64 {
    1.
}

/// Position- and size-related properties of a [`Window`].
///
/// Optional properties will be unset for some windows, do not rely on them being present. Whether
/// some optional properties are present or absent for certain window types may change across niri
/// releases.
///
/// All sizes and positions are in *logical pixels* unless stated otherwise. Logical sizes may be
/// fractional. For example, at 1.25 monitor scale, a 2-physical-pixel-wide window border is 1.6
/// logical pixels wide.
///
/// This struct contains positions and sizes both for full tiles ([`Self::tile_size`],
/// [`Self::tile_pos_in_workspace_view`]) and the window geometry ([`Self::window_size`],
/// [`Self::window_offset_in_tile`]). For visual displays, use the tile properties, as they
/// correspond to what the user visually considers "window". The window properties on the other
/// hand are mainly useful when you need to know the underlying Wayland window sizes, e.g. for
/// application debugging.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct WindowLayout {
    /// Location of a tiled window within a workspace: (column index, tile index in column).
    ///
    /// The indices are 1-based, i.e. the leftmost column is at index 1 and the topmost tile in a
    /// column is at index 1. This is consistent with [`Action::FocusColumn`] and
    /// [`Action::FocusWindowInColumn`].
    pub pos_in_scrolling_layout: Option<(usize, usize)>,
    /// Size of the tile this window is in, including decorations like borders.
    pub tile_size: (f64, f64),
    /// Size of the window's visual geometry itself.
    ///
    /// Does not include niri decorations like borders.
    ///
    /// Currently, Wayland toplevel windows can only be integer-sized in logical pixels, even
    /// though it doesn't necessarily align to physical pixels.
    pub window_size: (i32, i32),
    /// Tile position within the current view of the workspace.
    ///
    /// This is the same "workspace view" as in gradients' `relative-to` in the niri config.
    pub tile_pos_in_workspace_view: Option<(f64, f64)>,
    /// Location of the window's visual geometry within its tile.
    ///
    /// This includes things like border sizes. For fullscreened fixed-size windows this includes
    /// the distance from the corner of the black backdrop to the corner of the (centered) window
    /// contents.
    pub window_offset_in_tile: (f64, f64),
}

/// Output configuration change result.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum OutputConfigChanged {
    /// The target output was connected and the change was applied.
    Applied,
    /// The target output was not found, the change will be applied when it is connected.
    OutputWasMissing,
}

/// A workspace.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct Workspace {
    /// Unique id of this workspace.
    ///
    /// This id remains constant regardless of the workspace moving around and across monitors.
    ///
    /// Do not assume that workspace ids will always increase without wrapping, or start at 1. That
    /// is an implementation detail subject to change. For example, ids may change to be randomly
    /// generated for each new workspace.
    pub id: u64,
    /// Index of the workspace on its monitor.
    ///
    /// This is the same index you can use for requests like `niri msg action focus-workspace`.
    ///
    /// This index *will change* as you move and re-order workspace. It is merely the workspace's
    /// current position on its monitor. Workspaces on different monitors can have the same index.
    ///
    /// If you need a unique workspace id that doesn't change, see [`Self::id`].
    pub idx: u8,
    /// Optional name of the workspace.
    pub name: Option<String>,
    /// Name of the output that the workspace is on.
    ///
    /// Can be `None` if no outputs are currently connected.
    pub output: Option<String>,
    /// Whether the workspace currently has an urgent window in its output.
    pub is_urgent: bool,
    /// Whether the workspace is currently active on its output.
    ///
    /// Every output has one active workspace, the one that is currently visible on that output.
    pub is_active: bool,
    /// Whether the workspace is currently focused.
    ///
    /// There's only one focused workspace across all outputs.
    pub is_focused: bool,
    /// Id of the active window on this workspace, if any.
    pub active_window_id: Option<u64>,
}

/// Configured keyboard layouts.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct KeyboardLayouts {
    /// XKB names of the configured layouts.
    pub names: Vec<String>,
    /// Index of the currently active layout in `names`.
    pub current_idx: u8,
}

/// A layer-shell layer.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum Layer {
    /// The background layer.
    Background,
    /// The bottom layer.
    Bottom,
    /// The top layer.
    Top,
    /// The overlay layer.
    Overlay,
}

/// Keyboard interactivity modes for a layer-shell surface.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum LayerSurfaceKeyboardInteractivity {
    /// Surface cannot receive keyboard focus.
    None,
    /// Surface receives keyboard focus whenever possible.
    Exclusive,
    /// Surface receives keyboard focus on demand, e.g. when clicked.
    OnDemand,
}

/// A layer-shell surface.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct LayerSurface {
    /// Namespace provided by the layer-shell client.
    pub namespace: String,
    /// Name of the output the surface is on.
    pub output: String,
    /// Layer that the surface is on.
    pub layer: Layer,
    /// The surface's keyboard interactivity mode.
    pub keyboard_interactivity: LayerSurfaceKeyboardInteractivity,
}

/// A screencast.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct Cast {
    /// Stream ID of the screencast that uniquely identifies it.
    pub stream_id: u64,
    /// Session ID of the screencast.
    ///
    /// A session can have multiple screencast streams. Then multiple `Cast`s will have the same
    /// `session_id`. Though, usually there's only one stream per session.
    ///
    /// Do not confuse `session_id` with [`stream_id`](Self::stream_id).
    pub session_id: u64,
    /// Kind of this screencast.
    pub kind: CastKind,
    /// Target being captured.
    pub target: CastTarget,
    /// Whether this is a Dynamic Cast Target screencast.
    ///
    /// Meaning that actions like `SetDynamicCastWindow` will act on this screencast.
    ///
    /// Keep in mind that the target can change even if this is `false`.
    pub is_dynamic_target: bool,
    /// Whether the cast is currently streaming frames.
    ///
    /// This can be `false` for example when switching away to a different scene in OBS, which
    /// pauses the stream.
    pub is_active: bool,
    /// Process ID of the screencast consumer, if known.
    ///
    /// Currently, only wlr-screencopy screencasts can have a pid.
    pub pid: Option<i32>,
    /// PipeWire node ID of the screencast stream.
    ///
    /// This is `None` for wlr-screencopy casts, and also for PipeWire casts before the node is
    /// created (when the cast is just starting up).
    pub pw_node_id: Option<u32>,
}

/// Kind of screencast.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum CastKind {
    /// PipeWire screencast, typically via xdg-desktop-portal-gnome.
    PipeWire,
    /// wlr-screencopy protocol screencast.
    ///
    /// Tools like wf-recorder, and the xdg-desktop-portal-wlr portal.
    ///
    /// Only wlr-screencopy with damage tracking is reported here. Screencopy without damage is
    /// treated as a regular screenshot and not reported as a screencast.
    WlrScreencopy,
    /// ext-image-copy-capture protocol screencast.
    ///
    /// Tools like wayvnc, wl-mirror, and the xdg-desktop-portal-wlr portal.
    ///
    /// A client capturing both an output and the cursor creates two sessions, which are reported
    /// as two `Cast`s sharing one [`session_id`](Cast::session_id).
    ///
    /// A session is reported once it requests its second frame. Sessions requesting only one
    /// frame are treated as regular screenshots (e.g. grim) and not reported as screencasts.
    ExtImageCopyCapture,
    /// ext-image-copy-capture protocol cursor screencast.
    ///
    /// `Cast`s of this kind show the image of the cursor and cursor position. Their
    /// [`target`](Cast::target) indicates the output or window that the cursor is captured over.
    ///
    /// Like [`ExtImageCopyCapture`](CastKind::ExtImageCopyCapture), reported once the session
    /// requests its second frame.
    ExtImageCopyCaptureCursor,
}

/// Target of a screencast.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum CastTarget {
    /// The target is not yet set, or was cleared.
    Nothing {},
    /// Casting an output.
    Output {
        /// Name of the screencasted output.
        name: String,
    },
    /// Casting a window.
    Window {
        /// ID of the screencasted window.
        id: u64,
    },
}

/// A compositor event.
#[derive(Serialize, Deserialize, Debug, Clone)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum Event {
    /// The workspace configuration has changed.
    WorkspacesChanged {
        /// The new workspace configuration.
        ///
        /// This configuration completely replaces the previous configuration. I.e. if any
        /// workspaces are missing from here, then they were deleted.
        workspaces: Vec<Workspace>,
    },
    /// The workspace urgency changed.
    WorkspaceUrgencyChanged {
        /// Id of the workspace.
        id: u64,
        /// Whether this workspace has an urgent window.
        urgent: bool,
    },
    /// A workspace was activated on an output.
    ///
    /// This doesn't always mean the workspace became focused, just that it's now the active
    /// workspace on its output. All other workspaces on the same output become inactive.
    WorkspaceActivated {
        /// Id of the newly active workspace.
        id: u64,
        /// Whether this workspace also became focused.
        ///
        /// If `true`, this is now the single focused workspace. All other workspaces are no longer
        /// focused, but they may remain active on their respective outputs.
        focused: bool,
    },
    /// An active window changed on a workspace.
    WorkspaceActiveWindowChanged {
        /// Id of the workspace on which the active window changed.
        workspace_id: u64,
        /// Id of the new active window, if any.
        active_window_id: Option<u64>,
    },
    /// The window configuration has changed.
    WindowsChanged {
        /// The new window configuration.
        ///
        /// This configuration completely replaces the previous configuration. I.e. if any windows
        /// are missing from here, then they were closed.
        windows: Vec<Window>,
    },
    /// A new toplevel window was opened, or an existing toplevel window changed.
    WindowOpenedOrChanged {
        /// The new or updated window.
        ///
        /// If the window is focused, all other windows are no longer focused.
        window: Window,
    },
    /// A window is about to be minimized (angel-niri).
    ///
    /// Sent for every minimize request when something listens on the event stream. The window is
    /// still in the layout; niri minimizes it shortly unless the listener does it first with
    /// [`Action::MinimizeWindow`] `now`.
    WindowMinimizeRequested {
        /// Id of the window.
        id: u64,
        /// Output the window is shown on, if it is on screen.
        output: Option<String>,
        /// Where the window is on that output: x, y, width, height in logical pixels.
        rect: Option<[f64; 4]>,
        /// Path of a PNG snapshot of the window, cut to its geometry, if one was made.
        snapshot: Option<String>,
    },
    /// Windows were thrown between desks as stacking started or ended (angel-niri,
    /// [`Action::SetDeskThrow`]): where and when each one hits an edge of its output.
    DesksThrown {
        /// The impacts, soonest first.
        throws: Vec<DeskThrow>,
    },
    /// A window's title bar was right-clicked while stacking (angel-niri): the shell shows its
    /// window menu.
    WindowMenuRequested {
        /// Id of the window.
        id: u64,
        /// Output the pointer is on.
        output: String,
        /// Where the pointer is on that output, in logical pixels.
        pos: [f64; 2],
        /// The pointer rests on the green button: the shell shows its size menu instead (full
        /// screen, maximize, halves, another monitor).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        green: bool,
    },
    /// A floating window snapped to a part of its output's working area while stacking, or left
    /// it (angel-niri): the shell may offer to fill the rest (Snap Assist).
    WindowSnapped {
        /// Id of the window.
        id: u64,
        /// Output it is on.
        output: String,
        /// Where it snapped; none: it left its part.
        #[serde(default)]
        zone: Option<SnapZone>,
        /// The room the parts divide, x, y, width, height in the output's logical pixels (the
        /// working area below what is kept at the top for this window).
        area: [f64; 4],
    },
    /// A floating window dragged while stacking is near the top of an output, or not any more,
    /// or was let go there (angel-niri): the shell shows its snap bar, the Snap Layouts as in
    /// Windows 11, and snaps the window to the part it was let go on.
    WindowDraggedNearTop {
        /// Id of the window.
        id: u64,
        /// Output the pointer is on.
        output: String,
        /// Where the pointer is on that output, in logical pixels; none: away from the top.
        #[serde(default)]
        pos: Option<[f64; 2]>,
        /// Let go here.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        dropped: bool,
    },
    /// A toplevel window was closed.
    WindowClosed {
        /// Id of the removed window.
        id: u64,
    },
    /// Window focus changed.
    ///
    /// All other windows are no longer focused.
    WindowFocusChanged {
        /// Id of the newly focused window, or `None` if no window is now focused.
        id: Option<u64>,
    },
    /// Window focus timestamp changed.
    ///
    /// This event is separate from [`Event::WindowFocusChanged`] because the focus timestamp only
    /// updates after some debounce time so that quick window switching doesn't mark intermediate
    /// windows as recently focused.
    WindowFocusTimestampChanged {
        /// Id of the window.
        id: u64,
        /// The new focus timestamp.
        focus_timestamp: Option<Timestamp>,
    },
    /// Window urgency changed.
    WindowUrgencyChanged {
        /// Id of the window.
        id: u64,
        /// The new urgency state of the window.
        urgent: bool,
    },
    /// The layout of one or more windows has changed.
    WindowLayoutsChanged {
        /// Pairs consisting of a window id and new layout information for the window.
        changes: Vec<(u64, WindowLayout)>,
    },
    /// The configured keyboard layouts have changed.
    KeyboardLayoutsChanged {
        /// The new keyboard layout configuration.
        keyboard_layouts: KeyboardLayouts,
    },
    /// The keyboard layout switched.
    KeyboardLayoutSwitched {
        /// Index of the newly active layout.
        idx: u8,
    },
    /// The overview was opened or closed.
    OverviewOpenedOrClosed {
        /// The new state of the overview.
        is_open: bool,
    },
    /// The configuration was reloaded.
    ///
    /// You will always receive this event when connecting to the event stream, indicating the last
    /// config load attempt.
    ConfigLoaded {
        /// Whether the loading failed.
        ///
        /// For example, the config file couldn't be parsed.
        failed: bool,
    },
    /// A screenshot was captured.
    ScreenshotCaptured {
        /// The file path where the screenshot was saved, if it was written to disk.
        ///
        /// If `None`, the screenshot was either only copied to the clipboard, or the path couldn't
        /// be converted to a `String` (e.g. contained invalid UTF-8 bytes).
        path: Option<String>,
    },
    /// The screencasts have changed.
    CastsChanged {
        /// The new screencast information.
        ///
        /// This configuration completely replaces the previous configuration. I.e. if any casts
        /// are missing from here, then they were stopped.
        casts: Vec<Cast>,
    },
    /// A screencast started, or an existing cast changed.
    CastStartedOrChanged {
        /// The cast that started or changed.
        cast: Cast,
    },
    /// A screencast stopped.
    CastStopped {
        /// Stream ID of the stopped screencast.
        stream_id: u64,
    },
    /// Touchpad toggled on/off via [`Action::ToggleTouchpad`].
    TouchpadToggled {
        /// Whether the touchpad is now enabled.
        ///
        /// Note that this only indicates the [`Action::ToggleTouchpad`] state. The touchpad can be
        /// disabled in hardware, or via `input { touchpad { off; } }`—this is not reflected here.
        on: bool,
    },
    /// Mobile navigation gesture or action triggered (angelOS).
    MobileNav {
        /// Navigation action name (`"home"`, `"back"`, `"overview"`, or `"shade"`).
        action: String,
    },
}

impl From<Duration> for Timestamp {
    fn from(value: Duration) -> Self {
        Timestamp {
            secs: value.as_secs(),
            nanos: value.subsec_nanos(),
        }
    }
}

impl From<Timestamp> for Duration {
    fn from(value: Timestamp) -> Self {
        Duration::new(value.secs, value.nanos)
    }
}

impl FromStr for WorkspaceReferenceArg {
    type Err = &'static str;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let reference = if let Ok(index) = s.parse::<i32>() {
            if let Ok(idx) = u8::try_from(index) {
                Self::Index(idx)
            } else {
                return Err("workspace index must be between 0 and 255");
            }
        } else {
            Self::Name(s.to_string())
        };

        Ok(reference)
    }
}

impl FromStr for SizeChange {
    type Err = &'static str;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.split_once('%') {
            Some((value, empty)) => {
                if !empty.is_empty() {
                    return Err("trailing characters after '%' are not allowed");
                }

                match value.bytes().next() {
                    Some(b'-' | b'+') => {
                        let value = value.parse().map_err(|_| "error parsing value")?;
                        Ok(Self::AdjustProportion(value))
                    }
                    Some(_) => {
                        let value = value.parse().map_err(|_| "error parsing value")?;
                        Ok(Self::SetProportion(value))
                    }
                    None => Err("value is missing"),
                }
            }
            None => {
                let value = s;
                match value.bytes().next() {
                    Some(b'-' | b'+') => {
                        let value = value.parse().map_err(|_| "error parsing value")?;
                        Ok(Self::AdjustFixed(value))
                    }
                    Some(_) => {
                        let value = value.parse().map_err(|_| "error parsing value")?;
                        Ok(Self::SetFixed(value))
                    }
                    None => Err("value is missing"),
                }
            }
        }
    }
}

impl FromStr for PositionChange {
    type Err = &'static str;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.split_once('%') {
            Some((value, empty)) => {
                if !empty.is_empty() {
                    return Err("trailing characters after '%' are not allowed");
                }

                match value.bytes().next() {
                    Some(b'-' | b'+') => {
                        let value = value.parse().map_err(|_| "error parsing value")?;
                        Ok(Self::AdjustProportion(value))
                    }
                    Some(_) => {
                        let value = value.parse().map_err(|_| "error parsing value")?;
                        Ok(Self::SetProportion(value))
                    }
                    None => Err("value is missing"),
                }
            }
            None => {
                let value = s;
                match value.bytes().next() {
                    Some(b'-' | b'+') => {
                        let value = value.parse().map_err(|_| "error parsing value")?;
                        Ok(Self::AdjustFixed(value))
                    }
                    Some(_) => {
                        let value = value.parse().map_err(|_| "error parsing value")?;
                        Ok(Self::SetFixed(value))
                    }
                    None => Err("value is missing"),
                }
            }
        }
    }
}

impl FromStr for LayoutSwitchTarget {
    type Err = &'static str;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "next" => Ok(Self::Next),
            "prev" => Ok(Self::Prev),
            other => match other.parse() {
                Ok(layout) => Ok(Self::Index(layout)),
                _ => Err(r#"invalid layout action, can be "next", "prev" or a layout index"#),
            },
        }
    }
}

impl FromStr for ColumnDisplay {
    type Err = &'static str;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "normal" => Ok(Self::Normal),
            "tabbed" => Ok(Self::Tabbed),
            _ => Err(r#"invalid column display, can be "normal" or "tabbed""#),
        }
    }
}

impl FromStr for Transform {
    type Err = &'static str;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "normal" => Ok(Self::Normal),
            "90" => Ok(Self::_90),
            "180" => Ok(Self::_180),
            "270" => Ok(Self::_270),
            "flipped" => Ok(Self::Flipped),
            "flipped-90" => Ok(Self::Flipped90),
            "flipped-180" => Ok(Self::Flipped180),
            "flipped-270" => Ok(Self::Flipped270),
            _ => Err(concat!(
                r#"invalid transform, can be "90", "180", "270", "#,
                r#""flipped", "flipped-90", "flipped-180" or "flipped-270""#
            )),
        }
    }
}

impl TryFrom<u8> for MaxBpc {
    type Error = &'static str;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            6 => Ok(MaxBpc::_6),
            8 => Ok(MaxBpc::_8),
            10 => Ok(MaxBpc::_10),
            12 => Ok(MaxBpc::_12),
            14 => Ok(MaxBpc::_14),
            16 => Ok(MaxBpc::_16),
            _ => Err("invalid max-bpc, can be 6, 8, 10, 12, 14, 16"),
        }
    }
}

impl FromStr for MaxBpc {
    type Err = &'static str;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::try_from(s.parse::<u8>().unwrap_or_default())
    }
}

impl FromStr for Layer {
    type Err = &'static str;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "background" => Ok(Self::Background),
            "bottom" => Ok(Self::Bottom),
            "top" => Ok(Self::Top),
            "overlay" => Ok(Self::Overlay),
            _ => Err("invalid layer, can be \"background\", \"bottom\", \"top\" or \"overlay\""),
        }
    }
}

impl FromStr for ModeToSet {
    type Err = &'static str;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.eq_ignore_ascii_case("auto") {
            return Ok(Self::Automatic);
        }

        let mode = s.parse()?;
        Ok(Self::Specific(mode))
    }
}

impl FromStr for ConfiguredMode {
    type Err = &'static str;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let Some((width, rest)) = s.split_once('x') else {
            return Err("no 'x' separator found");
        };

        let (height, refresh) = match rest.split_once('@') {
            Some((height, refresh)) => (height, Some(refresh)),
            None => (rest, None),
        };

        let width = width.parse().map_err(|_| "error parsing width")?;
        let height = height.parse().map_err(|_| "error parsing height")?;
        let refresh = refresh
            .map(str::parse)
            .transpose()
            .map_err(|_| "error parsing refresh rate")?;

        Ok(Self {
            width,
            height,
            refresh,
        })
    }
}

impl FromStr for HSyncPolarity {
    type Err = &'static str;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "+hsync" => Ok(Self::PHSync),
            "-hsync" => Ok(Self::NHSync),
            _ => Err(r#"invalid horizontal sync polarity, can be "+hsync" or "-hsync"#),
        }
    }
}

impl FromStr for VSyncPolarity {
    type Err = &'static str;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "+vsync" => Ok(Self::PVSync),
            "-vsync" => Ok(Self::NVSync),
            _ => Err(r#"invalid vertical sync polarity, can be "+vsync" or "-vsync"#),
        }
    }
}

impl FromStr for ScaleToSet {
    type Err = &'static str;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.eq_ignore_ascii_case("auto") {
            return Ok(Self::Automatic);
        }

        let scale = s.parse().map_err(|_| "error parsing scale")?;
        Ok(Self::Specific(scale))
    }
}

macro_rules! ensure {
    ($cond:expr, $fmt:literal $($arg:tt)* ) => {
        if !$cond {
            return Err(format!($fmt $($arg)*));
        }
    };
}

impl OutputAction {
    /// Validates some required constraints on the modeline and custom mode.
    pub fn validate(&self) -> Result<(), String> {
        match self {
            OutputAction::Modeline {
                hdisplay,
                hsync_start,
                hsync_end,
                htotal,
                vdisplay,
                vsync_start,
                vsync_end,
                vtotal,
                ..
            } => {
                ensure!(
                    hdisplay < hsync_start,
                    "hdisplay {} must be < hsync_start {}",
                    hdisplay,
                    hsync_start
                );
                ensure!(
                    hsync_start < hsync_end,
                    "hsync_start {} must be < hsync_end {}",
                    hsync_start,
                    hsync_end
                );
                ensure!(
                    hsync_end < htotal,
                    "hsync_end {} must be < htotal {}",
                    hsync_end,
                    htotal
                );
                ensure!(0 < *htotal, "htotal {} must be > 0", htotal);
                ensure!(
                    vdisplay < vsync_start,
                    "vdisplay {} must be < vsync_start {}",
                    vdisplay,
                    vsync_start
                );
                ensure!(
                    vsync_start < vsync_end,
                    "vsync_start {} must be < vsync_end {}",
                    vsync_start,
                    vsync_end
                );
                ensure!(
                    vsync_end < vtotal,
                    "vsync_end {} must be < vtotal {}",
                    vsync_end,
                    vtotal
                );
                ensure!(0 < *vtotal, "vtotal {} must be > 0", vtotal);
                Ok(())
            }
            OutputAction::CustomMode {
                mode: ConfiguredMode { refresh, .. },
            } => {
                if refresh.is_none() {
                    return Err("refresh rate is required for custom modes".to_string());
                }
                if let Some(refresh) = refresh {
                    if *refresh <= 0. {
                        return Err(format!("custom mode refresh rate {refresh} must be > 0"));
                    }
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }
}

fn default_true() -> bool {
    true
}

/// Where a window minimizes to (angel-niri, [`Action::SetMinimizeTargets`]): its button on the
/// shell's taskbar, in logical pixels within `output`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct MinimizeTarget {
    /// Id of the window.
    pub window_id: u64,
    /// Name of the output the button is on.
    pub output: String,
    /// The button's x within the output.
    pub x: i32,
    /// The button's y within the output.
    pub y: i32,
    /// The button's width.
    pub width: i32,
    /// The button's height.
    pub height: i32,
}

#[cfg(feature = "clap")]
fn parse_minimize_targets(s: &str) -> Result<Vec<MinimizeTarget>, String> {
    serde_json::from_str(s).map_err(|err| err.to_string())
}

fn default_desk_throw_strength() -> u8 {
    1
}

fn default_cursor_camera_zoom() -> f64 {
    1.8
}

fn default_cursor_fx_one() -> f64 {
    1.
}

fn default_cursor_zoom_ms() -> u32 {
    170
}

fn default_window_pulse_ms() -> u32 {
    180
}

fn default_pixel_steps() -> u32 {
    2
}

fn default_dim_alpha() -> f64 {
    0.5
}

fn default_one() -> f64 {
    1.
}

fn default_throw_bounce() -> f64 {
    0.5
}

fn default_privacy_cell() -> f64 {
    16.
}

fn default_position_change() -> PositionChange {
    PositionChange::AdjustFixed(0.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_size_change() {
        assert_eq!(
            "10".parse::<SizeChange>().unwrap(),
            SizeChange::SetFixed(10),
        );
        assert_eq!(
            "+10".parse::<SizeChange>().unwrap(),
            SizeChange::AdjustFixed(10),
        );
        assert_eq!(
            "-10".parse::<SizeChange>().unwrap(),
            SizeChange::AdjustFixed(-10),
        );
        assert_eq!(
            "10%".parse::<SizeChange>().unwrap(),
            SizeChange::SetProportion(10.),
        );
        assert_eq!(
            "+10%".parse::<SizeChange>().unwrap(),
            SizeChange::AdjustProportion(10.),
        );
        assert_eq!(
            "-10%".parse::<SizeChange>().unwrap(),
            SizeChange::AdjustProportion(-10.),
        );

        assert!("-".parse::<SizeChange>().is_err());
        assert!("10% ".parse::<SizeChange>().is_err());
    }

    #[test]
    fn parse_position_change() {
        assert_eq!(
            "10".parse::<PositionChange>().unwrap(),
            PositionChange::SetFixed(10.),
        );
        assert_eq!(
            "+10".parse::<PositionChange>().unwrap(),
            PositionChange::AdjustFixed(10.),
        );
        assert_eq!(
            "-10".parse::<PositionChange>().unwrap(),
            PositionChange::AdjustFixed(-10.),
        );

        assert_eq!(
            "10%".parse::<PositionChange>().unwrap(),
            PositionChange::SetProportion(10.)
        );
        assert_eq!(
            "+10%".parse::<PositionChange>().unwrap(),
            PositionChange::AdjustProportion(10.)
        );
        assert_eq!(
            "-10%".parse::<PositionChange>().unwrap(),
            PositionChange::AdjustProportion(-10.)
        );
        assert!("-".parse::<PositionChange>().is_err());
        assert!("10% ".parse::<PositionChange>().is_err());
    }
}

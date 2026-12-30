//! The setup wizard window: the pages of [`crate::wizard`] drawn with egui, the
//! same on Windows, Linux and macOS. A strip in the two colours of the logo lists
//! the steps on the left; the page sits on the right with its buttons below it.
//! The window follows the system's light or dark theme. Where it cannot be opened
//! (no OpenGL, no usable font) the caller asks in the terminal instead.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui::epaint::{Mesh, Shadow};
use eframe::egui::{
    self, Align2, Color32, Context, CornerRadius, FontFamily, FontId, Label, Layout, Margin, Painter, Pos2, Rect, RichText, Role, Sense, Shape, Stroke,
    StrokeKind, Theme, Ui, UiBuilder, Vec2, ViewportCommand, WidgetInfo, pos2, vec2,
};

use crate::engine::{self, Bundle, CANCELLED, Event, Options, Progress, Report, Step};
use crate::platform;
use crate::text::{Key, fill};
use crate::wizard::{FolderFacts, Mode, Page, Stop, ThisMachine, Wizard};

/// What the license page shows: the notice, the exception for compiled programs, then the GPL.
const LICENSE: &str = concat!(
    include_str!("../../../../NOTICE.txt"),
    "\n\n",
    include_str!("../../../../LICENSE-EXCEPTION.txt"),
    "\n\n",
    include_str!("../../../../LICENSE")
);
const ICON_PNG: &[u8] = include_bytes!("../../../../assets/icons/linux/QBNex.png");
/// Who makes QBNex, shown at the foot of the side strip.
const DEVELOPER: &str = "Thirawat Sinlapasomsak";
/// With this environment variable set the wizard clicks its own way through every
/// page and closes: the installer's test of the real window. When its value names a
/// folder, a picture of every page is saved there first (`page-1.png`, ...).
pub const SELF_DRIVE: &str = "QBNEX_SETUP_SELF_DRIVE";
/// Set together with [`SELF_DRIVE`], the wizard installs and removes nothing: a
/// stand-in for the engine reports made-up progress, stops half way so the progress
/// page can be pictured, and ends as the value says: `done`, `fail` or `cancel`.
/// `dark` or `light` in the value picks the theme instead of the system's. This is
/// how pictures of every page are made without touching the machine.
pub const PREVIEW: &str = "QBNEX_SETUP_PREVIEW";

const WINDOW: Vec2 = vec2(760.0, 520.0);
/// Width of the strip that lists the steps.
const SIDE: f32 = 212.0;
/// Height of the row of buttons.
const FOOTER: f32 = 68.0;
/// Space left and right of the page.
const PAD: f32 = 36.0;
const BUTTON: Vec2 = vec2(100.0, 34.0);
/// How long a new page takes to fade in, in seconds.
const FADE: f32 = 0.16;

/// The colours of one theme.
#[derive(Clone, Copy)]
struct Palette {
    paper: Color32,
    /// The footer and the background of code.
    soft: Color32,
    card: Color32,
    hover: Color32,
    line: Color32,
    /// The edge of a box to type in or tick.
    edge: Color32,
    ink: Color32,
    muted: Color32,
    faint: Color32,
    /// Text, icons and lines in the accent colour.
    accent: Color32,
    /// The fill of the main button, dark enough for white text.
    button: Color32,
    button_hot: Color32,
    accent_soft: Color32,
    accent_edge: Color32,
    off_fill: Color32,
    off_ink: Color32,
    good: Color32,
    good_soft: Color32,
    good_edge: Color32,
    warn: Color32,
    warn_soft: Color32,
    warn_edge: Color32,
    warn_ink: Color32,
    bad: Color32,
    bad_soft: Color32,
    bad_edge: Color32,
    bad_ink: Color32,
    side_top: Color32,
    side_bottom: Color32,
    focus: Color32,
    dim: Color32,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

const LIGHT: Palette = Palette {
    paper: Color32::WHITE,
    soft: rgb(248, 250, 252),
    card: Color32::WHITE,
    hover: rgb(241, 245, 249),
    line: rgb(226, 232, 240),
    edge: rgb(203, 213, 225),
    ink: rgb(15, 23, 42),
    muted: rgb(71, 85, 105),
    faint: rgb(148, 163, 184),
    accent: rgb(37, 99, 235),
    button: rgb(37, 99, 235),
    button_hot: rgb(29, 78, 216),
    accent_soft: rgb(239, 246, 255),
    accent_edge: rgb(191, 219, 254),
    off_fill: rgb(226, 232, 240),
    off_ink: rgb(148, 163, 184),
    good: rgb(22, 163, 74),
    good_soft: rgb(240, 253, 244),
    good_edge: rgb(187, 247, 208),
    warn: rgb(217, 119, 6),
    warn_soft: rgb(255, 251, 235),
    warn_edge: rgb(253, 230, 138),
    warn_ink: rgb(146, 64, 14),
    bad: rgb(220, 38, 38),
    bad_soft: rgb(254, 242, 242),
    bad_edge: rgb(254, 202, 202),
    bad_ink: rgb(153, 27, 27),
    side_top: rgb(52, 84, 209),
    side_bottom: rgb(28, 163, 118),
    focus: rgb(147, 197, 253),
    dim: Color32::from_rgba_premultiplied(9, 14, 25, 110),
};

const DARK: Palette = Palette {
    paper: rgb(22, 27, 36),
    soft: rgb(27, 33, 44),
    card: rgb(30, 37, 49),
    hover: rgb(38, 46, 61),
    line: rgb(48, 58, 75),
    edge: rgb(71, 85, 105),
    ink: rgb(234, 238, 245),
    muted: rgb(163, 175, 194),
    faint: rgb(112, 124, 145),
    accent: rgb(112, 156, 255),
    button: rgb(46, 98, 226),
    button_hot: rgb(64, 116, 240),
    accent_soft: rgb(29, 42, 74),
    accent_edge: rgb(52, 82, 145),
    off_fill: rgb(44, 52, 67),
    off_ink: rgb(112, 124, 145),
    good: rgb(52, 199, 120),
    good_soft: rgb(20, 46, 36),
    good_edge: rgb(36, 92, 64),
    warn: rgb(245, 180, 40),
    warn_soft: rgb(50, 40, 18),
    warn_edge: rgb(104, 78, 26),
    warn_ink: rgb(252, 222, 140),
    bad: rgb(248, 113, 113),
    bad_soft: rgb(56, 26, 30),
    bad_edge: rgb(116, 44, 50),
    bad_ink: rgb(254, 202, 202),
    side_top: rgb(37, 60, 156),
    side_bottom: rgb(18, 110, 80),
    focus: rgb(96, 145, 255),
    dim: Color32::from_rgba_premultiplied(0, 0, 0, 140),
};

/// What the window is opened for.
pub struct Start {
    pub mode: Mode,
    pub options: Options,
    /// None for an uninstall, or when this program carries no files to install.
    pub bundle: Option<Bundle>,
}

/// How the wizard ended; set when the window closes.
static OUTCOME: Mutex<Option<Result<(), String>>> = Mutex::new(None);

/// What the working thread tells the window.
enum Work {
    Event(Event),
    /// The end, with what an install that worked has to tell the user.
    Done(Result<Vec<String>, String>),
}

/// A question shown over the page.
#[derive(Clone, Debug, PartialEq)]
enum Asking {
    /// Leave Setup?
    Exit,
    /// Use a folder that holds other files?
    Folder(String),
}

/// How much a button stands out.
#[derive(Clone, Copy, PartialEq)]
enum Weight {
    /// The step forward: filled with the accent colour.
    Primary,
    /// An outlined button.
    Plain,
    /// Text only, for the way out.
    Quiet,
}

/// The mood of a message box, and so its colours and its sign.
#[derive(Clone, Copy, PartialEq)]
enum Tone {
    Info,
    Good,
    Warn,
    Bad,
}

/// The small drawings the window uses instead of a font of icons.
#[derive(Clone, Copy, PartialEq)]
enum Glyph {
    Tick,
    Cross,
    Info,
    Bang,
    Prompt,
    Person,
    Undo,
    Folder,
}

/// How a preview run ends.
#[derive(Clone, Copy, PartialEq)]
enum Ending {
    Done,
    Fail,
    Cancel,
}

/// The stand-in engine of a preview runs, waits half way, then goes on.
const RUNNING: u8 = 0;
const HELD: u8 = 1;
const RELEASED: u8 = 2;

struct Preview {
    ending: Ending,
    hold: Arc<AtomicU8>,
}

/// A wizard that clicks itself through its pages.
struct Drive {
    /// Where the pictures of the pages go, and how many were saved.
    shots: Option<(PathBuf, u32)>,
    /// Frames to let the page settle before the next click.
    wait: u32,
    /// A picture was asked for and is not saved yet.
    picture_pending: Arc<AtomicBool>,
    /// The picture of the page being shown is saved.
    pictured: bool,
}

struct App {
    wizard: Wizard,
    bundle: Option<Arc<Bundle>>,
    asking: Option<Asking>,
    /// What is wrong with the page, shown on it.
    problem: Option<String>,
    step: Key,
    file: String,
    fraction: f32,
    /// The fraction the bar shows; it eases toward `fraction`.
    shown_fraction: f32,
    cancel: Arc<AtomicBool>,
    work: Option<Receiver<Work>>,
    /// What the finished install reports: files kept under a new name, warnings.
    notes: Vec<String>,
    logo: Option<egui::TextureHandle>,
    bold: FontFamily,
    p: Palette,
    drive: Option<Drive>,
    preview: Option<Preview>,
    /// The page on show and when it appeared, for the fade.
    since: (Page, f64),
    /// The command copied last and when.
    copied: Option<(String, f64)>,
    /// A button or box of the page has the keyboard focus: Enter and Space are its own.
    focus_taken: Cell<bool>,
    closing: bool,
    /// The first frame was drawn.
    shown: bool,
}

/// The icon as pixels: (width, height, RGBA).
fn icon_pixels(size: u32) -> Option<(u32, u32, Vec<u8>)> {
    let decoded = image::load_from_memory_with_format(ICON_PNG, image::ImageFormat::Png).ok()?;
    let small = decoded.resize(size, size, image::imageops::FilterType::Lanczos3).into_rgba8();
    Some((small.width(), small.height(), small.into_raw()))
}

/// Shows the wizard and returns how the install or uninstall ended. The outer
/// error means no window could be opened.
pub fn run(start: Start) -> Result<Result<(), String>, String> {
    let title = if start.mode == Mode::Install { Key::WindowTitle } else { Key::UninstallTitle }.text();
    let mut viewport = egui::ViewportBuilder::default().with_title(title).with_inner_size(WINDOW).with_resizable(false).with_maximize_button(false);
    if let Some((width, height, rgba)) = icon_pixels(64) {
        viewport = viewport.with_icon(egui::IconData { rgba, width, height });
    }
    let options = eframe::NativeOptions { viewport, centered: true, persist_window: false, ..eframe::NativeOptions::default() };
    eframe::run_native("qbnex-setup", options, Box::new(move |cc| Ok(Box::new(App::new(start, &cc.egui_ctx)?))))
        .map_err(|e| e.to_string())?;
    let outcome = OUTCOME.lock().ok().and_then(|mut o| o.take());
    Ok(outcome.unwrap_or_else(|| Err(engine::CANCELLED.into())))
}

/// Sends the engine's events to the window and carries Cancel the other way.
struct Channel {
    sender: Sender<Work>,
    cancel: Arc<AtomicBool>,
    ctx: Context,
}

impl Progress for Channel {
    fn event(&mut self, event: Event) {
        let _ = self.sender.send(Work::Event(event));
        self.ctx.request_repaint();
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// The stand-in for the engine in a preview: the events of an install or an
/// uninstall, a stop half way until `hold` is released, then the chosen end.
fn pretend(mode: Mode, ending: Ending, dir: &Path, hold: &AtomicU8, progress: &mut dyn Progress) -> Result<Vec<String>, String> {
    let nap = || std::thread::sleep(Duration::from_millis(40));
    let wait = || {
        if hold.load(Ordering::Relaxed) == RUNNING {
            hold.store(HELD, Ordering::Relaxed);
            while hold.load(Ordering::Relaxed) != RELEASED {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    };
    if mode == Mode::Uninstall {
        progress.event(Event::Step(Step::Remove));
        wait();
        return Ok(Vec::new());
    }
    progress.event(Event::Step(Step::Prepare));
    nap();
    progress.event(Event::Step(Step::Extract));
    let files = [platform::compiler_name(), "compiler/stdlib/strings.bas", "compiler/support/color.bi", "crates/engine/exec/bin/qb-exec", "licenses/zip.txt", "README.md"];
    for (i, name) in files.iter().enumerate() {
        if progress.cancelled() {
            return Err(CANCELLED.into());
        }
        progress.event(Event::File { name: (*name).to_string(), done: (i as u64 + 1) * 15, total: 100 });
        nap();
        if i == 2 {
            wait();
        }
    }
    if progress.cancelled() {
        return Err(CANCELLED.into());
    }
    if ending == Ending::Fail {
        return Err(format!("cannot write {}: the file is in use by another program (os error 32)", dir.join(platform::compiler_name()).display()));
    }
    progress.event(Event::Step(Step::Register));
    nap();
    Ok(Report { kept: vec![("README.md".into(), "README.md.before-qbnex".into())], warnings: Vec::new() }.lines())
}

/// The system's own interface fonts: regular, bold and fixed width. The window is
/// written in them, so it looks like the rest of the desktop and the installer
/// carries no font of its own. None when the system has none of the known ones.
fn system_fonts() -> Option<[Vec<u8>; 3]> {
    let sets: &[[&str; 3]] = if cfg!(windows) {
        &[
            [r"C:\Windows\Fonts\segoeui.ttf", r"C:\Windows\Fonts\seguisb.ttf", r"C:\Windows\Fonts\consola.ttf"],
            [r"C:\Windows\Fonts\segoeui.ttf", r"C:\Windows\Fonts\segoeuib.ttf", r"C:\Windows\Fonts\consola.ttf"],
            [r"C:\Windows\Fonts\arial.ttf", r"C:\Windows\Fonts\arialbd.ttf", r"C:\Windows\Fonts\cour.ttf"],
        ]
    } else if cfg!(target_os = "macos") {
        &[
            ["/System/Library/Fonts/Supplemental/Arial.ttf", "/System/Library/Fonts/Supplemental/Arial Bold.ttf", "/System/Library/Fonts/Supplemental/Courier New.ttf"],
            ["/Library/Fonts/Arial.ttf", "/Library/Fonts/Arial Bold.ttf", "/Library/Fonts/Courier New.ttf"],
        ]
    } else {
        &[
            ["/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"],
            ["/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf", "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-Bold.ttf", "/usr/share/fonts/dejavu-sans-mono-fonts/DejaVuSansMono.ttf"],
            ["/usr/share/fonts/dejavu/DejaVuSans.ttf", "/usr/share/fonts/dejavu/DejaVuSans-Bold.ttf", "/usr/share/fonts/dejavu/DejaVuSansMono.ttf"],
            ["/usr/share/fonts/TTF/DejaVuSans.ttf", "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf", "/usr/share/fonts/TTF/DejaVuSansMono.ttf"],
            [
                "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
            ],
            [
                "/usr/share/fonts/liberation-sans/LiberationSans-Regular.ttf",
                "/usr/share/fonts/liberation-sans/LiberationSans-Bold.ttf",
                "/usr/share/fonts/liberation-mono/LiberationMono-Regular.ttf",
            ],
            ["/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf", "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf", "/usr/share/fonts/truetype/noto/NotoSansMono-Regular.ttf"],
            ["/usr/share/fonts/noto/NotoSans-Regular.ttf", "/usr/share/fonts/noto/NotoSans-Bold.ttf", "/usr/share/fonts/noto/NotoSansMono-Regular.ttf"],
            ["/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf", "/usr/share/fonts/truetype/ubuntu/Ubuntu-B.ttf", "/usr/share/fonts/truetype/ubuntu/UbuntuMono-R.ttf"],
            ["/usr/share/fonts/truetype/freefont/FreeSans.ttf", "/usr/share/fonts/truetype/freefont/FreeSansBold.ttf", "/usr/share/fonts/truetype/freefont/FreeMono.ttf"],
        ]
    };
    sets.iter().find_map(|[regular, bold, fixed]| Some([std::fs::read(regular).ok()?, std::fs::read(bold).ok()?, std::fs::read(fixed).ok()?]))
}

/// Sets the fonts and the colours of both themes, and follows the system's theme
/// unless `theme` names one; returns the family headings are written in. An error
/// when the system has no font the window can be written in.
fn set_style(ctx: &Context, theme: Option<Theme>) -> Result<FontFamily, String> {
    let [regular, heavy, fixed] = system_fonts().ok_or("no usable system font was found")?;
    let mut fonts = egui::FontDefinitions::empty();
    let bold = FontFamily::Name("bold".into());
    for (name, bytes, family) in [("system", regular, FontFamily::Proportional), ("system-bold", heavy, bold.clone()), ("system-fixed", fixed, FontFamily::Monospace)] {
        fonts.font_data.insert(name.into(), Arc::new(egui::FontData::from_owned(bytes)));
        // a sign one font lacks is taken from the regular one
        fonts.families.insert(family, vec![name.to_string(), "system".to_string()]);
    }
    ctx.set_fonts(fonts);
    ctx.style_mut_of(Theme::Light, |style| style_with(style, &LIGHT));
    ctx.style_mut_of(Theme::Dark, |style| style_with(style, &DARK));
    ctx.set_theme(theme.map_or(egui::ThemePreference::System, Into::into));
    Ok(bold)
}

fn style_with(style: &mut egui::Style, p: &Palette) {
    style.spacing.item_spacing = vec2(8.0, 8.0);
    style.spacing.interact_size.y = 24.0;
    style.spacing.icon_width = 18.0;
    style.spacing.icon_spacing = 10.0;
    style.text_styles.insert(egui::TextStyle::Body, FontId::proportional(14.0));
    style.text_styles.insert(egui::TextStyle::Button, FontId::proportional(14.0));
    style.text_styles.insert(egui::TextStyle::Small, FontId::proportional(12.5));
    style.text_styles.insert(egui::TextStyle::Monospace, FontId::monospace(12.5));
    let v = &mut style.visuals;
    v.override_text_color = Some(p.ink);
    v.panel_fill = p.paper;
    v.window_fill = p.paper;
    v.selection.bg_fill = p.accent_edge;
    v.selection.stroke = Stroke::new(1.5, p.accent);
    v.extreme_bg_color = p.card;
    v.text_cursor.stroke = Stroke::new(2.0, p.accent);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.noninteractive] {
        w.corner_radius = CornerRadius::same(8);
        w.expansion = 0.0;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.line);
    v.widgets.inactive.bg_fill = p.card;
    v.widgets.inactive.weak_bg_fill = p.card;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.edge);
    v.widgets.hovered.bg_fill = p.card;
    v.widgets.hovered.weak_bg_fill = p.hover;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent);
    v.widgets.active.bg_fill = p.card;
    v.widgets.active.weak_bg_fill = p.hover;
    v.widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
    v.widgets.inactive.fg_stroke = Stroke::new(1.6, p.accent);
    v.widgets.hovered.fg_stroke = Stroke::new(1.6, p.accent);
    v.widgets.active.fg_stroke = Stroke::new(1.6, p.accent);
}

/// Lays `contents` out top down inside `rect`.
fn area(ui: &mut Ui, rect: Rect, contents: impl FnOnce(&mut Ui)) {
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect).layout(Layout::top_down(egui::Align::LEFT)));
    child.set_clip_rect(rect.expand(2.0));
    contents(&mut child);
}

/// A round box with an edge, for text that scrolls or lists.
fn card(p: &Palette) -> egui::Frame {
    egui::Frame::new().fill(p.card).stroke(Stroke::new(1.0, p.line)).corner_radius(10).inner_margin(Margin::same(14))
}

/// The colours of a message box of `tone`: fill, edge, sign and text.
fn tone_colours(p: &Palette, tone: Tone) -> (Color32, Color32, Color32, Color32) {
    match tone {
        Tone::Info => (p.accent_soft, p.accent_edge, p.accent, p.ink),
        Tone::Good => (p.good_soft, p.good_edge, p.good, p.ink),
        Tone::Warn => (p.warn_soft, p.warn_edge, p.warn, p.warn_ink),
        Tone::Bad => (p.bad_soft, p.bad_edge, p.bad, p.bad_ink),
    }
}

/// A run of short lines through `points`.
fn polyline(painter: &Painter, points: Vec<Pos2>, pen: Stroke) {
    painter.add(Shape::line(points, pen));
}

/// Part of a circle, from angle `from` to `to` (radians, clockwise from the right).
fn arc(painter: &Painter, centre: Pos2, radius: f32, from: f32, to: f32, pen: Stroke) {
    let n = 24;
    let points = (0..=n).map(|i| centre + radius * Vec2::angled(from + (to - from) * i as f32 / n as f32)).collect();
    polyline(painter, points, pen);
}

/// Draws `glyph` to fit a square of `size` around `c`.
fn glyph(painter: &Painter, glyph: Glyph, c: Pos2, size: f32, colour: Color32) {
    let s = size;
    let pen = Stroke::new((s * 0.1).clamp(1.4, 2.6), colour);
    let at = |x: f32, y: f32| c + vec2(x, y) * s;
    match glyph {
        Glyph::Tick => polyline(painter, vec![at(-0.3, 0.02), at(-0.08, 0.24), at(0.32, -0.2)], pen),
        Glyph::Cross => {
            painter.line_segment([at(-0.22, -0.22), at(0.22, 0.22)], pen);
            painter.line_segment([at(-0.22, 0.22), at(0.22, -0.22)], pen);
        }
        Glyph::Info | Glyph::Bang => {
            painter.circle_stroke(c, s * 0.42, pen);
            let (dot, from, to) = if glyph == Glyph::Info { (-0.2, -0.04, 0.22) } else { (0.2, -0.22, 0.06) };
            painter.circle_filled(at(0.0, dot), pen.width * 0.75, colour);
            painter.line_segment([at(0.0, from), at(0.0, to)], pen);
        }
        Glyph::Prompt => {
            painter.rect_stroke(Rect::from_center_size(c, vec2(s * 0.86, s * 0.7)), s * 0.12, pen, StrokeKind::Middle);
            polyline(painter, vec![at(-0.24, -0.12), at(-0.08, 0.0), at(-0.24, 0.12)], pen);
            painter.line_segment([at(0.0, 0.13), at(0.2, 0.13)], pen);
        }
        Glyph::Person => {
            painter.circle_stroke(at(0.0, -0.16), s * 0.16, pen);
            arc(painter, at(0.0, 0.36), s * 0.3, std::f32::consts::PI, std::f32::consts::TAU, pen);
        }
        Glyph::Undo => {
            arc(painter, c, s * 0.3, -2.6, 1.9, pen);
            let tip = c + s * 0.3 * Vec2::angled(-2.6);
            polyline(painter, vec![tip + vec2(-0.02, -0.2) * s, tip, tip + vec2(0.2, 0.02) * s], pen);
        }
        Glyph::Folder => {
            let points = vec![at(-0.4, -0.26), at(-0.12, -0.26), at(-0.04, -0.16), at(0.4, -0.16), at(0.4, 0.3), at(-0.4, 0.3), at(-0.4, -0.26)];
            polyline(painter, points, pen);
        }
    }
}

/// A sign on a round tile: the badges of the welcome page and of the last page.
fn badge(painter: &Painter, centre: Pos2, radius: f32, sign: Glyph, fill: Color32, ink: Color32) {
    painter.circle_filled(centre, radius, fill);
    glyph(painter, sign, centre, radius * 1.15, ink);
}

/// A size for people: megabytes up to a gigabyte, then gigabytes.
fn size_text(bytes: u64) -> String {
    const MB: u64 = 1024 * 1024;
    if bytes >= 1024 * MB { format!("{:.1} GB", bytes as f64 / (1024 * MB) as f64) } else { format!("{} MB", bytes.div_ceil(MB)) }
}

/// The names of the steps down the side, and which one `page` is.
fn steps(mode: Mode, page: Page) -> (&'static [&'static str], usize) {
    match mode {
        Mode::Install => {
            let order = [Page::Welcome, Page::License, Page::Folder, Page::Tasks, Page::Ready, Page::Working, Page::Finished];
            (&["Welcome", "License", "Location", "Options", "Review", "Install", "Finish"], order.iter().position(|p| *p == page).unwrap_or(0))
        }
        Mode::Uninstall => {
            let order = [Page::Remove, Page::Working, Page::Finished];
            (&["Confirm", "Remove", "Finish"], order.iter().position(|p| *p == page).unwrap_or(0))
        }
    }
}

/// The rows of the progress page, in the order the engine goes through them.
fn work_steps(mode: Mode) -> &'static [Key] {
    match mode {
        Mode::Install => &[Key::StepPrepare, Key::StepExtract, Key::StepRegister],
        Mode::Uninstall => &[Key::StepRemove],
    }
}

/// How the command line reaches the compiler: by name when it is on PATH, else by
/// its full path, quoted when it has a space. PowerShell, the shell of a Windows
/// terminal, takes a quoted path for text unless `&` is in front.
fn compiler_command(on_path: bool, dir: &Path) -> String {
    if on_path {
        return "qb".into();
    }
    let full = dir.join(platform::compiler_name()).display().to_string();
    match full.contains(' ') {
        true if cfg!(windows) => format!("& \"{full}\""),
        true => format!("\"{full}\""),
        false => full,
    }
}

impl App {
    fn new(start: Start, ctx: &Context) -> Result<App, String> {
        let drive = std::env::var_os(SELF_DRIVE).map(|value| {
            let folder = PathBuf::from(value);
            Drive { shots: folder.is_dir().then_some((folder, 0)), wait: 0, picture_pending: Arc::new(AtomicBool::new(false)), pictured: false }
        });
        // a preview only with a driver: it holds the stand-in engine until the page is pictured
        let preview_value = drive.as_ref().and_then(|_| std::env::var(PREVIEW).ok()).map(|v| v.to_ascii_lowercase());
        let theme = preview_value.as_deref().and_then(|v| if v.contains("dark") { Some(Theme::Dark) } else { v.contains("light").then_some(Theme::Light) });
        let preview = preview_value.map(|v| Preview {
            ending: if v.contains("fail") {
                Ending::Fail
            } else if v.contains("cancel") {
                Ending::Cancel
            } else {
                Ending::Done
            },
            hold: Arc::new(AtomicU8::new(RUNNING)),
        });
        let bold = set_style(ctx, theme)?;
        let required = start.bundle.as_ref().map_or(0, Bundle::installed_size);
        let mut wizard = Wizard::new(start.mode, &start.options, required, platform::can_associate());
        let mut problem = None;
        if start.mode == Mode::Install && start.bundle.is_none() {
            // nothing to install: the only page says so
            problem = Some(Key::NoBundle.text().to_string());
            wizard.finish(Err(Key::NoBundle.text().to_string()));
        }
        let logo = icon_pixels(128).map(|(w, h, rgba)| {
            let pixels = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
            ctx.load_texture("logo", pixels, egui::TextureOptions::LINEAR)
        });
        let page = wizard.page;
        Ok(App {
            wizard,
            bundle: start.bundle.map(Arc::new),
            asking: None,
            problem,
            step: Key::StepPrepare,
            file: String::new(),
            fraction: 0.0,
            shown_fraction: 0.0,
            cancel: Arc::new(AtomicBool::new(false)),
            work: None,
            notes: Vec::new(),
            logo,
            bold,
            p: LIGHT,
            drive,
            preview,
            since: (page, f64::NEG_INFINITY),
            copied: None,
            focus_taken: Cell::new(false),
            closing: false,
            shown: false,
        })
    }

    fn bold(&self, size: f32) -> FontId {
        FontId::new(size, self.bold.clone())
    }

    /// Runs the install or uninstall on a thread of its own; its events come back through a channel.
    fn start_work(&mut self, ctx: &Context) {
        let (sender, receiver) = mpsc::channel();
        let mut channel = Channel { sender: sender.clone(), cancel: self.cancel.clone(), ctx: ctx.clone() };
        let options = self.wizard.options();
        let bundle = self.bundle.clone();
        let mode = self.wizard.mode;
        let pretending = self.preview.as_ref().map(|p| (p.ending, p.hold.clone()));
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = match (mode, bundle, pretending) {
                (_, _, Some((ending, hold))) => pretend(mode, ending, &options.dir, &hold, &mut channel),
                (Mode::Install, Some(bundle), None) => engine::install(&options, &bundle, &mut channel).map(|report| report.lines()),
                (Mode::Install, None, None) => Err("nothing to install".into()),
                (Mode::Uninstall, _, None) => engine::uninstall(&options.dir, &mut channel).map(|()| Vec::new()),
            };
            let _ = sender.send(Work::Done(result));
            ctx.request_repaint();
        });
        self.work = Some(receiver);
    }

    /// Takes in what the working thread reported since the last frame.
    fn read_work(&mut self) {
        let Some(receiver) = &self.work else {
            return;
        };
        let reports: Vec<Work> = receiver.try_iter().collect();
        for report in reports {
            match report {
                Work::Event(Event::Step(step)) => {
                    self.step = match step {
                        Step::Prepare => Key::StepPrepare,
                        Step::Extract => Key::StepExtract,
                        Step::Register => Key::StepRegister,
                        Step::Remove => Key::StepRemove,
                    };
                    if step == Step::Register {
                        self.file.clear();
                        self.fraction = 1.0;
                    }
                }
                Work::Event(Event::File { name, done, total }) => {
                    self.file = name;
                    self.fraction = if total == 0 { 0.0 } else { done as f32 / total as f32 };
                }
                Work::Done(result) => {
                    let result = result.map(|notes| self.notes = notes);
                    self.asking = None;
                    self.problem = result.as_ref().err().filter(|e| e.as_str() != engine::CANCELLED).cloned();
                    self.wizard.finish(result);
                    self.work = None;
                }
            }
        }
    }

    /// Ends the wizard: the window closes and [`run`] returns the outcome.
    fn close(&mut self, ctx: &Context) {
        if self.closing {
            return;
        }
        self.closing = true;
        let done = self.wizard.page == Page::Finished && self.wizard.outcome == Some(Ok(()));
        if done && self.wizard.mode == Mode::Uninstall && self.preview.is_none() {
            // only now: the uninstaller deletes itself as the window closes
            platform::remove_install_dir(&self.wizard.folder());
        }
        if let Ok(mut outcome) = OUTCOME.lock() {
            *outcome = Some(self.wizard.outcome.clone().unwrap_or_else(|| Err(engine::CANCELLED.into())));
        }
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    fn next(&mut self, ctx: &Context) {
        if self.wizard.page == Page::Finished {
            return self.close(ctx);
        }
        match self.wizard.next(&ThisMachine) {
            Ok(()) => self.problem = None,
            Err(Stop::Problem(text)) => self.problem = Some(text),
            Err(Stop::Question(text)) => self.asking = Some(Asking::Folder(text)),
        }
        if self.wizard.page == Page::Working && self.work.is_none() && self.wizard.outcome.is_none() {
            self.step = if self.wizard.mode == Mode::Install { Key::StepPrepare } else { Key::StepRemove };
            self.start_work(ctx);
        }
    }

    fn cancel(&mut self, ctx: &Context) {
        if self.wizard.page == Page::Finished {
            self.close(ctx);
        } else if self.wizard.can_cancel() && self.asking.is_none() && !self.cancel.load(Ordering::Relaxed) {
            self.asking = Some(Asking::Exit);
        }
    }

    fn answer(&mut self, yes: bool, ctx: &Context) {
        match (self.asking.take(), yes) {
            (Some(Asking::Exit), true) if self.wizard.page == Page::Working => {
                // the engine notices between two files and puts everything back
                self.cancel.store(true, Ordering::Relaxed);
            }
            (Some(Asking::Exit), true) => self.close(ctx),
            (Some(Asking::Folder(_)), true) => {
                self.wizard.confirm();
                self.next(ctx);
            }
            _ => {}
        }
    }

    /// One step of a wizard that drives itself: picture the page, then accept,
    /// answer yes or press Next.
    fn self_drive(&mut self, ctx: &Context) {
        let Some(drive) = &mut self.drive else {
            return;
        };
        ctx.request_repaint();
        if drive.picture_pending.load(Ordering::Relaxed) {
            return;
        }
        drive.wait += 1;
        if drive.wait < 8 {
            return;
        }
        let hold = self.preview.as_ref().map(|p| p.hold.load(Ordering::Relaxed));
        // the progress page moves on its own: it is pictured only while a preview holds it
        let still = self.wizard.page != Page::Working || self.asking.is_some() || hold == Some(HELD);
        if let (Some((folder, count)), false, true) = (&mut drive.shots, drive.pictured, still) {
            *count += 1;
            let path = folder.join(format!("page-{count}.png"));
            let pending = drive.picture_pending.clone();
            pending.store(true, Ordering::Relaxed);
            drive.pictured = true;
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |picture: Arc<egui::ColorImage>| {
                let [width, height] = picture.resolution();
                let _ = image::save_buffer(path, picture.as_raw(), width as u32, height as u32, image::ColorType::Rgba8);
                pending.store(false, Ordering::Relaxed);
            })));
            return;
        }
        drive.wait = 0;
        drive.pictured = false;
        if self.asking.is_some() {
            return self.answer(true, ctx);
        }
        if self.problem.is_some() && self.wizard.page != Page::Finished {
            // a page that cannot be passed ends the drive with its message
            self.wizard.finish(Err(self.problem.clone().unwrap_or_default()));
            return self.close(ctx);
        }
        match self.wizard.page {
            Page::Working => {
                if let (Some(preview), Some(HELD)) = (&self.preview, hold) {
                    if preview.ending == Ending::Cancel && !self.cancel.load(Ordering::Relaxed) {
                        self.asking = Some(Asking::Exit);
                    } else {
                        preview.hold.store(RELEASED, Ordering::Relaxed);
                    }
                }
            }
            Page::Finished => self.close(ctx),
            Page::License if !self.wizard.accepted => self.wizard.accepted = true,
            _ => self.next(ctx),
        }
    }

    /// Remembers that a control has the keyboard focus, so Enter is left to it.
    fn note_focus(&self, response: &egui::Response) {
        if response.has_focus() {
            self.focus_taken.set(true);
        }
    }

    /// The ring around the control that has the keyboard focus.
    fn focus_ring(&self, ui: &Ui, response: &egui::Response, rect: Rect, radius: u8) {
        if response.has_focus() {
            ui.painter().rect_stroke(rect.expand(2.5), radius + 2, Stroke::new(2.0, self.p.focus), StrokeKind::Outside);
        }
    }

    /// Wide enough for `label`, and no narrower than the buttons of the footer.
    fn button_width(&self, ui: &Ui, label: &str) -> f32 {
        let text = ui.painter().layout_no_wrap(label.to_string(), self.bold(14.0), Color32::WHITE);
        (text.size().x + 32.0).max(BUTTON.x)
    }

    /// A flat round button.
    fn button(&self, ui: &mut Ui, rect: Rect, label: &str, weight: Weight, enabled: bool) -> bool {
        let p = &self.p;
        let response = ui.allocate_rect(rect, if enabled { Sense::click() } else { Sense::hover() });
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
        self.note_focus(&response);
        let pressed = enabled && response.is_pointer_button_down_on();
        let hot = enabled && response.hovered();
        let (fill, edge, ink) = match (weight, enabled) {
            (Weight::Primary, true) => (if hot || pressed { p.button_hot } else { p.button }, None, Color32::WHITE),
            (Weight::Primary, false) => (p.off_fill, None, p.off_ink),
            (Weight::Plain, true) => (if pressed { p.line } else if hot { p.hover } else { p.card }, Some(if hot { p.accent_edge } else { p.edge }), p.ink),
            (Weight::Plain, false) => (p.card, Some(p.line), p.off_ink),
            (Weight::Quiet, true) => (if pressed { p.line } else if hot { p.hover } else { Color32::TRANSPARENT }, None, p.muted),
            (Weight::Quiet, false) => (Color32::TRANSPARENT, None, p.off_ink),
        };
        let painter = ui.painter();
        painter.rect_filled(rect, 8, fill);
        if let Some(edge) = edge {
            painter.rect_stroke(rect, 8, Stroke::new(1.0, edge), StrokeKind::Inside);
        }
        self.focus_ring(ui, &response, rect, 8);
        let font = if weight == Weight::Primary { self.bold(14.0) } else { FontId::proportional(14.0) };
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, font, ink);
        response.clicked()
    }

    /// A box the user ticks, drawn as a card: a title in bold and, below it, what
    /// the choice does. The whole card takes the click, Space and Enter.
    fn check_card(&self, ui: &mut Ui, on: &mut bool, title: &str, hint: Option<&str>) -> bool {
        let p = self.p;
        let width = ui.available_width();
        let left = 14.0 + 20.0 + 12.0;
        let wrap = width - left - 14.0;
        let heading = ui.painter().layout(title.to_string(), self.bold(14.0), p.ink, wrap);
        let below = hint.map(|h| ui.painter().layout(h.to_string(), FontId::proportional(12.5), p.muted, wrap));
        let height = 12.0 + heading.size().y + below.as_ref().map_or(0.0, |g| 2.0 + g.size().y) + 12.0;
        let (rect, response) = ui.allocate_exact_size(vec2(width, height.max(44.0)), Sense::click());
        let mut changed = false;
        if response.clicked() {
            *on = !*on;
            changed = true;
        }
        let state = *on;
        response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, state, title));
        self.note_focus(&response);
        let hot = response.hovered();
        let (fill, edge) = if state { (p.accent_soft, p.accent_edge) } else { (if hot { p.hover } else { p.card }, if hot { p.accent_edge } else { p.line }) };
        let painter = ui.painter();
        painter.rect_filled(rect, 10, fill);
        painter.rect_stroke(rect, 10, Stroke::new(1.0, edge), StrokeKind::Inside);
        let first_line = rect.min.y + 12.0 + 9.5;
        let tick_box = Rect::from_center_size(pos2(rect.min.x + 14.0 + 10.0, first_line), vec2(20.0, 20.0));
        if state {
            painter.rect_filled(tick_box, 5, p.button);
            glyph(painter, Glyph::Tick, tick_box.center(), 18.0, Color32::WHITE);
        } else {
            painter.rect_stroke(tick_box, 5, Stroke::new(1.5, if hot { p.accent } else { p.edge }), StrokeKind::Inside);
        }
        let mut y = rect.min.y + 12.0;
        let heading_height = heading.size().y;
        painter.galley(pos2(rect.min.x + left, y), heading, p.ink);
        y += heading_height + 2.0;
        if let Some(below) = below {
            painter.galley(pos2(rect.min.x + left, y), below, p.muted);
        }
        self.focus_ring(ui, &response, rect, 10);
        changed
    }

    /// A message in a coloured box with its sign: an optional title in bold, then the text.
    fn banner(&self, ui: &mut Ui, tone: Tone, title: Option<&str>, text: &str) {
        let (fill, edge, sign, ink) = tone_colours(&self.p, tone);
        let mark = match tone {
            Tone::Info => Glyph::Info,
            Tone::Good => Glyph::Undo,
            Tone::Warn | Tone::Bad => Glyph::Bang,
        };
        egui::Frame::new().fill(fill).stroke(Stroke::new(1.0, edge)).corner_radius(10).inner_margin(Margin::symmetric(12, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                let (spot, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                glyph(ui.painter(), mark, spot.center(), 18.0, sign);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    if let Some(title) = title {
                        ui.label(RichText::new(title).font(self.bold(14.0)).color(ink));
                    }
                    ui.add(Label::new(RichText::new(text).color(ink)).wrap());
                });
            });
        });
    }

    /// The strip on the left, in the two colours of the logo: the product, the
    /// steps, and who makes it.
    fn side(&self, ui: &Ui, strip: Rect) {
        let p = &self.p;
        let mut blend = Mesh::default();
        blend.colored_vertex(strip.left_top(), p.side_top);
        blend.colored_vertex(strip.right_top(), p.side_top);
        blend.colored_vertex(strip.left_bottom(), p.side_bottom);
        blend.colored_vertex(strip.right_bottom(), p.side_bottom);
        blend.add_triangle(0, 1, 2);
        blend.add_triangle(1, 2, 3);
        ui.painter().add(blend);
        let painter = ui.painter();
        let white = |alpha: u8| Color32::from_white_alpha(alpha);
        let left = strip.min.x + 24.0;
        // the logo keeps its own colours on a white tile
        let tile = Rect::from_min_size(pos2(left, strip.min.y + 26.0), vec2(42.0, 42.0));
        painter.add(Shadow { offset: [0, 4], blur: 12, spread: 0, color: Color32::from_black_alpha(40) }.as_shape(tile, CornerRadius::same(11)));
        painter.rect_filled(tile, 11, Color32::WHITE);
        if let Some(logo) = &self.logo {
            painter.image(logo.id(), tile.shrink(5.0), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        painter.text(pos2(left + 54.0, strip.min.y + 28.0), Align2::LEFT_TOP, "QBNex", self.bold(18.0), Color32::WHITE);
        let kind = if self.wizard.mode == Mode::Install { Key::SideSetup } else { Key::SideUninstall };
        painter.text(pos2(left + 54.0, strip.min.y + 51.0), Align2::LEFT_TOP, fill(kind.text(), engine::VERSION), FontId::proportional(12.0), white(200));

        let (names, here) = steps(self.wizard.mode, self.wizard.page);
        let failed = self.wizard.page == Page::Finished && self.wizard.outcome != Some(Ok(()));
        // without files to install the wizard opens on its last page: the steps
        // before it never ran, so none of them is ticked
        let skipped = self.wizard.mode == Mode::Install && self.bundle.is_none();
        let gap = 38.0;
        for (i, name) in names.iter().enumerate() {
            let centre = pos2(left + 11.0, strip.min.y + 116.0 + i as f32 * gap);
            let done = !skipped && (i < here || (i == here && self.wizard.page == Page::Finished && !failed));
            if i == here {
                let pill = Rect::from_min_max(pos2(strip.min.x + 12.0, centre.y - 16.0), pos2(strip.max.x - 12.0, centre.y + 16.0));
                painter.rect_filled(pill, 9, white(34));
            }
            if i + 1 < names.len() {
                let pen = Stroke::new(1.5, white(if done { 200 } else { 70 }));
                painter.line_segment([centre + vec2(0.0, 13.0), centre + vec2(0.0, gap - 13.0)], pen);
            }
            if done {
                painter.circle_filled(centre, 10.0, Color32::WHITE);
                glyph(painter, Glyph::Tick, centre, 17.0, p.side_top);
            } else if i == here && failed {
                painter.circle_filled(centre, 10.0, Color32::WHITE);
                glyph(painter, Glyph::Cross, centre, 17.0, LIGHT.bad);
            } else if i == here {
                painter.circle_filled(centre, 10.0, Color32::WHITE);
                painter.text(centre, Align2::CENTER_CENTER, (i + 1).to_string(), self.bold(11.5), p.side_top);
            } else {
                painter.circle_stroke(centre, 9.5, Stroke::new(1.4, white(120)));
                painter.text(centre, Align2::CENTER_CENTER, (i + 1).to_string(), FontId::proportional(11.0), white(170));
            }
            let (font, colour) = if i == here { (self.bold(14.0), Color32::WHITE) } else if done { (FontId::proportional(14.0), white(230)) } else { (FontId::proportional(14.0), white(160)) };
            painter.text(centre + vec2(22.0, 0.0), Align2::LEFT_CENTER, *name, font, colour);
        }

        painter.text(pos2(left, strip.max.y - 46.0), Align2::LEFT_TOP, "Developed by", FontId::proportional(11.5), white(170));
        painter.text(pos2(left, strip.max.y - 30.0), Align2::LEFT_TOP, DEVELOPER, FontId::proportional(12.5), Color32::WHITE);
    }

    /// The title of a page with the step above it and a line below it.
    fn header(&self, ui: &mut Ui, title: &str, sub: Option<&str>) {
        let (names, here) = steps(self.wizard.mode, self.wizard.page);
        let step = fill(&fill(Key::StepOf.text(), &(here + 1).to_string()), &names.len().to_string());
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(RichText::new(step).font(self.bold(12.0)).color(self.p.accent));
        ui.label(RichText::new(title).font(self.bold(22.0)).color(self.p.ink));
        if let Some(sub) = sub {
            ui.label(RichText::new(sub).color(self.p.muted));
        }
        ui.spacing_mut().item_spacing.y = 8.0;
        ui.add_space(14.0);
    }

    fn problem_line(&self, ui: &mut Ui) {
        if let Some(problem) = &self.problem {
            self.banner(ui, Tone::Bad, None, problem);
        }
    }

    fn welcome(&mut self, ui: &mut Ui) {
        let p = self.p;
        self.header(ui, &fill(Key::WelcomeTitle.text(), engine::VERSION), Some(Key::WelcomeSub.text()));
        let points = [
            (Glyph::Prompt, Key::WelcomeCompile, Key::WelcomeCompileBody),
            (Glyph::Person, Key::WelcomeUser, Key::WelcomeUserBody),
            (Glyph::Undo, Key::WelcomeRemove, Key::WelcomeRemoveBody),
        ];
        for (sign, title, body) in points {
            ui.horizontal_top(|ui| {
                let (spot, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                ui.painter().rect_filled(spot, 10, p.accent_soft);
                glyph(ui.painter(), sign, spot.center(), 22.0, p.accent);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(RichText::new(title.text()).font(self.bold(14.0)));
                    ui.add(Label::new(RichText::new(body.text()).color(p.muted)).wrap());
                });
            });
            ui.add_space(8.0);
        }
        ui.with_layout(Layout::bottom_up(egui::Align::LEFT), |ui| {
            let line = fill(&fill(Key::WelcomeWhere.text(), &size_text(self.wizard.required)), &self.wizard.folder().display().to_string());
            ui.add(Label::new(RichText::new(line).small().color(p.faint)).truncate());
        });
    }

    fn license(&mut self, ui: &mut Ui) {
        self.header(ui, Key::LicenseTitle.text(), Some(Key::LicenseSub.text()));
        let p = self.p;
        let text_height = ui.available_height() - 112.0;
        egui::Frame::new().fill(p.soft).stroke(Stroke::new(1.0, p.line)).corner_radius(10).inner_margin(Margin::same(12)).show(ui, |ui| {
            egui::ScrollArea::vertical().max_height(text_height).auto_shrink([false, false]).show(ui, |ui| {
                ui.label(RichText::new(LICENSE).font(FontId::monospace(11.5)).color(p.muted));
            });
        });
        ui.add_space(2.0);
        let mut accepted = self.wizard.accepted;
        if self.check_card(ui, &mut accepted, Key::Accept.text(), Some(Key::LicenseNote.text())) {
            self.wizard.accepted = accepted;
        }
    }

    fn folder(&mut self, ui: &mut Ui) {
        self.header(ui, Key::FolderTitle.text(), Some(Key::FolderSub.text()));
        let p = self.p;
        ui.add(Label::new(RichText::new(Key::FolderBody.text()).color(p.muted)).wrap());
        ui.add_space(4.0);
        let row = ui.available_width();
        let browse = Key::Browse.text();
        let browse_width = self.button_width(ui, browse);
        ui.horizontal(|ui| {
            let edit = egui::TextEdit::singleline(&mut self.wizard.dir)
                .desired_width(row - browse_width - 8.0)
                .margin(Margin::symmetric(12, 8))
                .font(FontId::proportional(14.0));
            let response = ui.add(edit);
            response.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, Key::FolderTitle.text()));
            if response.changed() {
                self.problem = None;
            }
            let (rect, _) = ui.allocate_exact_size(vec2(browse_width, response.rect.height().max(BUTTON.y)), Sense::hover());
            if self.button(ui, rect, browse, Weight::Plain, true) {
                let mut dialog = rfd::FileDialog::new().set_title(Key::FolderTitle.text());
                if let Some(existing) = self.wizard.folder().ancestors().find(|p| p.is_dir()) {
                    dialog = dialog.set_directory(existing);
                }
                if let Some(picked) = dialog.pick_folder() {
                    self.problem = None;
                    self.wizard.dir = install_folder_in(picked).to_string_lossy().into_owned();
                }
            }
        });
        ui.add_space(2.0);
        self.problem_line(ui);
        let facts = self.wizard.folder_facts(&ThisMachine);
        self.space(ui, &facts);
        if let Some(upgrade) = facts.upgrade_note() {
            self.banner(ui, Tone::Info, None, &upgrade);
        }
        if let Some(caution) = &facts.caution {
            self.banner(ui, Tone::Warn, None, caution);
        }
    }

    /// The space the install needs and the space the drive has, with a bar.
    fn space(&self, ui: &mut Ui, facts: &FolderFacts) {
        let p = self.p;
        card(&p).inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let line = |ui: &mut Ui, name: Key, value: String| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(name.text()).color(p.muted));
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| ui.label(RichText::new(value).font(self.bold(14.0))));
                });
            };
            line(ui, Key::SpaceRequired, size_text(facts.required));
            if let Some(free) = facts.free {
                line(ui, Key::SpaceFree, size_text(free));
                let share = if free == 0 { 1.0 } else { (facts.required as f64 / free as f64).clamp(0.0, 1.0) as f32 };
                let (track, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
                ui.painter().rect_filled(track, 3, p.line);
                let used = Rect::from_min_size(track.min, vec2((track.width() * share).max(6.0), track.height()));
                ui.painter().rect_filled(used, 3, if facts.required > free { p.bad } else { p.accent });
            }
        });
    }

    fn tasks(&mut self, ui: &mut Ui) {
        self.header(ui, Key::TasksTitle.text(), Some(Key::TasksSub.text()));
        let can_associate = self.wizard.can_associate;
        let mut choices = [
            (self.wizard.add_path, Key::TaskPath, Key::TaskPathHint),
            (self.wizard.menu, Key::TaskMenu, Key::TaskMenuHint),
            (self.wizard.desktop, Key::TaskDesktop, Key::TaskDesktopHint),
            (self.wizard.associate, Key::TaskAssociate, Key::TaskAssociateHint),
        ];
        let shown = if can_associate { 4 } else { 3 };
        for (on, title, hint) in choices.iter_mut().take(shown) {
            self.check_card(ui, on, title.text(), Some(hint.text()));
            ui.add_space(2.0);
        }
        let w = &mut self.wizard;
        (w.add_path, w.menu, w.desktop, w.associate) = (choices[0].0, choices[1].0, choices[2].0, choices[3].0);
    }

    fn ready(&mut self, ui: &mut Ui) {
        self.header(ui, Key::ReadyTitle.text(), Some(Key::ReadySub.text()));
        let p = self.p;
        let folder = self.wizard.folder();
        let facts = self.wizard.folder_facts(&ThisMachine);
        let tasks = self.wizard.chosen_tasks();
        card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::ScrollArea::vertical().auto_shrink([false, true]).max_height(ui.available_height() - 30.0).show(ui, |ui| {
                let heading = |ui: &mut Ui, key: Key| {
                    ui.label(RichText::new(key.text()).font(self.bold(12.5)).color(p.muted));
                };
                ui.spacing_mut().item_spacing.y = 4.0;
                heading(ui, Key::ReadyFolder);
                ui.horizontal(|ui| {
                    let (spot, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                    glyph(ui.painter(), Glyph::Folder, spot.center(), 18.0, p.accent);
                    ui.add(Label::new(RichText::new(folder.display().to_string()).monospace().color(p.ink)).truncate());
                });
                if let Some(upgrade) = facts.upgrade_note() {
                    ui.label(RichText::new(upgrade).small().color(p.muted));
                }
                ui.add_space(8.0);
                heading(ui, Key::ReadyTasks);
                if tasks.is_empty() {
                    ui.label(RichText::new(Key::ReadyNoTasks.text()).color(p.muted));
                }
                for task in tasks {
                    ui.horizontal(|ui| {
                        let (spot, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                        glyph(ui.painter(), Glyph::Tick, spot.center(), 18.0, p.good);
                        ui.label(task);
                    });
                }
                ui.add_space(8.0);
                heading(ui, Key::SpaceRequired);
                ui.label(size_text(facts.required));
            });
        });
    }

    fn remove(&mut self, ui: &mut Ui) {
        self.header(ui, Key::RemoveTitle.text(), None);
        let p = self.p;
        ui.add(Label::new(RichText::new(Key::RemoveBody.text()).color(p.muted)).wrap());
        ui.add_space(4.0);
        card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (spot, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                glyph(ui.painter(), Glyph::Folder, spot.center(), 18.0, p.accent);
                ui.add(Label::new(RichText::new(self.wizard.folder().display().to_string()).monospace()).truncate());
            });
        });
        ui.add_space(4.0);
        self.banner(ui, Tone::Info, None, Key::RemoveKeeps.text());
    }

    /// A bar that fills to `fraction`, or, without one, a band that sweeps across.
    fn bar(&self, ui: &mut Ui, fraction: Option<f32>, label: &str) {
        let p = self.p;
        let (track, response) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
        response.widget_info(|| WidgetInfo::labeled(Role::ProgressIndicator, true, label));
        let painter = ui.painter();
        painter.rect_filled(track, 4, p.line);
        match fraction {
            Some(f) if f > 0.0 => {
                painter.rect_filled(Rect::from_min_size(track.min, vec2((track.width() * f).max(8.0), track.height())), 4, p.accent);
            }
            Some(_) => {}
            None => {
                let t = (ui.input(|i| i.time) * 0.8).fract() as f32;
                let band = track.width() * 0.3;
                let x = track.min.x - band + (track.width() + band) * t;
                let lit = Rect::from_min_max(pos2(x.max(track.min.x), track.min.y), pos2((x + band).min(track.max.x), track.max.y));
                painter.rect_filled(lit, 4, p.accent);
                ui.ctx().request_repaint();
            }
        }
    }

    fn working(&mut self, ui: &mut Ui) {
        let install = self.wizard.mode == Mode::Install;
        let (title, sub) = if install { (Key::InstallingTitle, Key::InstallingSub) } else { (Key::RemovingTitle, Key::RemovingSub) };
        self.header(ui, title.text(), Some(sub.text()));
        let p = self.p;
        let cancelling = self.cancel.load(Ordering::Relaxed);
        let (now, dt) = ui.input(|i| (i.time, i.stable_dt.min(0.1)));
        // the bar eases toward the engine's figure instead of jumping
        self.shown_fraction += (self.fraction - self.shown_fraction) * (dt * 10.0).min(1.0);
        if (self.fraction - self.shown_fraction).abs() < 0.002 {
            self.shown_fraction = self.fraction;
        }
        ui.ctx().request_repaint();
        let rows = work_steps(self.wizard.mode);
        let current = rows.iter().position(|k| *k == self.step).unwrap_or(0);
        card(&p).inner_margin(Margin::symmetric(16, 14)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            for (i, key) in rows.iter().enumerate() {
                ui.horizontal(|ui| {
                    let (spot, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                    let painter = ui.painter();
                    let c = spot.center();
                    let state = if i < current {
                        painter.circle_filled(c, 10.0, p.good);
                        glyph(painter, Glyph::Tick, c, 17.0, Color32::WHITE);
                        Key::StateDone
                    } else if i == current {
                        let colour = if cancelling { p.warn } else { p.accent };
                        painter.circle_stroke(c, 9.0, Stroke::new(2.2, p.line));
                        let turn = (now * 4.0) as f32;
                        arc(painter, c, 9.0, turn, turn + 1.9, Stroke::new(2.2, colour));
                        Key::StateNow
                    } else {
                        painter.circle_stroke(c, 9.0, Stroke::new(1.5, p.edge));
                        Key::StateWaiting
                    };
                    let (font, colour) = if i == current { (self.bold(14.0), p.ink) } else if i < current { (FontId::proportional(14.0), p.muted) } else { (FontId::proportional(14.0), p.faint) };
                    let response = ui.label(RichText::new(key.text()).font(font).color(colour));
                    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, format!("{}: {}", key.text(), state.text())));
                });
                let extracting = install && *key == Key::StepExtract && i <= current;
                if extracting {
                    ui.horizontal(|ui| {
                        ui.add_space(30.0);
                        ui.vertical(|ui| {
                            let percent = format!("{:.0}%", self.shown_fraction * 100.0);
                            self.bar(ui, Some(self.shown_fraction.clamp(0.0, 1.0)), &fill(Key::Progress.text(), &percent));
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(percent).font(self.bold(12.5)).color(p.accent));
                                ui.add(Label::new(RichText::new(&self.file).small().color(p.faint)).truncate());
                            });
                        });
                    });
                }
                if !install {
                    ui.horizontal(|ui| {
                        ui.add_space(30.0);
                        ui.vertical(|ui| self.bar(ui, None, Key::StepRemove.text()));
                    });
                }
                if i + 1 < rows.len() {
                    ui.add_space(4.0);
                }
            }
        });
        if cancelling {
            ui.add_space(4.0);
            self.banner(ui, Tone::Warn, Some(Key::CancellingTitle.text()), Key::Cancelling.text());
        }
    }

    /// The badge and the title of the last page.
    fn verdict(&self, ui: &mut Ui, tone: Tone, title: Key, sub: Option<&str>) {
        let (soft, _, sign, _) = tone_colours(&self.p, tone);
        let mark = match tone {
            Tone::Good => Glyph::Tick,
            Tone::Bad => Glyph::Cross,
            Tone::Warn | Tone::Info => Glyph::Bang,
        };
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let (spot, _) = ui.allocate_exact_size(vec2(48.0, 48.0), Sense::hover());
            badge(ui.painter(), spot.center(), 24.0, mark, soft, sign);
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(title.text()).font(self.bold(22.0)).color(self.p.ink));
                if let Some(sub) = sub {
                    ui.add(Label::new(RichText::new(sub).color(self.p.muted)).wrap());
                }
            });
        });
        ui.add_space(12.0);
    }

    /// A button sized to its label in a row that flows left to right.
    fn flow_button(&self, ui: &mut Ui, label: &str, weight: Weight) -> bool {
        let (rect, _) = ui.allocate_exact_size(vec2(self.button_width(ui, label), BUTTON.y), Sense::hover());
        self.button(ui, rect, label, weight, true)
    }

    /// A command to type, what it does, and a button that copies it.
    fn command(&mut self, ui: &mut Ui, line: &str, what: Key) {
        let p = self.p;
        let now = ui.input(|i| i.time);
        let copied = self.copied.as_ref().is_some_and(|(c, at)| c == line && now - at < 1.6);
        if copied {
            ui.ctx().request_repaint_after(Duration::from_millis(400));
        }
        let label = if copied { Key::Copied } else { Key::Copy }.text();
        let width = ui.available_width();
        ui.horizontal(|ui| {
            let copy_width = self.button_width(ui, Key::Copied.text()) - 24.0;
            ui.vertical(|ui| {
                ui.set_width(width - copy_width - 12.0);
                ui.spacing_mut().item_spacing.y = 2.0;
                egui::Frame::new().fill(p.soft).stroke(Stroke::new(1.0, p.line)).corner_radius(6).inner_margin(Margin::symmetric(8, 4)).show(ui, |ui| {
                    ui.add(Label::new(RichText::new(line).monospace().color(p.ink)).truncate());
                });
                ui.label(RichText::new(what.text()).small().color(p.muted));
            });
            let (rect, _) = ui.allocate_exact_size(vec2(copy_width, 30.0), Sense::hover());
            if self.button(ui, rect, label, Weight::Plain, true) {
                ui.ctx().copy_text(line.to_string());
                self.copied = Some((line.to_string(), now));
            }
        });
    }

    fn finished(&mut self, ui: &mut Ui) {
        let install = self.wizard.mode == Mode::Install;
        let p = self.p;
        match self.wizard.outcome.clone() {
            Some(Ok(())) if install => {
                self.verdict(ui, Tone::Good, Key::DoneTitle, Some(&fill(Key::DoneBody.text(), engine::VERSION)));
                let dir = self.wizard.folder();
                let qb = compiler_command(self.wizard.add_path, &dir);
                ui.label(RichText::new(Key::NextSteps.text()).font(self.bold(14.0)));
                if !self.wizard.add_path {
                    ui.label(RichText::new(Key::DoneNoPath.text()).small().color(p.muted));
                } else if let Some(note) = platform::off_path() {
                    ui.label(RichText::new(note).small().color(p.muted));
                }
                card(&p).inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    self.command(ui, &format!("{qb} --version"), Key::NextVersion);
                    ui.add_space(2.0);
                    self.command(ui, &format!("{qb} web prog.bas"), Key::NextWeb);
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let examples = dir.join("examples");
                    if examples.is_dir() && self.flow_button(ui, Key::OpenExamples.text(), Weight::Plain) {
                        platform::open(&examples);
                    }
                    if self.flow_button(ui, Key::OpenFolder.text(), Weight::Plain) {
                        platform::open(&dir);
                    }
                    let readme = dir.join("README.md");
                    if readme.is_file() && self.flow_button(ui, Key::OpenReadme.text(), Weight::Plain) {
                        platform::open(&readme);
                    }
                });
                if !self.notes.is_empty() {
                    // files kept under a new name, another qb first on PATH
                    ui.add_space(4.0);
                    let warned = self.notes.iter().any(|l| l.starts_with("Warning:"));
                    egui::ScrollArea::vertical().max_height(ui.available_height()).show(ui, |ui| {
                        self.banner(ui, if warned { Tone::Warn } else { Tone::Info }, None, &self.notes.join("\n"));
                    });
                }
            }
            Some(Ok(())) => {
                self.verdict(ui, Tone::Good, Key::RemovedTitle, Some(Key::RemovedBody.text()));
            }
            _ if install && self.bundle.is_none() => {
                self.verdict(ui, Tone::Bad, Key::NoBundleTitle, None);
                self.banner(ui, Tone::Warn, None, Key::NoBundle.text());
            }
            _ if install => {
                let cancelled = self.wizard.cancelled();
                let (tone, title) = if cancelled { (Tone::Warn, Key::CancelledTitle) } else { (Tone::Bad, Key::FailedTitle) };
                self.verdict(ui, tone, title, None);
                // whatever went wrong, the machine is as it was: say that first
                self.banner(ui, Tone::Good, Some(Key::RolledBackTitle.text()), if cancelled { Key::CancelledBody } else { Key::FailedBody }.text());
                self.details(ui);
            }
            _ => {
                self.verdict(ui, Tone::Bad, Key::RemoveFailedTitle, Some(Key::RemoveFailedBody.text()));
                self.details(ui);
            }
        }
    }

    /// What went wrong, word for word, in a box that scrolls, with a button that copies it.
    fn details(&mut self, ui: &mut Ui) {
        let Some(problem) = self.problem.clone() else {
            return;
        };
        let p = self.p;
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(Key::WhatWentWrong.text()).font(self.bold(14.0)));
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                let now = ui.input(|i| i.time);
                let copied = self.copied.as_ref().is_some_and(|(c, at)| *c == problem && now - at < 1.6);
                let label = if copied { Key::Copied } else { Key::CopyDetails }.text();
                let (rect, _) = ui.allocate_exact_size(vec2(self.button_width(ui, Key::CopyDetails.text()) - 16.0, 28.0), Sense::hover());
                if self.button(ui, rect, label, Weight::Plain, true) {
                    ui.ctx().copy_text(problem.clone());
                    self.copied = Some((problem.clone(), now));
                }
            });
        });
        egui::Frame::new().fill(p.soft).stroke(Stroke::new(1.0, p.line)).corner_radius(10).inner_margin(Margin::same(12)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::ScrollArea::vertical().max_height((ui.available_height() - 16.0).max(60.0)).show(ui, |ui| {
                ui.add(Label::new(RichText::new(&problem).monospace().color(p.bad_ink.lerp_to_gamma(p.ink, 0.35))).wrap().selectable(true));
            });
        });
    }

    /// The row of buttons along the bottom, on a band of its own.
    fn buttons(&mut self, ui: &mut Ui, band: Rect, row: Rect) {
        let p = self.p;
        ui.painter().rect_filled(band, 0, p.soft);
        ui.painter().line_segment([band.left_top(), band.right_top()], Stroke::new(1.0, p.line));
        let ctx = ui.ctx().clone();
        let w = &self.wizard;
        let free = self.asking.is_none();
        let mut right = row.max.x;
        let mut place = |width: f32| {
            let rect = Rect::from_min_size(pos2(right - width, row.center().y - BUTTON.y / 2.0), vec2(width, BUTTON.y));
            right -= width + 10.0;
            rect
        };
        let (page, can_next, can_back, can_cancel, label, install) = (w.page, w.can_next(), w.can_back(), w.can_cancel(), w.next_label(), w.mode == Mode::Install);
        if page != Page::Working {
            let rect = place(self.button_width(ui, label.text()));
            if self.button(ui, rect, label.text(), Weight::Primary, free && can_next) {
                self.next(&ctx);
            }
        }
        if install && can_back {
            let rect = place(BUTTON.x);
            if self.button(ui, rect, Key::Back.text(), Weight::Plain, free) {
                self.problem = None;
                self.wizard.back();
            }
        }
        if page != Page::Finished {
            // the way out sits apart, on the left
            let stopping = self.cancel.load(Ordering::Relaxed);
            let rect = Rect::from_min_size(pos2(row.min.x - 12.0, row.center().y - BUTTON.y / 2.0), vec2(88.0, BUTTON.y));
            if self.button(ui, rect, Key::Cancel.text(), Weight::Quiet, free && can_cancel && !stopping) {
                self.cancel(&ctx);
            }
        }
    }

    /// The question over the dimmed page.
    fn question(&mut self, ui: &mut Ui, whole: Rect) {
        let Some(asking) = self.asking.clone() else {
            return;
        };
        let p = self.p;
        // swallow clicks meant for the page below
        ui.allocate_rect(whole, Sense::click());
        ui.painter().rect_filled(whole, 0, p.dim);
        let working = self.wizard.page == Page::Working;
        let (heading, sentence, tone) = match &asking {
            Asking::Exit if working => (Key::ExitTitle, Key::ConfirmCancelWorking.text().to_string(), Tone::Warn),
            Asking::Exit => (Key::ExitTitle, Key::ConfirmCancel.text().to_string(), Tone::Info),
            Asking::Folder(text) => (Key::FolderQuestionTitle, text.clone(), Tone::Warn),
        };
        // A long question (what a setup run as administrator or root means, and a
        // folder that holds files) gets a wider dialog; it scrolls should it still not fit.
        let long = sentence.len() > 200;
        let width = if long { 560.0 } else { 440.0 };
        let inner = width - 56.0;
        let text_height = ui.painter().layout(sentence.clone(), FontId::proportional(14.0), p.ink, inner - 4.0).size().y;
        let height = (28.0 + 30.0 + 10.0 + text_height + 24.0 + BUTTON.y + 24.0).clamp(170.0, whole.height() - 40.0);
        let dialog = Rect::from_center_size(whole.center() - vec2(0.0, 8.0), vec2(width, height));
        let soft = Shadow { offset: [0, 14], blur: 40, spread: 0, color: Color32::from_black_alpha(60) };
        ui.painter().add(soft.as_shape(dialog, CornerRadius::same(16)));
        ui.painter().rect_filled(dialog, 16, p.paper);
        ui.painter().rect_stroke(dialog, 16, Stroke::new(1.0, p.line), StrokeKind::Inside);
        let (soft_fill, _, sign, _) = tone_colours(&p, tone);
        let top = dialog.min + vec2(28.0, 26.0);
        badge(ui.painter(), top + vec2(14.0, 14.0), 15.0, Glyph::Bang, soft_fill, sign);
        ui.painter().text(top + vec2(40.0, 14.0), Align2::LEFT_CENTER, heading.text(), self.bold(17.0), p.ink);
        let text_area = Rect::from_min_max(pos2(dialog.min.x + 28.0, top.y + 42.0), pos2(dialog.max.x - 28.0, dialog.max.y - 24.0 - BUTTON.y - 16.0));
        area(ui, text_area, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.add(Label::new(RichText::new(sentence).color(p.ink)).wrap());
            });
        });
        let no = Rect::from_min_size(dialog.max - vec2(24.0, 22.0) - BUTTON, BUTTON);
        let yes = no.translate(vec2(-(BUTTON.x + 10.0), 0.0));
        let ctx = ui.ctx().clone();
        if self.button(ui, yes, Key::Yes.text(), Weight::Primary, true) {
            self.answer(true, &ctx);
        } else if self.button(ui, no, Key::No.text(), Weight::Plain, true) {
            self.answer(false, &ctx);
        }
    }

    fn keys(&mut self, ctx: &Context) {
        let (enter, escape) = ctx.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
        // a focused button or box takes Enter itself
        let own_enter = self.focus_taken.get();
        if self.asking.is_some() {
            if (enter && !own_enter) || escape {
                self.answer(enter, ctx);
            }
        } else if enter && !own_enter && self.wizard.can_next() && self.wizard.page != Page::Working {
            self.next(ctx);
        } else if escape {
            self.cancel(ctx);
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if !self.shown {
            // only now that the window is up: had it failed to open, the questions
            // would be asked in the console instead
            self.shown = true;
            platform::leave_own_console();
        }
        self.p = if ctx.theme() == Theme::Dark { DARK } else { LIGHT };
        self.read_work();
        if ctx.input(|i| i.viewport().close_requested()) && !self.closing {
            // the close box is Cancel: it asks first, and an install is undone before the window goes
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.cancel(&ctx);
        }
        self.keys(&ctx);
        self.focus_taken.set(false);

        let whole = ui.max_rect();
        ui.painter().rect_filled(whole, 0, self.p.paper);
        let strip = Rect::from_min_size(whole.min, vec2(SIDE, whole.height()));
        let main = Rect::from_min_max(pos2(strip.max.x, whole.min.y), whole.max);
        let band = Rect::from_min_max(pos2(main.min.x, main.max.y - FOOTER), main.max);
        let body = Rect::from_min_max(pos2(main.min.x + PAD, main.min.y + 30.0), pos2(main.max.x - PAD, band.min.y - 16.0));
        let row = Rect::from_min_max(pos2(main.min.x + PAD, band.min.y), pos2(main.max.x - PAD, band.max.y));

        // a new page fades in; a wizard that drives itself is pictured without the fade
        let now = ctx.input(|i| i.time);
        if self.since.0 != self.wizard.page {
            self.since = (self.wizard.page, now);
        }
        let shown = if self.drive.is_some() { 1.0 } else { ((now - self.since.1) as f32 / FADE).clamp(0.0, 1.0) };
        if shown < 1.0 {
            ctx.request_repaint();
        }

        let asking = self.asking.is_some();
        let mut page = ui.new_child(UiBuilder::new().max_rect(whole));
        if asking {
            page.disable();
        }
        self.side(&page, strip);
        let draw: fn(&mut App, &mut Ui) = match self.wizard.page {
            Page::Welcome => App::welcome,
            Page::License => App::license,
            Page::Folder => App::folder,
            Page::Tasks => App::tasks,
            Page::Ready => App::ready,
            Page::Remove => App::remove,
            Page::Working => App::working,
            Page::Finished => App::finished,
        };
        let eased = 1.0 - (1.0 - shown) * (1.0 - shown);
        area(&mut page, body.translate(vec2(0.0, 6.0 * (1.0 - eased))), |ui| {
            ui.set_opacity(eased);
            draw(self, ui);
        });
        self.buttons(&mut page, band, row);
        if asking {
            let mut over = ui.new_child(UiBuilder::new().max_rect(whole));
            self.question(&mut over, whole);
        }
        self.self_drive(&ctx);
    }
}

/// The folder to install into when the user picked `picked`: the folder itself when
/// it is an install or is named for QBNex, else a `QBNex` folder inside it.
fn install_folder_in(picked: PathBuf) -> PathBuf {
    let named = picked.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().contains("qbnex"));
    if named || picked.join(engine::MANIFEST).is_file() { picked } else { picked.join("QBNex") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picked_folder_gets_a_folder_for_qbnex() {
        let base = std::env::temp_dir().join(format!("qbnex-setup-pick-{}", std::process::id()));
        assert_eq!(install_folder_in(base.join("Apps")), base.join("Apps").join("QBNex"));
        assert_eq!(install_folder_in(base.join("my-qbnex")), base.join("my-qbnex"));
        std::fs::create_dir_all(base.join("tools")).unwrap();
        std::fs::write(base.join("tools").join(engine::MANIFEST), "").unwrap();
        assert_eq!(install_folder_in(base.join("tools")), base.join("tools"));
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn the_icon_decodes() {
        let (w, h, rgba) = icon_pixels(64).unwrap();
        assert_eq!((w.max(h), rgba.len()), (64, (w * h * 4) as usize));
    }

    #[test]
    fn the_side_strip_names_the_step_the_wizard_is_on() {
        assert_eq!(steps(Mode::Install, Page::Folder), (&["Welcome", "License", "Location", "Options", "Review", "Install", "Finish"][..], 2));
        assert_eq!(steps(Mode::Install, Page::Finished).1, 6);
        assert_eq!(steps(Mode::Uninstall, Page::Working), (&["Confirm", "Remove", "Finish"][..], 1));
    }

    #[test]
    fn sizes_read_as_megabytes_then_gigabytes() {
        assert_eq!(size_text(1), "1 MB");
        assert_eq!(size_text(40 * 1024 * 1024), "40 MB");
        assert_eq!(size_text(3 * 1024 * 1024 * 1024 / 2), "1.5 GB");
    }

    #[test]
    fn the_next_steps_reach_the_compiler_by_name_or_by_its_path() {
        assert_eq!(compiler_command(true, Path::new("/x")), "qb");
        let spaced = std::env::temp_dir().join("My Apps");
        let line = compiler_command(false, &spaced);
        assert!(line.starts_with(if cfg!(windows) { "& \"" } else { "\"" }) && line.ends_with('"') && line.contains(platform::compiler_name()), "{line}");
        assert!(!compiler_command(false, &std::env::temp_dir().join("apps")).contains(' ') || std::env::temp_dir().to_string_lossy().contains(' '));
    }

    #[test]
    fn the_progress_rows_include_the_step_the_engine_starts_with() {
        assert_eq!(work_steps(Mode::Install)[0], Key::StepPrepare);
        assert_eq!(work_steps(Mode::Uninstall), [Key::StepRemove]);
    }

    #[test]
    fn a_preview_ends_as_asked_and_waits_half_way() {
        struct Count(usize, bool);
        impl Progress for Count {
            fn event(&mut self, _: Event) {
                self.0 += 1;
            }
            fn cancelled(&self) -> bool {
                self.1
            }
        }
        let hold = AtomicU8::new(RELEASED);
        let dir = std::env::temp_dir();
        assert!(pretend(Mode::Install, Ending::Done, &dir, &hold, &mut Count(0, false)).is_ok_and(|notes| !notes.is_empty()));
        assert!(pretend(Mode::Install, Ending::Fail, &dir, &hold, &mut Count(0, false)).is_err_and(|e| e.contains(platform::compiler_name())));
        assert_eq!(pretend(Mode::Install, Ending::Done, &dir, &hold, &mut Count(0, true)), Err(CANCELLED.into()));
        assert_eq!(pretend(Mode::Uninstall, Ending::Done, &dir, &hold, &mut Count(0, false)), Ok(Vec::new()));
    }
}

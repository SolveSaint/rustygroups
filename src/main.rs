//! RustyGroups: named zones on the desktop that group its files or show a folder. An add-on for rustyfiles (a program of its own).
//!
//! A second start reveals the groups. `--new-group` creates one. `--quit` and `--uninstall` end the app.
#![windows_subsystem = "windows"]

mod anim;
mod autostart;
mod config;
mod desktop;
mod desktop_menu;
mod geom;
mod items;
mod lang;
mod layouts;
mod look;
mod material;
mod options;
mod paint;
mod settings;
mod shell_menu;
mod themes;
mod transfer;
#[cfg(test)]
mod window_tests;
mod zorder;

use config::{Member, Zone};
use geom::{Edges, Hit, Layout, Rect};
use items::{wide, Item, Shared};
use lang::t;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::*;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Controls::{EM_LIMITTEXT, EM_SETSEL, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The window class and the "one at a time" name; a test copy has its own, so it runs beside the user's.
fn names() -> (PCWSTR, PCWSTR) {
    if std::env::var_os("RUSTYGROUPS_CONFIG_DIR").is_some() {
        (w!("RustyGroups.Zone.Test"), w!("Local\\RustyGroups.Test"))
    } else {
        (w!("RustyGroups.Zone"), w!("Local\\RustyGroups"))
    }
}
const WM_LIST: u32 = WM_APP + 1;
const WM_OVER: u32 = WM_APP + 2;
const WM_DROPPED: u32 = WM_APP + 3;
const WM_AGAIN: u32 = WM_APP + 4;
/// The name box is done: wParam 1 to keep what was typed.
const WM_NAMED: u32 = WM_APP + 5;
/// The screen is about to show a new picture: the next step of the animation.
const WM_FRAME: u32 = WM_APP + 6;
const WM_NEW_GROUP: u32 = WM_APP + 7;

/// Looks at the order now and then, for a change that came with no event (rustyfiles started again).
const TIMER_SLOW: usize = 1;
/// After an event: rustyfiles moves its desktop a moment after the event we both see, so one look is not enough.
const TIMER_SETTLE: usize = 2;
/// The pointer came over a rolled up or hidden zone: it opens if the pointer is still there a moment later.
const TIMER_PEEK: usize = 3;
/// Runs while such a zone is open, and closes it once the pointer has left.
const TIMER_AWAY: usize = 4;
/// Looks whether rustyfiles' look has changed.
const TIMER_LOOK: usize = 5;
/// Nothing has happened to the zone for a while: its glass goes to rest.
const TIMER_REST: usize = 6;
/// Glass at rest looks at the screen again: another wallpaper, say, comes without an event we could count on.
const TIMER_FRESH: usize = 7;
/// Only the selected group checks for desktop clicks that produce no shell selection event.
const TIMER_SELECTION: usize = 8;
/// Long enough for the engine to start and for windows to finish opening and closing.
const REST_AFTER: u32 = 2500;

const MENU_OPEN: usize = 1;
const MENU_CHOOSE: usize = 2;
const MENU_QUIT: usize = 3;
const MENU_GROUP: usize = 4;
const MENU_NAME: usize = 6;
const MENU_ROLL: usize = 7;
const MENU_HIDE: usize = 8;
const MENU_NEW: usize = 9;
const MENU_DELETE: usize = 10;
const MENU_START: usize = 11;
const MENU_AUTO: usize = 12;
const MENU_ENGLISH: usize = 13;
const MENU_ROMANIAN: usize = 14;
/// Plus the place in the list of what can be added.
const MENU_ADD: usize = 2000;

enum Press {
    Move { from: POINT, start: Rect },
    Scroll { grab: i32 },
    Divider { x: i32, col: i32, field: usize, widths: [i32; 3] },
    Size { from: POINT, start: Rect, edges: Edges },
    Item { from: POINT, index: usize },
}

/// One zone and its window.
struct App {
    hwnd: isize,
    cfg: Zone,
    /// It groups files (not: shows a folder); shared with its drop target.
    grouping: Rc<Cell<bool>>,
    shared: Shared,
    stop: Arc<AtomicBool>,
    items: Vec<Item>,
    measured: Option<(String, i32, bool, i32)>,
    cells: Vec<usize>,
    note: Option<String>,
    hover: Option<usize>,
    selected: Option<usize>,
    deleting: Option<PathBuf>,
    drop: bool,
    /// Where the dragged item would go.
    mark: Option<Rect>,
    scroll: i32,
    /// The size of the desktop's pictures.
    icon: i32,
    under: material::Under,
    joins: geom::Contacts,
    press: Option<Press>,
    settle: u32,
    motion: anim::Motion,
    /// A rolled up or hidden zone is open for now.
    peek: bool,
    /// It was just closed by the user with the pointer on it: it does not open again before the pointer has left.
    wait: bool,
    /// How many more looks a zone stays open without the pointer (shown at the start, so the user sees where it is).
    linger: u32,
    menu: bool,
    shell_handler: Option<Rc<shell_menu::Handler>>,
    /// The name box, while it is open.
    edit: Option<HWND>,
}

/// What is written to the file. Kept apart from the zones' states, so that one zone can save while it is being changed.
struct Store {
    dir: PathBuf,
    zones: Vec<(isize, Zone)>,
}

thread_local! {
    static ZONES: RefCell<Vec<App>> = const { RefCell::new(Vec::new()) };
    static RELOAD:RefCell<Option<Vec<Zone>>>=const{RefCell::new(None)};
    static STORE: RefCell<Store> = const { RefCell::new(Store { dir: PathBuf::new(), zones: Vec::new() }) };
}

/// Runs `f` on a zone's state. Never call Windows functions that send messages back from inside `f`.
fn with<R>(hwnd: HWND, f: impl FnOnce(&mut App) -> R) -> Option<R> {
    ZONES.with(|z| z.try_borrow_mut().ok().and_then(|mut z| z.iter_mut().find(|a| a.hwnd == hwnd.0 as isize).map(f)))
}

fn windows() -> Vec<HWND> {
    ZONES.with(|z| z.try_borrow().map(|z| z.iter().map(|a| HWND(a.hwnd as *mut _)).collect()).unwrap_or_default())
}

/// Repaint only zones whose exposed sides changed, including the old neighbour
/// when two zones come apart. Use actual visible heights during a roll.
fn refresh_joins() {
    let all = windows();
    let rects: Vec<_> = all.iter().filter_map(|&h| with(h, |a| a.visible(scale(h)))).collect();
    for (h, &r) in all.into_iter().zip(&rects) {
        let joins = geom::contacts(r, area(r), &rects);
        with(h, |a| {
            if a.joins != joins {
                a.joins = joins;
                a.draw(h);
            }
        });
    }
}

/// Whether `hwnd` is a zone of ours that groups files.
pub fn groups(hwnd: HWND) -> bool {
    with(hwnd, |a| a.grouping.get()).unwrap_or(false)
}

fn write(s: &Store) {
    if let Err(e) = config::save(&s.dir, &s.zones.iter().map(|(_, z)| z).collect::<Vec<_>>()) {
        log(&format!("config.json: {e}"));
    }
}

pub fn log(s: &str) {
    use std::io::Write;
    if let Some(d) = config::dir() {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(d.join("rustygroups.log")) {
            let _ = writeln!(f, "{s}");
        }
    }
}

fn scale(hwnd: HWND) -> f32 {
    unsafe { GetDpiForWindow(hwnd).max(96) as f32 / 96.0 }
}

impl App {
    fn layout(&self, scale: f32) -> Layout {
        let o = &self.cfg.options;
        let icon = o.icon.unwrap_or(self.icon).clamp(16, 128);
        let icon = if o.view == options::View::Icons { icon } else { icon.min(96) };
        let mut l = Layout {
            w: self.cfg.w,
            h: self.cfg.h,
            scale,
            icon,
            text: o.font_size.map(|n| n.clamp(8, 32) * 100 / 12).unwrap_or(look::now().percent),
            count: self.items.len(),
            scroll: self.scroll,
            columns: o.columns.unwrap_or([200, 75, 150]),
            desktop_line: if o.desktop_labels { paint::labels::line(scale) } else { None },
            name_width: self.measured.as_ref().map_or(0, |(_, _, _, width)| *width),
            manual: match o.view {
                options::View::List => o.list_width.map(|w| [w, 0, 0]),
                options::View::Details => o.manual_details,
                options::View::Icons => None,
            },
            column_height: o.column_height.unwrap_or(20),
            bottom: o.bottom,
            locked: o.locked,
            view: o.view,
            gap: o.gap,
            vertical_padding: config::vertical_padding(),
            custom_width: o.cell_width,
            header: o.title_height,
        };
        if o.custom_grid() {
            if let Some(max) = self.cells.iter().max() {
                l.count = *max + 1;
            }
        }
        l.h = l.title_h() + ((l.h - l.title_h()) as f32 * self.motion.open()).round() as i32;
        l.scroll = l.scroll.clamp(0, l.max_scroll());
        l
    }
    fn visible(&self, scale: f32) -> Rect {
        visible_rect(self.cfg.rect(), self.layout(scale).h, &self.cfg.options)
    }
    /// Puts the items `paths` before the item that is now at place `at`, in the picture at once.
    fn arrange(&mut self, paths: &[PathBuf], at: usize) {
        let before = self.items.iter().skip(at).map(|i| i.path.clone()).find(|p| !paths.iter().any(|q| config::same(p, q)));
        for p in paths {
            config::place(&mut self.cfg.members, p, before.as_deref());
        }
        let members = &self.cfg.members;
        self.items.sort_by_key(|i| members.iter().position(|m| m.path == i.path));
        (self.hover, self.selected) = (None, None);
    }
    /// Its height when the pointer is away.
    fn rest(&self, scale: f32) -> i32 {
        if self.cfg.rolled {
            self.layout(scale).title_h()
        } else {
            self.cfg.h
        }
    }
    fn collapsed(&self) -> bool {
        self.cfg.rolled && !self.peek
    }
    fn ghost(&self) -> bool {
        self.cfg.autohide && !self.peek
    }
    /// Opens a rolled up or hidden zone for as long as the pointer stays.
    fn open(&mut self, hwnd: HWND) {
        if self.collapsed() || self.ghost() {
            self.peek = true;
            self.draw(hwnd);
            unsafe { SetTimer(hwnd, TIMER_AWAY, 300, None) };
        }
    }
    /// After a choice of the user's: shows its effect at once, though the pointer is still on the zone.
    fn close(&mut self, hwnd: HWND) {
        self.peek = false;
        self.linger = 0;
        self.draw(hwnd);
        self.wait = under_pointer(hwnd);
        if self.wait {
            track(hwnd);
        }
        self.save();
    }
    fn draw(&mut self, hwnd: HWND) {
        // whatever changed, the picture moves to the new state from where it is now
        let on = |b: bool| if b { 1.0 } else { 0.0 };
        self.motion.aim(on(!self.collapsed()), on(!self.ghost()), hwnd, WM_FRAME);
        let look = self.cfg.options.styled(&look::now());
        if self.cfg.options.view != options::View::Icons {
            let layout = self.layout(scale(hwnd));
            let native = layout.desktop_line.is_some();
            let size = if native { layout.px(96) } else { layout.with_text(0, 12) };
            if !self.measured.as_ref().is_some_and(|(face, n, desktop, _)| face == &look.font && *n == size && *desktop == native) {
                let width = layout
                    .desktop_line
                    .and_then(|_| paint::labels::widest(&self.items, layout.scale))
                    .unwrap_or_else(|| paint::widest_name(&self.items, &look.font, layout.with_text(0, 12)));
                self.measured = Some((look.font.clone(), size, native, width));
            }
        }
        self.cells = self.cfg.options.cells(&self.items, self.layout(scale(hwnd)).cols() as usize);
        let layout = self.layout(scale(hwnd));
        self.scroll = layout.scroll;
        let empty =
            self.items.is_empty().then_some(t("Drop files, folders or shortcuts here", "Trage aici fișiere, foldere sau scurtături"));
        let (opacity, place) = (self.cfg.opacity.min(100) as f32 / 100.0, visible_rect(self.cfg.rect(), layout.h, &self.cfg.options));
        let radius = paint::corner_radius(&layout, &self.cfg.options, true);
        let material = !cfg!(test) && self.under.ready(hwnd, &look, radius);
        paint::show(
            hwnd,
            &paint::Scene {
                at: (place.x, place.y),
                joins: &self.joins,
                options: &self.cfg.options,
                opacity,
                material,
                seen: self.motion.seen(),
                content: self.motion.open(),
                layout,
                look: &look,
                title: &self.cfg.title,
                items: &self.items,
                cells: &self.cells,
                note: self.note.as_deref().or(empty),
                hover: self.hover,
                selected: self.selected,
                drop: self.drop,
                mark: self.mark,
            },
        );
        if material {
            self.under.place(hwnd, place, opacity * self.motion.seen());
            self.stir(hwnd);
        }
    }
    /// Something changed at or behind the zone: glass follows the screen for a moment.
    fn stir(&mut self, hwnd: HWND) {
        self.under.rest(false);
        if self.under.restless() {
            unsafe { SetTimer(hwnd, TIMER_REST, REST_AFTER, None) };
        }
    }
    fn watch(&mut self, hwnd: HWND) {
        self.stop.store(true, Ordering::Relaxed);
        // a list of its own for each watch: a late answer about the old folder goes nowhere
        self.shared = Arc::new(Mutex::new(Ok(Vec::new())));
        let icon = self.layout(scale(hwnd)).icon();
        self.grouping.set(self.cfg.folder.is_none());
        let source = match &self.cfg.folder {
            Some(f) => items::Source::Folder(f.clone(), self.cfg.options.folder_icons()),
            None => {
                let files: Vec<PathBuf> = self.cfg.members.iter().map(|m| m.path.clone()).collect();
                let mut watch = desktop::folders();
                watch.extend(files.iter().filter(|f| !desktop::is_system(f)).filter_map(|f| f.parent()).map(Path::to_path_buf));
                watch.sort();
                watch.dedup();
                items::Source::Files { files, watch }
            }
        };
        self.stop = items::watch(source, icon, hwnd, WM_LIST, self.shared.clone());
    }
    /// Hides the grouped files on the desktop; gives the ones that could not be. Also brings back in line a shortcut that a
    /// program's update wrote anew.
    fn conceal(&mut self) -> Vec<PathBuf> {
        if self.cfg.folder.is_some() || self.stop.load(Ordering::Relaxed) {
            return Vec::new();
        }
        let folders = desktop::folders();
        let mut todo = Vec::new();
        for m in &mut self.cfg.members {
            if m.display_only || self.deleting.as_ref() == Some(&m.path) || !desktop::is_on(&m.path, &folders) {
                continue;
            }
            if desktop::is_hidden(&m.path) == Some(false) {
                (m.ours, m.system) = (true, desktop::has_system(&m.path));
                todo.push(m.path.clone());
            } else if m.ours && desktop::is_covered(&m.path) == Some(false) {
                // hidden by a version before 0.8.1
                todo.push(m.path.clone());
            }
        }
        if !todo.is_empty() {
            // written down first: if we are ended half way, the next start or `--quit` still knows what to show again
            self.save();
        }
        todo.retain(|p| !desktop::hide(p));
        todo
    }
    fn release(&mut self, path: &Path) {
        if let Some(i) = self.cfg.members.iter().position(|m| config::same(&m.path, path)) {
            let m = self.cfg.members.remove(i);
            if m.ours {
                desktop::show(&m.path, m.system);
            }
            self.save();
        }
    }
    fn save(&self) {
        STORE.with(|s| {
            let mut s = s.borrow_mut();
            if let Some((_, z)) = s.zones.iter_mut().find(|(h, _)| *h == self.hwnd) {
                *z = self.cfg.clone();
                write(&s);
            }
        });
    }
}

/// Theme and DPI changes never override manually sized windows.
fn follow_look() {
    let Some(new) = look::changed() else { return };
    look::set(new);
    lang::apply();
    for h in windows() {
        with(h, |a| a.draw(h));
    }
}

/// Shows on the desktop again everything we hid.
fn reveal(cfg: &mut Zone) {
    for m in cfg.members.iter_mut().filter(|m| m.ours) {
        if desktop::show(&m.path, m.system) {
            m.ours = false;
        }
    }
}

/// Hides what was just grouped and says so when Windows does not allow it.
fn conceal_and_tell(hwnd: HWND) {
    let failed = with(hwnd, |a| a.conceal()).unwrap_or_default();
    if !failed.is_empty() {
        let names = failed.iter().map(|p| items::name(p)).collect::<Vec<_>>().join(", ");
        let zone = hwnd.0 as isize;
        std::thread::spawn(move || {
            let ask = if lang::romanian() {
                format!(
                "{names}\n\nEste pe desktopul comun al tuturor utilizatorilor, iar Windows nu te lasă să o ascunzi de acolo fără acordul \
                 administratorului.\n\nCeri acordul acum? Se dă o singură dată și îți permite doar să schimbi atributele acestei \
                 scurtături (de exemplu „ascuns”). Cât timp e în zonă, scurtătura nu se vede pe desktop la niciun utilizator.\n\n\
                 Dacă alegi Nu, apare și în zonă, și pe desktop."
            )
            } else {
                format!(
                "{names}\n\nIt is on the desktop all users share, and Windows does not let you hide it there without the consent of the \
                 administrator.\n\nAsk for it now? It is given once and only lets you change the attributes of this shortcut (such as \
                 \"hidden\"). While it is in a group, no user sees the shortcut on the desktop.\n\n\
                 If you choose No, it shows in the group and on the desktop."
            )
            };
            let ask = wide(ask);
            let yes = unsafe {
                MessageBoxW(None, PCWSTR(ask.as_ptr()), w!("RustyGroups"), MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND) == IDYES
            };
            if !yes {
                return;
            }
            if desktop::ask_for_attributes(&failed) {
                // the zone looks again, and hides what it now can
                unsafe {
                    let _ = PostMessageW(HWND(zone as *mut _), WM_LIST, WPARAM(0), LPARAM(0));
                }
            } else {
                fail(&format!(
                    "{names}\n\n{}",
                    t(
                        "The consent was not given. It stays in the group and on the desktop.",
                        "Acordul nu a fost dat. Rămâne și în zonă, și pe desktop."
                    )
                ));
            }
        });
    }
}

fn point(lp: LPARAM) -> POINT {
    POINT { x: lp.0 as i16 as i32, y: (lp.0 >> 16) as i16 as i32 }
}

fn cursor() -> POINT {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    p
}

fn hit(hwnd: HWND, p: POINT) -> Hit {
    hit_at(hwnd, p, false)
}

fn hit_at(hwnd: HWND, p: POINT, context: bool) -> Hit {
    with(hwnd, |a| {
        let mut layout = a.layout(scale(hwnd));
        // The resize strip is only for left-button drags. Right-clicks use the entire title bar.
        layout.locked |= context;
        let h = layout.hit(p.x, p.y);
        if let Hit::Item(cell) = h {
            if a.cfg.options.custom_grid() {
                return a.cells.iter().position(|p| *p == cell).map(Hit::Item).unwrap_or(Hit::Empty);
            }
        }
        if a.motion.open() < 1.0 {
            h.rolled()
        } else {
            h
        }
    })
    .unwrap_or(Hit::Empty)
}

// External drops on virtual desktop icons should never move files into the displayed folder.
fn over_system_icon(hwnd: HWND, mut p: POINT) -> bool {
    unsafe {
        let _ = ScreenToClient(hwnd, &mut p);
    }
    if let Hit::Item(i) = hit(hwnd, p) {
        return with(hwnd, |a| a.items.get(i).is_some_and(|item| desktop::is_system(&item.path))).unwrap_or(false);
    }
    false
}
fn under_pointer(hwnd: HWND) -> bool {
    unsafe { WindowFromPoint(cursor()) == hwnd }
}

/// Asks for a WM_MOUSELEAVE.
fn track(hwnd: HWND) {
    unsafe {
        let mut t =
            TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
        let _ = TrackMouseEvent(&mut t);
    }
}

/// The box for a new name, over the title. A window of its own: a zone drawn with per-pixel transparency shows no child windows.
fn rename(hwnd: HWND) {
    let s = scale(hwnd);
    let px = |v: i32| (v as f32 * s).round() as i32;
    let Some((r, l, title)) = with(hwnd, |a| (a.visible(s), a.layout(s), a.cfg.title.clone())) else { return };
    let face = wide(&look::now().font);
    let text = wide(title);
    unsafe {
        let style = WS_POPUP | WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL as u32);
        let (x, y, w, h) =
            (r.x + px(8), r.y + if l.bottom { r.h - l.title_h() } else { 0 } + px(4), (r.w - px(16)).max(px(160)), l.title_h() - px(8));
        let Ok(e) =
            CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, w!("EDIT"), PCWSTR(text.as_ptr()), style, x, y, w, h, None, None, None, None)
        else {
            return;
        };
        let font = CreateFontW(
            -l.with_text(0, 13),
            0,
            0,
            0,
            FW_SEMIBOLD.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            0,
            0,
            CLEARTYPE_QUALITY.0 as u32,
            0,
            PCWSTR(face.as_ptr()),
        );
        SendMessageW(e, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
        SendMessageW(e, EM_LIMITTEXT, WPARAM(60), LPARAM(0));
        let _ = SetWindowSubclass(e, Some(edit_proc), 1, hwnd.0 as usize);
        with(hwnd, |a| a.edit = Some(e));
        let _ = ShowWindow(e, SW_SHOW);
        let _ = SetForegroundWindow(e);
        let _ = SetFocus(e);
        SendMessageW(e, EM_SETSEL, WPARAM(0), LPARAM(-1));
    }
}

unsafe extern "system" fn edit_proc(e: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, zone: usize) -> LRESULT {
    // told by a message: the box is not to be destroyed from inside its own procedure
    let done = |keep: usize| {
        let _ = PostMessageW(HWND(zone as *mut _), WM_NAMED, WPARAM(keep), LPARAM(0));
    };
    match msg {
        WM_KEYDOWN if wp.0 == VK_RETURN.0 as usize => done(1),
        WM_KEYDOWN if wp.0 == VK_ESCAPE.0 as usize => done(0),
        // (the characters of the two keys would only beep)
        WM_CHAR if wp.0 == 13 || wp.0 == 27 => {}
        WM_KILLFOCUS => {
            done(1);
            return DefSubclassProc(e, msg, wp, lp);
        }
        WM_NCDESTROY => {
            let font = SendMessageW(e, WM_GETFONT, WPARAM(0), LPARAM(0));
            let r = DefSubclassProc(e, msg, wp, lp);
            let _ = DeleteObject(HGDIOBJ(font.0 as *mut _));
            return r;
        }
        _ => return DefSubclassProc(e, msg, wp, lp),
    }
    LRESULT(0)
}

fn named(hwnd: HWND, keep: bool) {
    let Some(e) = with(hwnd, |a| a.edit.take()).flatten() else { return };
    unsafe {
        let mut buf = [0u16; 128];
        let n = GetWindowTextW(e, &mut buf) as usize;
        let _ = DestroyWindow(e);
        let name = String::from_utf16_lossy(&buf[..n]).trim().to_string();
        if keep && !name.is_empty() {
            with(hwnd, |a| {
                a.cfg.title = name;
                a.save();
                a.draw(hwnd);
            });
        }
    }
}

fn visible_rect(r: Rect, height: i32, options: &options::Options) -> Rect {
    if r.h == height {
        return r;
    }
    let (work, screen) = monitor_bounds(r);
    r.visible(height, r.collapses_down(work, screen, options))
}

/// The nearest monitor's work area.
fn area(r: Rect) -> Rect {
    monitor_bounds(r).0
}

fn monitor_bounds(r: Rect) -> (Rect, Rect) {
    unsafe {
        let m = MonitorFromRect(&RECT { left: r.x, top: r.y, right: r.x + r.w, bottom: r.y + r.h }, MONITOR_DEFAULTTONEAREST);
        let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(m, &mut i);
        let rect = |a: RECT| Rect { x: a.left, y: a.top, w: a.right - a.left, h: a.bottom - a.top };
        (rect(i.rcWork), rect(i.rcMonitor))
    }
}

/// Opens an item; a folder goes straight to rustyfiles when it is installed.
fn open(path: &Path, is_dir: bool) {
    if let Some(icon) = desktop::SYSTEM.into_iter().find(|p| config::same(Path::new(p), path)) {
        let arg = wide(format!("shell:{icon}"));
        unsafe {
            ShellExecuteW(None, PCWSTR::null(), w!("explorer.exe"), PCWSTR(arg.as_ptr()), PCWSTR::null(), SW_SHOWNORMAL);
        }
        return;
    }
    if is_dir && !desktop::is_system(path) {
        let exe = std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join(r"rustyfiles\current\rustyfiles.exe"));
        if let Some(exe) = exe.filter(|e| e.is_file()) {
            if std::process::Command::new(exe).arg(path).spawn().is_ok() {
                return;
            }
        }
    }
    let p = wide(path);
    unsafe {
        ShellExecuteW(None, PCWSTR::null(), PCWSTR(p.as_ptr()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}

fn choose_folder(hwnd: HWND) -> Option<PathBuf> {
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL).ok()?;
        d.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        d.Show(hwnd).ok()?;
        let p = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}

fn entry(m: HMENU, flags: MENU_ITEM_FLAGS, id: usize, text: &str) {
    let t = wide(text);
    unsafe {
        let _ = AppendMenuW(m, flags, id, PCWSTR(t.as_ptr()));
    }
}

// Groups use WS_EX_NOACTIVATE, so a desktop click need not send WM_KILLFOCUS.
fn clear_selection(except: Option<HWND>) {
    for h in windows() {
        if Some(h) != except {
            with(h, |a| {
                if !a.menu && a.selected.take().is_some() {
                    a.hover = None;
                    a.draw(h);
                }
            });
        }
    }
}

fn select_group_item(hwnd: HWND) {
    // The shell pumps messages. Don't hold a borrow of ZONES across this call.
    if !cfg!(test) || std::env::var_os("RG_TEST_DESKTOP_SELECTION").is_some() {
        if let Err(e) = desktop::deselect() {
            log(&format!("Clear desktop selection: {e}"));
        }
    }
    unsafe {
        // The desktop panels normally stay inactive. Only an explicit item click
        // takes keyboard focus, never a hover, title drag, or background refresh.
        if !cfg!(test) {
            let _ = SetForegroundWindow(hwnd);
            let _ = SetFocus(hwnd);
        }
        SetTimer(hwnd, TIMER_SELECTION, 25, None);
    }
}

fn delete_selected(hwnd: HWND) {
    let Some((path, managed)) = with(hwnd, |a| {
        if a.menu || a.edit.is_some() || a.press.is_some() || a.drop || a.collapsed() || a.ghost() || a.deleting.is_some() {
            return None;
        }
        let path = a.items.get(a.selected?)?.path.clone();
        let member = a.cfg.members.iter().find(|m| config::same(&m.path, &path));
        if a.cfg.folder.is_none() && member.is_none() {
            return None;
        }
        let managed = member.filter(|m| a.cfg.folder.is_none() && m.ours).map(|m| m.system);
        a.selected = None;
        a.hover = None;
        a.deleting = Some(path.clone());
        a.menu = true;
        a.draw(hwnd);
        Some((path, managed))
    })
    .flatten() else {
        return;
    };

    // Shell dialogs can pump the message loop. Never hold the window borrow here.
    // Restore the original attributes so a recovered desktop item will be visible.
    let virtual_icon = desktop::is_system(&path);
    let result = if virtual_icon {
        Ok(true)
    } else if managed.is_some_and(|system| !desktop::show(&path, system)) {
        Err(windows::core::Error::from_win32())
    } else {
        transfer::recycle(hwnd, &path)
    };
    with(hwnd, |a| {
        a.deleting = None;
        a.menu = false;
        if matches!(result, Ok(true)) {
            if a.cfg.folder.is_none() {
                if virtual_icon {
                    a.release(&path);
                } else {
                    a.cfg.members.retain(|m| !config::same(&m.path, &path));
                    a.save();
                }
            } else if virtual_icon {
                a.cfg.options.set_icon(&path.to_string_lossy(), false);
                a.save();
            }
        } else if managed.is_some() {
            a.conceal();
        }
        a.watch(hwnd);
        a.draw(hwnd);
    });
    if let Err(e) = result {
        if e.code() != windows::core::HRESULT::from_win32(ERROR_CANCELLED.0) {
            log(&format!("Delete item: {e}"));
        }
    }
}

fn context_menu(hwnd: HWND, at: POINT) {
    if with(hwnd, |a| a.menu).unwrap_or(true) {
        return;
    }
    clear_selection(None);
    match hit_at(hwnd, at, true) {
        Hit::Title => group_menu(hwnd),
        Hit::Item(index) => {
            select_group_item(hwnd);
            let Some(path) = with(hwnd, |a| {
                let path = a.items.get(index)?.path.clone();
                a.menu = true;
                a.selected = Some(index);
                a.draw(hwnd);
                Some(path)
            })
            .flatten() else {
                return;
            };
            let result = shell_menu::show(hwnd, &path, cursor());
            with(hwnd, |a| a.menu = false);
            if let Err(e) = result {
                if e.code() != windows::core::HRESULT::from_win32(ERROR_CANCELLED.0) {
                    log(&format!("Windows item menu: {e}"));
                }
            }
        }
        _ => {}
    }
}

fn group_menu(hwnd: HWND) {
    let Some(shown) = with(hwnd, |a| a.cfg.folder.clone()) else { return };
    let grouping = shown.is_none();
    let folder = shown.or_else(|| desktop::folders().into_iter().next()).unwrap_or_default();
    let Some((rolled, autohide)) = with(hwnd, |a| {
        a.menu = true;
        (a.cfg.rolled, a.cfg.autohide)
    }) else {
        return;
    };
    let (system, shared) = if grouping { desktop::addable() } else { Default::default() };
    // a shared one that could not be hidden is in a zone and on the desktop: not offered to the zone that has it
    let mine = with(hwnd, |a| a.cfg.members.iter().map(|m| m.path.clone()).collect::<Vec<_>>()).unwrap_or_default();
    let is_new = |p: &PathBuf| !mine.iter().any(|m| config::same(m, p));
    let split = system.iter().filter(|p| is_new(p)).count();
    let add: Vec<PathBuf> = system.into_iter().chain(shared).filter(is_new).collect();
    let mark = |on: bool| if on { MF_STRING | MF_CHECKED } else { MF_STRING };
    let library = themes::library();
    let chosen = unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        if grouping {
            let Ok(s) = CreatePopupMenu() else { return };
            for (i, p) in add.iter().enumerate() {
                if i == split && i > 0 {
                    let _ = AppendMenuW(s, MF_SEPARATOR, 0, None);
                }
                // (a single & would underline the next letter)
                let t = wide(items::name(p).replace('&', "&&"));
                let _ = AppendMenuW(s, MF_STRING, MENU_ADD + i, PCWSTR(t.as_ptr()));
            }
            let kind = if add.is_empty() { MF_POPUP | MF_GRAYED } else { MF_POPUP };
            entry(m, kind, s.0 as usize, t("A&dd from desktop", "A&daugă de pe desktop"));
            let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
        }
        if let Some(zone) = with(hwnd, |a| a.cfg.clone()) {
            settings::append(m, &zone, &library);
        }
        entry(m, MF_STRING, MENU_NAME, t("&Rename…", "&Redenumește…"));
        entry(m, MF_STRING, MENU_ROLL, if rolled { t("Expand", "Extinde") } else { t("Collapse", "Restrânge") });
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
        entry(
            m,
            MF_STRING,
            MENU_OPEN,
            if grouping { t("Open desktop", "Deschide desktopul") } else { t("Open folder", "Deschide folderul") },
        );
        entry(m, MF_STRING, MENU_CHOOSE, t("Choose folder…", "Alege folderul…"));
        if !grouping {
            entry(m, MF_STRING, MENU_GROUP, t("Use desktop icons", "Pictograme desktop"));
        }
        // apart from "roll up": the two were easily taken for each other
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
        entry(m, mark(autohide), MENU_HIDE, t("Auto-&hide", "&Ascundere automată"));
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
        entry(m, MF_STRING, MENU_NEW, t("&New group", "Grup &nou"));
        let last = if windows().len() < 2 { MF_GRAYED } else { MF_STRING };
        entry(m, last, MENU_DELETE, t("D&elete group", "Ș&terge grupul"));
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
        if std::env::var_os("RUSTYGROUPS_CONFIG_DIR").is_none() {
            entry(m, mark(autostart::is_on()), MENU_START, t("Start with &Windows", "Pornește odată cu &Windows"));
        }
        if let Ok(l) = CreatePopupMenu() {
            let now = lang::choice();
            entry(l, mark(now.is_none()), MENU_AUTO, t("&Automatic", "&Automat"));
            entry(l, mark(now == Some("en")), MENU_ENGLISH, "&English");
            entry(l, mark(now == Some("ro")), MENU_ROMANIAN, "&Română");
            entry(m, MF_POPUP, l.0 as usize, t("&Language", "&Limbă (Language)"));
        }
        entry(m, MF_STRING, MENU_QUIT, t("Exit RustyGroups", "Închide RustyGroups"));
        // without the foreground the menu does not close on a click elsewhere
        let _ = SetForegroundWindow(hwnd);
        let p = cursor();
        let r = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, hwnd, None);
        let _ = DestroyMenu(m);
        r.0 as usize
    };
    let themed = themes::handle(hwnd, chosen, &library);
    with(hwnd, |a| a.menu = false);
    if themed || settings::handle(hwnd, chosen) {
        return;
    }
    match chosen {
        MENU_NAME => rename(hwnd),
        MENU_ROLL => roll(hwnd),
        MENU_HIDE => {
            with(hwnd, |a| {
                a.cfg.autohide = !a.cfg.autohide;
                a.close(hwnd);
            });
        }
        MENU_OPEN => open(&folder, true),
        MENU_CHOOSE => {
            if let Some(f) = choose_folder(hwnd) {
                with(hwnd, |a| {
                    a.cfg.title = f.file_name().map_or_else(|| f.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned());
                    reveal(&mut a.cfg);
                    a.cfg.folder = Some(f);
                    a.cfg.options.positions.clear();
                    a.cfg.options.order.clear();
                    a.cfg.options.sort = options::Sort::Name;
                    a.scroll = 0;
                    a.selected = None;
                    a.save();
                    a.watch(hwnd);
                });
            }
        }
        MENU_GROUP => {
            let title = config::new_title(&titles());
            with(hwnd, |a| {
                a.cfg.title = title;
                a.cfg.folder = None;
                a.scroll = 0;
                a.save();
                a.watch(hwnd);
            });
            conceal_and_tell(hwnd);
        }
        MENU_NEW => {
            if let Some(near) = with(hwnd, |a| a.cfg.rect()) {
                new_group(area(near), scale(hwnd));
            }
        }
        MENU_DELETE => delete(hwnd),
        MENU_START => {
            if let Err(e) = autostart::set(!autostart::is_on()) {
                std::thread::spawn(move || fail(&e));
            }
        }
        MENU_AUTO..=MENU_ROMANIAN => {
            lang::choose([None, Some("en"), Some("ro")][chosen - MENU_AUTO]);
            lang::apply();
            desktop_menu::sync(false);
            for h in windows() {
                with(h, |a| {
                    a.save();
                    a.draw(h);
                });
            }
        }
        MENU_QUIT => quit(hwnd),
        n if n >= MENU_ADD => {
            if let Some(p) = add.get(n - MENU_ADD) {
                group(hwnd, vec![p.clone()], usize::MAX);
            }
        }
        _ => {}
    }
}

fn titles() -> Vec<String> {
    ZONES.with(|z| z.borrow().iter().map(|a| a.cfg.title.clone()).collect())
}

/// The desktop command can come from a monitor that has no groups yet.
fn desktop_group(at: POINT) {
    let monitor = unsafe { MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST) };
    let (mut x, mut y) = (96, 96);
    let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) };
    new_group(area(Rect { x: at.x, y: at.y, w: 1, h: 1 }), x.max(96) as f32 / 96.0);
}

fn new_group(work: Rect, s: f32) {
    let taken: Vec<Rect> = ZONES.with(|z| z.borrow().iter().map(|a| a.cfg.rect()).collect());
    if taken.len() >= layouts::MAX_GROUPS {
        fail(t("The layout already has the maximum number of groups.", "Ai atins numărul maxim de grupuri."));
        return;
    }
    let px = |v: i32| (v as f32 * s) as i32;
    let r = geom::free_place(work, &taken, px(380), px(220), px(16));
    match create(config::fresh(config::new_title(&titles()), r)) {
        Ok(h) if !cfg!(test) => rename(h),
        Ok(_) => {}
        Err(e) => log(&e),
    }
}

/// Takes the zone away; its files are shown on the desktop again.
fn delete(hwnd: HWND) {
    let Some((title, n)) = with(hwnd, |a| {
        a.menu = true;
        (a.cfg.title.clone(), if a.cfg.folder.is_none() { a.cfg.members.len() } else { 0 })
    }) else {
        return;
    };
    let sure = n == 0 || {
        let t = wide(if lang::romanian() {
            format!("Ștergi grupul „{title}”?\n\nFișierele din grup ({n}) rămân pe desktop și redevin vizibile acolo.")
        } else {
            format!("Delete group \"{title}\"?\n\nThe files in it ({n}) stay on the desktop and can be seen there again.")
        });
        unsafe { MessageBoxW(None, PCWSTR(t.as_ptr()), w!("RustyGroups"), MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND) == IDYES }
    };
    with(hwnd, |a| a.menu = false);
    if sure {
        // shown again before it is forgotten
        with(hwnd, |a| {
            a.stop.store(true, Ordering::Relaxed);
            reveal(&mut a.cfg);
        });
        STORE.with(|s| {
            let mut s = s.borrow_mut();
            s.zones.retain(|(h, _)| *h != hwnd.0 as isize);
            write(&s);
        });
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        refresh_joins();
    }
}

/// Ends the program: every zone goes, the one that was asked last (`--quit` waits for that window).
fn quit(asked: HWND) {
    for h in windows().into_iter().filter(|h| *h != asked).chain([asked]) {
        unsafe {
            let _ = DestroyWindow(h);
        }
    }
}

/// Takes `path` out of every zone but `to`, as it is (hidden by us or not), for `to` to have.
fn take(path: &Path, to: HWND) -> Option<Member> {
    let mut found = None;
    for h in windows().into_iter().filter(|h| *h != to) {
        with(h, |a| {
            if let Some(i) = a.cfg.members.iter().position(|m| !m.display_only && config::same(&m.path, path)) {
                found = Some(a.cfg.members.remove(i));
                a.save();
                a.watch(h);
            }
        });
    }
    found
}

/// The place in the zone's order under the pointer.
fn slot(hwnd: HWND) -> usize {
    let mut p = cursor();
    unsafe {
        let _ = ScreenToClient(hwnd, &mut p);
    }
    with(hwnd, |a| {
        let l = a.layout(scale(hwnd));
        if a.cfg.options.custom_grid() {
            l.grid_at(p.x, p.y)
        } else {
            l.slot(p.x, p.y).0
        }
    })
    .unwrap_or(usize::MAX)
}

/// Groups `paths` in the zone, at place `at`.
fn group(hwnd: HWND, paths: Vec<PathBuf>, at: usize) {
    let all = paths.clone();
    let new =
        paths.into_iter().map(|p| take(&p, hwnd).unwrap_or(Member { path: p, ours: false, system: false, display_only: false })).collect();
    with(hwnd, |a| {
        // A real desktop item takes precedence over a display-only icon.
        a.cfg.members.retain(|m| !m.display_only || !all.iter().any(|p| config::same(p, &m.path)));
        config::adopt(&mut a.cfg.members, new);
        a.arrange(&all, at);
        a.save();
        a.watch(hwnd);
    });
    conceal_and_tell(hwnd);
}

fn roll(hwnd: HWND) {
    with(hwnd, |a| {
        a.cfg.rolled = !a.cfg.rolled;
        a.close(hwnd);
    });
}

fn mouse_move(hwnd: HWND, p: POINT) {
    let now = cursor();
    let far = |from: POINT| (now.x - from.x).abs() > 4 || (now.y - from.y).abs() > 4;
    let s = scale(hwnd);
    if with(hwnd, |a| {
        if let Some(Press::Divider { x, col, field, widths }) = a.press {
            if p.x != x || a.layout(s).manual.is_some() {
                let result = a.layout(s).drag_widths(widths, col, field, p.x - x);
                match a.cfg.options.view {
                    options::View::List => a.cfg.options.list_width = Some(result[0]),
                    options::View::Details => a.cfg.options.manual_details = Some(result),
                    _ => return true,
                }
                a.draw(hwnd);
            }
            true
        } else if let Some(Press::Scroll { grab }) = a.press {
            a.scroll = a.layout(s).scroll_to(p.y, grab);
            a.draw(hwnd);
            true
        } else {
            false
        }
    }) == Some(true)
    {
        return;
    }
    let reach = (12.0 * s) as i32;
    let others: Vec<Rect> = ZONES.with(|z| {
        let z = z.borrow();
        z.iter()
            .filter(|a| a.hwnd != hwnd.0 as isize)
            .map(|a| visible_rect(a.cfg.rect(), a.rest(scale(HWND(a.hwnd as *mut _))), &a.cfg.options))
            .collect()
    });
    let targets = |r| {
        let (area, screen) = monitor_bounds(r);
        geom::SnapTargets { area, screen, others: &others, reach }
    };
    let moved = with(hwnd, |a| match a.press {
        Some(Press::Move { from, start }) => {
            // from where the pointer is, not from where the zone stuck: a further pull frees it
            let r = Rect { x: start.x + now.x - from.x, y: start.y + now.y - from.y, ..start };
            let options = &a.cfg.options;
            if !a.collapsed() {
                return Some(targets(r).stick(r, options));
            }
            // Drag the visible bar from its original edge. Resolve the destination
            // anchor after snapping, so crossing monitors or edges keeps the bar under the pointer.
            let bar = visible_rect(start, a.rest(s), options);
            let moved = Rect { x: r.x, y: bar.y + now.y - from.y, ..bar };
            let snap = targets(moved).stick(moved, options);
            let (work, screen) = monitor_bounds(snap);
            let down = snap.collapses_down(work, screen, options);
            Some(Rect { x: snap.x, y: if down { snap.y + snap.h - r.h } else { snap.y }, ..r })
        }
        Some(Press::Size { from, start, edges }) => {
            let (min_w, min_h) = ((88.0 * s) as i32, (geom::MIN_H as f32 * s) as i32);
            let r = geom::resize(start, edges, now.x - from.x, now.y - from.y, min_w, min_h);
            Some(targets(r).stick_edge(r, edges, min_w, min_h, &a.cfg.options))
        }
        _ => None,
    })
    .flatten();
    if let Some(r) = moved {
        with(hwnd, |a| {
            let sized = (a.cfg.w, a.cfg.h) != (r.w, r.h);
            a.cfg.set_rect(r);
            if sized {
                a.draw(hwnd);
            }
        });
        unsafe {
            let shown = with(hwnd, |a| a.visible(s)).unwrap_or(r);
            let _ = SetWindowPos(hwnd, None, shown.x, shown.y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
        refresh_joins();
        return;
    }
    let drag = with(hwnd, |a| match a.press {
        Some(Press::Item { from, index }) if far(from) => {
            a.press = None;
            a.items.get(index).map(|i| i.path.clone())
        }
        _ => None,
    })
    .flatten();
    if let Some(path) = drag {
        unsafe {
            let _ = ReleaseCapture();
        }
        let grouped = with(hwnd, |a| a.cfg.folder.is_none()).unwrap_or(false);
        let release = transfer::drag_out(hwnd, &path, grouped);
        clear_selection(None);
        match release {
            Ok(transfer::Release::Desktop) if !grouped => {
                if desktop::is_system(&path) {
                    with(hwnd, |a| {
                        a.cfg.options.set_icon(&path.to_string_lossy(), false);
                        a.save();
                        a.watch(hwnd);
                    });
                } else if let Some(folder) = desktop::user_folder() {
                    transfer::move_out(path, folder);
                } else {
                    log("Cannot find the user's Desktop folder");
                }
            }
            // A grouped desktop file stays in place and only needs to become visible again.
            Ok(transfer::Release::Desktop | transfer::Release::Elsewhere) => {
                with(hwnd, |a| {
                    a.release(&path);
                    a.watch(hwnd);
                });
            }
            Ok(transfer::Release::Zone(to)) => {
                let to = HWND(to as *mut _);
                let at = slot(to);
                if with(hwnd, |a| a.cfg.members.iter().any(|m| m.display_only && m.path == path)) == Some(true) {
                    with(to, |a| {
                        config::adopt(&mut a.cfg.members, vec![Member::icon(path.clone())]);
                        a.arrange(std::slice::from_ref(&path), at);
                        a.save();
                        a.watch(to);
                    });
                    with(hwnd, |a| {
                        a.release(&path);
                        a.watch(hwnd);
                    });
                } else {
                    group(to, vec![path], at);
                }
            }
            Ok(transfer::Release::Here) => {
                let at = slot(hwnd);
                with(hwnd, |a| {
                    if a.cfg.options.custom_grid() {
                        let cols = a.layout(scale(hwnd)).cols() as usize;
                        a.cfg.options.move_cell(&a.items, cols, &path, at);
                        a.selected = None;
                        a.hover = None;
                        a.save();
                        a.draw(hwnd);
                        return;
                    }
                    if a.cfg.folder.is_some() {
                        a.cfg.options.reorder(&mut a.items, &path, at);
                        a.selected = None;
                        a.hover = None;
                        a.save();
                        a.draw(hwnd);
                        return;
                    }
                    let before = a.cfg.members.clone();
                    a.arrange(&[path], at);
                    if a.cfg.members != before {
                        a.save();
                        a.watch(hwnd);
                    }
                    a.draw(hwnd);
                });
            }
            Ok(transfer::Release::Nowhere) => {}
            Err(e) => log(&format!("drag: {e}")),
        }
        return;
    }
    let over = match hit(hwnd, p) {
        Hit::Item(i) => Some(i),
        _ => None,
    };
    with(hwnd, |a| {
        if a.hover != over && a.press.is_none() {
            a.hover = over;
            a.draw(hwnd);
        }
    });
    track(hwnd);
    if with(hwnd, |a| !a.wait && a.press.is_none() && (a.collapsed() || a.ghost())).unwrap_or(false) {
        unsafe { SetTimer(hwnd, TIMER_PEEK, 150, None) };
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_WINDOWPOSCHANGING => {
            // every request to change the order, Windows' own included, ends directly above the desktop
            let p = &mut *(lp.0 as *mut WINDOWPOS);
            if p.flags.0 & (SWP_NOZORDER.0 | SWP_HIDEWINDOW.0) == 0 && !zorder::MOVING.load(Ordering::Relaxed) {
                match zorder::target(&zorder::visible(), hwnd.0 as isize) {
                    Some(t) => p.hwndInsertAfter = HWND(t as *mut _),
                    None => p.flags |= SWP_NOZORDER,
                }
            }
            return LRESULT(0);
        }
        WM_TIMER if wp.0 == TIMER_SELECTION => {
            let Some((selected, busy)) = with(hwnd, |a| (a.selected.is_some(), a.menu || a.press.is_some())) else { return LRESULT(0) };
            if !selected {
                let _ = KillTimer(hwnd, TIMER_SELECTION);
            } else if !busy
                && (GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0 || GetAsyncKeyState(VK_RBUTTON.0 as i32) < 0)
                && zorder::desktop_at(cursor())
            {
                clear_selection(None);
            }
        }
        WM_TIMER if wp.0 == TIMER_PEEK => {
            let _ = KillTimer(hwnd, TIMER_PEEK);
            if under_pointer(hwnd) {
                with(hwnd, |a| {
                    if !a.wait && a.press.is_none() {
                        a.open(hwnd);
                    }
                });
            }
        }
        WM_TIMER if wp.0 == TIMER_AWAY => {
            let here = under_pointer(hwnd);
            with(hwnd, |a| {
                if here {
                    a.linger = 0;
                } else if a.linger > 0 {
                    a.linger -= 1;
                } else if !a.menu && !a.drop && a.edit.is_none() && a.press.is_none() {
                    let _ = KillTimer(hwnd, TIMER_AWAY);
                    a.peek = false;
                    a.draw(hwnd);
                }
            });
        }
        WM_TIMER if wp.0 == TIMER_REST => {
            let _ = KillTimer(hwnd, TIMER_REST);
            with(hwnd, |a| a.under.rest(true));
        }
        WM_TIMER if wp.0 == TIMER_FRESH => {
            with(hwnd, |a| a.stir(hwnd));
        }
        // (one zone asks for all)
        WM_TIMER if wp.0 == TIMER_LOOK => {
            with(hwnd, |a| {
                if a.under.failed() {
                    a.draw(hwnd);
                }
            });
            if windows().first() == Some(&hwnd) {
                follow_look();
            }
        }
        WM_NAMED => named(hwnd, wp.0 != 0),
        WM_FRAME => {
            with(hwnd, |a| {
                a.motion.taken();
                if a.motion.step() {
                    a.draw(hwnd);
                }
            });
            refresh_joins();
        }
        WM_TIMER => {
            if wp.0 == TIMER_SLOW {
                // the user may choose another size for the desktop's icons
                if let Some(size) = desktop::icon_size() {
                    with(hwnd, |a| {
                        if a.icon != size {
                            a.icon = size;
                            a.watch(hwnd);
                        }
                    });
                }
            }
            if wp.0 == TIMER_SETTLE {
                let left = with(hwnd, |a| {
                    a.settle = a.settle.saturating_sub(1);
                    a.settle
                });
                if left.unwrap_or(0) == 0 {
                    let _ = KillTimer(hwnd, TIMER_SETTLE);
                }
            }
            settle(hwnd);
        }
        // (nothing to do here while the zone is being drawn: that places the material itself)
        WM_WINDOWPOSCHANGED => {
            let p = &*(lp.0 as *const WINDOWPOS);
            if p.flags.0 & (SWP_NOMOVE.0 | SWP_NOZORDER.0) != SWP_NOMOVE.0 | SWP_NOZORDER.0 && !zorder::MOVING.load(Ordering::Relaxed) {
                with(hwnd, |a| {
                    a.under.tuck(hwnd, a.visible(scale(hwnd)));
                    a.stir(hwnd);
                });
            }
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        // Keep title and background clicks inactive. select_group_item opts in for icons.
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_KILLFOCUS => {
            with(hwnd, |a| {
                if !a.menu && a.selected.take().is_some() {
                    a.hover = None;
                    a.draw(hwnd);
                }
            });
        }
        WM_KEYDOWN if wp.0 == VK_DELETE.0 as usize => {
            let plain = [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN].iter().all(|key| GetKeyState(key.0 as i32) >= 0);
            if plain && lp.0 & (1 << 30) == 0 && GetForegroundWindow() == hwnd && GetFocus() == hwnd {
                delete_selected(hwnd);
            }
        }
        WM_LIST => {
            with(hwnd, |a| {
                a.conceal();
                let mut list = a.shared.lock().unwrap().clone();
                if let Ok(ref mut items) = list {
                    if a.cfg.folder.is_some() {
                        a.cfg.options.sort_items(items);
                    }
                }
                // the same items read again: an item that is just being taken hold of stays held
                let same = list.as_ref().is_ok_and(|v| v.iter().map(|i| &i.path).eq(a.items.iter().map(|i| &i.path)));
                a.measured = None;
                (a.items, a.note) = match list {
                    Ok(v) => (v, None),
                    Err(e) => {
                        let f = a.cfg.folder.clone().unwrap_or_default();
                        (
                            Vec::new(),
                            Some(format!("{}\n{}\n{e}", t("The folder cannot be read:", "Folderul nu poate fi citit:"), f.display())),
                        )
                    }
                };
                if !same {
                    (a.hover, a.selected) = (None, None);
                    if matches!(a.press, Some(Press::Item { .. })) {
                        a.press = None;
                    }
                }
                a.draw(hwnd);
            });
        }
        WM_OVER => {
            let mut p = cursor();
            let _ = ScreenToClient(hwnd, &mut p);
            with(hwnd, |a| {
                let on = wp.0 != 0;
                let mark = (on && (a.grouping.get() || transfer::local_drag(hwnd)) && !a.items.is_empty()).then(|| {
                    let l = a.layout(scale(hwnd));
                    if a.cfg.options.custom_grid() {
                        let c = l.cell(l.grid_at(p.x, p.y));
                        Rect { y: c.y + c.h - 3, h: 3, ..c }
                    } else {
                        l.slot(p.x, p.y).1
                    }
                });
                // (this comes many times a second while something is dragged)
                if (a.drop, a.mark) != (on, mark) {
                    (a.drop, a.mark) = (on, mark);
                    if on {
                        a.open(hwnd);
                    }
                    a.draw(hwnd);
                }
            });
        }
        WM_DROPPED => {
            let mut d = Box::from_raw(lp.0 as *mut transfer::Dropped);
            let Some(folder) = with(hwnd, |a| a.cfg.folder.clone()) else { return LRESULT(0) };
            let Some(folder) = folder else {
                group(hwnd, std::mem::take(&mut d.paths), slot(hwnd));
                return LRESULT(0);
            };
            {
                d.paths = config::incoming(std::mem::take(&mut d.paths), &folder);
                if !d.paths.is_empty() {
                    transfer::bring(*d, folder);
                }
            }
        }
        WM_NEW_GROUP => desktop_group(POINT { x: wp.0 as i32, y: lp.0 as i32 }),
        WM_AGAIN => {
            for h in windows() {
                with(h, |a| {
                    a.linger = 8;
                    a.open(h);
                });
                bring_into_view(h);
            }
        }
        WM_DISPLAYCHANGE => bring_into_view(hwnd),
        WM_SETTINGCHANGE if wp.0 as u32 == SPI_SETWORKAREA.0 => bring_into_view(hwnd),
        WM_SETTINGCHANGE if wp.0 as u32 == SPI_SETDESKWALLPAPER.0 => {
            with(hwnd, |a| a.stir(hwnd));
        }
        WM_SETTINGCHANGE | WM_FONTCHANGE => {
            paint::labels::refresh();
            with(hwnd, |a| {
                if a.cfg.options.desktop_labels {
                    a.measured = None;
                    a.draw(hwnd);
                }
            });
        }
        WM_DPICHANGED => {
            with(hwnd, |a| {
                a.watch(hwnd);
                a.draw(hwnd);
            });
            refresh_joins();
        }
        WM_SETCURSOR => {
            let mut p = cursor();
            let _ = ScreenToClient(hwnd, &mut p);
            let id = match hit(hwnd, p) {
                Hit::Edge(e) if (e.left && e.top) || (e.right && e.bottom) => IDC_SIZENWSE,
                Hit::Edge(e) if (e.right && e.top) || (e.left && e.bottom) => IDC_SIZENESW,
                Hit::Edge(e) if e.left || e.right => IDC_SIZEWE,
                Hit::Divider(..) => IDC_SIZEWE,
                Hit::Edge(_) => IDC_SIZENS,
                _ => IDC_ARROW,
            };
            if let Ok(c) = LoadCursorW(None, id) {
                SetCursor(c);
            }
            return LRESULT(1);
        }
        WM_LBUTTONDOWN => {
            clear_selection(Some(hwnd));
            let h = hit(hwnd, point(lp));
            // where the button went down, not where a quick pointer is by now
            let from = point(LPARAM(GetMessagePos() as isize));
            if matches!(h, Hit::Item(_)) {
                select_group_item(hwnd);
            }
            with(hwnd, |a| {
                let start = a.cfg.rect();
                a.press = match h {
                    Hit::Edge(edges) if !a.cfg.options.locked => Some(Press::Size { from, start, edges }),
                    Hit::Title if !a.cfg.options.locked => Some(Press::Move { from, start }),
                    Hit::Item(index) => Some(Press::Item { from, index }),
                    Hit::Divider(col, field) => {
                        Some(Press::Divider { x: point(lp).x, col, field, widths: a.layout(scale(hwnd)).column_widths() })
                    }
                    Hit::Column(i) => {
                        if a.cfg.folder.is_some() {
                            let o = &mut a.cfg.options;
                            let sort = [options::Sort::Name, options::Sort::Size, options::Sort::Modified][i];
                            o.descending = o.sort == sort && !o.descending;
                            o.sort = sort;
                            o.sort_items(&mut a.items);
                            a.scroll = 0;
                            a.hover = None;
                            a.save();
                        }
                        None
                    }
                    Hit::Scroll => {
                        let l = a.layout(scale(hwnd));
                        let pt = point(lp);
                        l.thumb().map(|t| {
                            let grab = if pt.y >= t.y && pt.y < t.y + t.h { pt.y - t.y } else { t.h / 2 };
                            a.scroll = l.scroll_to(pt.y, grab);
                            Press::Scroll { grab }
                        })
                    }
                    Hit::Title | Hit::Edge(_) | Hit::Empty => None,
                };
                a.selected = if let Hit::Item(i) = h { Some(i) } else { None };
                a.draw(hwnd);
            });
            SetCapture(hwnd);
        }
        WM_MOUSEMOVE => mouse_move(hwnd, point(lp)),
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
        }
        WM_CAPTURECHANGED => {
            with(hwnd, |a| {
                if matches!(a.press.take(), Some(Press::Move { .. } | Press::Size { .. } | Press::Divider { .. })) {
                    a.save();
                }
            });
        }
        WM_LBUTTONDBLCLK => {
            let target = match hit(hwnd, point(lp)) {
                Hit::Divider(..) => {
                    settings::handle(hwnd, 63);
                    None
                }
                Hit::Title => {
                    roll(hwnd);
                    None
                }
                Hit::Item(i) => with(hwnd, |a| a.items.get(i).map(|i| (i.path.clone(), i.is_dir))).flatten(),
                _ => None,
            };
            if let Some((p, d)) = target {
                open(&p, d);
            }
        }
        WM_RBUTTONUP => context_menu(hwnd, point(lp)),
        WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR => {
            return shell_menu::Handler::forward(hwnd, msg, wp, lp).unwrap_or_else(|| DefWindowProcW(hwnd, msg, wp, lp));
        }
        WM_MOUSELEAVE => {
            with(hwnd, |a| {
                a.wait = false;
                if a.hover.take().is_some() {
                    a.draw(hwnd);
                }
            });
        }
        WM_MOUSEWHEEL => {
            let step = (wp.0 >> 16) as i16 as i32;
            with(hwnd, |a| {
                a.scroll -= step * a.layout(scale(hwnd)).cell_h() / 120;
                a.draw(hwnd);
            });
        }
        // Windows is ending: we do not start with it, so the icons must be there at the next sign-in
        WM_ENDSESSION if wp.0 != 0 => {
            with(hwnd, |a| {
                a.stop.store(true, Ordering::Relaxed);
                reveal(&mut a.cfg);
                a.save();
            });
        }
        WM_CLOSE => quit(hwnd),
        WM_DESTROY => {
            let _ = RevokeDragDrop(hwnd);
            let _ = RemovePropW(hwnd, zorder::MARK);
            named(hwnd, false);
            with(hwnd, |a| {
                a.stop.store(true, Ordering::Relaxed);
                reveal(&mut a.cfg);
                a.save();
            });
            let gone = ZONES.with(|z| {
                let mut z = z.borrow_mut();
                let i = z.iter().position(|a| a.hwnd == hwnd.0 as isize);
                i.map(|i| z.remove(i))
            });
            drop(gone);
            if windows().is_empty() {
                PostQuitMessage(0);
            }
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    LRESULT(0)
}

fn bring_into_view(hwnd: HWND) {
    let Some(old) = with(hwnd, |a| a.cfg.rect()) else { return };
    let r = geom::clamp(old, area(old));
    with(hwnd, |a| {
        a.cfg.set_rect(r);
        a.draw(hwnd);
    });
    refresh_joins();
    if cfg!(test) {
        return;
    }
    unsafe {
        let shown = with(hwnd, |a| a.visible(scale(hwnd))).unwrap_or(r);
        let _ = SetWindowPos(hwnd, None, shown.x, shown.y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
    settle(hwnd);
}

/// Puts the zone, and its material under it, directly above the desktop.
fn settle(hwnd: HWND) {
    let moved = zorder::settle(hwnd);
    with(hwnd, |a| {
        a.under.tuck(hwnd, a.visible(scale(hwnd)));
        if moved {
            a.stir(hwnd);
        }
    });
}

/// The wallpaper may be another now, or a window over the zone has moved.
fn stir_all() {
    for h in windows() {
        with(h, |a| a.stir(h));
    }
}

/// The front window changed, or a window was minimized or restored: rustyfiles may be about to raise or lower its desktop.
unsafe extern "system" fn on_event(_: HWINEVENTHOOK, event: u32, hwnd: HWND, _: i32, _: i32, _: u32, _: u32) {
    if event == EVENT_SYSTEM_CAPTURESTART || (EVENT_OBJECT_SELECTION..=EVENT_OBJECT_SELECTIONWITHIN).contains(&event) {
        // Explorer captures the mouse even for an empty marquee. Our own deselect
        // can queue selection events, so check the current state before clearing.
        let selected = ZONES.with(|zones| zones.try_borrow().is_ok_and(|zones| zones.iter().any(|a| a.selected.is_some())));
        if selected
            && zorder::desktop_window(hwnd)
            && (event == EVENT_SYSTEM_CAPTURESTART
                || desktop::desktop_view().and_then(|v| v.ItemCount(SVGIO_SELECTION)).is_ok_and(|n| n > 0))
        {
            clear_selection(None);
        }
        return;
    }
    if event == EVENT_SYSTEM_FOREGROUND {
        clear_selection(None);
    }
    for h in windows() {
        with(h, |a| a.settle = 15);
        SetTimer(h, TIMER_SETTLE, 80, None);
    }
    stir_all();
}

/// Makes a zone's window and starts it.
fn create(cfg: Zone) -> Result<HWND, String> {
    let err = |e: windows::core::Error| e.to_string();
    unsafe {
        let module = GetModuleHandleW(None).map_err(err)?;
        let r = cfg.rect();
        let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let hwnd =
            CreateWindowExW(ex, names().0, w!("RustyGroups"), WS_POPUP, r.x, r.y, r.w, r.h, None, None, module, None).map_err(err)?;
        let _ = SetPropW(hwnd, zorder::MARK, HANDLE(1 as *mut _));
        let key = hwnd.0 as isize;
        let grouping = Rc::new(Cell::new(cfg.folder.is_none()));
        // a zone from the file has its place in the store already, still without a window (0)
        STORE.with(|s| {
            let mut s = s.borrow_mut();
            match s.zones.iter_mut().find(|(h, z)| *h == 0 && *z == cfg) {
                Some((h, _)) => *h = key,
                None => s.zones.push((key, cfg.clone())),
            }
        });
        let app = App {
            hwnd: key,
            cfg,
            grouping: grouping.clone(),
            shared: Arc::new(Mutex::new(Ok(Vec::new()))),
            stop: Arc::new(AtomicBool::new(false)),
            items: Vec::new(),
            measured: None,
            cells: Vec::new(),
            note: None,
            hover: None,
            selected: None,
            deleting: None,
            drop: false,
            mark: None,
            scroll: 0,
            icon: desktop::icon_size().unwrap_or(48),
            under: Default::default(),
            joins: Default::default(),
            press: None,
            settle: 0,
            motion: anim::Motion::new(),
            // open at first, so the user sees where it is; the timer closes it
            peek: true,
            wait: false,
            linger: 8,
            menu: false,
            shell_handler: None,
            edit: None,
        };
        ZONES.with(|z| z.borrow_mut().push(app));

        bring_into_view(hwnd);
        with(hwnd, |a| {
            a.save();
            a.watch(hwnd);
            a.conceal();
        });
        SetTimer(hwnd, TIMER_AWAY, 300, None);
        SetTimer(hwnd, TIMER_SLOW, 3000, None);
        SetTimer(hwnd, TIMER_LOOK, 1000, None);
        SetTimer(hwnd, TIMER_FRESH, 60_000, None);
        let target: IDropTarget =
            transfer::Target { hwnd, over: WM_OVER, dropped: WM_DROPPED, usable: Default::default(), grouping }.into();
        RegisterDragDrop(hwnd, &target).map_err(err)?;
        Ok(hwnd)
    }
}

fn fail(s: &str) {
    let t = wide(s);
    unsafe {
        MessageBoxW(None, PCWSTR(t.as_ptr()), w!("RustyGroups"), MB_ICONERROR);
    }
}

fn main() {
    if let Err(e) = run() {
        log(&e);
        if !std::env::args().any(|a| a == "--import-portals") {
            fail(&e);
        }
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let err = |e: windows::core::Error| e.to_string();
    let add = std::env::args().any(|a| a == "--new-group");
    let leave = std::env::args().any(|a| a == "--quit" || a == "--uninstall");
    if let Some(l) = look::changed() {
        look::set(l);
    }
    lang::apply();
    let (class_name, mutex_name) = names();
    if std::env::args().any(|a| a == "--uninstall") {
        desktop_menu::sync(true);
        let _ = autostart::set(false);
    }
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _mutex = CreateMutexW(None, false, mutex_name).map_err(err)?;
        let running = GetLastError() == ERROR_ALREADY_EXISTS;
        if running || leave {
            if running && std::env::args().any(|a| a == "--import-portals") {
                return Err("Use Layouts > Import from Portals in the running copy.".into());
            }
            if add && !leave {
                let at = cursor();
                // A second activation may arrive before the first window is registered.
                for _ in 0..50 {
                    if let Ok(h) = FindWindowW(class_name, None) {
                        let mut pid = 0;
                        GetWindowThreadProcessId(h, Some(&mut pid));
                        if pid != 0 {
                            let _ = AllowSetForegroundWindow(pid);
                        }
                        return PostMessageW(h, WM_NEW_GROUP, WPARAM(at.x as usize), LPARAM(at.y as isize)).map_err(err);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                return Err("The running copy of RustyGroups is not ready.".into());
            }
            if let Ok(h) = FindWindowW(class_name, None) {
                let _ = PostMessageW(h, if leave { WM_CLOSE } else { WM_AGAIN }, WPARAM(0), LPARAM(0));
                // the caller may delete our folder next: end only when the zone has
                for _ in 0..50 {
                    if !leave || !IsWindow(h).as_bool() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            } else if leave && !running {
                // the zone was ended by force: show what it left hidden
                let dir = config::dir().ok_or("APPDATA is not set")?;
                if dir.join("config.json").exists() {
                    let mut zones = config::load(&dir)?;
                    zones.iter_mut().for_each(reveal);
                    config::save(&dir, &zones.iter().collect::<Vec<_>>()).map_err(|e| e.to_string())?;
                }
            }
            return Ok(());
        }

        let dir = config::dir().ok_or("APPDATA is not set")?;
        if std::env::args().any(|a| a == "--import-portals") {
            let zones = layouts::portals(&layouts::source()?)?;
            if dir.join("config.json").exists() {
                layouts::backup(&dir, &config::load(&dir)?)?;
            }
            config::save(&dir, &zones.iter().collect::<Vec<_>>()).map_err(|e| e.to_string())?;
            return Ok(());
        }
        let first_start = !dir.join("config.json").exists();
        let zones = if add && first_start { Vec::new() } else { config::load(&dir)? };
        lang::apply();
        // all of them, before the first window saves: a start that is broken off loses none
        STORE.with(|s| *s.borrow_mut() = Store { dir: dir.clone(), zones: zones.iter().map(|z| (0, z.clone())).collect() });
        autostart::follow();
        OleInitialize(None).map_err(err)?;
        paint::start();

        let module = GetModuleHandleW(None).map_err(err)?;
        let class = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(proc),
            hInstance: module.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassW(&class);
        material::register();
        let request = add.then(cursor);
        for z in zones {
            create(z)?;
        }
        if let Some(at) = request {
            desktop_group(at);
            if windows().is_empty() {
                return Err("Could not create a group.".into());
            }
        }
        desktop_menu::sync(false);
        for (a, b) in [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_OBJECT_SELECTION, EVENT_OBJECT_SELECTIONWITHIN),
            (EVENT_SYSTEM_CAPTURESTART, EVENT_SYSTEM_CAPTURESTART),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND),
        ] {
            SetWinEventHook(a, b, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        }

        loop {
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).0 > 0 {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            let Some(replacement) = RELOAD.with(|v| v.borrow_mut().take()) else { break };
            config::save(&dir, &replacement.iter().collect::<Vec<_>>()).map_err(|e| e.to_string())?;
            STORE.with(|s| s.borrow_mut().zones = replacement.iter().map(|z| (0, z.clone())).collect());
            for z in replacement {
                create(z)?;
            }
        }
        OleUninitialize();
    }
    Ok(())
}

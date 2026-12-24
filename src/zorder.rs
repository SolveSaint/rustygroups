//! Keeps the zone directly above the desktop and under every program.
//!
//! "The desktop" is rustyfiles' own desktop window when it draws one (it carries the window property `rustyfiles.DesktopCover`),
//! and Explorer's; the zone goes above the higher of them. rustyfiles raises that window above the programs for Show Desktop and lowers it again afterwards; the zone
//! follows it both ways. Only our own window is ever moved.

use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, TRUE};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Win {
    pub hwnd: isize,
    pub topmost: bool,
    pub desktop: bool,
    /// One of the zones, of this program or of a test copy. They share the place above the desktop, in any order.
    pub zone: bool,
}

/// The window property every zone carries.
pub const MARK: PCWSTR = w!("RustyGroups.Zone");

/// The `hwndInsertAfter` that puts `me` directly above the desktop, or `None` when it is there. `order`: the visible windows, top to
/// bottom.
pub fn target(order: &[Win], me: isize) -> Option<isize> {
    let order: Vec<Win> = order.iter().copied().filter(|w| w.hwnd == me || !w.zone).collect();
    let others: Vec<Win> = order.iter().copied().filter(|w| w.hwnd != me).collect();
    // no desktop at all: the bottom of everything
    let Some(d) = others.iter().position(|w| w.desktop) else { return Some(HWND_BOTTOM.0 as isize) };
    let at = order.iter().position(|w| w.hwnd == me);
    if at == Some(d) && !order[d].topmost {
        return None;
    }
    match d.checked_sub(1).map(|i| others[i]) {
        // behind a topmost window we would become topmost ourselves; the top of the ordinary windows is the same place
        Some(above) if !above.topmost => Some(above.hwnd),
        _ => Some(HWND_TOP.0 as isize),
    }
}

/// Whether the desktop itself (rustyfiles' or Explorer's) is what the user sees at this point of the screen.
pub fn desktop_at(p: POINT) -> bool {
    desktop_window(unsafe { WindowFromPoint(p) })
}

pub fn desktop_window(window: HWND) -> bool {
    unsafe {
        let h = GetAncestor(window, GA_ROOT);
        if h.is_invalid() {
            return false;
        }
        !GetPropW(h, w!("rustyfiles.DesktopCover")).is_invalid()
            || h == GetShellWindow()
            || FindWindowExW(h, None, w!("SHELLDLL_DefView"), None).is_ok_and(|v| !v.is_invalid())
    }
}

pub fn visible() -> Vec<Win> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let out = &mut *(l.0 as *mut Vec<HWND>);
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut _, 4);
        if IsWindowVisible(h).as_bool() && cloaked == 0 {
            out.push(h);
        }
        TRUE
    }
    let mut all: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize));
        // (a test copy also takes a window of the test for the desktop; the user's zones do not)
        let test = std::env::var_os("RUSTYGROUPS_CONFIG_DIR").is_some();
        let cover = |h: HWND| !GetPropW(h, w!("rustyfiles.DesktopCover")).is_invalid() || test && !GetPropW(h, w!("RustyGroups.TestDesktop")).is_invalid();

        let shell = GetShellWindow();
        let mut out: Vec<Win> = all
            .iter()
            .map(|&h| Win {
                hwnd: h.0 as isize,
                zone: !GetPropW(h, MARK).is_invalid(),
                topmost: GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0,
                // Explorer's counts beside rustyfiles' own: after Win+D it can be the one on top, for rustyfiles raises its window with
                // HWND_TOP, which Windows ignores from a program that is not in front (seen with 1.3.3). (Explorer moves its icons to a
                // WorkerW of their own for some wallpapers.)
                desktop: cover(h) || h == shell || FindWindowExW(h, None, w!("SHELLDLL_DefView"), None).is_ok_and(|v| !v.is_invalid()),
            })
            .collect();
        // a helper of Explorer's that goes up and down together with its desktop
        for i in 1..out.len() {
            let mut name = [0u16; 32];
            let n = GetClassNameW(HWND(out[i - 1].hwnd as *mut _), &mut name) as usize;
            if out[i].desktop && String::from_utf16_lossy(&name[..n]) == "ExplorerBrowserOwner" {
                out[i - 1].desktop = true;
            }
        }
        out
    }
}

/// Set while [`settle`] moves the window itself: the window procedure then lets the request through as it is.
pub static MOVING: AtomicBool = AtomicBool::new(false);

/// Puts the window in its place if it is not there; tells whether it was not.
pub fn settle(me: HWND) -> bool {
    let Some(t) = target(&visible(), me.0 as isize) else { return false };
    let put = |after: HWND| unsafe {
        let _ = SetWindowPos(me, after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
    };
    MOVING.store(true, Ordering::Relaxed);
    if t == HWND_TOP.0 as isize {
        // Windows ignores HWND_TOP from a program that is not in front (it answers "done" and moves nothing; seen after Win+D).
        // Through the topmost band and out of it again ends at the top of the ordinary windows, which is where we belong here.
        put(HWND_TOPMOST);
        put(HWND_NOTOPMOST);
    } else {
        put(HWND(t as *mut _));
    }
    MOVING.store(false, Ordering::Relaxed);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: isize = 100;
    fn app(hwnd: isize) -> Win {
        Win { hwnd, topmost: false, desktop: false, zone: false }
    }
    fn top(hwnd: isize) -> Win {
        Win { topmost: true, ..app(hwnd) }
    }
    fn desk(hwnd: isize) -> Win {
        Win { desktop: true, ..app(hwnd) }
    }

    #[test]
    fn behind_the_lowest_program_and_then_at_rest() {
        assert_eq!(target(&[top(1), app(ME), app(50), app(51), desk(7)], ME), Some(51));
        assert_eq!(target(&[top(1), app(50), app(51), app(ME), desk(7)], ME), None);
    }

    #[test]
    fn zones_rest_beside_each_other() {
        let zone = |h| Win { zone: true, ..app(h) };
        let order = [top(1), app(50), zone(ME), zone(101), zone(102), desk(7)];
        for z in [ME, 101, 102] {
            assert_eq!(target(&order, z), None);
        }
        // one that is left behind goes to the others, not in a round with them
        assert_eq!(target(&[top(1), zone(101), desk(7), app(50), zone(ME)], ME), Some(HWND_TOP.0 as isize));
        assert_eq!(target(&[app(50), zone(ME), app(51), zone(101), desk(7)], ME), Some(51));
    }

    #[test]
    fn show_desktop_raises_the_desktop_and_the_zone_follows() {
        assert_eq!(target(&[top(1), desk(7), app(50), app(ME)], ME), Some(HWND_TOP.0 as isize));
        assert_eq!(target(&[top(1), app(ME), desk(7), app(50)], ME), None);
        // and when it is over the zone must not stay above the programs
        assert_eq!(target(&[top(1), app(ME), app(50), desk(7)], ME), Some(50));
    }

    #[test]
    fn explorer_s_desktop_on_top_of_the_cover_takes_the_zone_with_it() {
        assert_eq!(target(&[top(1), desk(6), desk(7), app(50), app(ME), desk(8)], ME), Some(HWND_TOP.0 as isize));
        assert_eq!(target(&[top(1), app(ME), desk(6), desk(7), app(50), desk(8)], ME), None);
        // over again: the cover is the higher one
        assert_eq!(target(&[app(ME), app(50), desk(8), desk(6), desk(7)], ME), Some(50));
    }

    #[test]
    fn above_the_covers_of_all_monitors() {
        assert_eq!(target(&[app(50), desk(7), app(ME), desk(8)], ME), Some(50));
        assert_eq!(target(&[app(50), app(ME), desk(7), desk(8)], ME), None);
    }

    #[test]
    fn a_topmost_zone_is_never_at_rest_and_no_desktop_means_the_bottom() {
        assert!(target(&[top(ME), desk(7)], ME).is_some());
        assert_eq!(target(&[app(ME), app(50)], ME), Some(HWND_BOTTOM.0 as isize));
    }
}

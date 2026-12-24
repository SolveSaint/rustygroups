//! The window under a zone that gives it its material: Windows' Mica, Mica Alt or Acrylic, or rustyfiles' HyperGlass.
//!
//! A zone is drawn with per-pixel transparency (`UpdateLayeredWindow`), and such a window can have no material of its own. So there is
//! a second, empty window directly under it, always of the same place and size. It takes no clicks.
//!
//! The glass (`rf-glass`) bends a live picture of the screen. A zone lies still on a wallpaper that does too, so its glass is frozen a
//! moment after the last thing that happened to it ([`Under::rest`]) and costs nothing then.

use crate::geom::Rect;
use crate::look::{Look, Material};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::{GetStockObject, BLACK_BRUSH, HBRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("RustyGroups.Material");

/// The number Windows has for it; `None`: no material.
fn backdrop(m: Material) -> Option<i32> {
    match m {
        Material::Solid | Material::Glass => None,
        Material::Mica => Some(DWMSBT_MAINWINDOW.0),
        Material::Acrylic => Some(DWMSBT_TRANSIENTWINDOW.0),
        Material::MicaAlt => Some(DWMSBT_TABBEDWINDOW.0),
    }
}

/// How solid the material is, as Windows wants it; 0 is not shown at all.
fn strength(alpha: f32) -> u8 {
    (alpha.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[derive(Default)]
pub struct Under {
    hwnd: Option<HWND>,
    /// The last material, dark mode and corner preference applied to the backdrop.
    set: Option<(i32, bool, bool)>,
    /// Windows refused: before Windows 11 22H2 there is none.
    none: bool,
    strength: u8,
    shown: bool,
    /// Set but not yet made to show (see [`Under::wake`]).
    asleep: bool,
    /// The window is one for glass, as it was last set.
    glass: Option<rf_glass::GlassOptions>,
    /// The glass could not be kept on this PC.
    no_glass: bool,
    frozen: bool,
}

impl Drop for Under {
    fn drop(&mut self) {
        self.end();
    }
}

impl Under {
    /// Takes the window away; what this PC cannot do stays known.
    fn end(&mut self) {
        if let Some(h) = self.hwnd.take() {
            if self.glass.take().is_some() {
                rf_glass::detach(h.0 as isize);
            }
            unsafe {
                let _ = RemovePropW(h, crate::zorder::MARK);
                let _ = DestroyWindow(h);
            }
        }
        (self.set, self.shown, self.strength, self.asleep, self.frozen) = (None, false, 0, false, false);
    }
}

pub fn register() {
    unsafe {
        // black under the frame's glass is what lets the material through
        let black = HBRUSH(GetStockObject(BLACK_BRUSH).0);
        let module = GetModuleHandleW(None).unwrap_or_default();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: module.into(), lpszClassName: CLASS, hbrBackground: black, ..Default::default() });
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        // Windows draws the material of a window that is not in use as a plain colour, and a zone never is in use
        WM_NCACTIVATE => DefWindowProcW(hwnd, msg, WPARAM(1), lp),
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        // it goes only together with its zone
        WM_CLOSE => LRESULT(0),
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

impl Under {
    /// Gets the material ready. `false`: there is none, the zone draws its own background.
    pub fn ready(&mut self, zone: HWND, look: &Look, radius: f32) -> bool {
        let (mut material, dark) = (look.material, look.dark);
        if material == Material::Glass {
            if self.glassy(zone, look, radius) {
                return true;
            }
            // what rustyfiles has in its place where it cannot run
            material = Material::Acrylic;
        }
        if self.glass.is_some() {
            self.end();
        }
        let Some(kind) = backdrop(material).filter(|_| !self.none) else {
            self.hide();
            return false;
        };
        let rounded = radius > 0.0;
        if self.set == Some((kind, dark, rounded)) {
            return true;
        }
        let Some(h) = self.hwnd.or_else(|| create(WS_EX_LAYERED)) else { return false };
        self.hwnd = Some(h);
        let set = |what: DWMWINDOWATTRIBUTE, v: i32| unsafe { DwmSetWindowAttribute(h, what, &v as *const i32 as *const _, 4) };
        if set(DWMWA_SYSTEMBACKDROP_TYPE, kind).is_err() {
            self.none = true;
            self.hide();
            return false;
        }
        let _ = set(DWMWA_USE_IMMERSIVE_DARK_MODE, dark as i32);
        let _ = set(DWMWA_WINDOW_CORNER_PREFERENCE, if rounded { DWMWCP_ROUND.0 } else { DWMWCP_DONOTROUND.0 });
        // the zone has its own outline
        let _ = set(DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE as i32);
        let all = MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
        let _ = unsafe { DwmExtendFrameIntoClientArea(h, &all) };
        (self.set, self.asleep) = (Some((kind, dark, rounded)), true);
        true
    }

    /// The same for glass.
    fn glassy(&mut self, zone: HWND, look: &Look, radius: f32) -> bool {
        if self.failed() {
            crate::log(&format!("HyperGlass: {:?}", self.hwnd.map(|h| rf_glass::state(h.0 as isize))));
            self.no_glass = true;
        }
        if self.no_glass {
            return false;
        }
        rf_glass::set_look(look.glass);
        let options = rf_glass::GlassOptions { radius_px: Some(radius), cut_corners: radius > 0.0, ..rf_glass::GlassOptions::window(look.dark) };
        if self.glass == Some(options) {
            return true;
        }
        if self.glass.is_none() {
            self.end();
            // (glass is shown by the compositor alone: the window has no picture of its own)
            self.hwnd = create(WS_EX_NOREDIRECTIONBITMAP);
        }
        let Some(h) = self.hwnd else { return false };
        rf_glass::set_freeze_when_behind(true);
        // the glass is not to bend the zone's own icons
        rf_glass::exclude_from_capture(zone.0 as isize, true);
        self.glass = Some(options);
        if !rf_glass::attach_with(h.0 as isize, options) {
            return self.glassy(zone, look, radius);
        }
        true
    }

    /// The glass went away by itself: the zone is to be drawn again, with something else.
    pub fn failed(&self) -> bool {
        self.glass.is_some() && self.hwnd.is_some_and(|h| matches!(rf_glass::state(h.0 as isize), rf_glass::GlassState::Failed(_)))
    }

    /// Whether there is glass that is seen, so that it can go to rest.
    pub fn restless(&self) -> bool {
        self.glass.is_some() && self.shown && !self.frozen
    }

    /// Freezes the glass as it is now, or lets it follow the screen again.
    pub fn rest(&mut self, on: bool) {
        if let Some(h) = self.hwnd.filter(|_| self.glass.is_some() && self.frozen != on) {
            // (one that has not drawn yet is not frozen by this: it draws first)
            rf_glass::set_freezable(h.0 as isize, on);
            self.frozen = on;
        }
    }

    /// Puts it under `zone`, at the same place, as solid as `alpha` says.
    pub fn place(&mut self, zone: HWND, r: Rect, alpha: f32) {
        let Some(h) = self.hwnd.filter(|_| self.set.is_some() || self.glass.is_some()) else { return };
        let strength = strength(alpha);
        if strength == 0 {
            return self.hide();
        }
        self.rest(false);
        let (id, shown) = (h.0 as isize, self.shown);
        if self.glass.is_some() && self.strength != strength {
            rf_glass::set_effects(id, rf_glass::GlassEffects { opacity: strength as f32 / 255.0, ..Default::default() });
            self.strength = strength;
        }
        unsafe {
            if self.strength != strength {
                let _ = SetLayeredWindowAttributes(h, COLORREF(0), strength, LWA_ALPHA);
                self.strength = strength;
            }
            let order = if self.shown && in_place(zone, h) { SWP_NOZORDER } else { SWP_SHOWWINDOW };
            let _ = SetWindowPos(h, zone, r.x, r.y, r.w, r.h, SWP_NOACTIVATE | order);
        }
        self.shown = true;
        if self.glass.is_some() && !shown {
            rf_glass::shown(id);
        }
        if std::mem::take(&mut self.asleep) {
            wake(h, r);
        }
    }

    /// The zone was moved without being drawn, or its place in the order changed.
    pub fn tuck(&self, zone: HWND, r: Rect) {
        if let Some(h) = self.hwnd.filter(|_| self.shown) {
            unsafe {
                let order = if in_place(zone, h) { SWP_NOZORDER } else { SET_WINDOW_POS_FLAGS(0) };
                let _ = SetWindowPos(h, zone, r.x, r.y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | order);
            }
        }
    }

    fn hide(&mut self) {
        if let Some(h) = self.hwnd.filter(|_| self.shown) {
            unsafe {
                let _ = ShowWindow(h, SW_HIDE);
            }
        }
        self.shown = false;
    }
}

/// Whether `h` is directly under `zone`.
fn in_place(zone: HWND, h: HWND) -> bool {
    unsafe { GetWindow(zone, GW_HWNDNEXT) }.is_ok_and(|n| n == h)
}

/// Windows shows a new material as a plain colour until the window has been "in use" and has then changed its size.
fn wake(h: HWND, r: Rect) {
    unsafe {
        SendMessageW(h, WM_NCACTIVATE, WPARAM(1), LPARAM(-1));
        for w in [r.w - 1, r.w] {
            let _ = SetWindowPos(h, None, 0, 0, w, r.h, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
}

fn create(kind: WINDOW_EX_STYLE) -> Option<HWND> {
    unsafe {
        let ex = kind | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let h = CreateWindowExW(ex, CLASS, w!("RustyGroups"), WS_POPUP, 0, 0, 1, 1, None, None, GetModuleHandleW(None).ok()?, None).ok()?;
        // for the order it counts as a zone
        let _ = SetPropW(h, crate::zorder::MARK, HANDLE(1 as *mut _));
        Some(h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hidden_zone_shows_no_material_and_solid_has_none() {
        assert_eq!((strength(0.0), strength(0.2), strength(1.0), strength(7.0)), (0, 51, 255, 255));
        assert_eq!(backdrop(Material::Solid), None);
        assert_eq!([Material::Mica, Material::Acrylic, Material::MicaAlt].map(backdrop), [Some(2), Some(3), Some(4)]);
    }
}

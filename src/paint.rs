//! Draws the zone into a premultiplied picture and hands it to Windows as a per-pixel transparent window.

use crate::geom::{Layout, Rect};
use crate::items::{Item, Picture};
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, POINT, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::GdiPlus::*;
use windows::Win32::UI::WindowsAndMessaging::{UpdateLayeredWindow, ULW_ALPHA};

pub struct Scene<'a> {
    /// Where the window goes, together with its new picture, so a resize from the left or the top does not jump.
    pub at: (i32, i32),
    /// The background, 0..=1.
    pub opacity: f32,
    /// How much of the zone is seen: at 0 only a faint outline marks its place.
    pub seen: f32,
    /// How much of the names and icons is seen: at 0 there is only the title.
    pub content: f32,
    pub layout: Layout,
    pub title: &'a str,
    pub items: &'a [Item],
    pub note: Option<&'a str>,
    pub hover: Option<usize>,
    pub selected: Option<usize>,
    pub drop: bool,
    /// The line where a dragged item would go.
    pub mark: Option<Rect>,
}

/// `src` over `dst`, both premultiplied.
fn over(dst: u32, src: u32) -> u32 {
    let inv = 255 - (src >> 24);
    let ch = |s: u32| ((src >> s) & 255) + (((dst >> s) & 255) * inv + 127) / 255;
    (ch(24).min(255) << 24) | (ch(16).min(255) << 16) | (ch(8).min(255) << 8) | ch(0).min(255)
}

/// `rgb` at `alpha` (0..=1), premultiplied.
fn tint(rgb: u32, alpha: f32) -> u32 {
    let ch = |s: u32| (((rgb >> s) & 255) as f32 * alpha).round() as u32;
    (((alpha * 255.0).round() as u32) << 24) | (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

/// A premultiplied pixel at `k` of its strength.
fn faded(p: u32, k: f32) -> u32 {
    let k = (k * 256.0) as u32;
    let ch = |s: u32| ((((p >> s) & 255) * k) >> 8) << s;
    ch(24) | ch(16) | ch(8) | ch(0)
}

struct Canvas<'a> {
    w: i32,
    h: i32,
    px: &'a mut [u32],
}

impl Canvas<'_> {
    /// A filled rounded rectangle with smooth corners, drawn only below `top`.
    fn round(&mut self, r: Rect, radius: f32, rgb: u32, alpha: f32, top: i32) {
        let (hw, hh) = (r.w as f32 / 2.0, r.h as f32 / 2.0);
        let (cx, cy) = (r.x as f32 + hw, r.y as f32 + hh);
        let full = tint(rgb, alpha);
        for y in r.y.max(top).max(0)..(r.y + r.h).min(self.h) {
            for x in r.x.max(0)..(r.x + r.w).min(self.w) {
                let dx = ((x as f32 + 0.5 - cx).abs() - (hw - radius)).max(0.0);
                let dy = ((y as f32 + 0.5 - cy).abs() - (hh - radius)).max(0.0);
                // (nearly every pixel is away from the corners, and this runs for each frame of the animation)
                let far = if dx == 0.0 || dy == 0.0 { dx + dy } else { dx.hypot(dy) };
                let cover = (radius - far + 0.5).clamp(0.0, 1.0);
                if cover > 0.0 {
                    let p = &mut self.px[(y * self.w + x) as usize];
                    *p = over(*p, if cover == 1.0 { full } else { tint(rgb, alpha * cover) });
                }
            }
        }
    }
    fn picture(&mut self, pic: &Picture, x0: i32, y0: i32, top: i32, k: f32) {
        for y in 0..pic.h {
            for x in 0..pic.w {
                let (tx, ty) = (x0 + x, y0 + y);
                if tx >= 0 && tx < self.w && ty >= top && ty < self.h {
                    let p = &mut self.px[(ty * self.w + tx) as usize];
                    *p = over(*p, faded(pic.px[(y * pic.w + x) as usize], k));
                }
            }
        }
    }
}

pub fn start() {
    unsafe {
        let mut token = 0usize;
        let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
        GdiplusStartup(&mut token, &input, std::ptr::null_mut());
    }
}

/// White text with a soft dark copy under it, readable on any wallpaper.
unsafe fn text(g: *mut GpGraphics, s: &str, r: Rect, size: f32, bold: bool, centre: bool, lines: bool, k: f32) {
    let s: Vec<u16> = s.encode_utf16().collect();
    let (mut family, mut font, mut fmt) = (std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
    GdipCreateFontFamilyFromName(w!("Segoe UI"), std::ptr::null_mut(), &mut family);
    GdipCreateFont(family, size, if bold { 1 } else { 0 }, UnitPixel, &mut font);
    GdipCreateStringFormat(if lines { 0 } else { StringFormatFlagsNoWrap.0 }, 0, &mut fmt);
    GdipSetStringFormatAlign(fmt, if centre { StringAlignmentCenter } else { StringAlignmentNear });
    GdipSetStringFormatLineAlign(fmt, if lines { StringAlignmentNear } else { StringAlignmentCenter });
    GdipSetStringFormatTrimming(fmt, StringTrimmingEllipsisCharacter);
    for (rgb, alpha, d) in [(0u32, 160.0, 1.0f32), (0xff_ffff, 255.0, 0.0)] {
        let colour = (((alpha * k) as u32) << 24) | rgb;
        let mut brush = std::ptr::null_mut();
        GdipCreateSolidFill(colour, &mut brush);
        let rect = RectF { X: r.x as f32 + d, Y: r.y as f32 + d, Width: r.w as f32, Height: r.h as f32 };
        GdipDrawString(g, windows::core::PCWSTR(s.as_ptr()), s.len() as i32, font, &rect, fmt, brush as *const GpBrush);
        GdipDeleteBrush(brush as *mut GpBrush);
    }
    GdipDeleteStringFormat(fmt);
    GdipDeleteFont(font);
    GdipDeleteFontFamily(family);
}

/// Windows gives the pointer to whatever is under a pixel of alpha 0, so no pixel of the zone goes below this.
const LEAST: f32 = 1.0 / 255.0;

/// What a hidden zone keeps: enough to find it when looked for.
const TRACE_LINE: f32 = 0.16;
const TRACE_FILL: f32 = 0.05;

fn shapes(c: &mut Canvas, s: &Scene) {
    let between = |hidden: f32, shown: f32| hidden + (shown - hidden) * s.seen;
    let content = s.content * s.seen;
    let l = &s.layout;
    let whole = Rect { x: 0, y: 0, w: l.w, h: l.h };
    let radius = l.px(10) as f32;
    let line = l.px(1).max(1);
    let inner = Rect { x: line, y: line, w: l.w - 2 * line, h: l.h - 2 * line };
    // the outline is the larger shape showing around the smaller one
    c.round(whole, radius, 0xffffff, between(TRACE_LINE, if s.drop { 0.75 } else { 0.22 }), 0);
    clear(c, inner, radius - line as f32);
    c.round(inner, radius - line as f32, if s.drop { 0x24415f } else { 0x16181d }, between(TRACE_FILL, if s.drop { s.opacity.max(0.6) } else { s.opacity.max(LEAST) }), 0);
    if content == 0.0 {
        return;
    }
    for x in inner.x + l.px(10)..inner.x + inner.w - l.px(10) {
        let i = ((l.title_h() - 1) * c.w + x) as usize;
        if x >= 0 && x < c.w && i < c.px.len() {
            c.px[i] = over(c.px[i], tint(0xffffff, 0.14 * content));
        }
    }
    for (i, item) in s.items.iter().enumerate() {
        let cell = l.cell(i);
        if cell.y + cell.h <= l.title_h() || cell.y >= l.h {
            continue;
        }
        let shade = if s.selected == Some(i) { 0.24 } else if s.hover == Some(i) { 0.12 } else { 0.0 };
        if shade > 0.0 {
            let m = l.px(2);
            let r = Rect { x: cell.x + m, y: cell.y + m, w: cell.w - 2 * m, h: cell.h - 2 * m };
            c.round(r, l.px(6) as f32, 0xffffff, shade * content, l.title_h());
        }
        if let Some(p) = &item.icon {
            c.picture(p, cell.x + (cell.w - p.w) / 2, cell.y + l.px(6) + (l.icon() - p.h) / 2, l.title_h(), content);
        }
    }
    if let Some(m) = s.mark {
        c.round(m, 1.0, 0x6cb6ff, 0.95 * content, l.title_h());
    }
}

/// Takes away what is under a rounded rectangle, with the same smooth edge.
fn clear(c: &mut Canvas, r: Rect, radius: f32) {
    let (hw, hh) = (r.w as f32 / 2.0, r.h as f32 / 2.0);
    let (cx, cy) = (r.x as f32 + hw, r.y as f32 + hh);
    for y in r.y.max(0)..(r.y + r.h).min(c.h) {
        for x in r.x.max(0)..(r.x + r.w).min(c.w) {
            let dx = ((x as f32 + 0.5 - cx).abs() - (hw - radius)).max(0.0);
            let dy = ((y as f32 + 0.5 - cy).abs() - (hh - radius)).max(0.0);
            let keep = 1.0 - (radius - dx.hypot(dy) + 0.5).clamp(0.0, 1.0);
            let p = &mut c.px[(y * c.w + x) as usize];
            let ch = |s: u32| ((((*p >> s) & 255) as f32 * keep).round() as u32) << s;
            *p = ch(24) | ch(16) | ch(8) | ch(0);
        }
    }
}

pub fn show(hwnd: HWND, s: &Scene) {
    let l = &s.layout;
    let (w, h) = (l.w, l.h);
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(screen);
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        // (GDI+ has an `Ok` of its own)
        if let Result::Ok(bmp) = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, None, 0) {
            let old = SelectObject(dc, bmp);
            let px = std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize);
            shapes(&mut Canvas { w, h, px }, s);

            if s.seen > 0.0 {
                words(w, h, bits as *const u8, s);
            }

            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
            let at = POINT { x: s.at.0, y: s.at.1 };
            let size = SIZE { cx: w, cy: h };
            let _ = UpdateLayeredWindow(hwnd, screen, Some(&at), Some(&size), dc, Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
            SelectObject(dc, old);
            let _ = DeleteObject(bmp);
        }
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
    }
}

unsafe fn words(w: i32, h: i32, bits: *const u8, s: &Scene) {
    let l = &s.layout;
    let (mut image, mut g) = (std::ptr::null_mut(), std::ptr::null_mut());
    // PixelFormat32bppPARGB
    GdipCreateBitmapFromScan0(w, h, w * 4, 0x000E_200B, Some(bits), &mut image);
    GdipGetImageGraphicsContext(image as *mut GpImage, &mut g);
    GdipSetTextRenderingHint(g, TextRenderingHintAntiAliasGridFit);
    let title = Rect { x: l.px(12), y: 0, w: w - l.px(24), h: l.title_h() };
    text(g, s.title, title, l.px(13) as f32, true, false, false, s.seen);
    let content = s.content * s.seen;
    if content == 0.0 {
        GdipDeleteGraphics(g);
        GdipDisposeImage(image as *mut GpImage);
        return;
    }
    GdipSetClipRectI(g, 0, l.title_h(), w, h - l.title_h(), CombineModeReplace);
    for (i, item) in s.items.iter().enumerate() {
        let c = l.cell(i);
        if c.y + c.h > l.title_h() && c.y < h {
            let r = Rect { x: c.x + l.px(2), y: c.y + l.px(l.icon + 8), w: c.w - l.px(4), h: l.px(35) };
            text(g, &item.name, r, l.px(12) as f32, false, true, true, content);
        }
    }
    if let Some(n) = s.note {
        let r = Rect { x: l.px(16), y: l.title_h() + l.px(20), w: w - l.px(32), h: (h - l.title_h() - l.px(24)).max(1) };
        text(g, n, r, l.px(12) as f32, false, true, true, content);
    }
    GdipDeleteGraphics(g);
    GdipDisposeImage(image as *mut GpImage);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blending() {
        assert_eq!(over(0xff10_2030, 0), 0xff10_2030);
        assert_eq!(over(0xff10_2030, 0xffaa_bbcc), 0xffaa_bbcc);
        assert_eq!(tint(0xffffff, 0.5), 0x8080_8080);
        assert_eq!((faded(0xff10_2030, 1.0), faded(0xff10_2030, 0.0)), (0xff10_2030, 0));
    }
}

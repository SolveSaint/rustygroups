//! Draws the zone into a premultiplied picture and hands it to Windows as a per-pixel transparent window.

pub(crate) mod labels;
use crate::geom::{Contacts, Join, Layout, Rect};
use crate::items::{wide, Item, Picture};
use crate::look::{Ink, Look};
use crate::options::{Options, View};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::GdiPlus::*;
use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows::Win32::UI::WindowsAndMessaging::{UpdateLayeredWindow, SM_CXICONSPACING, ULW_ALPHA};

pub struct Scene<'a> {
    /// Where the window goes, together with its new picture, so a resize from the left or the top does not jump.
    pub at: (i32, i32),
    pub joins: &'a Contacts,
    pub options: &'a Options,
    /// The background, 0..=1.
    pub opacity: f32,
    /// Windows' material is under it (`material.rs`).
    pub material: bool,
    /// How much of the zone is seen: at 0 only a faint outline marks its place.
    pub seen: f32,
    /// How much of the names and icons is seen: at 0 there is only the title.
    pub content: f32,
    pub layout: Layout,
    pub look: &'a Look,
    pub title: &'a str,
    pub items: &'a [Item],
    pub cells: &'a [usize],
    pub note: Option<&'a str>,
    pub hover: Option<usize>,
    pub selected: &'a std::collections::BTreeSet<usize>,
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
                let cover = if radius == 0.0 { 1.0 } else { (radius - far + 0.5).clamp(0.0, 1.0) };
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

/// Measure exactly the display names painted by GDI+, once per item list,
/// font or DPI change. Resizing or moving a window only reuses this width.
pub fn widest_name(items: &[Item], face: &str, size: i32) -> i32 {
    use std::ptr::null_mut;
    if items.is_empty() {
        return 0;
    }
    unsafe {
        let (mut image, mut g, mut family, mut font, mut fmt) = (null_mut(), null_mut(), null_mut(), null_mut(), null_mut());
        GdipCreateBitmapFromScan0(1, 1, 0, 0x000E_200B, None, &mut image);
        GdipGetImageGraphicsContext(image as *mut GpImage, &mut g);
        GdipSetTextRenderingHint(g, TextRenderingHintAntiAliasGridFit);
        if GdipCreateFontFamilyFromName(PCWSTR(wide(face).as_ptr()), null_mut(), &mut family) != Status(0) {
            GdipCreateFontFamilyFromName(w!("Segoe UI"), null_mut(), &mut family);
        }
        GdipCreateFont(family, size as f32, 0, UnitPixel, &mut font);
        GdipCreateStringFormat(StringFormatFlagsNoWrap.0, 0, &mut fmt);
        let mut widest = 0;
        let mut name = Vec::new();
        for item in items {
            name.clear();
            name.extend(item.name.encode_utf16());
            let mut bounds = RectF::default();
            let status = GdipMeasureString(
                g,
                PCWSTR(name.as_ptr()),
                name.len() as i32,
                font,
                &RectF::default(),
                fmt,
                &mut bounds,
                null_mut(),
                null_mut(),
            );
            widest = widest.max(if status == Status(0) { bounds.Width.ceil() as i32 } else { name.len() as i32 * size });
        }
        GdipDeleteStringFormat(fmt);
        GdipDeleteFont(font);
        GdipDeleteFontFamily(family);
        GdipDeleteGraphics(g);
        GdipDisposeImage(image as *mut GpImage);
        widest
    }
}

/// Text with a soft copy of the opposite brightness under it, readable on any wallpaper.
unsafe fn text(g: *mut GpGraphics, look: &Look, s: &str, r: Rect, size: f32, bold: bool, centre: bool, lines: bool, k: f32) {
    text_aligned(g, look, s, r, size, bold, if centre { StringAlignmentCenter } else { StringAlignmentNear }, lines, k);
}
unsafe fn text_aligned(
    g: *mut GpGraphics,
    look: &Look,
    s: &str,
    r: Rect,
    size: f32,
    bold: bool,
    align: StringAlignment,
    lines: bool,
    k: f32,
) {
    let s: Vec<u16> = s.encode_utf16().collect();
    let (mut family, mut font, mut fmt) = (std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
    let name = wide(&look.font);
    // (GDI+ knows no fonts but TrueType's)
    if GdipCreateFontFamilyFromName(PCWSTR(name.as_ptr()), std::ptr::null_mut(), &mut family) != Status(0) {
        GdipCreateFontFamilyFromName(w!("Segoe UI"), std::ptr::null_mut(), &mut family);
    }
    GdipCreateFont(family, size, if bold { 1 } else { 0 }, UnitPixel, &mut font);
    // Grid labels already have margins. Avoid adding GDI+ overhang padding
    // a second time, which can strand the last letter on its own line.
    let flags = if lines { StringFormatFlagsNoFitBlackBox.0 | StringFormatFlagsLineLimit.0 } else { StringFormatFlagsNoWrap.0 };
    GdipCreateStringFormat(flags, 0, &mut fmt);
    GdipSetStringFormatAlign(fmt, align);
    GdipSetStringFormatLineAlign(fmt, if lines { StringAlignmentNear } else { StringAlignmentCenter });
    GdipSetStringFormatTrimming(fmt, StringTrimmingEllipsisCharacter);
    for (rgb, alpha, d) in [(look.shadow(), 160.0, 1.0f32), (look.text.rgb, 255.0 * look.text.alpha, 0.0)] {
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

/// rustyfiles' lines and shades are made for its solid windows; over a wallpaper that shows through they are not to fade below this.
fn seen(i: Ink, least: f32) -> f32 {
    i.alpha.max(least)
}

/// Keep the painted frame and the material window behind it in sync.
pub fn corner_radius(layout: &Layout, options: &Options, material: bool) -> f32 {
    if options.square_corners {
        0.0
    } else {
        layout.px(if material { 8 } else { 10 }) as f32
    }
}

/// The right or lower window owns the shared stroke. Extend the other
/// window's fill through its redundant border without moving either HWND.
/// Clip previous-frame contacts during a resize or roll animation.
fn shared_borders(c: &mut Canvas, joins: &Contacts, line: i32, radius: f32, stroke: u32) {
    if c.w <= line || c.h <= line {
        return;
    }
    let corner = radius.ceil() as i32;
    for join in &joins.shared {
        let (span, vertical, owner) = match join {
            Join::Left(y) => (y, true, true),
            Join::Top(x) => (x, false, true),
            Join::Right(y) => (y, true, false),
            Join::Bottom(x) => (x, false, false),
        };
        // Owners already have a normal border except across a monitor boundary.
        if owner && !(if vertical { joins.work.left } else { joins.work.top }) {
            continue;
        }
        let (length, depth, step, stride) = if vertical { (c.h, c.w, c.w, 1) } else { (c.w, c.h, 1, c.w) };
        for p in span.start.max(corner)..span.end.min(length - corner) {
            let base = p * step;
            let color = if owner { stroke } else { c.px[(base + (depth - line - 1) * stride) as usize] };
            let edge = if owner { 0 } else { depth - line };
            for d in edge..edge + line {
                c.px[(base + d * stride) as usize] = color;
            }
        }
    }
}

fn shapes(c: &mut Canvas, s: &Scene) {
    let between = |hidden: f32, shown: f32| hidden + (shown - hidden) * s.seen;
    let content = s.content * s.seen;
    let l = &s.layout;
    let whole = Rect { x: 0, y: 0, w: l.w, h: l.h };
    let radius = corner_radius(l, s.options, s.material);
    let line = l.px(1).max(1);
    // Keep screen and taskbar edges flush. Drop targets keep their full outline.
    let inset = |joined: bool| if joined && !s.drop { 0 } else { line };
    let (left, right) = (inset(s.joins.work.left), inset(s.joins.work.right));
    let (top, bottom) = (inset(s.joins.work.top), inset(s.joins.work.bottom));
    let inner = Rect { x: left, y: top, w: l.w - left - right, h: l.h - top - bottom };
    // the outline is the larger shape showing around the smaller one
    let (line_rgb, line_alpha) = if s.drop { (s.look.accent, 0.75) } else { (s.look.border.rgb, seen(s.look.border, 0.22)) };
    c.round(whole, radius, line_rgb, between(TRACE_LINE, line_alpha), 0);
    let inner_radius = (radius - line as f32).max(0.0);
    clear(c, inner, inner_radius);
    let (fill, alpha) = if s.drop {
        (s.look.target(), s.opacity.max(0.6))
    } else {
        (s.look.window.rgb, (s.opacity * if s.material { s.look.window.alpha } else { 1.0 }).max(LEAST))
    };
    c.round(inner, inner_radius, fill, between(TRACE_FILL, alpha), 0);
    if let Some(rgb) = s.options.colors.header {
        let t = if l.title_y() == 0 { top } else { line };
        let b = if l.title_y() + l.title_h() == l.h { bottom } else { line };
        let r = Rect { x: left, y: l.title_y() + t, w: inner.w, h: l.title_h() - t - b };
        c.round(r, inner_radius, rgb, s.seen * s.opacity, 0);
    }
    if !s.drop {
        shared_borders(c, s.joins, line, radius, tint(line_rgb, between(TRACE_LINE, line_alpha)));
    }
    if content == 0.0 {
        return;
    }
    for x in inner.x + l.px(10)..inner.x + inner.w - l.px(10) {
        let i = ((if l.bottom { l.end() } else { l.title_h() - 1 }) * c.w + x) as usize;
        if x >= 0 && x < c.w && i < c.px.len() {
            c.px[i] = over(c.px[i], tint(s.look.divider.rgb, seen(s.look.divider, 0.14) * content));
        }
    }
    if l.header_h() > 0 {
        for col in (0..l.cols()).flat_map(|i| l.details(i)) {
            c.round(col, 0., s.options.colors.header.unwrap_or(s.look.window.rgb), content, l.body());
            c.round(
                Rect { x: col.x + col.w - 1, w: 1, ..col },
                0.,
                s.options.colors.divider.unwrap_or(s.look.text.rgb),
                content * 0.25,
                l.body(),
            );
        }
    }
    c.h = l.end();
    // Stripe by visual row, so adjacent columns line up even with an odd row
    // count. Use the scrolled cell position and draw underneath selection.
    if s.options.alternating_rows && l.view != View::Icons {
        let rows = l.count.div_ceil(l.cols().max(1) as usize);
        for i in (1..rows).step_by(2) {
            let cell = l.cell(i);
            if cell.y >= l.end() {
                break;
            }
            if cell.y + cell.h > l.top() {
                let last_col = (l.count - 1 - i) / rows;
                let r = Rect { w: cell.w * (last_col as i32 + 1), ..cell };
                c.round(r, 0., s.look.text.rgb, 0.075 * content, l.top());
            }
        }
    }
    if l.view == View::List {
        for i in 0..l.cols() {
            let r = Rect { x: l.divider_x(i) - 1, y: l.top() + l.px(3), w: l.px(1).max(1), h: l.end() - l.top() - l.px(6) };
            c.round(r, 0., s.options.colors.divider.unwrap_or(s.look.text.rgb), content * 0.18, l.top());
        }
    }
    // Paint both backgrounds before any icons. A desktop-sized highlight may extend past a compact cell.
    let cell_for = |i| l.cell(s.cells.get(i).copied().unwrap_or(i));
    let hover = s.hover.filter(|i| !s.selected.contains(i)).map(|i| (i, s.look.hover, 0.1));
    for (i, ink, min_alpha) in hover.into_iter().chain(s.selected.iter().map(|&i| (i, s.look.selection, 0.2))) {
        if i >= s.items.len() {
            continue;
        }
        let cell = cell_for(i);
        if cell.y + cell.h <= l.top() || cell.y >= l.end() {
            continue;
        }
        let (r, radius) = if l.view == View::Icons {
            let spacing = unsafe { GetSystemMetricsForDpi(SM_CXICONSPACING, l.px(96) as u32) };
            (l.icon_highlight(cell, spacing), l.px(3))
        } else {
            let m = l.px(2);
            (Rect { x: cell.x + m, y: cell.y + m, w: cell.w - 2 * m, h: cell.h - 2 * m }, l.px(6))
        };
        c.round(r, radius as f32, ink.rgb, seen(ink, min_alpha) * content, l.top());
    }
    for (i, item) in s.items.iter().enumerate() {
        let cell = cell_for(i);
        if cell.y + cell.h <= l.top() || cell.y >= l.end() {
            continue;
        }
        if let Some(p) = &item.icon {
            let (x, y) = if l.view == View::Icons {
                (cell.x + (cell.w - p.w) / 2, cell.y + l.gap_px() + (l.icon() - p.h) / 2)
            } else {
                (cell.x + l.px(4) + (l.icon() - p.w) / 2, cell.y + (cell.h - p.h) / 2)
            };
            c.picture(p, x, y, l.top(), content);
        }
    }
    if let Some(thumb) = l.thumb() {
        c.round(thumb, l.px(4) as f32, s.options.colors.scrollbar.unwrap_or(s.look.text.rgb), content * 0.46, l.top());
    }
    if let Some(m) = s.mark {
        c.round(m, 1.0, s.look.accent, 0.95 * content, l.top());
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
            let keep = if radius == 0.0 { 0.0 } else { 1.0 - (radius - dx.hypot(dy) + 0.5).clamp(0.0, 1.0) };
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
                let native = labels::draw(s, px);
                words(w, h, bits as *const u8, s, native);
            }

            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
                ..Default::default()
            };
            let at = POINT { x: s.at.0, y: s.at.1 };
            let size = SIZE { cx: w, cy: h };
            let _ = UpdateLayeredWindow(
                hwnd,
                screen,
                Some(&at),
                Some(&size),
                dc,
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            SelectObject(dc, old);
            let _ = DeleteObject(bmp);
        }
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
    }
}

fn item_labels(s: &Scene, mut draw: impl FnMut(&str, Rect, bool)) {
    let l = &s.layout;
    for (i, item) in s.items.iter().enumerate() {
        let c = l.cell(s.cells.get(i).copied().unwrap_or(i));
        if c.y + c.h <= l.top() || c.y >= l.end() {
            continue;
        }
        if l.view == View::Icons {
            let (margin, offset, height) = match l.desktop_line {
                Some(line) => (l.px(2), l.px(1), 2 * line),
                None => (l.px(1), l.px(2), l.with_text(0, 33)),
            };
            let r = Rect { x: c.x + margin, y: c.y + l.icon() + l.gap_px() + offset, w: c.w - 2 * margin, h: height };
            draw(&item.name, r, true);
        } else {
            let x = c.x + l.label_left();
            let mut right = c.x + c.w;
            if l.view == View::Details {
                let cols = l.details((c.x - l.cell(0).x) / c.w);
                for (col, value) in [(cols[1], item.size_text()), (cols[2], item.date_text())] {
                    draw(&value, Rect { x: col.x + l.px(4), y: c.y, w: (col.w - l.px(6)).max(1), h: c.h }, false);
                }
                right = cols[0].x + cols[0].w;
            }
            draw(&item.name, Rect { x, y: c.y, w: (right - x - l.label_right()).max(1), h: c.h }, false);
        }
    }
}

unsafe fn words(w: i32, h: i32, bits: *const u8, s: &Scene, native: bool) {
    let l = &s.layout;
    let (mut image, mut g) = (std::ptr::null_mut(), std::ptr::null_mut());
    // PixelFormat32bppPARGB
    GdipCreateBitmapFromScan0(w, h, w * 4, 0x000E_200B, Some(bits), &mut image);
    GdipGetImageGraphicsContext(image as *mut GpImage, &mut g);
    GdipSetTextRenderingHint(g, TextRenderingHintAntiAliasGridFit);
    let title = Rect { x: l.px(8), y: l.title_y(), w: w - l.px(16), h: l.title_h() };
    let mut header = s.look.clone();
    if let Some(color) = s.options.colors.header_text {
        header.text.rgb = color;
        header.text.alpha = 1.;
    }
    let title_size = s.options.title_size.map(|t| l.px(t.clamp(8, 32))).unwrap_or_else(|| l.with_text(0, 13));
    text(g, &header, s.title, title, title_size as f32, true, s.options.centered, false, s.seen);
    let content = s.content * s.seen;
    if content == 0.0 {
        GdipDeleteGraphics(g);
        GdipDisposeImage(image as *mut GpImage);
        return;
    }
    if l.header_h() > 0 {
        let align = match s.options.align {
            Some(1) => StringAlignmentNear,
            Some(2) => StringAlignmentFar,
            _ => StringAlignmentCenter,
        };
        for i in 0..l.cols() {
            let cols = l.details(i);
            let labels = if cols[1].w < l.px(70) || cols[2].w < l.px(140) {
                ["Name", "Size", "Modified"]
            } else {
                ["Name", "File Size", "Last Modified Date"]
            };
            for (r, label) in cols.into_iter().zip(labels) {
                let size = (r.h as f32 * 0.72).min(l.with_text(0, 14) as f32);
                text_aligned(g, &header, label, Rect { x: r.x + 2, w: (r.w - 4).max(1), ..r }, size, true, align, false, content);
            }
        }
    }
    GdipSetClipRectI(g, 0, l.top(), if l.thumb().is_some() { w - l.px(15) } else { w }, l.end() - l.top(), CombineModeReplace);
    if !native {
        let size = l.with_text(0, 12) as f32;
        item_labels(s, |name, r, grid| text(g, s.look, name, r, size, false, grid, grid, content));
    }
    if let Some(n) = s.note {
        let r = Rect { x: l.px(16), y: l.top() + l.px(20), w: w - l.px(32), h: (h - l.title_h() - l.px(24)).max(1) };
        text(g, s.look, n, r, l.with_text(0, 12) as f32, false, true, true, content);
    }
    GdipDeleteGraphics(g);
    #[cfg(test)]
    if let Some(file) = crate::window_tests::CAPTURE.with(|p| p.take()) {
        let png = windows::core::GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
        let _ = GdipSaveImageToFile(image as *mut GpImage, PCWSTR(wide(file).as_ptr()), &png, std::ptr::null());
    }
    GdipDisposeImage(image as *mut GpImage);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn square_frames_have_no_transparent_corners() {
        let look = crate::look::now();
        for bottom in [false, true] {
            for h in [30, 110] {
                for material in [false, true] {
                    let layout = Layout {
                        columns: [200, 75, 150],
                        name_width: 0,
                        desktop_line: None,
                        vertical_padding: None,
                        manual: None,
                        column_height: 20,
                        bottom,
                        locked: true,
                        view: View::Icons,
                        gap: None,
                        custom_width: None,
                        header: Some(30),
                        w: 128,
                        h,
                        scale: 1.0,
                        icon: 32,
                        text: 100,
                        count: 0,
                        scroll: 0,
                    };
                    for square_corners in [false, true] {
                        let options = Options {
                            square_corners,
                            colors: crate::themes::Colors { header: Some(0xabcdef), ..Default::default() },
                            ..Default::default()
                        };
                        let scene = Scene {
                            at: (0, 0),
                            joins: &Contacts::default(),
                            options: &options,
                            opacity: 1.0,
                            material,
                            seen: 1.0,
                            content: if h == 30 { 0.0 } else { 1.0 },
                            layout,
                            look: &look,
                            title: "",
                            items: &[],
                            cells: &[],
                            note: None,
                            hover: None,
                            selected: &Default::default(),
                            drop: false,
                            mark: None,
                        };
                        let mut px = vec![0; (128 * h) as usize];
                        shapes(&mut Canvas { w: 128, h, px: &mut px }, &scene);
                        for y in [0, h as usize - 1] {
                            for x in [0, 127] {
                                assert_eq!(px[y * 128 + x] != 0, square_corners);
                                if square_corners {
                                    assert_eq!(px[y * 128 + x], px[y * 128 + 64]);
                                }
                            }
                        }
                        if square_corners {
                            let y = (layout.title_y() + 1) as usize;
                            assert_eq!(px[y * 128 + 1], 0xffabcdef);
                            assert_eq!(px[y * 128 + 126], 0xffabcdef);
                            let flush = crate::geom::Edges { top: true, bottom: true, left: true, right: true };
                            px.fill(0);
                            shapes(
                                &mut Canvas { w: 128, h, px: &mut px },
                                &Scene { joins: &Contacts { work: flush, ..Default::default() }, ..scene },
                            );
                            for (edge, inside) in [(0, 1), (h as usize - 1, h as usize - 2)] {
                                for x in [0, 64, 127] {
                                    assert_eq!(px[edge * 128 + x], px[inside * 128 + 64]);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn snapped_titles_and_bodies_share_one_border_only_where_they_touch() {
        let look = crate::look::now();
        let options = Options {
            square_corners: true,
            colors: crate::themes::Colors { header: Some(0x121212), ..Default::default() },
            ..Default::default()
        };
        let area = Rect { x: 0, y: 0, w: 1920, h: 1032 };
        let vr = Rect { x: 1147, y: 1002, w: 228, h: 30 };
        let related = Rect { x: 1375, y: 1002, w: 272, h: 30 };
        let render = |r: Rect, work: Rect, others: &[Rect]| {
            let layout = Layout {
                columns: [200, 75, 150],
                name_width: 0,
                desktop_line: None,
                vertical_padding: None,
                manual: None,
                column_height: 20,
                bottom: true,
                locked: true,
                view: View::Icons,
                gap: None,
                custom_width: None,
                header: Some(30),
                w: r.w,
                h: r.h,
                scale: 1.0,
                icon: 48,
                text: 108,
                count: 0,
                scroll: 0,
            };
            let scene = Scene {
                at: (r.x, r.y),
                joins: &crate::geom::contacts(r, work, others),
                options: &options,
                opacity: 1.0,
                material: false,
                seen: 1.0,
                content: if r.h == 30 { 0.0 } else { 1.0 },
                layout,
                look: &look,
                title: "",
                items: &[],
                cells: &[],
                note: None,
                hover: None,
                selected: &Default::default(),
                drop: false,
                mark: None,
            };
            let mut pixels = vec![0; (r.w * r.h) as usize];
            shapes(&mut Canvas { w: r.w, h: r.h, px: &mut pixels }, &scene);
            move |x: i32, y: i32| pixels[(y * r.w + x) as usize]
        };
        let left = render(vr, area, &[related]);
        let right = render(related, area, &[vr]);
        let stroke = left(0, 15);
        let fill = left(1, 15);
        assert_ne!(stroke, fill);
        for y in 1..30 {
            assert_eq!([left(226, y), left(227, y), right(0, y), right(1, y)], [fill, fill, stroke, fill]);
        }
        assert_eq!(render(vr, area, &[])(227, 15), stroke);
        let expanded = Rect { y: 888, h: 144, ..vr };
        let partial = render(expanded, area, &[related]);
        assert_eq!(partial(227, 113), stroke);
        assert_eq!(partial(227, 114), partial(226, 114));
        assert_eq!(partial(227, 115), fill);
        let upper = Rect { x: vr.x - 100, y: vr.y - 30, ..vr };
        let above = render(upper, area, &[vr]);
        let below = render(vr, area, &[upper]);
        assert_eq!(above(99, 29), stroke);
        assert_eq!([above(120, 29), below(20, 0), below(20, 1)], [fill, stroke, fill]);
        // At a monitor seam the work areas normally suppress both strokes.
        let first = render(vr, Rect { w: related.x, ..area }, &[related]);
        let second = render(related, Rect { x: related.x, ..area }, &[vr]);
        assert_eq!([first(227, 15), second(0, 15)], [fill, stroke]);
    }

    #[test]
    fn alternating_rows_follow_scroll_and_line_up_across_columns() {
        let look = crate::look::now();
        for view in [View::List, View::Details, View::Icons] {
            let mut layout = Layout {
                columns: [145, 75, 150],
                name_width: 95,
                desktop_line: None,
                vertical_padding: None,
                manual: None,
                column_height: 20,
                bottom: false,
                locked: true,
                view,
                gap: None,
                custom_width: None,
                header: Some(30),
                w: 900,
                h: 215,
                scale: 1.,
                icon: 32,
                text: 100,
                count: 41,
                scroll: 0,
            };
            let render = |l: Layout, alternating_rows| {
                let options = Options { view, alternating_rows, ..Default::default() };
                let scene = Scene {
                    at: (0, 0),
                    joins: &Contacts::default(),
                    options: &options,
                    opacity: 1.,
                    material: false,
                    seen: 1.,
                    content: 1.,
                    layout: l,
                    look: &look,
                    title: "",
                    items: &[],
                    cells: &[],
                    note: None,
                    hover: None,
                    selected: &Default::default(),
                    drop: false,
                    mark: None,
                };
                let mut pixels = vec![0; (l.w * l.h) as usize];
                shapes(&mut Canvas { w: l.w, h: l.h, px: &mut pixels }, &scene);
                pixels
            };
            assert!(layout.cols() >= 2);
            for scroll in [0, layout.cell_h()] {
                layout.scroll = scroll;
                let plain = render(layout, false);
                let striped = render(layout, true);
                if view == View::Icons {
                    assert!(plain == striped);
                    continue;
                }
                let cell = layout.cell(1);
                let at = |x, y| (y * layout.w + x) as usize;
                for x in [cell.x + 8, cell.x + cell.w + 8] {
                    for (y, changed) in [(layout.top() - 1, false), (cell.y + cell.h / 2, true), (cell.y + cell.h + cell.h / 2, false)] {
                        assert_eq!(plain[at(x, y)] != striped[at(x, y)], changed, "{view:?}, {x},{y}, scroll {scroll}");
                    }
                }
            }
        }
    }

    #[test]
    fn blending() {
        assert_eq!(over(0xff10_2030, 0), 0xff10_2030);
        assert_eq!(over(0xff10_2030, 0xffaa_bbcc), 0xffaa_bbcc);
        assert_eq!(tint(0xffffff, 0.5), 0x8080_8080);
        assert_eq!((faded(0xff10_2030, 1.0), faded(0xff10_2030, 0.0)), (0xff10_2030, 0));
    }
}

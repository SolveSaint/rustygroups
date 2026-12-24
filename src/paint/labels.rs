//! Render item labels with the Windows icon-title font. A monochrome coverage
//! mask keeps native text metrics without putting ClearType fringes in the glass.
use super::{item_labels, over, tint, Item, Scene};
use std::cell::RefCell;
use windows::Win32::Foundation::{COLORREF, RECT, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::SystemParametersInfoForDpi;
use windows::Win32::UI::WindowsAndMessaging::SPI_GETICONTITLELOGFONT;

struct Font {
    dc: HDC,
    font: HFONT,
    old: HGDIOBJ,
    line: i32,
}

impl Drop for Font {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.font);
            let _ = DeleteDC(self.dc);
        }
    }
}

impl Font {
    unsafe fn new(dpi: u32) -> Option<Self> {
        let mut info = LOGFONTW::default();
        SystemParametersInfoForDpi(
            SPI_GETICONTITLELOGFONT.0,
            std::mem::size_of::<LOGFONTW>() as u32,
            Some(std::ptr::addr_of_mut!(info).cast()),
            0,
            dpi,
        )
        .ok()?;
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            return None;
        }
        let font = CreateFontIndirectW(&info);
        if font.is_invalid() {
            let _ = DeleteDC(dc);
            return None;
        }
        let old = SelectObject(dc, font);
        let mut face = Self { dc, font, old, line: 0 };
        let mut metrics = TEXTMETRICW::default();
        if !GetTextMetricsW(dc, &mut metrics).as_bool() || metrics.tmHeight <= 0 {
            return None;
        }
        face.line = metrics.tmHeight;
        SetTextColor(dc, COLORREF(0xffffff));
        SetBkMode(dc, TRANSPARENT);
        Some(face)
    }
}

thread_local! {
    static FONTS: RefCell<std::collections::HashMap<u32, Option<Font>>> = RefCell::new(Default::default());
}

pub fn refresh() {
    FONTS.with(|fonts| fonts.borrow_mut().clear());
}

fn with_font<T>(scale: f32, f: impl FnOnce(&Font) -> T) -> Option<T> {
    let dpi = (96.0 * scale).round() as u32;
    FONTS.with(|fonts| fonts.borrow_mut().entry(dpi).or_insert_with(|| unsafe { Font::new(dpi) }).as_ref().map(f))
}

pub fn line(scale: f32) -> Option<i32> {
    with_font(scale, |font| font.line)
}

pub fn widest(items: &[Item], scale: f32) -> Option<i32> {
    with_font(scale, |font| {
        let mut size = SIZE::default();
        let mut widest = 0;
        let mut buf = Vec::new();
        for item in items {
            if item.name.is_empty() {
                continue;
            }
            buf.clear();
            buf.extend(item.name.encode_utf16());
            if unsafe { GetTextExtentPoint32W(font.dc, &buf, &mut size) }.as_bool() {
                widest = widest.max(size.cx);
            }
        }
        widest
    })
}

unsafe fn fits(dc: HDC, text: &[u16], width: i32) -> bool {
    let mut size = SIZE::default();
    GetTextExtentPoint32W(dc, text, &mut size).as_bool() && size.cx <= width
}

pub(super) fn draw(s: &Scene, pixels: &mut [u32]) -> bool {
    let l = &s.layout;
    let opacity = s.seen * s.content;
    if l.desktop_line.is_none() || opacity <= 0.0 || l.end() <= l.top() || s.items.is_empty() {
        return false;
    }
    with_font(l.scale, |font| unsafe {
        let (w, h) = (l.w, l.end() - l.top());
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(font.dc, &info, DIB_RGB_COLORS, &mut bits, None, 0) else { return false };
        let old = SelectObject(font.dc, bitmap);
        let len = (w * h) as usize;
        std::ptr::write_bytes(bits.cast::<u32>(), 0, len);
        let right = if l.thumb().is_some() { w - l.px(15) } else { w };
        let mut buf = Vec::new();
        item_labels(s, |name, r, grid| {
            // Folders have no size string. A zero-capacity Vec has no readable buffer for DrawTextW.
            if name.is_empty() || r.w <= 0 || r.h <= 0 {
                return;
            }
            let mut rect = RECT { left: r.x, top: r.y - l.top(), right: (r.x + r.w).min(right), bottom: r.y + r.h - l.top() };
            let flags = if grid { DT_CENTER | DT_WORDBREAK | DT_EDITCONTROL } else { DT_SINGLELINE | DT_VCENTER };
            buf.clear();
            buf.extend(name.encode_utf16());
            // Prefer Hand/Brake to HandBra/ke when a compound name needs two lines.
            if grid && !name.contains(char::is_whitespace) && !fits(font.dc, &buf, r.w) {
                if let Some(split) = (2..buf.len().saturating_sub(1)).rev().find(|&i| {
                    (b'a' as u16..=b'z' as u16).contains(&buf[i - 1])
                        && (b'A' as u16..=b'Z' as u16).contains(&buf[i])
                        && fits(font.dc, &buf[..i], r.w)
                        && fits(font.dc, &buf[i..], r.w)
                }) {
                    buf.insert(split, b'\n' as u16);
                }
            }
            buf.push(0);
            let n = buf.len() - 1;
            DrawTextW(font.dc, &mut buf[..n], &mut rect, flags | DT_NOPREFIX | DT_END_ELLIPSIS);
        });
        let _ = GdiFlush();
        SelectObject(font.dc, old);
        let mask = std::slice::from_raw_parts(bits.cast::<u32>(), len);
        let body = &mut pixels[(w * l.top()) as usize..(w * l.end()) as usize];
        let coverage = |p: u32| (((p >> 16) & 255) + 2 * ((p >> 8) & 255) + (p & 255)) as f32 / 1020.;
        let shadow = s.look.shadow();
        let offset = l.px(1).max(1);
        for (i, &p) in mask.iter().enumerate() {
            if p == 0 {
                continue;
            }
            let x = i as i32 % w;
            let y = i as i32 / w;
            let a = coverage(p) * opacity;
            for (dx, dy, strength) in [(0, 1, 0.78), (-1, 1, 0.21), (1, 1, 0.21), (0, 2, 0.22), (0, 0, 0.26)] {
                let (x, y) = (x + dx * offset, y + dy * offset);
                if (0..right).contains(&x) && y < h {
                    let dst = &mut body[(y * w + x) as usize];
                    *dst = over(*dst, tint(shadow, a * strength));
                }
            }
        }
        for (dst, &p) in body.iter_mut().zip(mask) {
            if p != 0 {
                *dst = over(*dst, tint(s.look.text.rgb, coverage(p) * opacity));
            }
        }
        let _ = DeleteObject(bitmap);
        true
    })
    .unwrap_or(false)
}

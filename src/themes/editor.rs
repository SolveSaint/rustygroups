//! Native, keyboard-accessible color editor. All changes are staged until OK.
use super::*;
use windows::Win32::UI::Controls::{Dialogs::*, DRAWITEMSTRUCT};

const LABELS: [&str; 11] = [
    "Background",
    "Item labels",
    "Title bar",
    "Title text",
    "Border",
    "Dividers",
    "Hover",
    "Selection",
    "Drag and drop",
    "Scrollbar",
    "Text shadow",
];
const HEX: u16 = 100;
const PICK: u16 = 200;
const CHIP: u16 = 300;
const OPACITY: u16 = 400;
const NAME: u16 = 401;
const STATIC: u16 = 0x82;
const EDIT: u16 = 0x81;
const BUTTON: u16 = 0x80;
const OWNER_DRAW: u32 = 13; // SS_OWNERDRAW

struct Draft {
    value: Saved,
    require_name: bool,
    custom: [COLORREF; 16],
}

fn rgb(c: u32) -> u32 {
    (c & 0xff00) | ((c >> 16) & 0xff) | ((c & 255) << 16)
}

fn parse_color(text: &str) -> Result<Option<u32>, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let hex = text.strip_prefix('#').unwrap_or(text);
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Use six hex digits, for example #122134.");
    }
    Ok(u32::from_str_radix(hex, 16).ok())
}

// Standard DLGTEMPLATE in dialog units, with DWORD-aligned child templates.
// Use a system dialog so Tab, Escape, Enter, DPI and focus work natively.
fn template(require_name: bool) -> Vec<u32> {
    let flags = WS_POPUP.0 | WS_CAPTION.0 | WS_SYSMENU.0 | DS_CENTER as u32 | DS_SETFONT as u32;
    let mut words = vec![flags as u16, (flags >> 16) as u16, 0, 0, 0, 0, 0, 292, 282, 0, 0];
    words.extend(wide(if require_name { "Save as theme" } else { "Customize group colors" }));
    words.push(9);
    words.extend(wide("Segoe UI"));
    let mut add = |class: u16, id: u16, style: u32, x: u16, y: u16, w: u16, h: u16, title: &str| {
        if words.len() % 2 != 0 {
            words.push(0);
        }
        words[4] += 1;
        let s = WS_VISIBLE.0 | WS_CHILD.0 | style;
        words.extend([s as u16, (s >> 16) as u16, 0, 0, x, y, w, h, id, 0xffff, class]);
        words.extend(wide(title));
        words.push(0);
    };
    let field = WS_TABSTOP.0 | WS_BORDER.0 | ES_AUTOHSCROLL as u32;
    let tab = WS_TABSTOP.0;
    add(STATIC, 0xffff, 0, 11, 9, 272, 11, "Enter #RRGGBB or pick a color. Clear a field to use its default.");
    for (i, label) in LABELS.iter().enumerate() {
        let i = i as u16;
        let (x, y) = (11 + (i % 2) * 141, 26 + (i / 2) * 30);
        add(STATIC, 0xffff, 0, x, y, 128, 10, label);
        add(STATIC, CHIP + i, OWNER_DRAW, x, y + 11, 17, 14, "");
        add(EDIT, HEX + i, field, x + 21, y + 11, 62, 14, "");
        add(BUTTON, PICK + i, tab, x + 87, y + 10, 41, 16, "Pick…");
    }
    add(STATIC, 0xffff, 0, 152, 176, 128, 10, "Background opacity (%)");
    add(EDIT, OPACITY, field | ES_NUMBER as u32, 152, 187, 62, 14, "");
    add(STATIC, 0xffff, 0, 11, 210, 270, 10, if require_name { "Theme name" } else { "Save as theme (optional)" });
    add(EDIT, NAME, field, 11, 221, 269, 15, "");
    add(
        STATIC,
        0xffff,
        0,
        11,
        239,
        270,
        11,
        if require_name { "Saves a reusable copy and applies it to this group." } else { "Leave blank to change only this group." },
    );
    add(BUTTON, 1, tab | BS_DEFPUSHBUTTON as u32, 139, 256, 75, 17, if require_name { "Save and apply" } else { "Apply" });
    add(BUTTON, 2, tab, 219, 256, 61, 17, "Cancel");
    if words.len() % 2 != 0 {
        words.push(0);
    }
    words.chunks_exact(2).map(|p| p[0] as u32 | ((p[1] as u32) << 16)).collect()
}

unsafe fn read_field(h: HWND, id: u16) -> String {
    let mut buf = [0u16; 128];
    let n = GetDlgItemTextW(h, id as i32, &mut buf);
    String::from_utf16_lossy(&buf[..n as usize]).trim().to_owned()
}

unsafe fn set(h: HWND, id: u16, text: &str) {
    let _ = SetDlgItemTextW(h, id as i32, PCWSTR(wide(text).as_ptr()));
}

unsafe fn collect(h: HWND, draft: &Draft) -> Result<Saved, String> {
    let mut value = draft.value.clone();
    let original = value.colors.displayed();
    for (i, slot) in value.colors.slots().into_iter().enumerate() {
        let color = parse_color(&read_field(h, HEX + i as u16)).map_err(|e| format!("{}\n{e}", LABELS[i]))?;
        // Preserve inheritance (including Mica/Glass) for untouched fields.
        if color != Some(original[i]) {
            *slot = color;
        }
    }
    value.opacity = read_field(h, OPACITY).parse::<u8>().ok().filter(|n| *n <= 100).ok_or("Opacity must be between 0 and 100.")?;
    value.name = read_field(h, NAME);
    if draft.require_name || !value.name.is_empty() {
        validate_name(&value.name)?;
    }
    Ok(value)
}

unsafe fn pick(h: HWND, i: u16, state: *mut Draft) {
    let old = parse_color(&read_field(h, HEX + i)).ok().flatten().unwrap_or_else(|| (*state).value.colors.displayed()[i as usize]);
    let mut custom = (*state).custom;
    let mut dialog = CHOOSECOLORW {
        lStructSize: std::mem::size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: h,
        rgbResult: COLORREF(rgb(old)),
        lpCustColors: custom.as_mut_ptr(),
        Flags: CC_RGBINIT | CC_FULLOPEN | CC_ANYCOLOR,
        ..Default::default()
    };
    if ChooseColorW(&mut dialog).as_bool() {
        (*state).custom = custom;
        set(h, HEX + i, &format!("#{:06X}", rgb(dialog.rgbResult.0)));
    } else if CommDlgExtendedError().0 != 0 {
        message(h, "Windows could not open the color picker.", MB_OK | MB_ICONERROR);
    }
}

unsafe extern "system" fn dialog_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    if msg == WM_INITDIALOG {
        SetWindowLongPtrW(h, GWLP_USERDATA, lp.0);
        let draft = &*(lp.0 as *const Draft);
        for (i, c) in draft.value.colors.displayed().into_iter().enumerate() {
            set(h, HEX + i as u16, &format!("#{c:06X}"));
        }
        set(h, OPACITY, &draft.value.opacity.to_string());
        if let Ok(name) = GetDlgItem(h, NAME as i32) {
            SendMessageW(name, EM_LIMITTEXT, WPARAM(60), LPARAM(0));
            if draft.require_name && !cfg!(test) {
                let _ = SetFocus(name);
                return 0;
            }
        }
        return 1;
    }
    let state = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut Draft;
    if state.is_null() {
        return 0;
    }
    let count = LABELS.len() as u16;
    match msg {
        WM_DRAWITEM if (CHIP..CHIP + count).contains(&(wp.0 as u16)) => {
            let draw = &*(lp.0 as *const DRAWITEMSTRUCT);
            let i = wp.0 as u16 - CHIP;
            let c = parse_color(&read_field(h, HEX + i)).ok().flatten().unwrap_or_else(|| (*state).value.colors.displayed()[i as usize]);
            let dc = draw.hDC;
            let brush = HBRUSH(GetStockObject(DC_BRUSH).0);
            let old = SetDCBrushColor(dc, COLORREF(rgb(c)));
            FillRect(dc, &draw.rcItem, brush);
            SetDCBrushColor(dc, COLORREF(0x888888));
            FrameRect(dc, &draw.rcItem, brush);
            SetDCBrushColor(dc, old);
        }
        WM_COMMAND => {
            let id = wp.0 as u16;
            if (HEX..HEX + count).contains(&id) && (wp.0 >> 16) as u32 == EN_CHANGE {
                if let Ok(chip) = GetDlgItem(h, (CHIP + id - HEX) as i32) {
                    let _ = InvalidateRect(chip, None, false);
                }
            } else if (PICK..PICK + count).contains(&id) {
                pick(h, id - PICK, state);
            } else if id == 1 {
                let result = collect(h, &*state).and_then(|value| {
                    if !value.name.is_empty()
                        && !save(&dir(), value.clone(), |old| {
                            message(
                                h,
                                &format!("Replace your saved theme “{old}”? Other groups keep their current colors."),
                                MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
                            ) == IDYES
                        })?
                    {
                        return Ok(());
                    }
                    (*state).value = value;
                    let _ = EndDialog(h, 1);
                    Ok(())
                });
                if let Err(e) = result {
                    message(h, &e, MB_OK | MB_ICONWARNING);
                }
            } else if id == 2 {
                let _ = EndDialog(h, 2);
            } else {
                return 0;
            }
        }
        WM_CLOSE => {
            let _ = EndDialog(h, 2);
        }
        _ => return 0,
    }
    1
}

pub(super) fn edit(hwnd: HWND, value: Saved, require_name: bool) -> Option<Saved> {
    let form = template(require_name);
    let mut draft = Draft { value, require_name, custom: [COLORREF(0xffffff); 16] };
    // DialogBox is synchronous. The stack draft outlives every dialog callback.
    let result = unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None).ok()?.into();
        DialogBoxIndirectParamW(instance, form.as_ptr().cast(), hwnd, Some(dialog_proc), LPARAM(std::ptr::addr_of_mut!(draft) as isize))
    };
    if result == -1 {
        fail("Windows could not open the theme editor.");
    }
    (result == 1).then_some(draft.value)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hidden_editor_stages_edits_and_protects_builtin_names() {
        assert_eq!(rgb(0x12abcd), 0xcdab12);
        assert_eq!(parse_color("Ffab01"), Ok(Some(0xffab01)));
        assert!(parse_color("1234").is_err());
        assert_eq!(parse_color(""), Ok(None));
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None).unwrap().into();
            for require_name in [false, true] {
                let form = template(require_name);
                let value = Saved { name: String::new(), colors: PRESETS[0].1, opacity: 69 };
                let mut draft = Draft { value: value.clone(), require_name, custom: [COLORREF(0xffffff); 16] };
                let h = CreateDialogIndirectParamW(
                    instance,
                    form.as_ptr().cast(),
                    None,
                    Some(dialog_proc),
                    LPARAM(std::ptr::addr_of_mut!(draft) as isize),
                )
                .unwrap();
                assert!(!IsWindowVisible(h).as_bool());
                assert_eq!(collect(h, &draft).is_err(), require_name);
                for i in 0..LABELS.len() as u16 {
                    assert!(GetDlgItem(h, (PICK + i) as i32).is_ok());
                    assert!(GetDlgItem(h, (CHIP + i) as i32).is_ok());
                    assert_eq!(read_field(h, HEX + i).len(), 7);
                }
                set(h, NAME, "  eMbEr ");
                assert!(collect(h, &draft).is_err());
                set(h, NAME, "Camp fire");
                set(h, HEX + 2, "#abc123");
                set(h, OPACITY, "101");
                assert!(collect(h, &draft).is_err());
                set(h, OPACITY, "87");
                let mut expected = value.clone();
                expected.colors.header = Some(0xabc123);
                expected.opacity = 87;
                expected.name = "Camp fire".into();
                assert_eq!(collect(h, &draft).unwrap(), expected);
                assert_eq!(draft.value, value);
                assert_eq!(PRESETS[0].1, value.colors);
                DestroyWindow(h).unwrap();
            }
        }
    }
}

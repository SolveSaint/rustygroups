//! A zone owns its colors. Presets are immutable, and saved themes are
//! snapshots, so editing one group never changes another group's appearance.
use super::*;
use serde::{Deserialize, Serialize};
use settings::{check, message, submenu};
mod editor;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Colors {
    pub background: Option<u32>,
    pub foreground: Option<u32>,
    pub header: Option<u32>,
    pub header_text: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub divider: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hover: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selection: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accent: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scrollbar: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shadow: Option<u32>,
}

impl Colors {
    pub fn style(self, l: &mut look::Look) {
        if let Some(rgb) = self.background {
            l.window = look::Ink { rgb, alpha: 1.0 };
            l.material = look::Material::Solid;
        }
        if let Some(rgb) = self.foreground {
            l.text = look::Ink { rgb, alpha: 1.0 };
        }
        for (ink, color, alpha) in [
            (&mut l.border, self.border, 0.56),
            (&mut l.divider, self.divider, 0.44),
            (&mut l.hover, self.hover, 0.16),
            (&mut l.selection, self.selection, 0.28),
        ] {
            if let Some(rgb) = color {
                *ink = look::Ink { rgb, alpha };
            }
        }
        l.accent = self.accent.unwrap_or(l.accent);
        l.text_shadow = self.shadow;
    }

    fn slots(&mut self) -> [&mut Option<u32>; 11] {
        [
            &mut self.background,
            &mut self.foreground,
            &mut self.header,
            &mut self.header_text,
            &mut self.border,
            &mut self.divider,
            &mut self.hover,
            &mut self.selection,
            &mut self.accent,
            &mut self.scrollbar,
            &mut self.shadow,
        ]
    }

    fn displayed(self) -> [u32; 11] {
        let mut l = (*look::now()).clone();
        self.style(&mut l);
        [
            l.window.rgb,
            l.text.rgb,
            self.header.unwrap_or(l.window.rgb),
            self.header_text.unwrap_or(l.text.rgb),
            l.border.rgb,
            l.divider.rgb,
            l.hover.rgb,
            l.selection.rgb,
            l.accent,
            self.scrollbar.unwrap_or(l.text.rgb),
            l.shadow(),
        ]
    }

    const fn basic(bg: u32, title: u32, text: u32) -> Self {
        Self {
            background: Some(bg),
            header: Some(title),
            foreground: Some(text),
            header_text: Some(text),
            border: None,
            divider: None,
            hover: None,
            selection: None,
            accent: None,
            scrollbar: None,
            shadow: None,
        }
    }

    const fn accented(bg: u32, title: u32, text: u32, heading: u32, accent: u32, edge: u32) -> Self {
        Self {
            header_text: Some(heading),
            border: Some(edge),
            divider: Some(edge),
            hover: Some(accent),
            selection: Some(accent),
            accent: Some(accent),
            scrollbar: Some(heading),
            ..Self::basic(bg, title, text)
        }
    }
}

// Preserve the existing presets exactly. The new palettes use quieter versions
// of the accent on borders, a bright title, and neutral item labels.
const PRESETS: &[(&str, Colors)] = &[
    ("Ember", Colors::accented(0x10161e, 0x070e18, 0xfffaf5, 0xffb57c, 0xff843d, 0xb78a73)),
    ("High Tide", Colors::accented(0x021929, 0x002032, 0xf2fdff, 0x85eff2, 0x3ed7df, 0x4fabbc)),
    ("Iris", Colors::accented(0x19112e, 0x100821, 0xfbf8ff, 0xd9c0ff, 0xb296ff, 0x9883cc)),
    ("Black", Colors::basic(0x060606, 0x050505, 0xffffff)),
    ("Graphite", Colors::basic(0x191b1f, 0x0c0e11, 0xf5f7fa)),
    ("Midnight blue", Colors::basic(0x172b40, 0x0b1b2a, 0xe3f3ff)),
    ("Forest", Colors::basic(0x18342d, 0x10241f, 0xc7f6db)),
    ("Plum", Colors::basic(0x39273f, 0x26192b, 0xffe8fb)),
    ("Warm grey", Colors::basic(0x342e29, 0x231f1a, 0xffedd7)),
    ("Linen", Colors::accented(0xfff6e4, 0xf5dfb9, 0x251c18, 0x602913, 0x9e471f, 0x986441)),
    ("Paper", Colors::basic(0xf2f3f5, 0xdbe2ea, 0x202b39)),
];

const FOLLOW: usize = 1040;
const CUSTOM: usize = 1301;
const SAVE_AS: usize = 1302;
const APPLY: usize = 1400;
const DELETE: usize = 1700;
const LIMIT: usize = 256;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Saved {
    name: String,
    colors: Colors,
    opacity: u8,
}
pub(super) type Library = Result<Vec<Saved>, String>;

fn dir() -> PathBuf {
    STORE.with(|s| s.borrow().dir.clone())
}

fn name_key(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

fn validate_name(name: &str) -> Result<(), String> {
    let key = name_key(name);
    if key.is_empty() || name.encode_utf16().count() > 60 || name.chars().any(char::is_control) {
        return Err("Enter a theme name of 1 to 60 characters.".into());
    }
    if PRESETS.iter().any(|(s, _)| name_key(s) == key) || matches!(key.as_str(), "follow rustyfiles" | "default" | "custom") {
        return Err("That name belongs to a built-in theme. Choose a new name for your copy.".into());
    }
    Ok(())
}

fn read(dir: &Path) -> Library {
    let bytes = match std::fs::read(dir.join("themes.json")) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e.to_string()),
    };
    let mut list: Vec<Saved> = serde_json::from_slice(&bytes).map_err(|e| format!("themes.json: {e}"))?;
    let mut keys = std::collections::HashSet::new();
    for s in &mut list {
        validate_name(&s.name)?;
        if !keys.insert(name_key(&s.name)) || s.opacity > 100 || s.colors.slots().iter().any(|v| v.is_some_and(|c| c > 0xffffff)) {
            return Err("Invalid or duplicate entry in themes.json.".into());
        }
    }
    if list.len() > LIMIT {
        return Err("Too many saved themes.".into());
    }
    Ok(list)
}

pub(super) fn library() -> Library {
    read(&dir())
}

fn write_library(dir: &Path, mut list: Vec<Saved>) -> Result<(), String> {
    if list.len() > LIMIT {
        return Err("Your theme library is full. Remove a saved theme first.".into());
    }
    list.sort_by_cached_key(|s| name_key(&s.name));
    let bytes = serde_json::to_vec_pretty(&list).map_err(|e| e.to_string())?;
    let tmp = dir.join("themes.json.tmp");
    std::fs::create_dir_all(dir)
        .and_then(|_| std::fs::write(&tmp, bytes))
        .and_then(|_| std::fs::rename(tmp, dir.join("themes.json")))
        .map_err(|e| e.to_string())
}

fn save(dir: &Path, mut theme: Saved, confirm: impl FnOnce(&str) -> bool) -> Result<bool, String> {
    theme.name = theme.name.trim().to_owned();
    validate_name(&theme.name)?;
    let mut list = read(dir)?;
    if let Some(old) = list.iter_mut().find(|s| name_key(&s.name) == name_key(&theme.name)) {
        if !confirm(&old.name) {
            return Ok(false);
        }
        *old = theme;
    } else {
        list.push(theme);
    }
    write_library(dir, list)?;
    Ok(true)
}

fn remove(dir: &Path, selected: &Saved) -> Result<(), String> {
    let mut list = read(dir)?;
    let i = list.iter().position(|s| s == selected).ok_or("The theme has changed. Reopen the menu.")?;
    list.remove(i);
    write_library(dir, list)
}

pub(super) fn append(menu: HMENU, zone: &Zone, library: &Library) {
    let current = zone.options.colors;
    submenu(menu, t("Themes", "Teme"), |m| {
        check(m, FOLLOW, "Follow RustyFiles", current == Colors::default());
        entry(m, MF_SEPARATOR, 0, "");
        for (i, (name, colors)) in PRESETS.iter().enumerate() {
            if *name == "Linen" {
                entry(m, MF_SEPARATOR, 0, "");
            }
            check(m, FOLLOW + i + 1, name, *colors == current);
        }
        entry(m, MF_SEPARATOR, 0, "");
        if let Ok(list) = library {
            if !list.is_empty() {
                submenu(m, "My themes", |p| {
                    for (i, s) in list.iter().enumerate() {
                        check(p, APPLY + i, &s.name.replace('&', "&&"), current == s.colors && zone.opacity == s.opacity);
                    }
                });
            }
        } else {
            entry(m, MF_GRAYED, 0, "Cannot read themes.json");
        }
        entry(m, MF_STRING, CUSTOM, "Customize colors…");
        entry(m, MF_STRING, SAVE_AS, "Save as theme…");
        if let Ok(list) = library {
            if !list.is_empty() {
                submenu(m, "Delete saved theme", |p| {
                    for (i, s) in list.iter().enumerate() {
                        entry(p, MF_STRING, DELETE + i, &s.name.replace('&', "&&"));
                    }
                });
            }
        }
    });
}

pub(super) fn handle(hwnd: HWND, id: usize, library: &Library) -> bool {
    let selected = |base| library.as_ref().ok()?.get(id.checked_sub(base)?);
    let (colors, opacity) = if id == FOLLOW {
        (Colors::default(), None)
    } else if let Some((_, colors)) = id.checked_sub(FOLLOW + 1).and_then(|i| PRESETS.get(i)) {
        (*colors, None)
    } else if matches!(id, CUSTOM | SAVE_AS) {
        let Some(draft) = with(hwnd, |a| Saved { name: String::new(), colors: a.cfg.options.colors, opacity: a.cfg.opacity }) else {
            return true;
        };
        let Some(result) = editor::edit(hwnd, draft, id == SAVE_AS) else { return true };
        (result.colors, Some(result.opacity))
    } else if let Some(s) = selected(APPLY) {
        (s.colors, Some(s.opacity))
    } else if let Some(s) = selected(DELETE) {
        if message(
            hwnd,
            &format!("Delete “{}” from My themes? Groups using it will keep their colors.", s.name),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
        ) == IDYES
        {
            if let Err(e) = remove(&dir(), s) {
                fail(&e);
            }
        }
        return true;
    } else {
        return false;
    };
    with(hwnd, |a| {
        a.cfg.options.colors = colors;
        if let Some(p) = opacity {
            a.cfg.opacity = p;
        }
        a.save();
        a.draw(hwnd);
    });
    true
}

#[cfg(test)]
pub(super) fn verify_copy(windows: &[HWND], original: &[Zone]) {
    let dir = dir();
    let mut copy = Saved { name: "My Ember".into(), colors: PRESETS[0].1, opacity: 81 };
    copy.colors.header = Some(0x3b1c12);
    assert!(save(&dir, copy.clone(), |_| panic!()).unwrap());
    let target = windows.len() - 1;
    let h = windows[target];
    assert!(handle(h, APPLY, &library()));
    let mut expected = original.to_vec();
    expected[target].options.colors = copy.colors;
    expected[target].opacity = copy.opacity;
    assert_eq!(config::load(&dir).unwrap(), expected);
    remove(&dir, &copy).unwrap();
    assert_eq!(config::load(&dir).unwrap(), expected);
    assert_eq!(PRESETS[0].1.header, Some(0x070e18));
    with(h, |a| {
        a.cfg = original[target].clone();
        a.save();
        a.draw(h);
    });
    std::fs::remove_file(dir.join("themes.json")).unwrap();
}

#[cfg(test)]
pub(super) fn capture(a: &mut App, h: HWND, dest: &Path, i: usize) {
    let before = a.cfg.clone();
    for (name, colors) in PRESETS {
        if colors.accent.is_none() {
            continue;
        }
        a.cfg.options.colors = *colors;
        a.cfg.title = name.to_string();
        crate::window_tests::CAPTURE.with(|p| p.replace(Some(dest.join(format!("zone-{i}-{name}.png")))));
        a.draw(h);
    }
    a.cfg = before;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn named_copies_are_isolated_and_presets_are_reserved() {
        let dir = std::env::temp_dir().join(format!("rg-colors-{}", std::process::id()));
        let mut theme = Saved { name: "Night & Day".into(), colors: PRESETS[0].1, opacity: 69 };
        theme.colors.header = Some(0x012345);
        assert!(save(&dir, theme.clone(), |_| panic!()).unwrap());
        assert_eq!(read(&dir).unwrap(), [theme.clone()]);
        for (name, _) in PRESETS {
            let copy = Saved { name: format!(" {} ", name.to_uppercase().replace(' ', "  ")), ..theme.clone() };
            assert!(save(&dir, copy, |_| true).is_err());
        }
        assert!(validate_name(" follow   rUstyfiles ").is_err());
        let changed = Saved { name: "Night & day".into(), opacity: 84, ..theme.clone() };
        assert!(!save(&dir, changed.clone(), |_| false).unwrap());
        assert_eq!(read(&dir).unwrap(), [theme.clone()]);
        assert!(save(&dir, changed.clone(), |_| true).unwrap());
        assert_eq!(read(&dir).unwrap(), [changed.clone()]);
        assert_ne!(PRESETS[0].1.header, theme.colors.header);
        assert!(remove(&dir, &theme).is_err());
        remove(&dir, &changed).unwrap();
        assert!(read(&dir).unwrap().is_empty());
        let file = dir.join("themes.json");
        std::fs::write(&file, b"invalid").unwrap();
        assert!(save(&dir, theme, |_| true).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), b"invalid");
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn old_layout_keys_round_trip_and_new_colors_reach_the_renderer() {
        let mut o: options::Options =
            serde_json::from_str(r#"{"background":1,"foreground":2,"header":3,"header_text":4,"font_size":13}"#).unwrap();
        assert_eq!(&o.colors.displayed()[..4], &[1, 2, 3, 4]);
        for (i, c) in o.colors.slots().iter_mut().enumerate() {
            **c = Some(100 + i as u32);
        }
        let data = serde_json::to_value(&o).unwrap();
        assert_eq!(data["background"], 100);
        assert_eq!(data["header_text"], 103);
        let back: options::Options = serde_json::from_value(data).unwrap();
        assert_eq!(back, o);
        assert_eq!(back.colors.displayed(), [100, 101, 102, 103, 104, 105, 106, 107, 108, 109, 110]);
        assert_eq!(back.styled(&look::now()).shadow(), 110);
    }

    #[test]
    fn new_dark_palettes_keep_labels_legible_over_a_white_desktop() {
        let lum = |rgb: u32, p: f64| {
            let channel = |shift: u32| {
                let v = (((rgb >> shift) & 255) as f64 * p + 255.0 * (1.0 - p)).round() / 255.0;
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
        };
        for (name, colors) in &PRESETS[..3] {
            for opacity in [0.60, 0.69, 1.0] {
                let ratio = (lum(colors.foreground.unwrap(), 1.0) + 0.05) / (lum(colors.background.unwrap(), opacity) + 0.05);
                assert!(ratio >= 4.5, "{name} at {opacity}: {ratio}");
            }
        }
    }
}

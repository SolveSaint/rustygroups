//! rustyfiles' look: the colours, the material, the font, the text size and the language, from the `look.json` it keeps for its add-ons
//! (docs/addons.md there). Without that file (an older rustyfiles, or none) the theme and the accent of Windows.

use rf_glass::LookParams;
use serde::Deserialize;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::SystemTime;
use windows::core::{w, PCWSTR};
use windows::Win32::System::Registry::*;

/// A colour and how solid it is, 0..=1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ink {
    pub rgb: u32,
    pub alpha: f32,
}

/// What is behind the windows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Material {
    Solid,
    Mica,
    MicaAlt,
    Acrylic,
    Glass,
}

impl Material {
    fn named(s: &str) -> Material {
        match s {
            "mica" => Material::Mica,
            "mica_alt" => Material::MicaAlt,
            "acrylic" => Material::Acrylic,
            "glass" => Material::Glass,
            _ => Material::Solid,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    /// The zone's background. Its alpha is for lying over the material. How solid the whole is, is the zone's own setting.
    pub window: Ink,
    pub material: Material,
    /// HyperGlass' look, for `Material::Glass`.
    pub glass: LookParams,
    /// The material's dark kind.
    pub dark: bool,
    pub text: Ink,
    pub border: Ink,
    pub divider: Ink,
    pub hover: Ink,
    pub selection: Ink,
    pub accent: u32,
    pub text_shadow: Option<u32>,
    pub font: String,
    /// The text's size in percent of the usual.
    pub percent: i32,
    /// `None`: not said (no `look.json`).
    pub language: Option<String>,
}

impl Look {
    fn of(theme: &str, accent: u32) -> Look {
        let ink = |rgb, alpha: u32| Ink { rgb, alpha: alpha as f32 / 255.0 };
        let (window, on, text, line, hover, selection) = match theme {
            "light" => (0xf3f3f3, 0x000000, 0xe4, 0x0f, 0x09, 0x10),
            "black" => (0x000000, 0xffffff, 0xf0, 0x14, 0x0f, 0x16),
            _ => (0x202020, 0xffffff, 0xf0, 0x14, 0x0f, 0x16),
        };
        Look {
            window: ink(window, 0x66),
            material: Material::Solid,
            glass: LookParams::DEFAULT,
            dark: theme != "light",
            text: ink(on, text),
            border: ink(on, line),
            divider: ink(on, line),
            hover: ink(on, hover),
            selection: ink(on, selection),
            accent,
            text_shadow: None,
            font: "Segoe UI".into(),
            percent: 100,
            language: None,
        }
    }

    /// What goes softly under the text, so that it can be read on any wallpaper: dark under light text, light under dark.
    pub fn shadow(&self) -> u32 {
        self.text_shadow.unwrap_or_else(|| if brightness(self.text.rgb) > 127 { 0x000000 } else { 0xffffff })
    }

    /// The background while something is held over the zone.
    pub fn target(&self) -> u32 {
        let ch = |s: u32| (((self.window.rgb >> s) & 255) * 3 + ((self.accent >> s) & 255)) / 4;
        (ch(16) << 16) | (ch(8) << 8) | ch(0)
    }
}

fn brightness(rgb: u32) -> u32 {
    (((rgb >> 16) & 255) * 299 + ((rgb >> 8) & 255) * 587 + (rgb & 255) * 114) / 1000
}

thread_local! {
    static NOW: RefCell<Rc<Look>> = RefCell::new(Rc::new(Look::of("dark", 0x4cc2ff)));
    /// The file as it was when it was last read.
    static SEEN: RefCell<Option<(SystemTime, u64)>> = const { RefCell::new(None) };
}

/// The look to draw with. (Everything that draws is on one thread.)
pub fn now() -> Rc<Look> {
    NOW.with(|n| n.borrow().clone())
}

pub fn set(l: Look) {
    NOW.with(|n| *n.borrow_mut() = Rc::new(l));
}

/// The look, when it is another than the one in use. Cheap enough to be asked every second.
pub fn changed() -> Option<Look> {
    let stamp = path().and_then(|p| std::fs::metadata(p).ok()).and_then(|m| Some((m.modified().ok()?, m.len())));
    let new = match stamp {
        Some(s) => {
            if SEEN.with(|l| l.replace(Some(s))) == Some(s) {
                return None;
            }
            let read = path().and_then(|p| std::fs::read(p).ok()).and_then(|b| parse(&b));
            // not readable, or of a layout we do not know: Windows' own, as without it
            read.unwrap_or_else(windows_look)
        }
        None => {
            SEEN.with(|l| l.replace(None));
            windows_look()
        }
    };
    (new != *now()).then_some(new)
}

/// rustyfiles tells it when it starts us. Started by Windows, it is in the add-ons folder: ours is `<add-ons>\rustygroups\<version>`.
fn path() -> Option<PathBuf> {
    std::env::var_os("RUSTYFILES_LOOK")
        .map(PathBuf::from)
        .or_else(|| Some(std::env::current_exe().ok()?.parent()?.parent()?.parent()?.join("look.json")))
}

#[derive(Deserialize)]
struct File {
    version: u32,
    #[serde(default)]
    theme: String,
    language: Option<String>,
    accent: Option<String>,
    font: Option<String>,
    text_percent: Option<i32>,
    #[serde(default)]
    material: String,
    glass: Option<Glass>,
    #[serde(default)]
    colors: std::collections::HashMap<String, serde_json::Value>,
}

#[derive(Deserialize)]
struct Glass {
    frost: Option<f32>,
    tint: Option<f32>,
    refraction: Option<f32>,
    saturation: Option<f32>,
    surface: Option<f32>,
}

impl Glass {
    fn look(&self) -> LookParams {
        let d = LookParams::DEFAULT;
        LookParams {
            frost: self.frost.unwrap_or(d.frost),
            tint: self.tint.unwrap_or(d.tint),
            refraction: self.refraction.unwrap_or(d.refraction),
            saturation: self.saturation.unwrap_or(d.saturation),
        }
        .clamped()
    }
}

/// The alpha of rustyfiles' window colour over glass, for its "surface" value (`glass_washes` in its theme.rs).
fn wash(dark: bool, surface: f32) -> f32 {
    let (half, full) = if dark { (0.18, 0.40) } else { (0.20, 0.30) };
    let v = surface.clamp(0.0, 100.0) / 50.0;
    if v <= 1.0 { half * v } else { half + (full - half) * (v - 1.0) }
}

fn parse(b: &[u8]) -> Option<Look> {
    let f: File = serde_json::from_slice(b).ok().filter(|f: &File| f.version == 1)?;
    let mut l = Look::of(&f.theme, f.accent.as_deref().and_then(colour).map_or_else(windows_accent, |i| i.rgb));
    let get = |name: &str| f.colors.get(name).and_then(|v| v.as_str()).and_then(colour);
    l.window = get("window").unwrap_or(l.window);
    l.material = if f.theme == "black" { Material::Solid } else { Material::named(&f.material) };
    if let Some(g) = f.glass.filter(|_| l.material == Material::Glass) {
        l.glass = g.look();
        l.window.alpha = wash(l.dark, g.surface.unwrap_or(50.0));
    }
    for (to, name) in [(&mut l.text, "text"), (&mut l.border, "border"), (&mut l.divider, "divider"), (&mut l.hover, "hover"), (&mut l.selection, "selection")] {
        *to = get(name).unwrap_or(*to);
    }
    l.font = f.font.filter(|s| !s.trim().is_empty()).unwrap_or(l.font);
    l.percent = f.text_percent.unwrap_or(100).clamp(50, 200);
    l.language = f.language.filter(|s| !s.is_empty());
    Some(l)
}

/// `#RRGGBB` or `#RRGGBBAA`.
fn colour(s: &str) -> Option<Ink> {
    let h = s.strip_prefix('#').filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let v = u32::from_str_radix(h, 16).ok()?;
    match h.len() {
        6 => Some(Ink { rgb: v, alpha: 1.0 }),
        8 => Some(Ink { rgb: v >> 8, alpha: (v & 255) as f32 / 255.0 }),
        _ => None,
    }
}

fn windows_look() -> Look {
    let said = crate::lang::said("--theme").or_else(|| crate::lang::setting("theme"));
    let theme = said.filter(|t| ["light", "dark", "black"].contains(&t.as_str())).unwrap_or_else(|| {
        let light = dword(w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("AppsUseLightTheme"));
        if light == Some(1) { "light" } else { "dark" }.into()
    });
    let mut l = Look::of(&theme, windows_accent());
    if theme != "black" {
        l.material = crate::lang::setting("backdrop").map_or(Material::Solid, |m| Material::named(&m));
        l.window.alpha = crate::lang::setting("background_opacity").and_then(|v| v.parse().ok()).map_or(l.window.alpha, |v: f32| v.clamp(0.0, 1.0));
        if l.material == Material::Glass {
            let value = |name: &str| crate::lang::setting(name).and_then(|v| v.parse().ok());
            let g = Glass { frost: value("hg_frost"), tint: value("hg_tint"), refraction: value("hg_refraction"), saturation: value("hg_saturation"), surface: value("hg_surface") };
            l.glass = g.look();
            l.window.alpha = wash(l.dark, g.surface.unwrap_or(50.0));
        }
    }
    l
}

fn windows_accent() -> u32 {
    // (kept as 0xAABBGGRR)
    dword(w!("Software\\Microsoft\\Windows\\DWM"), w!("AccentColor")).map_or(0x4cc2ff, |v| ((v & 255) << 16) | (v & 0xff00) | ((v >> 16) & 255))
}

fn dword(key: PCWSTR, name: PCWSTR) -> Option<u32> {
    let (mut v, mut len) = (0u32, 4u32);
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as *mut _), Some(&mut len)) };
    r.is_ok().then_some(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_is_read_and_what_is_missing_comes_from_the_theme() {
        let l = parse(
            br##"{ "version": 1, "theme": "light", "language": "ro", "accent": "#FF8000", "font": "Verdana", "text_percent": 112, "material": "mica_alt", "later": [1],
                 "colors": { "window": "#FAF0E666", "text": "#101010", "hover": "#00000080", "border": 7, "divider": "nonsense" } }"##,
        )
        .unwrap();
        assert_eq!((l.window, l.accent, l.percent), (Ink { rgb: 0xfaf0e6, alpha: 102.0 / 255.0 }, 0xff8000, 112));
        assert_eq!((l.material, l.dark), (Material::MicaAlt, false));
        assert_eq!((l.font.as_str(), l.language.as_deref()), ("Verdana", Some("ro")));
        assert_eq!(l.text, Ink { rgb: 0x101010, alpha: 1.0 });
        assert_eq!(l.hover, Ink { rgb: 0, alpha: 128.0 / 255.0 });
        let light = Look::of("light", 0);
        assert_eq!((l.border, l.divider, l.selection), (light.border, light.divider, light.selection));
        assert_eq!((l.shadow(), Look::of("dark", 0).shadow()), (0xffffff, 0));
    }

    #[test]
    fn the_material_and_where_there_is_none() {
        let of = |theme: &str, m: &str| parse(format!(r#"{{ "version": 1, "theme": "{theme}", "material": "{m}" }}"#).as_bytes()).unwrap().material;
        assert_eq!(["mica", "acrylic", "glass", "solid", "new"].map(|m| of("dark", m)), [Material::Mica, Material::Acrylic, Material::Glass, Material::Solid, Material::Solid]);
        assert_eq!(of("black", "mica"), Material::Solid);
    }

    #[test]
    fn the_values_of_the_glass() {
        let l = parse(br#"{ "version": 1, "theme": "dark", "material": "glass", "glass": { "frost": 10, "tint": 300, "surface": 0 } }"#).unwrap();
        assert_eq!((l.glass.frost, l.glass.tint, l.glass.refraction), (10.0, 100.0, LookParams::DEFAULT.refraction));
        assert_eq!(l.window.alpha, wash(true, 0.0));
        assert!(wash(true, 0.0) < wash(true, 50.0) && wash(true, 50.0) < wash(true, 100.0) && wash(true, 100.0) <= 1.0);
        let none = parse(br#"{ "version": 1, "theme": "dark", "material": "glass", "glass": null }"#).unwrap();
        assert_eq!((none.material, none.glass), (Material::Glass, LookParams::DEFAULT));
    }

    #[test]
    fn a_broken_file_or_another_layout_is_not_taken() {
        assert!(parse(b"{").is_none());
        assert!(parse(br#"{ "version": 2, "theme": "dark" }"#).is_none());
        let least = parse(br##"{ "version": 1, "accent": "#010203" }"##).unwrap();
        assert_eq!(least, Look::of("dark", 0x010203));
        assert_eq!([colour("123456"), colour("#12345"), colour("#+12345"), colour("")], [None; 4]);
    }
}

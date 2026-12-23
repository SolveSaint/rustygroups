//! The language of the texts: English or Romanian.
//!
//! What the user picked in the menu comes first, then the `--lang` rustyfiles starts us with, then rustyfiles' own setting (started
//! with Windows there is no `--lang`), then the language of Windows.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use windows::Win32::Globalization::GetUserDefaultUILanguage;

/// The place in `CODES` of what the user picked; 0: nothing picked.
static CHOICE: AtomicU8 = AtomicU8::new(0);
static ROMANIAN: AtomicBool = AtomicBool::new(false);
const CODES: [&str; 3] = ["", "en", "ro"];

pub fn romanian() -> bool {
    ROMANIAN.load(Ordering::Relaxed)
}

pub fn t<'a>(english: &'a str, romanian_text: &'a str) -> &'a str {
    if romanian() {
        romanian_text
    } else {
        english
    }
}

pub fn choice() -> Option<&'static str> {
    Some(CODES[CHOICE.load(Ordering::Relaxed) as usize]).filter(|c| !c.is_empty())
}

pub fn choose(code: Option<&str>) {
    let i = CODES.iter().position(|c| Some(*c) == code).unwrap_or(0);
    CHOICE.store(i as u8, Ordering::Relaxed);
}

/// Works out the language to use from now on.
pub fn apply() {
    let args: Vec<String> = std::env::args().collect();
    let said = args.iter().position(|a| a == "--lang").and_then(|i| args.get(i + 1).cloned());
    let theirs = std::env::var_os("APPDATA")
        .and_then(|a| std::fs::read_to_string(std::path::PathBuf::from(a).join(r"rustyfiles\settings.toml")).ok())
        .and_then(|s| setting(&s));
    let windows = unsafe { GetUserDefaultUILanguage() } & 0x3ff == 0x18;
    ROMANIAN.store(pick([choice(), said.as_deref(), theirs.as_deref()], windows), Ordering::Relaxed);
}

/// Whether it is Romanian: the first that names a language decides, else Windows.
fn pick(said: [Option<&str>; 3], windows: bool) -> bool {
    said.into_iter().flatten().find(|c| !c.is_empty() && *c != "system").map_or(windows, |c| c.to_lowercase().starts_with("ro"))
}

fn setting(toml: &str) -> Option<String> {
    toml.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == "language").map(|(_, v)| v.trim().trim_matches('"').to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_that_names_a_language_decides() {
        assert!(pick([None, None, None], true) && !pick([None, None, None], false));
        assert!(pick([Some("ro"), Some("en"), Some("de")], false));
        assert!(!pick([Some("en"), Some("ro"), None], true));
        assert!(pick([None, Some("system"), Some("ro")], false));
        assert!(pick([None, Some("system"), Some("system")], true));
        assert!(!pick([None, None, Some("tr")], true), "a language we do not have is English");
        assert_eq!(setting("theme = \"dark\"\nlanguage = \"ro\"\n").as_deref(), Some("ro"));
        assert_eq!(setting("language_x = \"ro\"\n"), None);
    }
}

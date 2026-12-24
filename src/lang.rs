//! The language of the texts: English or Romanian.
//!
//! What the user picked in the menu comes first, then the language rustyfiles is in now (its `look.json`). An older rustyfiles has no
//! such file: then the `--lang` it starts us with, its own setting (started with Windows there is no `--lang`), the language of Windows.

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
    let (look, said, theirs) = (crate::look::now(), said("--lang"), setting("language"));
    let windows = unsafe { GetUserDefaultUILanguage() } & 0x3ff == 0x18;
    ROMANIAN.store(pick([choice(), look.language.as_deref(), said.as_deref(), theirs.as_deref()], windows), Ordering::Relaxed);
}

/// What follows `name` in the command line.
pub fn said(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

/// A setting of rustyfiles itself.
pub fn setting(name: &str) -> Option<String> {
    let file = std::path::PathBuf::from(std::env::var_os("APPDATA")?).join(r"rustyfiles\settings.toml");
    value(&std::fs::read_to_string(file).ok()?, name)
}

/// Whether it is Romanian: the first that names a language decides, else Windows.
fn pick(said: [Option<&str>; 4], windows: bool) -> bool {
    said.into_iter().flatten().find(|c| !c.is_empty() && *c != "system").map_or(windows, |c| c.to_lowercase().starts_with("ro"))
}

fn value(toml: &str, name: &str) -> Option<String> {
    toml.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == name).map(|(_, v)| v.trim().trim_matches('"').to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_that_names_a_language_decides() {
        assert!(pick([None; 4], true) && !pick([None; 4], false));
        assert!(pick([Some("ro"), Some("en"), Some("en"), Some("de")], false));
        assert!(!pick([Some("en"), Some("ro"), Some("ro"), None], true));
        assert!(pick([None, Some("ro"), Some("en"), None], false), "rustyfiles' language was changed after it started us");
        assert!(pick([None, None, Some("system"), Some("ro")], false));
        assert!(pick([None, None, Some("system"), Some("system")], true));
        assert!(!pick([None, None, None, Some("tr")], true), "a language we do not have is English");
        assert_eq!(value("theme = \"dark\"\nlanguage = \"ro\"\n", "language").as_deref(), Some("ro"));
        assert_eq!(value("language_x = \"ro\"\n", "language"), None);
    }
}

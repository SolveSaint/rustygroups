//! Starting with Windows: the user's own "Run" entry, set only from the menu.

use crate::items::wide;
use std::path::{Path, PathBuf};
use windows::core::{w, PCWSTR};
use windows::Win32::System::Registry::*;

const NAME: PCWSTR = w!("RustyGroups");

fn key() -> PCWSTR {
    if cfg!(test) {
        w!("Software\\RustyGroups.UnitTest.Run")
    } else if std::env::var_os("RUSTYGROUPS_CONFIG_DIR").is_some() {
        w!("Software\\RustyGroups.Test.Run")
    } else {
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run")
    }
}

/// The program the entry starts.
fn entry() -> Option<PathBuf> {
    let mut buf = [0u16; 1024];
    let mut len = std::mem::size_of_val(&buf) as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key(), NAME, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut len)) };
    let n = buf.iter().position(|c| *c == 0)?;
    r.is_ok().then(|| PathBuf::from(String::from_utf16_lossy(&buf[..n]).trim_matches('"')))
}

pub fn is_on() -> bool {
    entry().is_some()
}

pub fn set(on: bool) -> Result<(), String> {
    if on {
        write(&std::env::current_exe().map_err(|e| e.to_string())?)
    } else if is_on() {
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key(), NAME) }.ok().map_err(|e| e.to_string())
    } else {
        Ok(())
    }
}

fn write(exe: &Path) -> Result<(), String> {
    let v = wide(format!("\"{}\"", exe.display()));
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key(), NAME, REG_SZ.0, Some(v.as_ptr() as *const _), (v.len() * 2) as u32) }.ok().map_err(|e| e.to_string())
}

/// An update puts the program in another folder and takes the old one away: the entry then follows to this one.
pub fn follow() {
    if entry().is_some_and(|e| !e.is_file()) {
        if let Err(e) = set(true) {
            crate::log(&format!("start with Windows: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entry_is_made_followed_and_taken_away() {
        let me = std::env::current_exe().unwrap();
        let _ = set(false);
        follow();
        assert!(!is_on(), "never on by itself");
        set(true).unwrap();
        assert_eq!(entry(), Some(me.clone()));
        write(Path::new(r"C:\no such folder\0.1.0\rustygroups.exe")).unwrap();
        follow();
        assert_eq!(entry(), Some(me));
        // another copy that is still there keeps its entry
        let other = PathBuf::from(std::env::var("SystemRoot").unwrap()).join("explorer.exe");
        write(&other).unwrap();
        follow();
        assert_eq!(entry(), Some(other));
        set(false).unwrap();
        assert!(!is_on());
        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, key());
        }
    }
}
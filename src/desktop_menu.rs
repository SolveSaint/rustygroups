//! The per-user Windows desktop background verb. No file, folder or global background commands.
use crate::{items::wide, lang::t};
use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::*;

#[cfg(not(test))]
const VERB: &str = r"Software\Classes\DesktopBackground\Shell\RustyGroups.NewGroup";
#[cfg(test)]
const VERB: &str = r"Software\RustyGroups.UnitTest.DesktopVerb";

/// Only the active installed add-on can register. Starting a build or a preview
/// beside it must never point Explorer at the development copy.
fn installed(exe: &Path) -> bool {
    let Some(version) = exe.parent() else { return false };
    let Some(addon) = version.parent() else { return false };
    if !addon.ends_with("rustygroups") || !exe.is_file() {
        return false;
    }
    let Ok(data) = std::fs::read(addon.join("installed.json")) else { return false };
    let Ok(manifest) = serde_json::from_slice::<serde_json::Value>(&data) else { return false };
    let matches = |part: &Path, key: &str| {
        part.file_name().and_then(|s| s.to_str()).is_some_and(|name| manifest[key].as_str().is_some_and(|v| v.eq_ignore_ascii_case(name)))
    };
    matches(version, "version") && matches(exe, "exe")
}

fn put(key: &str, name: &str, value: &str) -> windows::core::Result<()> {
    let v = wide(value);
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            PCWSTR(wide(key).as_ptr()),
            PCWSTR(wide(name).as_ptr()),
            REG_SZ.0,
            Some(v.as_ptr().cast()),
            (v.len() * 2) as u32,
        )
        .ok()
    }
}

fn register(exe: &Path) -> windows::core::Result<()> {
    let program = format!("\"{}\"", exe.display());
    put(&format!(r"{VERB}\command"), "", &format!("{program} --new-zone"))?;
    put(VERB, "Icon", &format!("{program},0"))?;
    put(VERB, "", t("RustyGroups - New zone", "RustyGroups - Zonă nouă"))
}

fn remove() -> windows::core::Result<()> {
    // Remove only the two keys this add-on owns.
    for key in [format!(r"{VERB}\command"), VERB.to_owned()] {
        let result = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, PCWSTR(wide(key).as_ptr())) };
        if result != ERROR_FILE_NOT_FOUND {
            result.ok()?;
        }
    }
    Ok(())
}

pub fn sync(uninstall: bool) {
    if std::env::var_os("RUSTYGROUPS_CONFIG_DIR").is_some() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    if !installed(&exe) {
        return;
    }
    let result = if uninstall { remove() } else { register(&exe) };
    if let Err(e) = result {
        crate::log(&format!("Desktop menu: {e}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(key: &str) -> Option<String> {
        let mut buf = [0u16; 2048];
        let mut size = std::mem::size_of_val(&buf) as u32;
        unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                PCWSTR(wide(key).as_ptr()),
                PCWSTR::null(),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut size),
            )
            .ok()
            .ok()?;
        }
        Some(String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0)?]))
    }

    #[test]
    fn only_active_install_registers_and_the_command_follows_updates() {
        let root = std::env::temp_dir().join(format!("rg menu {} ă", std::process::id()));
        let addon = root.join("rustygroups");
        let manifest = addon.join("installed.json");
        let key = format!(r"{VERB}\command");
        let mut previous: Option<std::path::PathBuf> = None;
        for ver in ["1", "2"] {
            let exe = addon.join(ver).join("rustygroups.exe");
            std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
            std::fs::write(&exe, []).unwrap();
            assert!(!installed(&exe));
            std::fs::write(&manifest, serde_json::json!({"version":ver,"exe":"rustygroups.exe"}).to_string()).unwrap();
            if let Some(ref old) = previous {
                assert!(!installed(old));
            }
            assert!(installed(&exe));
            register(&exe).unwrap();
            assert_eq!(value(&key).unwrap(), format!("\"{}\" --new-zone", exe.display()));
            assert_eq!(value(VERB).unwrap(), t("RustyGroups - New zone", "RustyGroups - Zonă nouă"));
            previous = Some(exe);
        }
        remove().unwrap();
        remove().unwrap();
        assert!(value(VERB).is_none() && value(&key).is_none());
        std::fs::remove_dir_all(root).unwrap();
    }
}

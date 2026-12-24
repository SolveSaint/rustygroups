//! Files that stay on the Desktop while the zone shows them.
//!
//! rustyfiles' desktop and Explorer's both leave out a file with the "hidden" attribute (with "system" beside it, see `COVER`), and rustyfiles keeps its icon's place for when
//! it comes back. So a grouped file is not moved: it is hidden where it is, and shown again when it leaves the zone or the zone ends.
//!
//! The system icons (This PC, the Recycle Bin ...) are no files. Their path here is the shell's name for them, `::{CLSID}`, and what
//! hides them is the user's own setting of Windows, the one behind "Desktop icon settings"; rustyfiles follows it at once.

use crate::items::wide;
use std::path::{Path, PathBuf};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

pub const BIN: &str = "::{645FF040-5081-101B-9F08-00AA002F954E}";
/// This PC, the user's files, Network, the Recycle Bin, Control Panel.
pub const SYSTEM: [&str; 5] = [
    "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}",
    "::{59031A47-3F72-44A7-89C5-5595FE6B30EE}",
    "::{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}",
    BIN,
    "::{5399E694-6CE5-4D6C-8FCE-1D8870FDCBA0}",
];

/// Address the desktop shell view only. Never change selection in an open Explorer folder.
pub(super) fn desktop_view() -> windows::core::Result<IFolderView> {
    use windows::core::{Interface, VARIANT};
    use windows::Win32::System::Com::{CoCreateInstance, IServiceProvider, CLSCTX_ALL};
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
        let mut hwnd = 0;
        let desktop = windows.FindWindowSW(&VARIANT::from(0i32), &VARIANT::default(), SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH)?;
        let service: IServiceProvider = desktop.cast()?;
        let browser: IShellBrowser = service.QueryService(&SID_STopLevelBrowser)?;
        browser.QueryActiveShellView()?.cast()
    }
}

pub(super) fn deselect() -> windows::core::Result<()> {
    let view = desktop_view()?;
    unsafe {
        if view.ItemCount(SVGIO_SELECTION)? > 0 {
            view.SelectItem(-1, SVSI_DESELECTOTHERS.0 as u32)?;
        }
    }
    Ok(())
}

/// Never fall back to the shared Desktop as the destination of a move.
pub fn user_folder() -> Option<PathBuf> {
    std::env::var_os("RUSTYGROUPS_DESKTOP").map(PathBuf::from).or_else(|| known(&FOLDERID_Desktop))
}

/// The user's Desktop and the one all users share.
pub fn folders() -> Vec<PathBuf> {
    user_folder().into_iter().chain(public()).collect()
}

/// The desktop all users share (`RUSTYGROUPS_PUBLIC` for a test copy).
fn public() -> Option<PathBuf> {
    if std::env::var_os("RUSTYGROUPS_DESKTOP").is_some() {
        return std::env::var_os("RUSTYGROUPS_PUBLIC").map(PathBuf::from);
    }
    known(&FOLDERID_PublicDesktop)
}

fn known(id: &windows::core::GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}

pub fn is_system(path: &Path) -> bool {
    path.to_string_lossy().starts_with("::")
}

pub fn is_bin(path: &Path) -> bool {
    path.to_string_lossy().eq_ignore_ascii_case(BIN)
}

/// What is on the desktop now but cannot be dragged from the desktop of rustyfiles: the system icons and the shared shortcuts.
pub fn addable() -> (Vec<PathBuf>, Vec<PathBuf>) {
    let shown = |p: &PathBuf| is_hidden(p) == Some(false);
    let system = SYSTEM.iter().map(PathBuf::from).filter(shown).collect();
    let mut shared: Vec<PathBuf> =
        public().and_then(|d| std::fs::read_dir(d).ok()).map(|d| d.flatten().map(|e| e.path()).filter(shown).collect()).unwrap_or_default();
    shared.sort();
    (system, shared)
}

/// The size of the desktop's pictures at 96 dpi: as rustyfiles has it, else as Explorer has it.
pub fn icon_size() -> Option<i32> {
    let ours = std::env::var_os("APPDATA").and_then(|a| {
        let b = std::fs::read(PathBuf::from(a).join(r"rustyfiles\desktop-layout.json")).ok()?;
        serde_json::from_slice::<serde_json::Value>(&b).ok()?.get("icon_size")?.as_i64()
    });
    let size = ours.or_else(|| dword(w!("Software\\Microsoft\\Windows\\Shell\\Bags\\1\\Desktop"), w!("IconSize")).map(i64::from))?;
    Some(size.clamp(16, 256) as i32)
}

fn dword(key: PCWSTR, name: PCWSTR) -> Option<u32> {
    let (mut v, mut len) = (0u32, 4u32);
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as *mut _), Some(&mut len)) };
    r.is_ok().then_some(v)
}

/// Where Windows keeps which system icons are hidden; a test has a place of its own.
fn system_key() -> PCWSTR {
    if cfg!(test) {
        w!("Software\\RustyGroups.UnitTest")
    } else if std::env::var_os("RUSTYGROUPS_CONFIG_DIR").is_some() {
        w!("Software\\RustyGroups.Test")
    } else {
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\HideDesktopIcons\\NewStartPanel")
    }
}

/// The value's name for a system icon.
fn clsid(path: &Path) -> HSTRING {
    HSTRING::from(path.to_string_lossy().trim_start_matches(':'))
}

/// Lets the user, and nobody else, change the attributes of these shared shortcuts; Windows asks for the administrator's consent.
/// Waits for the answer.
pub fn ask_for_attributes(paths: &[PathBuf]) -> bool {
    let env = |n: &str| std::env::var(n).unwrap_or_default();
    let user = format!("{}\\{}", env("USERDOMAIN"), env("USERNAME"));
    paths.iter().all(|p| unsafe {
        let args = HSTRING::from(grant(p, &user));
        let exe = HSTRING::from(format!(r"{}\System32\icacls.exe", env("SystemRoot")));
        let mut i = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(exe.as_ptr()),
            lpParameters: PCWSTR(args.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        if ShellExecuteExW(&mut i).is_err() {
            return false;
        }
        WaitForSingleObject(i.hProcess, INFINITE);
        let mut code = 1;
        let _ = GetExitCodeProcess(i.hProcess, &mut code);
        let _ = CloseHandle(i.hProcess);
        code == 0
    })
}

fn grant(path: &Path, user: &str) -> String {
    format!("\"{}\" /grant \"{user}:(WA)\"", path.display())
}

/// Whether `path` is directly in one of `folders`. Anything else has no icon on the desktop, so there is nothing to hide.
pub fn is_on(path: &Path, folders: &[PathBuf]) -> bool {
    let low = |p: &Path| p.to_string_lossy().to_lowercase();
    is_system(path) || path.parent().is_some_and(|p| folders.iter().any(|f| low(f) == low(p)))
}

fn attributes(path: &Path) -> Option<u32> {
    let a = unsafe { GetFileAttributesW(PCWSTR(wide(path).as_ptr())) };
    (a != INVALID_FILE_ATTRIBUTES).then_some(a)
}

/// `None`: the file is not there.
pub fn is_hidden(path: &Path) -> Option<bool> {
    if is_system(path) {
        // with nothing set, a fresh Windows shows the bin alone
        return Some(dword(system_key(), PCWSTR(clsid(path).as_ptr())).map_or(!is_bin(path), |v| v != 0));
    }
    attributes(path).map(|a| a & FILE_ATTRIBUTE_HIDDEN.0 != 0)
}

/// Whether nothing shows it, not even a desktop that shows hidden files. `None`: the file is not there.
pub fn is_covered(path: &Path) -> Option<bool> {
    if is_system(path) {
        return is_hidden(path);
    }
    attributes(path).map(|a| a & COVER == COVER)
}

pub fn has_system(path: &Path) -> bool {
    !is_system(path) && attributes(path).is_some_and(|a| a & FILE_ATTRIBUTE_SYSTEM.0 != 0)
}

/// "Hidden" alone is not enough: with "show hidden files" on, rustyfiles and Explorer show such a file dimmed. Together with "system"
/// it is one of the protected files (as desktop.ini is), which have a switch of their own that is nearly always off.
const COVER: u32 = FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0;

/// Takes a file off the desktop; true when it is so afterwards. Every other attribute stays (OneDrive's "always keep on this device"
/// is one).
pub fn hide(path: &Path) -> bool {
    if is_system(path) {
        return set_shown(path, false);
    }
    set(path, COVER, 0) && is_covered(path) == Some(true)
}

/// Shows it again; `system`: it had that attribute before.
pub fn show(path: &Path, system: bool) -> bool {
    if is_system(path) {
        return set_shown(path, true);
    }
    set(path, if system { FILE_ATTRIBUTE_SYSTEM.0 } else { 0 }, COVER) && is_hidden(path) == Some(false)
}

fn set(path: &Path, on: u32, off: u32) -> bool {
    let Some(a) = attributes(path) else { return false };
    let want = a & !off | on;
    if want != a {
        let w = wide(path);
        // zero means "leave as it is" to Windows
        let value = if want == 0 { FILE_ATTRIBUTE_NORMAL.0 } else { want };
        unsafe {
            let _ = SetFileAttributesW(PCWSTR(w.as_ptr()), FILE_FLAGS_AND_ATTRIBUTES(value));
            SHChangeNotify(SHCNE_ATTRIBUTES, SHCNF_PATHW, Some(w.as_ptr() as *const _), None);
        }
    }
    true
}

/// The setting of a system icon.
fn set_shown(path: &Path, shown: bool) -> bool {
    if is_hidden(path) != Some(!shown) {
        let v = !shown as u32;
        unsafe {
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, system_key(), PCWSTR(clsid(path).as_ptr()), REG_DWORD.0, Some(&v as *const _ as *const _), 4);
            // rustyfiles watches the setting; Explorer is told to look at its desktop again
            if let Some(d) = known(&FOLDERID_Desktop) {
                SHChangeNotify(SHCNE_UPDATEDIR, SHCNF_PATHW, Some(wide(d).as_ptr() as *const _), None);
            }
        }
    }
    is_hidden(path) == Some(!shown)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_hidden_and_shown_and_keeps_its_other_attributes() {
        let f = std::env::temp_dir().join(format!("rustygroups-hide-{}.txt", std::process::id()));
        std::fs::write(&f, "x").unwrap();
        let before = attributes(&f).unwrap();
        assert!(hide(&f) && hide(&f));
        assert_eq!(attributes(&f), Some(before | COVER));
        assert!(show(&f, false));
        assert_eq!(attributes(&f), Some(before));
        // one that was a system file before, and one that an older version hid
        set(&f, FILE_ATTRIBUTE_SYSTEM.0, 0);
        assert!(has_system(&f) && hide(&f) && show(&f, true) && has_system(&f));
        set(&f, FILE_ATTRIBUTE_HIDDEN.0, COVER);
        assert_eq!((is_hidden(&f), is_covered(&f)), (Some(true), Some(false)));
        assert!(show(&f, false));
        std::fs::remove_file(&f).unwrap();
        assert!(!hide(&f) && !show(&f, false) && is_hidden(&f).is_none());
    }

    #[test]
    fn a_system_icon_is_hidden_by_its_setting() {
        let (pc, bin) = (PathBuf::from(SYSTEM[0]), PathBuf::from(BIN));
        assert!(is_on(&pc, &[]) && is_system(&bin) && is_bin(&bin) && !is_bin(&pc));
        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, system_key());
        }
        // nothing set: only the bin shows
        assert_eq!((is_hidden(&pc), is_hidden(&bin)), (Some(true), Some(false)));
        assert!(show(&pc, false) && hide(&bin));
        assert_eq!((is_hidden(&pc), is_hidden(&bin)), (Some(false), Some(true)));
        assert_eq!(dword(system_key(), w!("{20D04FE0-3AEA-1069-A2D8-08002B30309D}")), Some(0));
        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, system_key());
        }
    }

    /// A file with the rights a shortcut on the shared desktop has: the granted right is just enough.
    #[test]
    fn a_shared_shortcut_can_be_hidden_after_the_grant() {
        use std::os::windows::process::CommandExt;
        let run = |args: String| std::process::Command::new("icacls").raw_arg(args).output().unwrap().status.success();
        let user = format!("{}\\{}", std::env::var("USERDOMAIN").unwrap(), std::env::var("USERNAME").unwrap());
        let f = std::env::temp_dir().join(format!("rustygroups shared {}.txt", std::process::id()));
        std::fs::write(&f, "x").unwrap();
        assert!(run(format!("\"{}\" /inheritance:r /grant:r \"{user}:(DE,DC)\" *S-1-5-4:(RX)", f.display())));
        // (an administrator's program may do it anyway, as on GitHub's build machine)
        let admin = unsafe { IsUserAnAdmin() }.as_bool();
        assert!(admin || !hide(&f), "without the grant Windows refuses");
        assert!(run(grant(&f, &user)));
        assert!(hide(&f) && show(&f, false));
        assert!(admin || std::fs::write(&f, "y").is_err(), "the contents stay protected");
        std::fs::remove_file(&f).unwrap();
    }

    #[test]
    fn only_what_is_directly_on_a_desktop_counts() {
        let d = [PathBuf::from(r"C:\Users\me\Desktop"), PathBuf::from(r"C:\Users\Public\Desktop")];
        assert!(is_on(Path::new(r"c:\users\me\desktop\Steam.lnk"), &d));
        assert!(is_on(Path::new(r"C:\Users\Public\Desktop\Chrome.lnk"), &d));
        assert!(!is_on(Path::new(r"C:\Users\me\Desktop\dir\a.txt"), &d));
        assert!(!is_on(Path::new(r"D:\a.txt"), &d));
    }
}

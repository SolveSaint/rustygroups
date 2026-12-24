//! The folder's contents: read, drawn as icons and watched on a thread of its own, so a slow disk never holds the window.

use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, SIZE, WAIT_TIMEOUT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::WaitForMultipleObjects;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// Premultiplied BGRA, top row first.
#[derive(Clone)]
pub struct Picture {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
}

#[derive(Clone)]
pub struct Item {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub icon: Option<Picture>,
    /// Last count from the background watcher, shared by the bin icon and its menu.
    pub bin_full: Option<bool>,
    pub bytes: u64,
    pub created: u64,
    pub modified: u64,
}

impl Item {
    pub fn kind(&self) -> String {
        if self.is_dir {
            return "Folder".into();
        }
        self.path.extension().map(|x| x.to_string_lossy().to_uppercase()).unwrap_or_else(|| "File".into())
    }
    pub fn size_text(&self) -> String {
        if self.is_dir {
            return String::new();
        }
        let mut size = self.bytes as f64;
        for unit in ["B", "KB", "MB", "GB", "TB"] {
            if size < 1024. || unit == "TB" {
                return if unit == "B" { format!("{} B", self.bytes) } else { format!("{size:.1} {unit}") };
            }
            size /= 1024.;
        }
        String::new()
    }
    pub fn date_text(&self) -> String {
        use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
        use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
        if self.modified == 0 {
            return String::new();
        }
        let ft = FILETIME { dwLowDateTime: self.modified as u32, dwHighDateTime: (self.modified >> 32) as u32 };
        let (mut utc, mut d) = (SYSTEMTIME::default(), SYSTEMTIME::default());
        unsafe {
            if FileTimeToSystemTime(&ft, &mut utc).is_err() || SystemTimeToTzSpecificLocalTime(None, &utc, &mut d).is_err() {
                return String::new();
            }
        }
        format!("{:04}-{:02}-{:02} {:02}:{:02}", d.wYear, d.wMonth, d.wDay, d.wHour, d.wMinute)
    }
}

pub type Shared = Arc<Mutex<Result<Vec<Item>, String>>>;

pub fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

/// What a zone shows.
#[derive(Clone)]
pub enum Source {
    Folder(PathBuf, Vec<PathBuf>),
    /// These files, in this order; the folders are the ones to watch for changes to them.
    Files {
        files: Vec<PathBuf>,
        watch: Vec<PathBuf>,
    },
}

/// Watches `source` until the returned flag is set, posting `msg` to `hwnd` whenever `out` has a new list.
pub fn watch(source: Source, icon: i32, hwnd: HWND, msg: u32, out: Shared) -> Arc<AtomicBool> {
    let stop = Arc::new(AtomicBool::new(false));
    let (flag, hwnd) = (stop.clone(), hwnd.0 as isize);
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let (mut dirs, has_bin) = match &source {
            Source::Folder(f, icons) => (vec![f.clone()], icons.iter().any(|p| crate::desktop::is_bin(p))),
            Source::Files { files, watch } => (watch.clone(), files.iter().any(|f| crate::desktop::is_bin(f))),
        };
        dirs.truncate(64);
        // Windows sometimes has no icon at the first asking (several zones asking at once): asked again, but not for ever
        let mut again = 5;
        while !flag.load(Ordering::Relaxed) {
            // the watch starts before the read, so a change during the read is not lost
            let filter = FILE_NOTIFY_CHANGE_FILE_NAME
                | FILE_NOTIFY_CHANGE_DIR_NAME
                | FILE_NOTIFY_CHANGE_ATTRIBUTES
                | FILE_NOTIFY_CHANGE_LAST_WRITE
                | FILE_NOTIFY_CHANGE_SIZE;
            let changes: Vec<HANDLE> =
                dirs.iter().filter_map(|d| FindFirstChangeNotificationW(PCWSTR(wide(d).as_ptr()), false, filter).ok()).collect();
            let close = |all: &[HANDLE]| {
                for c in all {
                    let _ = FindCloseChangeNotification(*c);
                }
            };
            let mut list = match &source {
                Source::Folder(f, icons) => read(f, icon).map(|mut items| {
                    items.extend(icons.iter().filter_map(|p| look(p, true, icon)));
                    items
                }),
                Source::Files { files, .. } => {
                    Ok(files.iter().filter_map(|p| look(p, crate::desktop::is_system(p) || p.metadata().ok()?.is_dir(), icon)).collect())
                }
            };
            if flag.load(Ordering::Relaxed) {
                close(&changes);
                break;
            }
            let mut state = has_bin.then(bin_full).flatten();
            if let (Some(full), Ok(items)) = (state, &mut list) {
                set_bin_icon(items, full, icon);
            }
            let missing = again > 0 && list.as_ref().is_ok_and(|v| v.iter().any(|i| i.icon.is_none()));
            *out.lock().unwrap() = list;
            let _ = PostMessageW(HWND(hwnd as *mut _), msg, WPARAM(0), LPARAM(0));
            if changes.is_empty() {
                // the folder is away (an unplugged drive): look again now and then
                std::thread::sleep(std::time::Duration::from_secs(2));
            } else {
                let mut last = std::time::Instant::now();
                while !flag.load(Ordering::Relaxed) && WaitForMultipleObjects(&changes, false, 500) == WAIT_TIMEOUT {
                    // Query the shell on this worker only. No subscriptions to other users' folders,
                    // and no rescanning a whole folder of shortcuts on each bin change.
                    if has_bin && last.elapsed() >= std::time::Duration::from_secs(3) {
                        last = std::time::Instant::now();
                        if let Some(full) = bin_full() {
                            if state != Some(full) {
                                if let Ok(items) = &mut *out.lock().unwrap() {
                                    if set_bin_icon(items, full, icon) {
                                        state = Some(full);
                                        let _ = PostMessageW(HWND(hwnd as *mut _), msg, WPARAM(0), LPARAM(0));
                                    }
                                }
                            }
                        }
                    }
                    if missing {
                        again -= 1;
                        break;
                    }
                }
                close(&changes);
                // many files arriving at once are read once
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
        }
        CoUninitialize();
    });
    stop
}

fn read(folder: &Path, icon: i32) -> Result<Vec<Item>, String> {
    let mut v: Vec<Item> = std::fs::read_dir(folder)
        .map_err(|e| e.to_string())?
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            if m.file_attributes() & (FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0) != 0 {
                return None;
            }
            look(&e.path(), m.is_dir(), icon)
        })
        .collect();
    v.sort_by_cached_key(|i| (!i.is_dir, i.name.to_lowercase()));
    Ok(v)
}

fn look(path: &Path, is_dir: bool, icon: i32) -> Option<Item> {
    let (name, icon) = unsafe { shell_look(path, icon) };
    let name = name.or_else(|| path.file_name().map(|n| n.to_string_lossy().into_owned()))?;
    let (bytes, created, modified) = path.metadata().map(|m| (m.file_size(), m.creation_time(), m.last_write_time())).unwrap_or_default();
    Some(Item { path: path.to_path_buf(), is_dir, name, icon, bin_full: None, bytes, created, modified })
}

/// The name as Windows shows it.
pub fn name(path: &Path) -> String {
    unsafe { shell_name(path) }.unwrap_or_else(|| path.file_name().unwrap_or_default().to_string_lossy().into_owned())
}

unsafe fn shell_name(path: &Path) -> Option<String> {
    let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(wide(path).as_ptr()), None).ok()?;
    let p = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
    let s = p.to_string().ok();
    CoTaskMemFree(Some(p.0 as *const _));
    s
}

/// The name and the icon. The icon only, never a thumbnail: a thumbnail would download a cloud file.
unsafe fn shell_look(path: &Path, size: i32) -> (Option<String>, Option<Picture>) {
    let w = wide(path);
    let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(w.as_ptr()), None) else { return (None, None) };
    let name = shell_name(path);
    let pic = windows_core::Interface::cast::<IShellItemImageFactory>(&item)
        .and_then(|f| f.GetImage(SIZE { cx: size, cy: size }, SIIGBF_ICONONLY))
        .ok()
        .and_then(|b| {
            let p = pixels(b);
            let _ = DeleteObject(b);
            p
        });
    (name, pic)
}

unsafe fn pixels(b: HBITMAP) -> Option<Picture> {
    let mut bm = BITMAP::default();
    if GetObjectW(b, std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut _)) == 0 {
        return None;
    }
    let (w, h) = (bm.bmWidth, bm.bmHeight.abs());
    let mut bi = BITMAPINFO::default();
    bi.bmiHeader = BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
    let mut px = vec![0u32; (w * h) as usize];
    let dc = GetDC(None);
    let n = GetDIBits(dc, b, 0, h as u32, Some(px.as_mut_ptr() as *mut _), &mut bi, DIB_RGB_COLORS);
    ReleaseDC(None, dc);
    if n == 0 {
        return None;
    }
    // nothing drawn at all is no icon
    if px.iter().all(|p| *p == 0) {
        return None;
    }
    // an icon without an alpha channel comes with alpha 0 everywhere: it is opaque
    if px.iter().all(|p| p >> 24 == 0) {
        px.iter_mut().for_each(|p| *p |= 0xff00_0000);
    }
    Some(Picture { w, h, px })
}

#[cfg(test)]
pub static TEST_BIN: std::sync::atomic::AtomicI8 = std::sync::atomic::AtomicI8::new(-1);
fn bin_full() -> Option<bool> {
    #[cfg(test)]
    match TEST_BIN.load(Ordering::Relaxed) {
        0 => return Some(false),
        1 => return Some(true),
        _ => {}
    }
    query_bin()
}
fn query_bin() -> Option<bool> {
    let mut info = SHQUERYRBINFO { cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    unsafe {
        SHQueryRecycleBinW(PCWSTR::null(), &mut info).ok()?;
    }
    Some(info.i64NumItems > 0)
}

fn set_bin_icon(items: &mut [Item], full: bool, size: i32) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{CopyImage, DestroyIcon, GetIconInfo, HICON, ICONINFO, IMAGE_ICON, LR_DEFAULTCOLOR};
    let Some(item) = items.iter_mut().find(|i| crate::desktop::is_bin(&i.path)) else { return false };
    item.bin_full = Some(full);
    let mut stock = SHSTOCKICONINFO { cbSize: std::mem::size_of::<SHSTOCKICONINFO>() as u32, ..Default::default() };
    let mut icon = ICONINFO::default();
    unsafe {
        if SHGetStockIconInfo(
            if full { SIID_RECYCLERFULL } else { SIID_RECYCLER },
            SHGSI_ICON | SHGSI_LARGEICON | SHGSI_SYSICONINDEX,
            &mut stock,
        )
        .is_err()
        {
            return false;
        }
        // Prefer the shell's 48px artwork over the 32px stock fallback.
        use windows::Win32::UI::Controls::{IImageList, ILD_TRANSPARENT};
        let big = SHGetImageList::<IImageList>(SHIL_EXTRALARGE as i32)
            .and_then(|list| list.GetIcon(stock.iSysImageIndex, ILD_TRANSPARENT.0))
            .ok();
        let original = big.unwrap_or(stock.hIcon);
        let scaled = CopyImage(HANDLE(original.0), IMAGE_ICON, size, size, LR_DEFAULTCOLOR).ok().map(|h| HICON(h.0));
        let result = GetIconInfo(scaled.unwrap_or(original), &mut icon);
        if let Some(h) = scaled {
            let _ = DestroyIcon(h);
        }
        if let Some(h) = big {
            let _ = DestroyIcon(h);
        }
        let _ = DestroyIcon(stock.hIcon);
        if result.is_err() {
            return false;
        }
        let pic = pixels(icon.hbmColor);
        let _ = DeleteObject(icon.hbmMask);
        let _ = DeleteObject(icon.hbmColor);
        if let Some(pic) = pic {
            item.icon = Some(pic);
            return true;
        }
    }
    false
}

#[cfg(test)]
mod bin_tests {
    use super::*;
    #[test]
    fn switch_between_real_windows_bin_icons_without_changing_the_bin() {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        }
        let mut items = [look(Path::new(crate::desktop::BIN), true, 48).unwrap()];
        assert!(query_bin().is_some());
        assert!(set_bin_icon(&mut items, false, 48));
        assert_eq!(items[0].bin_full, Some(false));
        let empty = items[0].icon.as_ref().unwrap().px.clone();
        assert!(set_bin_icon(&mut items, true, 48));
        assert_eq!(items[0].bin_full, Some(true));
        assert!(empty != items[0].icon.as_ref().unwrap().px);
        assert!(set_bin_icon(&mut items, false, 48));
        assert_eq!(items[0].bin_full, Some(false));
        assert!(empty == items[0].icon.as_ref().unwrap().px);
        for size in [16, 32, 64, 96] {
            assert!(set_bin_icon(&mut items, true, size));
            let pic = items[0].icon.as_ref().unwrap();
            assert_eq!((pic.w, pic.h), (size, size));
        }
        unsafe {
            CoUninitialize();
        }
    }
}

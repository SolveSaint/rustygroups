//! Files in and out: the drop target, the drag source, and the move or copy itself.

use crate::items::wide;
use std::cell::Cell;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::{implement, Result, HRESULT, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::{MK_CONTROL, MK_LBUTTON, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, PostMessageW, WindowFromPoint};

/// What a drop brought. Posted to the window as a boxed pointer.
pub struct Dropped {
    pub paths: Vec<PathBuf>,
    pub copy: bool,
}

/// One of our grouped items is being dragged. A system icon is no file, but another place in a zone is open to it too.
static OURS: AtomicBool = AtomicBool::new(false);

/// Tells the window about a drop: `over` with wParam 1/0 while something hovers and moves, `dropped` with a `Box<Dropped>` in lParam.
#[implement(IDropTarget)]
pub struct Target {
    pub hwnd: HWND,
    pub over: u32,
    pub dropped: u32,
    pub usable: Cell<bool>,
    /// The zone groups files where they are: a drop moves nothing, and the pointer shows a link.
    pub grouping: Rc<Cell<bool>>,
}

fn hdrop() -> FORMATETC {
    FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 }
}

/// Move, unless Ctrl is held or the source allows only a copy.
fn choose(allowed: DROPEFFECT, ctrl: bool) -> DROPEFFECT {
    let can = |e: DROPEFFECT| allowed.0 & e.0 != 0;
    if can(DROPEFFECT_MOVE) && !(ctrl && can(DROPEFFECT_COPY)) {
        DROPEFFECT_MOVE
    } else if can(DROPEFFECT_COPY) {
        DROPEFFECT_COPY
    } else {
        DROPEFFECT_NONE
    }
}

impl Target {
    fn tell(&self, on: bool) {
        unsafe {
            let _ = PostMessageW(self.hwnd, self.over, WPARAM(on as usize), LPARAM(0));
        }
    }
    unsafe fn set(&self, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> DROPEFFECT {
        let e = if local_drag(self.hwnd) {
            DROPEFFECT_MOVE
        } else if crate::over_system_icon(self.hwnd, POINT { x: at.x, y: at.y }) {
            DROPEFFECT_NONE
        } else if self.usable.get() && self.grouping.get() {
            // (rarely, a source allows no link: what it allows is shown instead, and still nothing is moved)
            [DROPEFFECT_LINK, DROPEFFECT_COPY, DROPEFFECT_MOVE].into_iter().find(|e| (*effect).0 & e.0 != 0).unwrap_or(DROPEFFECT_NONE)
        } else if self.usable.get() {
            choose(*effect, keys.0 & MK_CONTROL.0 != 0)
        } else {
            DROPEFFECT_NONE
        };
        *effect = e;
        e
    }
}

#[allow(non_snake_case)]
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Option<&IDataObject>, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        unsafe {
            let ours = self.grouping.get() && OURS.load(Ordering::Relaxed);
            self.usable.set(ours || data.is_some_and(|d| d.QueryGetData(&hdrop()).is_ok()));
            let e = self.set(keys, at, effect);
            self.tell(e != DROPEFFECT_NONE);
        }
        Ok(())
    }
    fn DragOver(&self, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        if unsafe { self.set(keys, at, effect) } != DROPEFFECT_NONE {
            self.tell(true);
        }
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        self.tell(false);
        Ok(())
    }
    fn Drop(&self, data: Option<&IDataObject>, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.tell(false);
        unsafe {
            let e = self.set(keys, at, effect);
            let paths = data.map(|d| paths_of(d)).unwrap_or_default();
            if e != DROPEFFECT_NONE && !paths.is_empty() {
                let b = Box::new(Dropped { paths, copy: e == DROPEFFECT_COPY });
                let p = Box::into_raw(b);
                if PostMessageW(self.hwnd, self.dropped, WPARAM(0), LPARAM(p as isize)).is_err() {
                    drop(Box::from_raw(p));
                }
            }
            // We move the files ourselves, later. "Move" as the answer would let the source delete the originals, even if the user
            // then cancels our move: the answer for a move done by the target is "none".
            if e == DROPEFFECT_MOVE || self.grouping.get() {
                *effect = DROPEFFECT_NONE;
            }
        }
        Ok(())
    }
}

unsafe fn paths_of(d: &IDataObject) -> Vec<PathBuf> {
    let Ok(mut medium) = d.GetData(&hdrop()) else { return Vec::new() };
    let out = drop_paths(HDROP(medium.u.hGlobal.0));
    ReleaseStgMedium(&mut medium);
    out
}

pub(super) unsafe fn drop_paths(h: HDROP) -> Vec<PathBuf> {
    (0..DragQueryFileW(h, u32::MAX, None))
        .map(|i| {
            let mut buf = vec![0u16; DragQueryFileW(h, i, None) as usize + 1];
            let n = DragQueryFileW(h, i, Some(&mut buf)) as usize;
            PathBuf::from(std::ffi::OsString::from_wide(&buf[..n]))
        })
        .collect()
}

/// Delete the shell item itself, including the .lnk rather than its target.
/// Let Windows ask before any operation that cannot go to the Recycle Bin.
pub fn recycle(owner: HWND, paths: &[PathBuf]) -> Result<bool> {
    if paths.is_empty() || paths.iter().any(|path| crate::desktop::is_system(path) || !path.is_absolute()) {
        return Ok(false);
    }
    unsafe {
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        op.SetOwnerWindow(owner)?;
        op.SetOperationFlags(FOFX_RECYCLEONDELETE | FOFX_ADDUNDORECORD | FOF_WANTNUKEWARNING)?;
        for path in paths {
            let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(wide(path).as_ptr()), None)?;
            op.DeleteItem(&item, None)?;
        }
        op.PerformOperations()?;
        Ok(!op.GetAnyOperationsAborted()?.as_bool())
    }
}

/// Moves or copies with Windows' own engine: its questions, its progress window, its undo. On a thread of its own.
pub fn bring(d: Dropped, folder: PathBuf) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let r = (|| -> Result<()> {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            op.SetOperationFlags(FOF_ALLOWUNDO | FOF_NOCONFIRMMKDIR)?;
            let to: IShellItem = SHCreateItemFromParsingName(PCWSTR(wide(&folder).as_ptr()), None)?;
            for p in &d.paths {
                let from: IShellItem = SHCreateItemFromParsingName(PCWSTR(wide(p).as_ptr()), None)?;
                if d.copy {
                    op.CopyItem(&from, &to, PCWSTR::null(), None)?;
                } else {
                    op.MoveItem(&from, &to, PCWSTR::null(), None)?;
                }
            }
            op.PerformOperations()
        })();
        if let Err(e) = r {
            crate::log(&format!("transfer: {e}"));
        }
        CoUninitialize();
    })
}

static DRAG_ORIGIN: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
pub fn local_drag(hwnd: HWND) -> bool {
    !hwnd.0.is_null() && DRAG_ORIGIN.load(Ordering::Relaxed) == hwnd.0 as isize
}

/// Where a dragged item was let go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Release {
    Nowhere,
    /// In the zone it came from: it is put there in the order.
    Here,
    Desktop,
    /// Another zone that groups files: it takes the file over as it is, with no drop.
    Zone(isize),
    Elsewhere,
}

/// A cloud-backed folder and the Desktop can be different volumes. A normal drop
/// must move the actual item (including a .lnk), even when the shell defaults to copy.
fn desktop_move(keys: MODIFIERKEYS_FLAGS) -> bool {
    keys.0 & (MK_CONTROL.0 | MK_ALT) == 0
}

pub fn move_out(path: PathBuf, desktop: PathBuf) -> Option<std::thread::JoinHandle<()>> {
    let paths = crate::config::incoming(vec![path], &desktop);
    (!paths.is_empty()).then(|| bring(Dropped { paths, copy: false }, desktop))
}

/// The drag of a grouped file. The desktop is never given the drop (the file is on it already, and could be copied beside itself), and
/// any other target gets a file that is visible again, because "hidden" would travel with it.
#[implement(IDropSource)]
struct Source {
    grouped: bool,
    hwnd: HWND,
    path: PathBuf,
    release: Rc<Cell<Release>>,
}

#[allow(non_snake_case)]
impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if escape.as_bool() {
            return DRAGDROP_S_CANCEL;
        }
        if keys.0 & MK_LBUTTON.0 != 0 {
            return S_OK;
        }
        let mut p = POINT::default();
        let at = unsafe {
            let _ = GetCursorPos(&mut p);
            WindowFromPoint(p)
        };
        if at == self.hwnd {
            self.release.set(Release::Here);
            return DRAGDROP_S_CANCEL;
        }
        if !self.grouped {
            if desktop_move(keys) && crate::zorder::desktop_at(p) {
                // Cancel the target's default copy. Only the source schedules the move.
                self.release.set(Release::Desktop);
                return DRAGDROP_S_CANCEL;
            }
            return if crate::desktop::is_system(&self.path) { DRAGDROP_S_CANCEL } else { DRAGDROP_S_DROP };
        }
        if crate::groups(at) {
            self.release.set(Release::Zone(at.0 as isize));
            return DRAGDROP_S_CANCEL;
        }
        if crate::zorder::desktop_at(p) {
            self.release.set(Release::Desktop);
            return DRAGDROP_S_CANCEL;
        }
        if crate::desktop::is_system(&self.path) {
            // This PC is no file: there is nothing to give to another program
            return DRAGDROP_S_CANCEL;
        }
        self.release.set(Release::Elsewhere);
        crate::desktop::show(&self.path, false);
        DRAGDROP_S_DROP
    }
    fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

/// Drags `path` out of the zone; returns when the button is up. `grouped`: the file is on the desktop, hidden by us.
pub fn drag_out(hwnd: HWND, path: &std::path::Path, grouped: bool) -> Result<Release> {
    let release = Rc::new(Cell::new(Release::Nowhere));
    unsafe {
        let mut pidl: *mut ITEMIDLIST = std::ptr::null_mut();
        SHParseDisplayName(PCWSTR(wide(path).as_ptr()), None, &mut pidl, 0, None)?;
        let r = (|| -> Result<()> {
            let list = SHCreateShellItemArrayFromIDLists(&[pidl as *const _])?;
            let data: IDataObject = list.BindToHandler(None, &BHID_DataObject)?;
            let source: Option<IDropSource> = Some(Source { grouped, hwnd, path: path.to_path_buf(), release: release.clone() }.into());
            DRAG_ORIGIN.store(hwnd.0 as isize, Ordering::Relaxed);
            OURS.store(grouped, Ordering::Relaxed);
            let r = SHDoDragDrop(hwnd, &data, source.as_ref(), DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK);
            DRAG_ORIGIN.store(0, Ordering::Relaxed);
            OURS.store(false, Ordering::Relaxed);
            r.map(|_| ())
        })();
        CoTaskMemFree(Some(pidl as *const _));
        r.map(|_| release.get())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The whole way with Windows' real parts: a shell data object is dropped on the target, and the files are moved or copied.
    #[test]
    fn a_dropped_file_is_moved_or_copied_and_the_source_is_never_told_to_delete() {
        use windows::Win32::UI::WindowsAndMessaging::{PeekMessageW, MSG, PM_REMOVE, WM_APP};
        // (Windows answers with the long names, and the folder may be given to us with a short one)
        let temp = std::env::temp_dir().canonicalize().unwrap();
        let base =
            PathBuf::from(temp.to_string_lossy().trim_start_matches(r"\\?\")).join(format!("rustygroups-drop-{}", std::process::id()));
        let (from, zone) = (base.join("desktop"), base.join("zonă"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::create_dir_all(&zone).unwrap();
        unsafe {
            OleInitialize(None).unwrap();
            // no window: the target's messages come to this thread's own queue
            let grouping = Rc::new(Cell::new(false));
            let t: IDropTarget = Target {
                hwnd: HWND::default(),
                over: WM_APP + 2,
                dropped: WM_APP + 3,
                usable: Default::default(),
                grouping: grouping.clone(),
            }
            .into();
            for (name, keys, copy) in [("mută.txt", MODIFIERKEYS_FLAGS(0), false), ("copiază.txt", MK_CONTROL, true)] {
                let file = from.join(name);
                std::fs::write(&file, name).unwrap();
                let mut pidl: *mut ITEMIDLIST = std::ptr::null_mut();
                SHParseDisplayName(PCWSTR(wide(&file).as_ptr()), None, &mut pidl, 0, None).unwrap();
                let list = SHCreateShellItemArrayFromIDLists(&[pidl as *const _]).unwrap();
                let data: IDataObject = list.BindToHandler(None, &BHID_DataObject).unwrap();
                CoTaskMemFree(Some(pidl as *const _));

                let mut e = DROPEFFECT_COPY | DROPEFFECT_MOVE;
                t.DragEnter(&data, keys, POINTL::default(), &mut e).unwrap();
                assert_eq!(e, if copy { DROPEFFECT_COPY } else { DROPEFFECT_MOVE });
                e = DROPEFFECT_COPY | DROPEFFECT_MOVE;
                t.Drop(&data, keys, POINTL::default(), &mut e).unwrap();
                assert_eq!(e, if copy { DROPEFFECT_COPY } else { DROPEFFECT_NONE });

                let mut m = MSG::default();
                assert!(PeekMessageW(&mut m, HWND(-1isize as *mut _), WM_APP + 3, WM_APP + 3, PM_REMOVE).as_bool());
                let d = Box::from_raw(m.lParam.0 as *mut Dropped);
                assert_eq!((d.paths.as_slice(), d.copy), ([file.clone()].as_slice(), copy));
                bring(*d, zone.clone()).join().unwrap();
                assert_eq!(std::fs::read_to_string(zone.join(name)).unwrap(), name);
                assert_eq!(file.exists(), copy);
            }

            // grouping: the same drop is a link, the source hears "none" and the file stays where it is
            grouping.set(true);
            let file = from.join("copiază.txt");
            let mut pidl: *mut ITEMIDLIST = std::ptr::null_mut();
            SHParseDisplayName(PCWSTR(wide(&file).as_ptr()), None, &mut pidl, 0, None).unwrap();
            let list = SHCreateShellItemArrayFromIDLists(&[pidl as *const _]).unwrap();
            let data: IDataObject = list.BindToHandler(None, &BHID_DataObject).unwrap();
            CoTaskMemFree(Some(pidl as *const _));
            let mut e = DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK;
            t.DragEnter(&data, MODIFIERKEYS_FLAGS(0), POINTL::default(), &mut e).unwrap();
            assert_eq!(e, DROPEFFECT_LINK);
            e = DROPEFFECT_COPY | DROPEFFECT_MOVE;
            t.Drop(&data, MODIFIERKEYS_FLAGS(0), POINTL::default(), &mut e).unwrap();
            assert_eq!(e, DROPEFFECT_NONE);
            let mut m = MSG::default();
            assert!(PeekMessageW(&mut m, HWND(-1isize as *mut _), WM_APP + 3, WM_APP + 3, PM_REMOVE).as_bool());
            assert_eq!(Box::from_raw(m.lParam.0 as *mut Dropped).paths, [file.clone()]);
            assert!(file.exists());
        }
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn dragging_a_shortcut_to_the_desktop_moves_only_the_link() {
        use windows::core::Interface;
        assert!(desktop_move(MODIFIERKEYS_FLAGS(0)));
        assert!(!desktop_move(MK_CONTROL));
        assert!(!desktop_move(MODIFIERKEYS_FLAGS(MK_ALT)));
        let dir = std::env::temp_dir().join(format!("rg-move-link-{}", std::process::id()));
        let desktop = dir.join("Desktop");
        std::fs::create_dir_all(&desktop).unwrap();
        let target = dir.join("target.txt");
        std::fs::write(&target, "original").unwrap();
        let link = dir.join("Launcher.lnk");
        unsafe {
            OleInitialize(None).unwrap();
            {
                let shortcut: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
                shortcut.SetPath(PCWSTR(wide(&target).as_ptr())).unwrap();
                shortcut.cast::<IPersistFile>().unwrap().Save(PCWSTR(wide(&link).as_ptr()), true).unwrap();
            }
            OleUninitialize();
        }
        let before = std::fs::read(&link).unwrap();
        move_out(link.clone(), desktop.clone()).unwrap().join().unwrap();
        let moved = desktop.join("Launcher.lnk");
        assert!(!link.exists());
        assert_eq!(std::fs::read(&moved).unwrap(), before);
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "original");
        assert!(move_out(moved.clone(), desktop.clone()).is_none());
        std::fs::remove_file(moved).unwrap();
        std::fs::remove_file(target).unwrap();
        std::fs::remove_dir(desktop).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn a_drop_moves_unless_ctrl_or_a_copy_only_source() {
        let both = DROPEFFECT_COPY | DROPEFFECT_MOVE;
        assert_eq!(choose(both, false), DROPEFFECT_MOVE);
        assert_eq!(choose(both, true), DROPEFFECT_COPY);
        assert_eq!(choose(DROPEFFECT_COPY, false), DROPEFFECT_COPY);
        assert_eq!(choose(DROPEFFECT_MOVE, true), DROPEFFECT_MOVE);
        assert_eq!(choose(DROPEFFECT_LINK, false), DROPEFFECT_NONE);
    }
}

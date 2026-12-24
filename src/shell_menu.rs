//! Let the Windows shell own item commands, including installed shell extensions.
use super::*;
use windows::core::{Interface, Result, PCSTR};

const FIRST: u32 = 1;
const LAST: u32 = 0x7fff;

pub(super) enum Handler {
    V3(IContextMenu3),
    V2(IContextMenu2),
}

impl Handler {
    fn new(context: &IContextMenu) -> Option<Self> {
        context.cast().map(Self::V3).or_else(|_| context.cast().map(Self::V2)).ok()
    }

    // Shell extensions may pump more messages. Never call them with the group state borrowed.
    pub(super) unsafe fn forward(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        if matches!(msg, WM_DRAWITEM | WM_MEASUREITEM) && wp.0 != 0 {
            return None;
        }
        let handler = with(hwnd, |a| a.shell_handler.clone())??;
        match &*handler {
            Self::V3(menu) => {
                let mut result = LRESULT(0);
                menu.HandleMenuMsg2(msg, wp, lp, Some(&mut result)).ok()?;
                Some(result)
            }
            Self::V2(menu) if msg != WM_MENUCHAR => {
                menu.HandleMenuMsg(msg, wp, lp).ok()?;
                Some(LRESULT(matches!(msg, WM_DRAWITEM | WM_MEASUREITEM) as isize))
            }
            _ => None,
        }
    }
}

struct Popup {
    menu: HMENU,
    context: IContextMenu,
}

impl Drop for Popup {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyMenu(self.menu);
        }
    }
}

impl Popup {
    unsafe fn new(path: &Path, extended: bool) -> Result<Self> {
        // Bind to the item itself (including .lnk files and virtual desktop icons).
        let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(wide(path).as_ptr()), None)?;
        let context: IContextMenu = item.BindToHandler(None, &BHID_SFUIObject)?;
        let popup = Self { menu: CreatePopupMenu()?, context };
        let flags = if extended { CMF_EXTENDEDVERBS } else { CMF_NORMAL };
        popup.context.QueryContextMenu(popup.menu, 0, FIRST, LAST, flags)?;
        Ok(popup)
    }
}

pub(super) fn show(hwnd: HWND, path: &Path, at: POINT) -> Result<()> {
    unsafe {
        let down = |key: VIRTUAL_KEY| GetKeyState(key.0 as i32) < 0;
        let popup = Popup::new(path, down(VK_SHIFT))?;
        let handler = Handler::new(&popup.context).map(Rc::new);
        if with(hwnd, |a| a.shell_handler = handler).is_none() {
            return Ok(());
        }
        let _ = SetForegroundWindow(hwnd);
        let id = TrackPopupMenu(popup.menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, at.x, at.y, 0, hwnd, None).0 as u32;
        let active = with(hwnd, |a| a.shell_handler.take());
        if active.is_none() || !(FIRST..=LAST).contains(&id) {
            return Ok(());
        }
        // The shell expects a zero-based command offset, not the menu ID.
        let offset = (id - FIRST) as usize;
        let mut mask = SEE_MASK_UNICODE | CMIC_MASK_PTINVOKE;
        if down(VK_SHIFT) {
            mask |= CMIC_MASK_SHIFT_DOWN;
        }
        if down(VK_CONTROL) {
            mask |= CMIC_MASK_CONTROL_DOWN;
        }
        let dir = path.parent().map(wide);
        let info = CMINVOKECOMMANDINFOEX {
            cbSize: std::mem::size_of::<CMINVOKECOMMANDINFOEX>() as u32,
            fMask: mask,
            hwnd,
            lpVerb: PCSTR(offset as *const u8),
            lpVerbW: PCWSTR(offset as *const u16),
            lpDirectoryW: dir.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
            nShow: SW_SHOWNORMAL.0,
            ptInvoke: at,
            ..Default::default()
        };
        popup.context.InvokeCommand(std::ptr::addr_of!(info).cast())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_populates_item_menus_without_invoking_commands() {
        let dir = std::env::temp_dir().join(format!("rg-shell-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("Sample & Test.txt");
        let shortcut = dir.join("Sample.lnk");
        std::fs::write(&file, "sample").unwrap();
        unsafe {
            OleInitialize(None).unwrap();
            {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
                link.SetPath(PCWSTR(wide(&file).as_ptr())).unwrap();
                link.cast::<IPersistFile>().unwrap().Save(PCWSTR(wide(&shortcut).as_ptr()), true).unwrap();
            }
            for path in [file.as_path(), dir.as_path(), shortcut.as_path()].into_iter().chain(desktop::SYSTEM.map(Path::new)) {
                let popup = Popup::new(path, false).unwrap();
                let count = GetMenuItemCount(popup.menu);
                assert!(count > 0, "empty Windows menu for {path:?}");
                assert!((0..count).any(|i| (FIRST..=LAST).contains(&GetMenuItemID(popup.menu, i))));
                println!("{path:?} has {count} menu entries");
            }
            OleUninitialize();
        }
        std::fs::remove_file(shortcut).unwrap();
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}

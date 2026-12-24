//! Windows file clipboard shared with Explorer and other file managers.
use super::*;
use windows::core::{Error, Result};
use windows::Win32::System::Ole::{CF_HDROP, DROPEFFECT_COPY, DROPEFFECT_MOVE};
use windows::Win32::System::{DataExchange::*, Memory::*};

// Exercise the same command handlers in hidden test windows without opening
// or replacing the user's clipboard.
#[cfg(test)]
thread_local! { static PRIVATE: RefCell<Option<(Vec<PathBuf>, bool, u32)>> = const {RefCell::new(None)}; }

struct Clipboard;
impl Clipboard {
    fn open(owner: HWND) -> Result<Self> {
        unsafe {
            OpenClipboard(owner)?;
        }
        Ok(Self)
    }
}
impl Drop for Clipboard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

struct Block(HGLOBAL);
impl Block {
    fn new(bytes: &[u8]) -> Result<Self> {
        unsafe {
            let block = Self(GlobalAlloc(GMEM_MOVEABLE, bytes.len())?);
            let ptr = GlobalLock(block.0);
            if ptr.is_null() {
                return Err(Error::from_win32());
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast(), bytes.len());
            let _ = GlobalUnlock(block.0);
            Ok(block)
        }
    }
    fn publish(self, format: u32) -> Result<()> {
        unsafe {
            SetClipboardData(format, HANDLE(self.0 .0))?;
        }
        std::mem::forget(self); // Windows owns it now.
        Ok(())
    }
}
impl Drop for Block {
    fn drop(&mut self) {
        unsafe {
            let _ = GlobalFree(self.0);
        }
    }
}

fn files(paths: &[PathBuf]) -> Result<Block> {
    // DROPFILES followed by a double-NUL-terminated list of UTF-16 paths.
    let size = std::mem::size_of::<DROPFILES>();
    let mut bytes = vec![0u8; size];
    bytes[..4].copy_from_slice(&(size as u32).to_le_bytes());
    bytes[size - 4..].copy_from_slice(&1u32.to_le_bytes());
    for p in paths {
        for ch in wide(p) {
            bytes.extend_from_slice(&ch.to_le_bytes());
        }
    }
    bytes.extend_from_slice(&[0, 0]);
    Block::new(&bytes)
}

fn format() -> Result<u32> {
    let f = unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) };
    if f == 0 {
        Err(Error::from_win32())
    } else {
        Ok(f)
    }
}

pub fn put(hwnd: HWND, paths: &[PathBuf], cut: bool) -> Result<()> {
    if paths.is_empty() {
        return Ok(());
    }
    if cfg!(test) {
        #[cfg(test)]
        PRIVATE.with(|c| c.replace(Some((paths.to_vec(), cut, 1))));
        return Ok(());
    }
    let fmt = format()?;
    let data = files(paths)?;
    let effect = if cut { DROPEFFECT_MOVE } else { DROPEFFECT_COPY };
    let preferred = Block::new(&effect.0.to_le_bytes())?;
    let _open = Clipboard::open(hwnd)?;
    unsafe {
        EmptyClipboard()?;
    }
    data.publish(CF_HDROP.0.into())?;
    preferred.publish(fmt)
}

unsafe fn is_cut(mem: HGLOBAL) -> bool {
    if GlobalSize(mem) < 4 {
        return false;
    }
    let p = GlobalLock(mem);
    if p.is_null() {
        return false;
    }
    let effect = std::ptr::read_unaligned(p.cast::<u32>());
    let _ = GlobalUnlock(mem);
    effect == DROPEFFECT_MOVE.0
}

pub fn get(hwnd: HWND) -> Result<Option<(Vec<PathBuf>, bool, u32)>> {
    #[cfg(test)]
    if cfg!(test) {
        return Ok(PRIVATE.with(|c| c.borrow().clone()));
    }
    let _open = Clipboard::open(hwnd)?;
    unsafe {
        let Ok(data) = GetClipboardData(CF_HDROP.0.into()) else { return Ok(None) };
        let paths = transfer::drop_paths(HDROP(data.0));
        let cut = GetClipboardData(format()?).is_ok_and(|m| is_cut(HGLOBAL(m.0)));
        Ok(Some((paths, cut, GetClipboardSequenceNumber())))
    }
}

pub fn finish_cut(hwnd: HWND, sequence: u32) {
    if cfg!(test) {
        #[cfg(test)]
        PRIVATE.with(|c| c.take());
        return;
    }
    if let Ok(_open) = Clipboard::open(hwnd) {
        unsafe {
            if sequence != 0 && GetClipboardSequenceNumber() == sequence {
                let _ = EmptyClipboard();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_decodes_unicode_file_list_and_preferred_effect_without_touching_the_clipboard() {
        let paths: Vec<PathBuf> = [r"C:\one two\Žluťoučký.lnk", r"D:\音乐\test.txt"].map(PathBuf::from).into();
        let data = files(&paths).unwrap();
        unsafe {
            assert_eq!(transfer::drop_paths(HDROP(data.0 .0)), paths);
            assert!(is_cut(Block::new(&DROPEFFECT_MOVE.0.to_le_bytes()).unwrap().0));
            assert!(!is_cut(Block::new(&DROPEFFECT_COPY.0.to_le_bytes()).unwrap().0));
        }
    }
}

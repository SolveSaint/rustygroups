//! Request the running file manager's menu. An absent or incompatible
//! provider leaves the existing Windows shell and its extensions in charge.
use super::*;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};
use windows::core::PWSTR;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Pipes::*;
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::*;

pub(super) struct Pending {
    path: PathBuf,
    dir: bool,
    point: POINT,
    result: Receiver<Outcome>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Outcome {
    Shell,
    Dismiss,
    Open,
    Key(VIRTUAL_KEY, bool),
}

fn response(accepted: bool, byte: Option<u8>) -> Outcome {
    match (accepted, byte) {
        (false, _) | (_, Some(b'F')) => Outcome::Shell,
        (_, Some(b'O')) => Outcome::Open,
        (_, Some(b'C')) => Outcome::Key(VK_C, true),
        (_, Some(b'X')) => Outcome::Key(VK_X, true),
        (_, Some(b'R')) => Outcome::Key(VK_F2, false),
        (_, Some(b'D')) => Outcome::Key(VK_DELETE, false),
        _ => Outcome::Dismiss,
    }
}

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn connect() -> Option<Handle> {
    let name = match std::env::var("RUSTYFILES_MENU_CHANNEL") {
        Ok(n) if !n.is_empty() && n.len() <= 64 && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') => n,
        Err(_) if std::env::var_os("RUSTYGROUPS_CONFIG_DIR").is_none() => "default".into(),
        _ => return None,
    };
    let expected = std::env::var_os("RUSTYFILES_MENU_EXE")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join(r"rustyfiles\current\rustyfiles.exe")))?;
    unsafe {
        let mut session = 0;
        ProcessIdToSessionId(std::process::id(), &mut session).ok()?;
        let pipe = wide(format!(r"\\.\pipe\rustyfiles-menu-v1-{session}-{name}"));
        let h = Handle(
            CreateFileW(
                PCWSTR(pipe.as_ptr()),
                GENERIC_READ.0 | GENERIC_WRITE.0,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                None,
            )
            .ok()?,
        );
        // A pipe name alone is not proof of who is asking for the item's path.
        let (mut pid, mut remote) = (0, 0);
        GetNamedPipeServerSessionId(h.0, &mut remote).ok()?;
        GetNamedPipeServerProcessId(h.0, &mut pid).ok()?;
        if remote != session {
            return None;
        }
        let process = Handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        let mut buf = vec![0u16; 32768];
        let mut n = buf.len() as u32;
        QueryFullProcessImageNameW(process.0, PROCESS_NAME_FORMAT(0), PWSTR(buf.as_mut_ptr()), &mut n).ok()?;
        let actual = PathBuf::from(String::from_utf16(&buf[..n as usize]).ok()?);
        // Packaged apps can see a redirected LocalAppData path. Compare the
        // resolved files in that case, never just their executable names.
        if actual != expected && actual.canonicalize().ok()? != expected.canonicalize().ok()? {
            return None;
        }
        let _ = AllowSetForegroundWindow(pid);
        Some(h)
    }
}

fn read(h: HANDLE, wait: Duration) -> Option<u8> {
    let end = Instant::now() + wait;
    let mut delay = 2;
    unsafe {
        loop {
            let mut available = 0;
            PeekNamedPipe(h, None, 0, None, Some(&mut available), None).ok()?;
            if available > 0 {
                let mut b = [0u8];
                let mut n = 0;
                ReadFile(h, Some(&mut b), Some(&mut n), None).ok()?;
                return (n == 1).then_some(b[0]);
            }
            if Instant::now() >= end {
                return None;
            }
            std::thread::sleep(Duration::from_millis(delay));
            delay = (delay * 2).min(16);
        }
    }
}

fn ask(data: &[u8]) -> Outcome {
    let Some(pipe) = connect() else { return Outcome::Shell };
    let mut n = 0;
    if unsafe { WriteFile(pipe.0, Some(data), Some(&mut n), None) }.is_err() || n as usize != data.len() {
        return Outcome::Shell;
    }
    let first = read(pipe.0, Duration::from_millis(950));
    let accepted = first == Some(b'A');
    let result = if accepted { read(pipe.0, Duration::from_secs(300)) } else { first };
    response(accepted, result)
}

fn fallback(hwnd: HWND, path: &Path, point: POINT) {
    let result = shell_menu::show(hwnd, path, point);
    with(hwnd, |a| a.menu = false);
    if let Err(e) = result {
        if e.code() != windows::core::HRESULT::from_win32(ERROR_CANCELLED.0) {
            log(&format!("Windows item menu: {e}"));
        }
    }
}

pub(super) fn start(hwnd: HWND, path: PathBuf, dir: bool, point: POINT) {
    let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) < 0 };
    let Some(p) = path.to_str().filter(|s| !desktop::is_system(&path) && !s.starts_with(r"\\")) else {
        return fallback(hwnd, &path, point);
    };
    let mut data = serde_json::json!({"path":p,"x":point.x,"y":point.y,"dir":dir,"shift":shift}).to_string().into_bytes();
    data.push(b'\n');
    if data.len() > 32768 {
        return fallback(hwnd, &path, point);
    }
    let (tx, result) = mpsc::channel();
    let raw = hwnd.0 as usize;
    if std::thread::Builder::new()
        .name("zone-menu".into())
        .spawn(move || {
            let answer = ask(&data);
            if tx.send(answer).is_ok() {
                unsafe {
                    let _ = PostMessageW(HWND(raw as _), WM_MENU_DONE, WPARAM(0), LPARAM(0));
                }
            }
        })
        .is_err()
    {
        return fallback(hwnd, &path, point);
    }
    with(hwnd, |a| a.addon_menu = Some(Pending { path, dir, point, result }));
}

pub(super) fn finish(hwnd: HWND) {
    // Never trust a message's payload as a command. The answer comes through
    // our own worker and is bound to the original file, even after a re-sort.
    let pending = with(hwnd, |a| {
        let action = a.addon_menu.as_ref()?.result.try_recv().ok()?;
        let p = a.addon_menu.take()?;
        a.menu = false;
        let i = a.items.iter().position(|it| it.path == p.path)?;
        if action == Outcome::Dismiss || action == Outcome::Shell && unsafe { GetForegroundWindow() } != hwnd {
            if a.selected.len() == 1 && a.selected.contains(&i) {
                a.selected.clear();
                a.hover = None;
                a.draw(hwnd);
            }
            return None;
        }
        if action != Outcome::Shell {
            a.selected = [i].into();
            a.draw(hwnd);
        }
        Some((action, p))
    })
    .flatten();
    let Some((action, p)) = pending else { return };
    match action {
        Outcome::Shell => {
            with(hwnd, |a| a.menu = true);
            fallback(hwnd, &p.path, p.point);
        }
        Outcome::Dismiss => {}
        Outcome::Open => open(&p.path, p.dir),
        Outcome::Key(key, ctrl) => {
            if key == VK_F2 {
                select_group_item(hwnd);
            }
            shortcuts::key(hwnd, key, ctrl);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fallback_before_acceptance_and_on_refusal_only() {
        assert_eq!(response(false, None), Outcome::Shell);
        assert_eq!(response(false, Some(b'D')), Outcome::Shell);
        assert_eq!(response(true, Some(b'F')), Outcome::Shell);
        assert_eq!(response(true, None), Outcome::Dismiss);
        assert_eq!(response(true, Some(b'-')), Outcome::Dismiss);
        assert_eq!(response(true, Some(b'?')), Outcome::Dismiss);
        assert_eq!(response(true, Some(b'R')), Outcome::Key(VK_F2, false));
        assert_eq!(response(true, Some(b'O')), Outcome::Open);
    }
}

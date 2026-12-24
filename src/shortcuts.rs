//! File commands are scoped to the active panel, never registered globally.
use super::*;
mod clipboard;
mod paste;

fn ready(a: &App) -> bool {
    !a.menu && a.edit.is_none() && a.press.is_none() && !a.drop && !a.collapsed() && !a.ghost() && a.transferring.is_empty()
}

fn selected(a: &App) -> Vec<PathBuf> {
    a.selected
        .iter()
        .filter_map(|i| a.items.get(*i))
        .filter(|i| a.cfg.folder.is_some() || a.cfg.members.iter().any(|m| config::same(&m.path, &i.path)))
        .map(|i| i.path.clone())
        .collect()
}

fn file(p: &Path) -> bool {
    p.is_absolute() && p.file_name().is_some() && !desktop::is_system(p)
}

pub fn key(hwnd: HWND, key: VIRTUAL_KEY, ctrl: bool) {
    if !with(hwnd, |a| ready(a)).unwrap_or(false) {
        return;
    }
    match (ctrl, key) {
        (true, VK_A) => {
            with(hwnd, |a| {
                a.selected = (0..a.items.len()).collect();
                a.draw(hwnd);
            });
            unsafe {
                SetTimer(hwnd, TIMER_SELECTION, 25, None);
            }
        }
        (true, VK_C | VK_X) => {
            let mut paths = with(hwnd, |a| selected(a)).unwrap_or_default();
            paths.retain(|p| file(p));
            if let Err(e) = clipboard::put(hwnd, &paths, key == VK_X) {
                log(&format!("Clipboard: {e}"));
            }
        }
        (true, VK_V) => match clipboard::get(hwnd) {
            Ok(Some((paths, cut, seq))) => {
                if paste_into(hwnd, paths, cut) && cut {
                    clipboard::finish_cut(hwnd, seq);
                }
            }
            Err(e) => log(&format!("Clipboard: {e}")),
            _ => {}
        },
        (false, VK_DELETE) => delete(hwnd),
        (false, VK_F2) => {
            let item = with(hwnd, |a| {
                if a.selected.len() != 1 {
                    return None;
                }
                let i = *a.selected.first()?;
                let p = a.items.get(i)?.path.clone();
                file(&p).then(|| (p, a.layout(scale(hwnd)).cell(a.cells.get(i).copied().unwrap_or(i))))
            })
            .flatten();
            if item.is_some() {
                begin_edit(hwnd, item);
            }
        }
        _ => {}
    }
}

// Desktop zones conceal managed files. Restore their original attributes while
// Windows operates on them. Shell dialogs can pump messages, so release all App
// borrows and suppress reconcealment until the operation finishes.
fn operate(hwnd: HWND, paths: &[PathBuf], action: impl FnOnce() -> windows::core::Result<bool>) -> bool {
    with(hwnd, |a| {
        a.menu = true;
        a.selected.clear();
        a.hover = None;
        a.draw(hwnd);
    });
    let mut owners = Vec::new();
    let mut managed = Vec::new();
    for h in windows() {
        with(h, |a| {
            if a.cfg.folder.is_some() || !a.transferring.is_empty() {
                return;
            }
            for m in &a.cfg.members {
                if !desktop::is_system(&m.path) && paths.iter().any(|p| config::same(p, &m.path)) {
                    a.transferring.push(m.path.clone());
                    if m.ours {
                        managed.push((m.path.clone(), m.system));
                    }
                }
            }
            if !a.transferring.is_empty() {
                owners.push(h);
            }
        });
    }
    let result =
        if managed.iter().all(|(p, system)| desktop::show(p, *system)) { action() } else { Err(windows::core::Error::from_win32()) };
    for h in owners {
        with(h, |a| {
            let touched = std::mem::take(&mut a.transferring);
            let before = a.cfg.members.len();
            a.cfg.members.retain(|m| {
                !(touched.contains(&m.path) && std::fs::symlink_metadata(&m.path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound))
            });
            if before != a.cfg.members.len() {
                a.save();
            }
            a.conceal();
            if h != hwnd {
                a.watch(h);
            }
        });
    }
    with(hwnd, |a| {
        a.menu = false;
        a.watch(hwnd);
        a.draw(hwnd);
    });
    result.unwrap_or_else(|e| {
        if e.code() != windows::core::HRESULT::from_win32(ERROR_CANCELLED.0) {
            log(&format!("File operation: {e}"));
        }
        false
    })
}

fn delete(hwnd: HWND) {
    let Some(paths) = with(hwnd, |a| ready(a).then(|| selected(a))).flatten() else { return };
    if paths.is_empty() {
        return;
    }
    let (icons, files): (Vec<_>, Vec<_>) = paths.into_iter().partition(|p| desktop::is_system(p));
    if operate(hwnd, &files, || if files.is_empty() { Ok(true) } else { transfer::recycle(hwnd, &files) }) && !icons.is_empty() {
        with(hwnd, |a| {
            for path in icons {
                if a.cfg.folder.is_none() {
                    a.release(&path);
                } else {
                    a.cfg.options.set_icon(&path.to_string_lossy(), false);
                }
            }
            a.save();
            a.watch(hwnd);
            a.draw(hwnd);
        });
    }
}

fn paste_into(hwnd: HWND, paths: Vec<PathBuf>, cut: bool) -> bool {
    let Some(target) = with(hwnd, |a| ready(a).then(|| a.cfg.folder.clone())).flatten() else { return false };
    let desktop_group = target.is_none();
    let Some(folder) = target.or_else(desktop::user_folder) else { return false };
    let mut added = Vec::new();
    let mut pending = Vec::new();
    let desktops = desktop::folders();
    if paths.is_empty() {
        return false;
    }
    for p in paths {
        if !file(&p) || folder.ancestors().any(|f| config::same(&p, f)) {
            return false;
        }
        if cut && desktop_group && desktop::is_on(&p, &desktops) {
            if !p.try_exists().unwrap_or(false) {
                return false;
            }
            added.push(p);
        } else if !(cut && p.parent().is_some_and(|f| config::same(f, &folder))) && !pending.contains(&p) {
            pending.push(p);
        }
    }
    let ok = pending.is_empty() || operate(hwnd, &pending, || paste::run(hwnd, &pending, &folder, cut, &mut added));
    if desktop_group && !added.is_empty() {
        group(hwnd, added, usize::MAX);
    }
    ok
}

fn shortcut(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("lnk") || ext.eq_ignore_ascii_case("url")) && !path.is_dir()
}

pub fn edit_name(path: &Path) -> (String, isize) {
    let name = if shortcut(path) { path.file_stem() } else { path.file_name() }.unwrap_or_default();
    let stem = if path.is_dir() || shortcut(path) { name } else { path.file_stem().unwrap_or(name) };
    (name.to_string_lossy().into_owned(), (wide(stem).len() - 1) as isize)
}

fn rename_file(old: &Path, name: &str) -> std::io::Result<PathBuf> {
    if !file(old)
        || name.is_empty()
        || name.ends_with(['.', ' '])
        || name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        || name.chars().any(char::is_control)
    {
        return Err(std::io::Error::from(std::io::ErrorKind::InvalidInput));
    }
    let mut leaf = std::ffi::OsString::from(name);
    if shortcut(old) {
        leaf.push(".");
        leaf.push(old.extension().unwrap());
    }
    let new = old.with_file_name(leaf);
    // Unlike std::fs::rename, MoveFileW never replaces an existing file.
    if new != old {
        unsafe {
            windows::Win32::Storage::FileSystem::MoveFileW(PCWSTR(wide(old).as_ptr()), PCWSTR(wide(&new).as_ptr()))?;
        }
    }
    Ok(new)
}

pub fn rename_item(hwnd: HWND, old: &Path, name: &str) {
    match rename_file(old, name) {
        Ok(new) => {
            for h in windows() {
                with(h, |a| {
                    let mut changed = h == hwnd;
                    for m in &mut a.cfg.members {
                        if config::same(&m.path, old) {
                            m.path = new.clone();
                            changed = true;
                        }
                    }
                    if changed {
                        a.cfg.options.renamed(old, &new);
                        a.selected.clear();
                        a.save();
                        a.watch(h);
                        a.draw(h);
                    }
                });
            }
        }
        Err(e) => {
            settings::message(hwnd, &format!("{}\n{e}", t("Cannot rename item.", "Redenumirea nu a reușit.")), MB_ICONWARNING);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rename_preserves_shortcuts_and_rejects_collisions_and_other_directories() {
        let dir = std::env::temp_dir().join(format!("rg-rename-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let original = dir.join("one.lnk");
        let existing = dir.join("two.lnk");
        std::fs::write(&original, b"one").unwrap();
        std::fs::write(&existing, b"two").unwrap();
        assert_eq!(edit_name(&original), ("one".into(), 3));
        assert_eq!(edit_name(&dir.join("file.txt")), ("file.txt".into(), 4));
        for invalid in ["two", "..", r"..\bad", "x:stream", "bad?"] {
            assert!(rename_file(&original, invalid).is_err());
        }
        let new = rename_file(&original, "new.name").unwrap();
        assert_eq!(new, dir.join("new.name.lnk"));
        assert_eq!(std::fs::read(&new).unwrap(), b"one");
        assert_eq!(std::fs::read(&existing).unwrap(), b"two");
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn shell_reports_the_exact_destination_after_a_collision() {
        let dir = std::env::temp_dir().join(format!("rg-paste-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("example.txt");
        std::fs::write(&path, b"original").unwrap();
        let mut added = Vec::new();
        unsafe {
            OleInitialize(None).unwrap();
        }
        let done = paste::run(HWND::default(), std::slice::from_ref(&path), &dir, false, &mut added);
        unsafe {
            OleUninitialize();
        }
        assert!(done.unwrap());
        assert_eq!(added.len(), 1);
        assert_ne!(added[0], path);
        assert_eq!(std::fs::read(&added[0]).unwrap(), b"original");
        assert!(path.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}

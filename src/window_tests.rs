//! Exercise the real window procedure, persistence and painting without showing windows.
//! The optional Portals import and local PNGs are opt-in, never CI artifacts.
use super::*;
use std::time::{Duration, Instant};
thread_local! {pub static CAPTURE:RefCell<Option<PathBuf>>=const{RefCell::new(None)};}
fn pump(ms: u64) {
    let until = Instant::now() + Duration::from_millis(ms);
    unsafe {
        while Instant::now() < until {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
#[test]
fn hidden_desktop_windows() {
    let dir = std::env::temp_dir().join(format!("rg-test-{}", std::process::id()));
    let input = dir.join("sample");
    std::fs::create_dir_all(&input).unwrap();
    std::fs::write(input.join("sample.txt"), "sample").unwrap();
    let mut sample = config::fresh("Sample".into(), Rect { x: 20, y: 20, w: 415, h: 330 });
    sample.folder = Some(input.clone());
    let private = std::env::var_os("RG_TEST_PORTALS");
    let zones = if let Some(path) = std::env::var_os("RG_TEST_BACKUP") {
        layouts::restore(&PathBuf::from(path)).unwrap()
    } else if let Some(path) = private {
        layouts::portals(&PathBuf::from(path)).unwrap()
    } else {
        vec![sample]
    };
    let total = zones.len();
    STORE.with(|s| *s.borrow_mut() = Store { dir: dir.clone(), zones: zones.iter().map(|z| (0, z.clone())).collect() });
    unsafe {
        OleInitialize(None).unwrap();
        paint::start();
        let class = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(proc),
            hInstance: GetModuleHandleW(None).unwrap().into(),
            lpszClassName: names().0,
            ..Default::default()
        };
        assert_ne!(RegisterClassW(&class), 0);
        for zone in zones {
            assert!(zone.folder.is_some() && zone.members.is_empty());
            create(zone).unwrap();
        }
        let all = windows();
        assert_eq!(all.len(), total);
        let until = Instant::now() + Duration::from_secs(12);
        while Instant::now() < until && all.iter().any(|h| with(*h, |a| a.items.is_empty()).unwrap()) {
            pump(50)
        }
        if let Ok(value) = std::env::var("RG_TEST_PADDING") {
            config::set_vertical_padding(Some(value.parse().unwrap()));
        }
        let mut items = 0;
        for (i, h) in all.iter().copied().enumerate() {
            assert!(!IsWindowVisible(h).as_bool());
            with(h, |a| {
                assert!(a.note.is_none(), "zone {i} failed to load");
                items += a.items.len();
                if let Some(dest) = std::env::var_os("RG_TEST_PREVIEW") {
                    if let Some(name) = std::env::var_os("RG_TEST_ZONE") {
                        if a.cfg.title != name.to_string_lossy() {
                            return;
                        }
                    }
                    let dest = PathBuf::from(dest);
                    CAPTURE.with(|p| p.replace(Some(dest.join(format!("zone-{i}-saved.png")))));
                    a.draw(h);
                    if !a.items.is_empty() {
                        a.selected = [1.min(a.items.len() - 1)].into();
                        CAPTURE.with(|p| p.replace(Some(dest.join(format!("zone-{i}-selected.png")))));
                        a.draw(h);
                        a.selected.clear();
                    }
                    let saved_layout = a.layout(scale(h));
                    if saved_layout.vertical_padding.is_some() {
                        let full = Layout { h: a.cfg.h, ..saved_layout };
                        let original = Layout { vertical_padding: None, ..full };
                        println!(
                            "zone {i}: {} items, {} cols, scroll {} -> {} px, height {}",
                            a.items.len(),
                            full.cols(),
                            original.max_scroll(),
                            full.max_scroll(),
                            full.h
                        );
                    }
                    if saved_layout.view != options::View::Icons {
                        println!("zone {i}: {} px widest name, {} column(s)", saved_layout.name_width, saved_layout.cols());
                    }
                    if a.cfg.options.recycle_bin {
                        let index = a.items.iter().position(|item| desktop::is_bin(&item.path)).unwrap();
                        assert!(a.items[index].icon.is_some());
                        if a.cfg.options.custom_grid() {
                            let l = a.layout(scale(h));
                            let cell = l.cell(a.cells[index]);
                            assert_eq!(l.hit(cell.x + cell.w / 2, cell.y + cell.h / 2), Hit::Item(a.cells[index]));
                        }
                    }
                    if std::env::var_os("RG_TEST_THEMES").is_some() {
                        themes::capture(a, h, &dest, i);
                    }
                    let saved = a.cfg.clone();
                    for (mode, w) in [(options::View::List, 221), (options::View::Details, 465), (options::View::Icons, 802)] {
                        a.cfg.w = w;
                        a.cfg.h = if mode == options::View::Icons { 218 } else { 558 };
                        a.cfg.options.view = mode;
                        CAPTURE.with(|p| p.replace(Some(dest.join(format!("zone-{i}-{mode:?}.png")))));
                        a.draw(h);
                    }
                    a.cfg.options.view = options::View::Details;
                    a.cfg.w = 1080;
                    a.cfg.h = 558;
                    CAPTURE.with(|p| p.replace(Some(dest.join(format!("zone-{i}-wide.png")))));
                    a.draw(h);
                    a.cfg = saved;
                }
            });
        }
        assert!(items > 0);
        println!("{} hidden windows, {} items", all.len(), items);
        let h = all[0];
        if std::env::var_os("RG_TEST_BACKUP").is_none() && std::env::var_os("RG_TEST_PORTALS").is_none() {
            let layout = with(h, |a| a.layout(scale(h))).unwrap();
            let cell = layout.cell(0);
            let p = POINT { x: cell.x + cell.w / 2, y: cell.y + cell.h / 2 };
            assert_eq!(hit_at(h, p, true), Hit::Item(0));
            assert_eq!(hit_at(h, POINT { x: 1, y: 1 }, true), Hit::Title);
            let at = LPARAM(((p.y << 16) | p.x) as isize);
            let click = || {
                SendMessageW(h, WM_LBUTTONDOWN, WPARAM(0), at);
                SendMessageW(h, WM_LBUTTONUP, WPARAM(0), at);
                assert_eq!(with(h, |a| a.selected.first().copied()), Some(Some(0)));
            };
            // Opt in locally only. Normal tests never touch the user's desktop selection.
            if std::env::var_os("RG_TEST_DESKTOP_SELECTION").is_some() {
                use windows::core::Interface;
                let view: IFolderView2 = desktop::desktop_view().unwrap().cast().unwrap();
                let mut previous = Vec::new();
                for _ in 0..view.ItemCount(SVGIO_SELECTION).unwrap() {
                    previous.push(view.GetSelectedItem(previous.last().copied().unwrap_or(-1)).unwrap());
                }
                let select = |i| view.SelectItem(i, (SVSI_SELECT.0 | SVSI_NOTAKEFOCUS.0) as u32).unwrap();
                let count = || view.ItemCount(SVGIO_SELECTION).unwrap();
                let hook = SetWinEventHook(
                    EVENT_OBJECT_SELECTION,
                    EVENT_OBJECT_SELECTIONWITHIN,
                    None,
                    Some(on_event),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                );
                assert!(!hook.is_invalid());
                select(0);
                pump(120);
                assert!(count() > 0);
                click();
                pump(200);
                let cleared = count();
                let kept = with(h, |a| a.selected.first().copied());
                select(0);
                pump(200);
                let released = with(h, |a| a.selected.first().copied());
                let _ = UnhookWinEvent(hook);
                let _ = view.SelectItem(-1, SVSI_DESELECTOTHERS.0 as u32);
                click();
                for i in previous {
                    select(i);
                }
                println!("Explorer selected after zone click: {cleared}, zone after shell notifications: {kept:?}, after desktop selection: {released:?}");
                assert_eq!((cleared, kept, released), (0, Some(Some(0)), Some(None)));
            } else {
                click();
            }
            // Run the real editor hidden, with disposable files and a private clipboard.
            let edit = || {
                shortcuts::key(h, VK_F2, false);
                let e = with(h, |a| a.edit).flatten().unwrap();
                assert!(!IsWindowVisible(e).as_bool());
                SetWindowTextW(e, w!("renamed.txt")).unwrap();
                e
            };
            SendMessageW(edit(), WM_KEYDOWN, WPARAM(VK_ESCAPE.0 as usize), LPARAM(1));
            pump(60);
            assert!(input.join("sample.txt").is_file());
            click();
            SendMessageW(edit(), WM_KEYDOWN, WPARAM(VK_RETURN.0 as usize), LPARAM(1));
            pump(120);
            assert!(input.join("renamed.txt").is_file());
            assert_eq!(with(h, |a| a.cfg.title.clone()).unwrap(), "Sample");
            shortcuts::rename_item(h, &input.join("renamed.txt"), "sample.txt");
            pump(150);
            click();
            shortcuts::key(h, VK_C, true);
            shortcuts::key(h, VK_V, true);
            assert_eq!(std::fs::read_dir(&input).unwrap().count(), 2);
            let until = Instant::now() + Duration::from_secs(5);
            while with(h, |a| a.items.len()) != Some(2) && Instant::now() < until {
                pump(50);
            }
            shortcuts::key(h, VK_A, true);
            assert_eq!(with(h, |a| a.selected.len()), Some(2));
            shortcuts::key(h, VK_F2, false);
            assert!(with(h, |a| a.edit.is_none()).unwrap());
            shortcuts::key(h, VK_X, true);
            let dest = dir.join("paste");
            std::fs::create_dir(&dest).unwrap();
            with(h, |a| {
                a.cfg.folder = Some(dest.clone());
                a.selected.clear();
                a.watch(h);
            });
            shortcuts::key(h, VK_V, true);
            assert_eq!(std::fs::read_dir(&input).unwrap().count(), 0);
            assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 2);
            std::fs::rename(dest.join("sample.txt"), input.join("sample.txt")).unwrap();
            with(h, |a| {
                a.cfg.folder = Some(input.clone());
                a.watch(h);
            });
            pump(150);
            click();
            // A second app or a rename field must never delete a previous selection.
            SendMessageW(h, WM_KILLFOCUS, WPARAM(0), LPARAM(0));
            assert_eq!(with(h, |a| a.selected.first().copied()), Some(None));
            SendMessageW(h, WM_KEYDOWN, WPARAM(VK_DELETE.0 as usize), LPARAM(1));
            assert!(input.join("sample.txt").is_file());
            click();
            // Exercise a blank icon view with no selected items, without clicking the user's desktop.
            let host = CreateWindowExW(WS_EX_NOACTIVATE, w!("STATIC"), None, WS_POPUP, 0, 0, 160, 140, None, None, None, None).unwrap();
            let list = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("SysListView32"),
                None,
                WS_CHILD | WS_VISIBLE,
                0,
                0,
                160,
                140,
                host,
                None,
                None,
                None,
            )
            .unwrap();
            SetPropW(host, w!("rustyfiles.DesktopCover"), HANDLE(1 as *mut _)).unwrap();
            let hook = SetWinEventHook(
                EVENT_SYSTEM_CAPTURESTART,
                EVENT_SYSTEM_CAPTURESTART,
                None,
                Some(on_event),
                std::process::id(),
                0,
                WINEVENT_OUTOFCONTEXT,
            );
            assert!(!hook.is_invalid());
            let blank = LPARAM((20 << 16) | 20);
            PostMessageW(list, WM_LBUTTONUP, WPARAM(0), blank).unwrap();
            SendMessageW(list, WM_LBUTTONDOWN, WPARAM(1), blank);
            pump(120);
            let _ = UnhookWinEvent(hook);
            let _ = RemovePropW(host, w!("rustyfiles.DesktopCover"));
            DestroyWindow(host).unwrap();
            assert_eq!(with(h, |a| a.selected.first().copied()), Some(None), "blank desktop click left a selection");
        }
        let bin_pixels =
            || with(h, |a| a.items.iter().find(|i| desktop::is_bin(&i.path)).and_then(|i| i.icon.as_ref()).map(|p| p.px.clone())).flatten();
        let wait_bin = |previous: Option<&Vec<u32>>| {
            let end = Instant::now() + Duration::from_secs(10);
            loop {
                pump(50);
                if let Some(px) = bin_pixels() {
                    if Some(&px) != previous {
                        return px;
                    }
                }
                assert!(Instant::now() < end, "missing Recycle Bin update");
            }
        };
        if with(h, |a| a.cfg.options.recycle_bin).unwrap() {
            settings::handle(h, 36);
            let limit = Instant::now() + Duration::from_secs(10);
            while bin_pixels().is_some() && Instant::now() < limit {
                pump(50);
            }
            assert!(bin_pixels().is_none());
        }
        items::TEST_BIN.store(0, Ordering::Relaxed);
        settings::handle(h, 36);
        let empty = wait_bin(None);
        let show_bin = |name: &str| {
            if let Some(dest) = std::env::var_os("RG_TEST_PREVIEW") {
                with(h, |a| {
                    let saved = a.cfg.clone();
                    a.cfg.w = 465;
                    a.cfg.h = 242;
                    a.cfg.options.view = options::View::Details;
                    a.cfg.options.sort = options::Sort::Manual;
                    a.cfg.options.order.insert(0, PathBuf::from(desktop::BIN));
                    a.cfg.options.sort_items(&mut a.items);
                    CAPTURE.with(|p| p.replace(Some(PathBuf::from(dest).join(format!("bin-{name}.png")))));
                    a.draw(h);
                    a.cfg = saved;
                    a.cfg.options.sort_items(&mut a.items);
                });
            }
        };
        show_bin("empty");
        items::TEST_BIN.store(1, Ordering::Relaxed);
        let full = wait_bin(Some(&empty));
        show_bin("full");
        items::TEST_BIN.store(0, Ordering::Relaxed);
        assert!(wait_bin(Some(&full)) == empty);
        assert!(config::load(&dir).unwrap()[0].options.recycle_bin);
        settings::handle(h, 36);
        items::TEST_BIN.store(-1, Ordering::Relaxed);
        let limit = Instant::now() + Duration::from_secs(10);
        while bin_pixels().is_some() && Instant::now() < limit {
            pump(50);
        }
        assert!(bin_pixels().is_none());
        assert_eq!(std::fs::read_dir(&input).unwrap().count(), 1);
        println!("Verified empty -> full -> empty via simulated counts in a hidden window");
        if with(h, |a| a.cfg.folder.as_deref() == Some(input.as_path())) == Some(true) {
            let saved = config::load(&dir).unwrap();
            let wait_for_icons = |count: usize| {
                let limit = Instant::now() + Duration::from_secs(12);
                loop {
                    pump(50);
                    if with(h, |a| {
                        let icons: Vec<_> = a.items.iter().filter(|i| desktop::is_system(&i.path)).collect();
                        icons.len() == count && icons.iter().all(|i| i.icon.is_some() && !i.name.is_empty() && !i.name.starts_with("::"))
                    }) == Some(true)
                    {
                        break;
                    }
                    assert!(
                        Instant::now() < limit,
                        "missing system icons: {:?}",
                        with(h, |a| a.items.iter().map(|i| (i.name.clone(), i.icon.is_some())).collect::<Vec<_>>())
                    );
                }
            };
            for folder in [true, false] {
                with(h, |a| a.cfg.folder = folder.then(|| input.clone()));
                let ids = [70, 71, 72, 36, 73];
                for id in ids {
                    assert!(settings::handle(h, id));
                }
                wait_for_icons(5);
                shortcuts::key(h, VK_A, true);
                assert!(with(h, |a| a.selected.len() == a.items.len() && a.selected.len() >= 5).unwrap());
                for id in [25, 26] {
                    settings::handle(h, id);
                    assert!(settings::handle(h, 67));
                    assert!(config::load(&dir).unwrap()[0].options.alternating_rows);
                    settings::handle(h, 67);
                    assert!(!config::load(&dir).unwrap()[0].options.alternating_rows);
                }
                settings::handle(h, 24);
                let z = &config::load(&dir).unwrap()[0];
                if folder {
                    assert_eq!(z.options.folder_icons(), desktop::SYSTEM.map(PathBuf::from));
                } else {
                    assert_eq!(z.members.len(), 5);
                    assert!(z.members.iter().all(|m| m.display_only && !m.ours));
                }
                let m = CreatePopupMenu().unwrap();
                settings::append(m, z, &themes::library());
                let choices = GetSubMenu(GetSubMenu(m, 1), 5);
                assert_eq!(GetMenuItemCount(choices), 5);
                for id in ids {
                    let state = GetMenuState(choices, id as u32, MF_BYCOMMAND);
                    assert_ne!(state, u32::MAX);
                    assert_ne!(state & MF_CHECKED.0, 0);
                }
                DestroyMenu(m).unwrap();
                if let Some(dest) = std::env::var_os("RG_TEST_PREVIEW") {
                    CAPTURE.with(|p| p.replace(Some(PathBuf::from(dest).join(format!("desktop-icons-{folder}.png")))));
                    with(h, |a| a.draw(h));
                }
                // Delete on a virtual Bin only removes the zone's icon.
                with(h, |a| {
                    a.selected = a.items.iter().position(|i| desktop::is_bin(&i.path)).into_iter().collect();
                    assert!(!a.selected.is_empty());
                    a.menu = true;
                });
                shortcuts::key(h, VK_DELETE, false);
                assert!(with(h, |a| !a.selected.is_empty()).unwrap());
                with(h, |a| a.menu = false);
                shortcuts::key(h, VK_DELETE, false);
                wait_for_icons(4);
                assert!(bin_pixels().is_none());
                for id in [70, 71, 72, 73] {
                    assert!(settings::handle(h, id));
                }
                wait_for_icons(0);
            }
            with(h, |a| {
                a.cfg.folder = Some(input.clone());
                a.save();
                a.watch(h);
            });
            let limit = Instant::now() + Duration::from_secs(10);
            while with(h, |a| a.items.is_empty()).unwrap() && Instant::now() < limit {
                pump(50);
            }
            assert_eq!(saved, config::load(&dir).unwrap());
            assert_eq!(std::fs::read_dir(&input).unwrap().count(), 1);
            println!("Verified all five Windows desktop icons in both zone types");
        }
        let menu = CreatePopupMenu().unwrap();
        let zone = with(h, |a| a.cfg.clone()).unwrap();
        settings::append(menu, &zone, &themes::library());
        assert_eq!(GetMenuItemCount(menu), 3);
        assert_eq!(GetMenuItemID(menu, 0), 20);
        assert_eq!(GetMenuState(menu, 20, MF_BYCOMMAND) & MF_CHECKED.0 != 0, zone.options.locked);
        let settings_menu = GetSubMenu(menu, 1);
        assert_eq!(GetMenuState(settings_menu, 20, MF_BYCOMMAND), u32::MAX);
        let checked = GetMenuState(settings_menu, 37, MF_BYCOMMAND);
        assert_ne!(checked, u32::MAX);
        assert_eq!(checked & MF_CHECKED.0 != 0, !zone.options.square_corners);
        let _ = DestroyMenu(menu);
        assert!(settings::handle(h, 37));
        let changed = config::load(&dir).unwrap();
        assert_eq!(changed[0].options.square_corners, !zone.options.square_corners);
        assert_eq!(changed[0].rect(), zone.rect());
        assert!(settings::handle(h, 37));
        assert_eq!(config::load(&dir).unwrap()[0], zone);
        let original = config::load(&dir).unwrap();
        assert!(settings::handle(h, 1123));
        assert_eq!(config::load(&dir).unwrap(), original);
        assert_eq!(config::vertical_padding(), Some(8));
        for &hwnd in &all {
            assert_eq!(with(hwnd, |a| a.layout(scale(hwnd)).vertical_padding), Some(Some(8)));
        }
        assert!(settings::handle(h, 1120));
        assert_eq!(config::load(&dir).unwrap(), original);
        assert_eq!(config::vertical_padding(), None);
        // Details includes blank size fields for directories. Exercise the native
        // renderer on one even when the test folder only contains a single file.
        with(h, |a| {
            let old = a.cfg.options.clone();
            let is_dir = a.items[0].is_dir;
            a.items[0].is_dir = true;
            a.cfg.options.desktop_labels = true;
            a.cfg.options.view = options::View::Details;
            assert!(a.layout(scale(h)).desktop_line.unwrap() > 0);
            a.draw(h);
            a.items[0].is_dir = is_dir;
            a.cfg.options = old;
            a.draw(h);
        });
        themes::verify_copy(&all, &original);
        let library = themes::library();
        assert!(themes::handle(h, 1041, &library));
        let themed = config::load(&dir).unwrap();
        assert_eq!(themed[0].options.colors.header_text, Some(0xffb57c));
        assert_eq!(themed[0].opacity, zone.opacity);
        assert_eq!(themed[0].rect(), zone.rect());
        assert_eq!(themed[0].options.font_size, zone.options.font_size);
        assert_eq!(&themed[1..], &original[1..]);
        assert!(themes::handle(h, 1040, &library));
        assert_eq!(config::load(&dir).unwrap()[0].options.colors, themes::Colors::default());
        with(h, |a| {
            a.cfg = zone.clone();
            a.save();
            a.draw(h);
        });
        for id in 60..=62 {
            assert!(settings::handle(h, id));
            let saved = config::load(&dir).unwrap();
            let o = &saved[0].options;
            let flags = [o.no_snap_taskbar, o.no_snap_screen, o.no_snap_groups];
            let old = &zone.options;
            let previous = [old.no_snap_taskbar, old.no_snap_screen, old.no_snap_groups];
            for i in 0..3 {
                assert_eq!(flags[i] != previous[i], i == id - 60);
            }
            assert!(settings::handle(h, id));
            assert_eq!(config::load(&dir).unwrap(), original);
        }
        // A locked zone still permits editing its columns. Use client
        // coordinates so the real desktop pointer never needs to move.
        for view in [25, 26] {
            settings::handle(h, view);
            with(h, |a| {
                a.cfg.options.locked = true;
                a.cfg.rolled = false;
                a.cfg.w = 700;
                a.draw(h);
            });
            settings::handle(h, 63);
            let l = with(h, |a| a.layout(scale(h))).unwrap();
            let pt = |x: i32, y: i32| LPARAM(((y << 16) | x) as isize);
            let (x, y) = if view == 25 {
                (l.divider_x(0), l.top() + 15)
            } else {
                let name = l.details(0)[0];
                (name.x + name.w, name.y + name.h / 2)
            };
            SendMessageW(h, WM_LBUTTONDOWN, WPARAM(0), pt(x, y));
            SendMessageW(h, WM_MOUSEMOVE, WPARAM(1), pt(x - 20, y));
            SendMessageW(h, WM_LBUTTONUP, WPARAM(0), pt(x - 20, y));
            let manual = config::load(&dir).unwrap();
            let o = &manual[0].options;
            assert!(if view == 25 { o.list_width.is_some() } else { o.manual_details.is_some() });
            assert_eq!(manual[0].w, 700);
            let l = with(h, |a| a.layout(scale(h))).unwrap();
            let end = if view == 25 { l.divider_x(0) } else { l.details(0)[0].x + l.details(0)[0].w };
            assert!((end - (x - 20)).abs() <= 2);
            SendMessageW(h, WM_LBUTTONDBLCLK, WPARAM(0), pt(end, y));
            assert!(with(h, |a| a.layout(scale(h)).manual.is_none()).unwrap());
        }
        with(h, |a| {
            a.cfg = zone.clone();
            a.save();
            a.draw(h);
        });
        // Test the actual menu commands on a private copy. Check both ends
        // of each size menu and every other zone's persisted settings.
        for (icon_id, text_id, icon, text) in [(1001, 1081, 16, 9), (1010, 1090, 96, 24)] {
            for id in [icon_id, text_id, text_id + 20] {
                assert!(settings::handle(h, id));
            }
            let saved = config::load(&dir).unwrap();
            assert_eq!(&saved[1..], &original[1..]);
            assert_eq!(saved[0].options.title_size, Some(text));
            assert_eq!(saved[0].rect(), zone.rect());
            with(h, |a| {
                let l = a.layout(1.0);
                assert_eq!((l.icon(), l.with_text(0, 12)), (icon, text));
                for i in 0..a.items.len() {
                    assert_eq!(l.cell(i).h, l.cell_h());
                }
            });
        }
        with(h, |a| {
            a.cfg = zone.clone();
            a.watch(h);
            a.save();
            a.draw(h);
        });
        assert_eq!(config::load(&dir).unwrap(), original);
        if !zone.options.locked {
            settings::handle(h, 20);
        }
        settings::handle(h, 66);
        settings::handle(h, 22);
        with(h, |a| {
            a.cfg.rolled = false;
            a.peek = true;
            a.linger = 0;
            a.draw(h);
        });
        let r = with(h, |a| a.cfg.rect()).unwrap();
        let header = LPARAM((((r.h - 14) << 16) | 60) as isize);
        assert_eq!(hit_at(h, point(header), true), Hit::Title);
        SendMessageW(h, WM_LBUTTONDOWN, WPARAM(0), header);
        assert!(with(h, |a| a.press.is_none()).unwrap());
        SendMessageW(h, WM_LBUTTONUP, WPARAM(0), header);
        SendMessageW(h, WM_LBUTTONDBLCLK, WPARAM(0), header);
        pump(650);
        let mut collapsed = RECT::default();
        GetWindowRect(h, &mut collapsed).unwrap();
        assert_eq!(collapsed.bottom, r.y + r.h);
        assert!(collapsed.top > r.y);
        with(h, |a| {
            a.linger = 8;
            a.open(h);
        });
        pump(450);
        let mut expanded = RECT::default();
        GetWindowRect(h, &mut expanded).unwrap();
        assert_eq!(expanded.top, r.y);
        assert_eq!(expanded.bottom, collapsed.bottom);
        settings::handle(h, 65);
        settings::handle(h, 21);
        with(h, |a| {
            a.peek = false;
            a.draw(h);
        });
        pump(650);
        GetWindowRect(h, &mut collapsed).unwrap();
        assert_eq!(collapsed.top, r.y);
        assert!(collapsed.bottom < expanded.bottom);
        // A top title can travel to the bottom edge, and vice versa.
        settings::handle(h, 66);
        pump(300);
        GetWindowRect(h, &mut collapsed).unwrap();
        assert_eq!(collapsed.bottom, r.y + r.h);
        assert!(collapsed.top > r.y);
        assert_eq!(config::load(&dir).unwrap()[0].options.collapse_down, Some(true));
        with(h, |a| {
            a.linger = 8;
            a.open(h);
        });
        pump(450);
        assert_eq!(hit_at(h, POINT { x: 60, y: 14 }, true), Hit::Title);
        GetWindowRect(h, &mut expanded).unwrap();
        assert_eq!((expanded.top, expanded.bottom), (r.y, r.y + r.h));
        settings::handle(h, 22);
        settings::handle(h, 65);
        with(h, |a| {
            a.peek = false;
            a.draw(h);
        });
        pump(650);
        GetWindowRect(h, &mut collapsed).unwrap();
        assert_eq!(collapsed.top, r.y);
        assert!(collapsed.bottom < expanded.bottom);
        settings::handle(h, 64);
        settings::handle(h, 21);
        let read = config::load(&dir).unwrap();
        assert_eq!(read.len(), total);
        assert!(read[0].options.locked && !read[0].options.bottom);
        assert_eq!(read[0].rect(), r);
        assert_eq!(read[0].options.collapse_down, None);
        // Test both opposite title/edge combinations on the actual monitor.
        let work = area(r);
        for down in [true, false] {
            let y = if down { work.y + work.h - r.h } else { work.y };
            with(h, |a| a.cfg.y = y);
            settings::handle(h, if down { 21 } else { 22 });
            pump(250);
            GetWindowRect(h, &mut collapsed).unwrap();
            if down {
                assert_eq!(collapsed.bottom, work.y + work.h);
            } else {
                assert_eq!(collapsed.top, work.y);
            }
            settings::handle(h, if down { 65 } else { 66 });
            pump(250);
            GetWindowRect(h, &mut collapsed).unwrap();
            if down {
                assert_eq!(collapsed.top, y);
            } else {
                assert_eq!(collapsed.bottom, y + r.h);
            }
            settings::handle(h, 64);
        }
        println!("Verified automatic edges and manual overrides in a locked zone");
        // Optional local shell integration check. Never use a real layout's files.
        if std::env::var_os("RG_TEST_DELETE").is_some() && with(h, |a| a.cfg.folder.as_deref() == Some(input.as_path())) == Some(true) {
            use windows::core::Interface;
            let target = input.join("sample.txt");
            let link = input.join(format!("RustyGroups-Delete-Test-{}.lnk", std::process::id()));
            assert!(!link.exists());
            let shortcut: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            shortcut.SetPath(PCWSTR(wide(&target).as_ptr())).unwrap();
            shortcut.cast::<IPersistFile>().unwrap().Save(PCWSTR(wide(&link).as_ptr()), true).unwrap();
            drop(shortcut);
            with(h, |a| {
                a.cfg.rolled = false;
                a.peek = true;
                a.draw(h);
                a.watch(h);
            });
            let limit = Instant::now() + Duration::from_secs(10);
            while !with(h, |a| a.items.iter().any(|i| i.path == link)).unwrap() {
                assert!(Instant::now() < limit);
                pump(80);
            }
            with(h, |a| {
                a.selected = a.items.iter().position(|i| i.path == link).into_iter().collect();
                assert_eq!(a.items[*a.selected.first().unwrap()].path, link);
                a.save();
            });
            shortcuts::key(h, VK_DELETE, false);
            assert!(!link.exists(), "disposable shortcut was not recycled");
            assert_eq!(std::fs::read_to_string(&target).unwrap(), "sample");
            assert_eq!(with(h, |a| a.selected.first().copied()), Some(None));
            println!("Recycled only the disposable shortcut {link:?}, target intact");
        }
        let before = config::load(&dir).unwrap();
        let at = POINT { x: r.x + 10, y: r.y + 10 };
        PostMessageW(h, WM_NEW_GROUP, WPARAM(at.x as usize), LPARAM(at.y as isize)).unwrap();
        pump(250);
        let after = config::load(&dir).unwrap();
        assert_eq!(windows().len(), total + 1);
        assert_eq!(after.len(), before.len() + 1);
        assert_eq!(&after[..before.len()], &before);
        let added = after.last().unwrap();
        assert!(added.members.is_empty() && added.folder.is_none());
        assert_eq!(added.title, config::new_title(&before.iter().map(|z| z.title.clone()).collect::<Vec<_>>()));
        assert_eq!(area(added.rect()), work);
        println!("Verified one empty zone on the requested monitor and preserved existing zones");
        quit(h);
        assert!(windows().is_empty());
        OleUninitialize();
    }
    std::fs::remove_file(input.join("sample.txt")).unwrap();
    std::fs::remove_dir(input).unwrap();
    std::fs::remove_file(dir.join("config.json")).unwrap();
    let _ = std::fs::remove_dir(dir);
}

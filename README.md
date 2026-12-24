<img src="assets/rustygroups-256.png" width="96" alt="">

# RustyGroups

> **Development fork**
>
> This fork contains experimental enhancements to RustyGroups intended for contribution to the original project. For official releases, please visit [k1rkman/rustygroups](https://github.com/k1rkman/rustygroups).

Named zones on the Windows desktop that group its icons, or show a folder. Made as an add-on for
[rustyfiles](https://github.com/gelenmedya/rustyfiles): a separate program whose zones stay just above the desktop that rustyfiles (or
Explorer) draws and under every other window, also after Win+D.

[Română](README.ro.md)

![Four zones on a desktop](assets/zones.png)

In rustyfiles' look, here HyperGlass in its dark theme and Acrylic in its light one:

![Zones with HyperGlass and with Acrylic](assets/look.png)

## Use

- After the installed add-on starts, right-click empty space on the Windows desktop and choose **RustyGroups - New zone**. On Windows 11 this may be under **Show more options**. The command opens RustyGroups if needed and creates a zone on that monitor, ready to name. It also works from the title bar of an existing zone.
- Right-click an item for its Windows context menu. Right-click the title bar for zone commands and **Settings**.
- Click an item or empty space in a zone to focus it. **Ctrl+A** selects all, **Ctrl+click** toggles individual items, and **Ctrl+C**, **Ctrl+X** and **Ctrl+V** copy, cut and paste files. Paste goes to the displayed folder or, for desktop zones, to the Desktop and into that zone. System icons are excluded from file transfers.
- Press **F2** on one file, folder or shortcut to rename it. **Enter** saves and **Esc** cancels. A shortcut keeps its extension and target.
- In **List** or **Details**, right-click the title bar and choose **Settings → View → Alternating rows** to shade every other row in that zone.
- Click an item and press **Delete** to send it to the Recycle Bin. Windows prompts before permanent deletion if recycling is unavailable. For a shortcut, only the shortcut is deleted. For a system icon such as This PC or Recycle Bin, Delete removes it from the zone.
- Selecting an item in a zone clears the Windows desktop selection. Clicking a desktop icon, blank desktop space or another zone clears the previous zone selection. Icons use a desktop-sized highlight. List and Details highlight the row.
- Drag the title to move a zone or drag its edges to resize it. All four sides snap flush. Drag farther to pull free.
  Right-click the title bar and open **Settings → Snap to** to toggle **Taskbar**, **Screen edges** and **Other zones** independently.
  All three are on by default. Right-click the title bar and choose **Lock zone** to prevent moving or resizing.
- **Settings → Title bar** places the title at the top or bottom. Double-click the title to collapse or expand the zone.
- **Settings → Collapse direction** controls where the collapsed bar rests. **Auto** follows the top or bottom edge of the screen or work area, including the taskbar. Away from both edges, or when touching both, it follows the title. **Up** and **Down** override Auto for this zone, even after moving it.
- **Corners:** turn off **Rounded corners** in Settings for square edges, including when collapsed.
- In **Settings → View**, choose **Icons**, **List** or **Details**. List and Details measure the longest name and fill down, then across as the zone widens. Each Details column repeats the sortable folder headings.
- Drag a vertical divider in List or a header divider in Details to set widths, even in a locked zone. Repeated columns share the same widths. Double-click a divider or choose **Auto-fit columns** to reset the current view. List and Details remember widths separately for each zone.
- **Settings → Icons & text → Padding (all zones)** sets the minimum space above the first row and below the last row in current and future zones. It scales with the display. **Default** restores the original layout. Use **Spacing** to adjust the distance between items in one zone.
- Turn on **Settings → Icons & text → Desktop labels** to use the Windows desktop font and text size for items in all three views. The zone keeps its theme colors. Turn it off to restore manual settings. Choosing a font or label size switches back to manual control.
- **Icons & text** controls the zone's icon size, spacing, font and label size. **Title bar** controls its position, alignment and title size. Open **Settings → Themes** for the color presets.
- Try **Ember** (charcoal and apricot), **High Tide** (deep blue and cyan), **Iris** (violet and lilac) or **Linen** (cream and copper). Built-ins keep the current opacity. **Follow RustyFiles** restores the host colors and material.
- **Edit colors…** accepts hex colors or the Windows picker. Clear a field to restore its default. Leave the name blank for a change local to this zone, or use **Save as…** to save colors and opacity together. Apply the copy from **My themes** on any zone.
- Built-ins are read-only. Replacing or deleting a saved theme asks for confirmation. Zones already using that theme keep their appearance. Named themes are stored in `themes.json` beside `config.json`, separately from layout backups.
- **Add:** drag icons from the desktop into the zone. The files **stay in the Desktop folder**; the zone only hides them on the desktop
  (the attributes "hidden" and "system"), so they do not show twice.
- **This PC, the Recycle Bin and the shortcuts of all users:** right-click the title bar and choose **Add from desktop**. (rustyfiles does not let them be
  dragged off its desktop.) System icons are hidden with Windows' own "Desktop icon settings". Shortcuts in `C:\Users\Public\Desktop`
  need the administrator's consent once, which gives your account only the right to change their attributes.
- **Order:** drag an icon within the zone to change its order. In a folder, choose Sort by for automatic sorting.
  For fixed grid positions, enable **Manual layout** and drag icons to individual cells.
- **Settings → Desktop icons** toggles This PC, User's Files, Network, Recycle Bin and Control Panel in each zone. New icons here leave Windows desktop visibility unchanged. Removing an icon previously moved with **Add from desktop** returns it to the desktop. Double-click to open an icon. The Recycle Bin tracks its full and empty states. External drops on these icons are ignored.
- **Layouts:** back up or restore zones, or import local Portals settings. Import reads Portals files without changing them.
  Each tab becomes a separate zone. Backups store settings and paths, so keep them private.
- Drag an icon out of a desktop zone to reveal it on the desktop. From a folder zone, dragging to the desktop moves the item. Hold Ctrl to copy. Moving a shortcut leaves its target in place.
- **Open:** double click. Folders open in rustyfiles.
- Choose **New zone** on a title bar to add a zone. Drag icons between zones. **Delete the zone** returns grouped desktop icons to the desktop. The last zone stays open.
- Choose **Rename…** on the title bar to rename the zone. **Settings → Opacity** adjusts its background.
- **Collapsed zones** open temporarily while the pointer is over them.
- **Auto-hide** leaves a faint outline until you point at the zone. Open RustyGroups again to reveal hidden zones briefly.
- **Choose folder…** displays a folder. Dropping files there moves them into that folder. Hold Ctrl to copy. Choose **Use desktop icons** to switch back.
- Enable **Start with Windows** on the title bar menu to launch at sign-in.
- **Look:** the zones follow rustyfiles while they run (its `look.json`): theme and colours, accent, window material (Mica, Mica Alt,
  Acrylic, Solid, HyperGlass), font and text size. Without that file they take the theme and the material from rustyfiles' settings, else
  the theme from Windows. The opacity of each zone is your own; at 100 % the material shows best.
- Choose English or Romanian under **Language**. **Automatic** follows rustyfiles, then Windows.

## What it leaves on your PC

Settings are in `%APPDATA%\rustygroups\config.json`. It uses no network and does not update itself.

With HyperGlass, the zones bend a live picture of the screen, as rustyfiles' own windows do. That picture is only drawn, never kept or sent.
The glass rests while nothing happens to a zone. Before Windows 11 24H2, zones with glass may be missing from screenshots.

When it closes, also with Windows, everything it hid is shown on the desktop again. After it was ended by force, start it again or run
`rustygroups.exe --quit`. The desktop command runs `rustygroups.exe --new-zone`. `rustygroups.exe --uninstall`, which rustyfiles runs on Remove, removes the desktop command and the startup entry. The
settings stay, and so does the right given on shortcuts of all users.

Grouped files stay out of sight with "show hidden files" on; only "show protected operating system files" shows them, dimmed. A shortcut
of all users is hidden for every user of the PC while it is in a zone.

## Build

With Rust's `x86_64-pc-windows-gnu` toolchain and a `dlltool` on the PATH, which HyperGlass needs. Without MinGW, the small one here does
(`package.ps1` makes it when there is none): `cargo build --release --manifest-path tools/dlltool/Cargo.toml`, then add
`tools/dlltool/target/release` to the PATH.

```powershell
cargo test
.\package.ps1
```

`package.ps1` makes the zip and `dist\addons.local.json`, a list to try the add-on with (rustyfiles' `RUSTYFILES_ADDONS_MANIFEST`).
Releases are built by [the workflow](.github/workflows/release.yml) from a tag.

RustyGroups is an independent project, not affiliated with Microsoft, Stardock or any other maker of desktop software.

## License

MIT. HyperGlass is rustyfiles' own, also MIT: see [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

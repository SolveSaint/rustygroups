<img src="assets/rustygroups-256.png" width="96" alt="">

# RustyGroups

Named zones on the Windows desktop that group its icons, or show a folder. Made as an add-on for
[rustyfiles](https://github.com/gelenmedya/rustyfiles): a separate program whose zones stay just above the desktop that rustyfiles (or
Explorer) draws and under every other window, also after Win+D.

[Română](README.ro.md)

![Four zones on a desktop](assets/zones.png)

In rustyfiles' look, here HyperGlass in its dark theme and Acrylic in its light one:

![Zones with HyperGlass and with Acrylic](assets/look.png)

## Use

- Drag the title to move a group or drag its edges to resize it. All four sides snap flush. Drag farther to pull free.
  Right-click the group and open **Window settings → Snap to** to toggle **Taskbar**, **Screen edges** and **Other groups** independently.
  All three are on by default. **Lock position and size** keeps the group in place.
- **Title bar:** choose Top or Bottom in Window settings. Double-click the title to collapse toward that edge.
- **Corners:** turn off **Rounded corners** in Window settings for square edges, including when collapsed.
- In **Window settings → View & columns**, choose **Icons**, **List** or **Details**. List and Details measure the longest name and fill down, then across as the group widens. Each Details column repeats the sortable folder headings.
- Drag a vertical divider in List or a header divider in Details to set widths, even in a locked group. Repeated columns share the same widths. Double-click a divider or choose **Auto-size columns** to reset the current view. List and Details remember widths separately for each group.
- **Icons & text** controls the group's icon size, spacing, font and label size. **Title bar** controls its position, alignment and title size. Open **Window settings → Themes** for the color presets.
- Try **Ember** (charcoal and apricot), **High Tide** (deep blue and cyan), **Iris** (violet and lilac) or **Linen** (cream and copper). Built-ins keep the current opacity. **Follow RustyFiles** restores the host colors and material.
- **Customize colors…** accepts hex colors or the Windows picker. Clear a field to restore its default. Leave the name blank for a change local to this group, or use **Save as theme…** to save colors and opacity together. Apply the copy from **My themes** on any group.
- Built-ins are read-only. Replacing or deleting a saved theme asks for confirmation. Groups already using that theme keep their appearance. Named themes are stored in `themes.json` beside `config.json`, separately from layout backups.
- **Add:** drag icons from the desktop into the zone. The files **stay in the Desktop folder**; the zone only hides them on the desktop
  (the attributes "hidden" and "system"), so they do not show twice.
- **This PC, the Recycle Bin and the shortcuts of all users:** right click › Add from the desktop. (rustyfiles does not let them be
  dragged off its desktop.) System icons are hidden with Windows' own "Desktop icon settings". Shortcuts in `C:\Users\Public\Desktop`
  need the administrator's consent once, which gives your account only the right to change their attributes.
- **Order:** drag an icon within the zone to change its order. In a folder, choose Sort by for automatic sorting.
  For fixed grid positions, enable **Custom icon positions (keep gaps)** and drag icons to individual cells.
- **Recycle Bin in a folder:** enable **Show Recycle Bin** in Window settings. Double-click to open it. The icon updates
  when the bin fills or empties. This leaves the desktop icon in place. External drops on the bin are ignored.
- **Layouts:** back up or restore zones, or import local Portals settings. Import reads Portals files without changing them.
  Each tab becomes a separate zone. Backups store settings and paths, so keep them private.
- **Take out:** drag the icon back to the desktop, or right click › Remove from zone.
- **Open:** double click. Folders open in rustyfiles.
- **More zones:** right click › New zone. Icons can be dragged from one zone to another. Deleting a zone shows its files on the desktop
  again; the last zone cannot be deleted.
- Right-click to rename a group. **Window settings → Opacity** adjusts the background.
- **Collapsed zones** open temporarily while the pointer is over them.
- **Hide until the pointer is over it:** only a faint outline stays. If you forgot where a zone is, start the program again: it shows for
  a few seconds.
- **Show a folder…:** the zone shows a folder instead; what you drop on it then is **moved** into that folder (copied with Ctrl).
- **Start with Windows:** right click. Off until you turn it on.
- **Look:** the zones follow rustyfiles while they run (its `look.json`): theme and colours, accent, window material (Mica, Mica Alt,
  Acrylic, Solid, HyperGlass), font and text size. Without that file they take the theme and the material from rustyfiles' settings, else
  the theme from Windows. The opacity of each zone is your own; at 100 % the material shows best.
- **Language:** right click. English or Romanian; Automatic follows rustyfiles, then Windows.

## What it leaves on your PC

Settings are in `%APPDATA%\rustygroups\config.json`. It uses no network and does not update itself.

With HyperGlass, the zones bend a live picture of the screen, as rustyfiles' own windows do. That picture is only drawn, never kept or sent.
The glass rests while nothing happens to a zone. Before Windows 11 24H2, zones with glass may be missing from screenshots.

When it closes, also with Windows, everything it hid is shown on the desktop again. After it was ended by force, start it again or run
`rustygroups.exe --quit`. `rustygroups.exe --uninstall`, which rustyfiles runs on Remove, also takes away the start with Windows. The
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

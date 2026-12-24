//! Local layout operations. Portals is always a read-only input.
use crate::{
    config::{self, Zone},
    geom::Rect,
    options::{Sort, View},
};
use roxmltree::Node;
use std::{
    fs,
    path::{Path, PathBuf},
};

fn child<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.has_tag_name(name))
}
fn val<'a, 'i>(n: Node<'a, 'i>, key: &str) -> Option<&'a str> {
    let v = child(n, key)?;
    child(v, "Value").unwrap_or(v).text().map(str::trim).filter(|s| !s.is_empty())
}
fn number(n: Node, key: &str) -> Option<i32> {
    val(n, key)?.parse::<f64>().ok().filter(|n| n.is_finite()).map(|n| n.round() as i32)
}
fn yes(n: Node, key: &str) -> bool {
    val(n, key) == Some("true")
}
fn color(n: Node, key: &str) -> Option<u32> {
    let s = val(n, key)?.strip_prefix('#')?;
    if s.len() != 6 && s.len() != 8 {
        return None;
    }
    u32::from_str_radix(s, 16).ok()
}

pub const MAX_GROUPS: usize = 256;

pub fn validate(zones: &[Zone]) -> Result<(), String> {
    if zones.len() > MAX_GROUPS {
        return Err("Too many groups".into());
    }
    for z in zones {
        if !(48..=16384).contains(&z.w)
            || !(20..=16384).contains(&z.h)
            || z.w * z.h > 36_000_000
            || z.x.unsigned_abs() > 1_000_000
            || z.y.unsigned_abs() > 1_000_000
            || z.title.contains('\0')
        {
            return Err(format!("Invalid group dimensions or title: {}", z.title));
        }
    }
    Ok(())
}
pub fn portals(path: &Path) -> Result<Vec<Zone>, String> {
    let data = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let defaults = fs::read_to_string(path.with_file_name("globalsettings.ptl")).ok();
    parse(&data, defaults.as_deref())
}
fn parse(data: &str, global: Option<&str>) -> Result<Vec<Zone>, String> {
    let global = global.and_then(|xml| roxmltree::Document::parse(xml.trim_start_matches('\u{feff}')).ok());
    let defaults = global.as_ref().and_then(|doc| doc.descendants().find(|n| n.has_tag_name("PortalSettings")));
    let doc = roxmltree::Document::parse(data.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    let mut zones = Vec::new();
    for portal in doc.root_element().children().filter(|n| n.has_tag_name("Portal")) {
        let settings = child(portal, "Settings").unwrap_or(portal);
        // Portals keeps the old local value even after its override is turned off.
        let source = |key: &str| {
            let inherit = child(settings, key).is_none_or(|n| val(n, "IsOverridden") == Some("false"));
            defaults.filter(|n| inherit && val(*n, key).is_some()).unwrap_or(settings)
        };
        let setting = |key: &str| val(source(key), key);
        let metric = |key: &str| number(source(key), key);
        let mut tabs: Vec<_> =
            child(portal, "Tabs").into_iter().flat_map(|n| n.descendants()).filter(|n| n.has_tag_name("PortalTab")).collect();
        if tabs.is_empty() {
            tabs.push(portal)
        }
        let get = |k: &str| number(portal, k).ok_or_else(|| format!("Missing Portals field {k}"));
        let rect = Rect { x: get("PositionLeft")?, y: get("PositionTop")?, w: get("Width")?, h: get("Height")? };
        for (idx, tab) in tabs.iter().copied().enumerate() {
            let raw = val(tab, "Path").or_else(|| val(portal, "PortalPath")).ok_or("Missing folder path")?;
            let path = PathBuf::from(raw);
            if !path.is_absolute() {
                return Err("Expected an absolute folder path".into());
            }
            let name = path.file_name().and_then(|v| v.to_str()).unwrap_or(raw);
            let title = if tabs.len() == 1 { val(portal, "DisplayName").unwrap_or(name) } else { name };
            let off = (idx as i32).saturating_mul(32);
            let mut z = config::fresh(title.to_owned(), Rect { x: rect.x.saturating_add(off), y: rect.y.saturating_add(off), ..rect });
            z.folder = Some(path.clone());
            z.rolled = yes(portal, "IsMinimized");
            z.autohide = yes(portal, "IsHidden");
            let o = &mut z.options;
            o.locked = yes(portal, "IsLocked");
            o.bottom = setting("HeaderDock") == Some("Bottom");
            o.view = match setting("ViewType") {
                Some("1" | "List") => View::List,
                Some("2" | "Details") => View::Details,
                _ => View::Icons,
            };
            o.sort = match val(tab, "SortType") {
                Some("FileSize") => Sort::Size,
                Some("Custom") => Sort::Manual,
                Some("Type") => Sort::Type,
                Some("CreationDate" | "DateCreated") => Sort::Created,
                Some("LastModifiedDate" | "ModifiedDate" | "DateModified") => Sort::Modified,
                _ => Sort::Name,
            };
            o.descending = yes(tab, "IsDescending") && o.sort != Sort::Manual;
            if let Some(order) = child(tab, "CustomSortOrder") {
                o.order = order
                    .descendants()
                    .filter(|n| n.has_tag_name("FullPath"))
                    .filter_map(|n| n.text())
                    .map(PathBuf::from)
                    .filter(|p| p.parent().is_some_and(|dir| config::same(dir, &path)))
                    .collect();
            }
            o.font = setting("ContentFont").map(str::to_owned);
            o.font_size = metric("ContentFontSize");
            o.title_size = metric("HeaderFontSize");
            o.title_height = metric("HeaderHeight");
            o.centered = setting("CenterTitle") == Some("true");
            let rgb = |k| color(source(k), k).map(|n| n & 0xffffff);
            o.colors.foreground = rgb("ContentForegroundColor");
            o.colors.background = rgb("ContentBackgroundColor");
            o.colors.header = rgb("HeaderBackgroundColor");
            o.colors.header_text = rgb("HeaderForegroundColor");
            if let Some(bg) = color(source("ContentBackgroundColor"), "ContentBackgroundColor") {
                if setting("ContentBackgroundColor").unwrap().len() == 9 {
                    z.opacity = (((bg >> 24) * 100 + 127) / 255) as u8;
                }
            }
            let icon = metric("IconSize").unwrap_or(48).clamp(16, 128);
            o.icon = Some(icon);
            o.columns = Some([
                number(tab, "NameColumnWidth").unwrap_or(200),
                number(tab, "FileSizeColumnWidth").unwrap_or(75),
                number(tab, "LastModifiedDateColumnWidth").unwrap_or(150),
            ]);
            o.column_height = metric("ColumnHeaderHeight");
            o.align = metric("ColumnHeaderTextAlignment");
            o.gap = Some(metric("ItemMargin").unwrap_or(3).clamp(0, 40));
            let factor = setting("ItemWidthMultiplier").and_then(|s| s.parse::<f32>().ok()).unwrap_or(1.25);
            o.cell_width = Some((icon as f32 * factor.clamp(1., 4.)).round() as i32);
            zones.push(z);
        }
    }
    if zones.is_empty() {
        return Err("No Portals panels found".into());
    }
    validate(&zones)?;
    Ok(zones)
}

pub fn source() -> Result<PathBuf, String> {
    Ok(PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Missing LOCALAPPDATA")?).join("Portals").join("portals.ptl"))
}
pub fn backup(dir: &Path, zones: &[Zone]) -> Result<PathBuf, String> {
    use std::io::Write;
    validate(zones)?;
    let folder = dir.join("Backups");
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
    let path = folder.join(format!("Layout-{stamp}.json"));
    let data = serde_json::to_vec_pretty(&serde_json::json!({"format":"RustyGroups/1","zones":zones})).map_err(|e| e.to_string())?;
    let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e| e.to_string())?;
    file.write_all(&data).and_then(|_| file.sync_all()).map_err(|e| e.to_string())?;
    Ok(path)
}
pub fn restore(path: &Path) -> Result<Vec<Zone>, String> {
    #[derive(serde::Deserialize)]
    struct Backup {
        format: String,
        zones: Vec<Zone>,
    }
    let mut b: Backup = serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    if b.format != "RustyGroups/1" || b.zones.is_empty() {
        return Err("Not a RustyGroups backup".into());
    }
    validate(&b.zones)?;
    // A backup cannot claim ownership of a hidden icon. Re-evaluate after the old layout exits.
    for z in &mut b.zones {
        for m in &mut z.members {
            m.ours = false;
        }
    }
    Ok(b.zones)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imports_title_edge_lock_sort_and_custom_paths() {
        let s = r#"<ArrayOfPortal><Portal><Settings><HeaderDock><Value>Bottom</Value></HeaderDock><ViewType>2</ViewType></Settings>
        <IsLocked>true</IsLocked><IsMinimized>true</IsMinimized><PositionLeft>-600</PositionLeft><PositionTop>700</PositionTop>
        <Width>473</Width><Height>332</Height><Tabs><Value><PortalTab><Path><Value>C:\Test &amp; Data</Value></Path>
        <SortType>Custom</SortType><CustomSortOrder><Value><PortalItem><FullPath>C:\Test &amp; Data\B.lnk</FullPath></PortalItem>
        </Value></CustomSortOrder></PortalTab></Value></Tabs></Portal></ArrayOfPortal>"#;
        let zones = parse(s, None).unwrap();
        let inherited = s.replace("<ViewType>2</ViewType>", "<ViewType><IsOverridden>false</IsOverridden><Value>2</Value></ViewType>");
        let defaults = Some("<PortalSettings><ViewType>1</ViewType><HeaderDock>Top</HeaderDock></PortalSettings>");
        let inherited = parse(&inherited, defaults).unwrap();
        assert_eq!(inherited[0].options.view, View::List);
        assert!(inherited[0].options.bottom);
        let z = &zones[0];
        assert_eq!(z.title, "Test & Data");
        assert!(z.options.bottom && z.options.locked && z.rolled);
        assert_eq!((z.x, z.w, z.options.order.len()), (-600, 473, 1));
        assert_eq!(z.options.view, View::Details);
        assert!(parse(&s.replace("473", "-2"), None).is_err());
        assert!(parse("<bad/>", None).is_err());
        let dir = std::env::temp_dir().join(format!("rustygroups-layout-{}", std::process::id()));
        let file = backup(&dir, &zones).unwrap();
        assert_eq!(restore(&file).unwrap(), zones);
        fs::remove_file(file).unwrap();
    }
}

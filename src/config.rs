//! What is kept between runs: `%APPDATA%\rustygroups\config.json`, or `RUSTYGROUPS_CONFIG_DIR` for a test copy.

use crate::geom::Rect;
use crate::lang;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Member {
    pub path: PathBuf,
    /// We hid it on the desktop, so we show it again. A file the user had hidden stays hidden.
    #[serde(default)]
    pub ours: bool,
    /// It had the "system" attribute before we hid it (a folder with an icon of its own can have it): it gets it back.
    #[serde(default)]
    pub system: bool,
    /// A virtual icon added in Settings leaves the Windows desktop alone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub display_only: bool,
}

impl Member {
    pub fn icon(path: PathBuf) -> Self {
        Self { path, ours: false, system: false, display_only: true }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    #[serde(default)]
    pub options: crate::options::Options,
    pub title: String,
    /// A folder to show instead of the grouped files.
    #[serde(default)]
    pub folder: Option<PathBuf>,
    /// The files grouped in the zone, in its order. They stay where they are.
    #[serde(default)]
    pub members: Vec<Member>,
    /// How solid the background is, in percent. The names and icons are always solid.
    #[serde(default = "opacity")]
    pub opacity: u8,
    /// Rolled up to the title; it opens while the pointer is over it.
    #[serde(default)]
    pub rolled: bool,
    /// Not seen until the pointer comes over it.
    #[serde(default)]
    pub autohide: bool,
    /// Screen position and size in device pixels.
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Zone {
    pub fn rect(&self) -> Rect {
        Rect { x: self.x, y: self.y, w: self.w, h: self.h }
    }
    pub fn set_rect(&mut self, r: Rect) {
        (self.x, self.y, self.w, self.h) = (r.x, r.y, r.w, r.h);
    }
}

pub fn dir() -> Option<PathBuf> {
    std::env::var_os("RUSTYGROUPS_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("rustygroups")))
}

fn opacity() -> u8 {
    60
}

fn first() -> Zone {
    Zone {
        options: Default::default(),
        title: new_title(&[]),
        folder: None,
        members: Vec::new(),
        opacity: opacity(),
        rolled: false,
        autohide: false,
        x: 1100,
        y: 120,
        w: 380,
        h: 300,
    }
}

pub fn same(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// Adds the files that are not in the zone yet.
pub fn adopt(members: &mut Vec<Member>, new: Vec<Member>) {
    for n in new {
        if !members.iter().any(|m| same(&m.path, &n.path)) {
            members.push(n);
        }
    }
}

/// Puts `path` directly before `before`, or last.
pub fn place(members: &mut Vec<Member>, path: &Path, before: Option<&Path>) {
    if before.is_some_and(|b| same(b, path)) {
        return;
    }
    if let Some(i) = members.iter().position(|m| same(&m.path, path)) {
        let m = members.remove(i);
        let to = before.and_then(|b| members.iter().position(|m| same(&m.path, b))).unwrap_or(members.len());
        members.insert(to, m);
    }
}

/// "Group 1", "Group 2" ...: the first that is free.
pub fn new_title(taken: &[String]) -> String {
    (1..).map(|n| format!("{} {n}", lang::t("Group", "Grup"))).find(|t| !taken.contains(t)).unwrap_or_default()
}

pub fn fresh(title: String, r: Rect) -> Zone {
    let mut z = Zone { title, ..first() };
    z.set_rect(r);
    z
}

// A profile preference shared by open groups and groups created later.
// Leave it unset for existing layouts and new installations.
thread_local! {
    static VERTICAL_PADDING: std::cell::Cell<Option<i32>> = const { std::cell::Cell::new(None) };
}

pub fn vertical_padding() -> Option<i32> {
    VERTICAL_PADDING.get()
}

pub fn set_vertical_padding(value: Option<i32>) {
    VERTICAL_PADDING.set(value.map(|v| v.clamp(0, 40)));
}

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    vertical_padding: Option<i32>,
    zones: Vec<Zone>,
    /// Picked in the menu.
    #[serde(default)]
    language: Option<String>,
}

/// Reads the settings. A file that cannot be understood is an error, never replaced by the defaults: it names the user's folder.
pub fn load(dir: &Path) -> Result<Vec<Zone>, String> {
    match std::fs::read(dir.join("config.json")) {
        Ok(b) => {
            let f: File = serde_json::from_slice(&b).map_err(|e| format!("config.json: {e}"))?;
            crate::layouts::validate(&f.zones)?;
            set_vertical_padding(f.vertical_padding);
            lang::choose(f.language.as_deref());
            lang::apply();
            Ok(if f.zones.is_empty() { vec![first()] } else { f.zones })
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            set_vertical_padding(None);
            Ok(vec![first()])
        }
        Err(e) => Err(format!("config.json: {e}")),
    }
}

/// Written beside and renamed over, so a crash half way leaves the old file whole.
pub fn save(dir: &Path, zones: &[&Zone]) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join("config.json.tmp");
    let mut file = serde_json::json!({ "language": lang::choice(), "zones": zones });
    if let Some(px) = vertical_padding() {
        file["vertical_padding"] = px.into();
    }
    std::fs::write(&tmp, serde_json::to_vec_pretty(&file)?)?;
    std::fs::rename(tmp, dir.join("config.json"))
}

/// Which of the dropped `paths` are to be brought into `folder`: not what is already directly in it, and not the folder itself or
/// one that contains it.
pub fn incoming(paths: Vec<PathBuf>, folder: &Path) -> Vec<PathBuf> {
    let low = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let f = low(folder);
    paths
        .into_iter()
        .filter(|p| {
            let p = low(p);
            p.parent() != Some(f.as_path()) && !f.starts_with(&p)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn padding_belongs_to_the_profile_and_is_optional() {
        let d = std::env::temp_dir().join(format!("rustygroups-padding-{}", std::process::id()));
        let original = first();
        set_vertical_padding(Some(8));
        save(&d, &[&original]).unwrap();
        set_vertical_padding(None);
        assert_eq!(load(&d).unwrap(), [original.clone()]);
        assert_eq!(vertical_padding(), Some(8));
        set_vertical_padding(None);
        save(&d, &[&original]).unwrap();
        let path = d.join("config.json");
        assert!(!std::fs::read_to_string(&path).unwrap().contains("vertical_padding"));
        set_vertical_padding(Some(12));
        load(&d).unwrap();
        assert_eq!(vertical_padding(), None);
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(d).unwrap();
    }

    #[test]
    fn a_saved_zone_comes_back_and_a_broken_file_is_not_replaced() {
        let d = std::env::temp_dir().join(format!("rustygroups-test-{}", std::process::id()));
        let members = vec![Member { path: r"C:\d\Joc.lnk".into(), ours: true, system: false, display_only: false }];
        let c = Zone {
            options: Default::default(),
            title: "Școală".into(),
            folder: Some(r"C:\x\y".into()),
            members,
            opacity: 20,
            rolled: true,
            autohide: true,
            x: -20,
            y: 5,
            w: 300,
            h: 200,
        };
        let other = Zone { title: "B".into(), folder: None, ..c.clone() };
        save(&d, &[&c]).unwrap();
        save(&d, &[&c, &other]).unwrap();
        assert_eq!(load(&d).unwrap(), [c.clone(), other]);
        std::fs::write(d.join("config.json"), "{").unwrap();
        assert!(load(&d).is_err());
        std::fs::remove_dir_all(&d).unwrap();
        let least: Zone = serde_json::from_str(r#"{ "title": "A", "x": 1, "y": 2, "w": 380, "h": 300 }"#).unwrap();
        assert_eq!((least.opacity, least.rolled, least.autohide), (60, false, false), "what a file does not say");
    }

    #[test]
    fn a_file_is_grouped_once() {
        let new = |v: &[&str]| v.iter().map(|p| Member { path: p.into(), ours: false, system: false, display_only: false }).collect::<Vec<_>>();
        let mut m = Vec::new();
        adopt(&mut m, new(&[r"C:\d\A.lnk", r"C:\d\B.lnk"]));
        m[0].ours = true;
        adopt(&mut m, new(&[r"c:\D\a.lnk", r"C:\d\C.lnk"]));
        assert_eq!(m.len(), 3);
        assert!(m[0].ours);
    }

    #[test]
    fn an_item_is_put_before_another_or_last() {
        let mut m: Vec<Member> = ["a", "b", "c", "d"].iter().map(|p| Member { path: p.into(), ours: true, system: false, display_only: false }).collect();
        let mut put = |p: &str, before: Option<&str>| {
            place(&mut m, Path::new(p), before.map(Path::new));
            m.iter().map(|m| m.path.to_string_lossy().into_owned()).collect::<String>()
        };
        assert_eq!(put("a", Some("c")), "bacd");
        assert_eq!(put("d", Some("b")), "dbac");
        assert_eq!(put("b", None), "dacb");
        assert_eq!(put("a", Some("a")), "dacb");
        assert_eq!(put("a", Some("c")), "dacb");
        assert_eq!(put("x", Some("c")), "dacb");
    }

    #[test]
    fn a_new_zone_takes_the_first_free_name() {
        assert_eq!(new_title(&["Games".into(), "Zone 1".into()]), "Group 1");
        assert_eq!(new_title(&["Group 1".into(), "Group 3".into()]), "Group 2");
    }

    #[test]
    fn a_drop_leaves_out_what_is_there_already_and_the_zone_s_own_folders() {
        let zone = Path::new(r"C:\Users\me\files\Zone 1");
        let got = incoming(
            vec![
                r"C:\Users\me\Desktop\a.txt".into(),
                r"c:\users\ME\files\zone 1\b.txt".into(),
                r"C:\Users\me\files\Zone 1".into(),
                r"C:\Users\me\files".into(),
                r"C:\Users\me\files\Zone 1\sub\c.txt".into(),
                r"C:\Users\me\files\Zone 10".into(),
            ],
            zone,
        );
        let want: Vec<PathBuf> =
            vec![r"C:\Users\me\Desktop\a.txt".into(), r"C:\Users\me\files\Zone 1\sub\c.txt".into(), r"C:\Users\me\files\Zone 10".into()];
        assert_eq!(got, want);
    }
}

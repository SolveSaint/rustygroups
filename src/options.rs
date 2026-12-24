//! Per-zone presentation. Folder ordering never changes the filesystem or desktop membership.
use crate::{items::Item, look::Look};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum View {
    #[default]
    Icons,
    List,
    Details,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sort {
    #[default]
    Name,
    Type,
    Created,
    Modified,
    Size,
    Manual,
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    // Keep the original Recycle Bin flag readable by older builds and backups.
    pub recycle_bin: bool,
    #[serde(skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub desktop_icons: std::collections::BTreeSet<String>,
    pub locked: bool,
    pub bottom: bool,
    /// Auto follows the monitor edge, then the title bar away from the edges.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collapse_down: Option<bool>,
    pub square_corners: bool,
    pub no_snap_taskbar: bool,
    pub no_snap_screen: bool,
    pub no_snap_groups: bool,
    pub view: View,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub alternating_rows: bool,
    pub sort: Sort,
    pub descending: bool,
    pub grid: bool,
    pub positions: std::collections::BTreeMap<String, [usize; 2]>,
    pub order: Vec<PathBuf>,
    pub icon: Option<i32>,
    pub gap: Option<i32>,
    pub cell_width: Option<i32>,
    pub font: Option<String>,
    pub font_size: Option<i32>,
    pub desktop_labels: bool,
    pub title_size: Option<i32>,
    pub title_height: Option<i32>,
    // Keep existing layout files and backups compatible.
    #[serde(flatten)]
    pub colors: crate::themes::Colors,
    pub centered: bool,
    pub columns: Option<[i32; 3]>,
    pub list_width: Option<i32>,
    pub manual_details: Option<[i32; 3]>,
    pub column_height: Option<i32>,
    pub align: Option<i32>,
}
impl Options {
    pub fn shows_icon(&self, icon: &str) -> bool {
        if icon == crate::desktop::BIN {
            self.recycle_bin
        } else {
            self.desktop_icons.contains(icon)
        }
    }
    pub fn set_icon(&mut self, icon: &str, show: bool) {
        if icon == crate::desktop::BIN {
            self.recycle_bin = show;
        } else if show {
            self.desktop_icons.insert(icon.to_owned());
        } else {
            self.desktop_icons.remove(icon);
        }
    }
    pub fn folder_icons(&self) -> Vec<PathBuf> {
        // Resolve only the known Windows icons, even when loading a third-party backup.
        crate::desktop::SYSTEM.into_iter().filter(|p| self.shows_icon(p)).map(PathBuf::from).collect()
    }
    pub fn custom_grid(&self) -> bool {
        self.grid && self.view == View::Icons
    }
    /// Keep the saved coordinates while a narrow window temporarily wraps a column.
    pub fn cells(&self, items: &[Item], cols: usize) -> Vec<usize> {
        use std::collections::HashSet;
        if !self.custom_grid() {
            return Vec::new();
        }
        let mut taken = HashSet::new();
        let mut free = 0;
        let mut result = vec![usize::MAX; items.len()];
        for (i, item) in items.iter().enumerate() {
            if let Some(&[x, y]) = self.positions.get(&key(&item.path)) {
                if x < cols && y < 100000 && taken.insert(y * cols + x) {
                    result[i] = y * cols + x;
                }
            }
        }
        for p in &mut result {
            if *p == usize::MAX {
                while !taken.insert(free) {
                    free += 1;
                }
                *p = free;
            }
        }
        result
    }
    pub fn move_cell(&mut self, items: &[Item], cols: usize, path: &Path, to: usize) {
        let Some(i) = items.iter().position(|v| v.path == path) else { return };
        let mut cells = self.cells(items, cols);
        if cells.is_empty() || to / cols >= 100000 {
            return;
        }
        if let Some(j) = cells.iter().position(|p| *p == to) {
            cells[j] = cells[i]
        }
        cells[i] = to;
        self.positions = items.iter().zip(cells).map(|(v, n)| (key(&v.path), [n % cols, n / cols])).collect();
    }
    pub fn renamed(&mut self, old: &Path, new: &Path) {
        if let Some(pos) = self.positions.remove(&key(old)) {
            self.positions.insert(key(new), pos);
        }
        for p in &mut self.order {
            if crate::config::same(p, old) {
                *p = new.to_owned();
            }
        }
    }
    pub fn styled(&self, base: &Look) -> Look {
        let mut l = base.clone();
        self.colors.style(&mut l);
        if let Some(v) = &self.font {
            l.font = v.clone();
        }
        if let Some(v) = self.font_size {
            l.percent = v.clamp(8, 32) * 100 / 12;
        }
        l
    }
    pub fn sort_items(&self, items: &mut [Item]) {
        use std::collections::HashMap;
        let ranks: HashMap<_, _> = self.order.iter().enumerate().map(|(i, p)| (key(p), i)).collect();
        items.sort_by_cached_key(|i| {
            let rank = if self.sort == Sort::Manual { *ranks.get(&key(&i.path)).unwrap_or(&usize::MAX) } else { 0 };
            let ext = if self.sort == Sort::Type { i.kind() } else { String::new() };
            let time = match self.sort {
                Sort::Created => i.created,
                Sort::Modified => i.modified,
                Sort::Size => i.bytes,
                _ => 0,
            };
            (rank, ext, time, i.name.to_lowercase(), key(&i.path))
        });
        if self.descending && self.sort != Sort::Manual {
            items.reverse()
        }
    }
    pub fn reorder(&mut self, items: &mut [Item], path: &Path, at: usize) {
        let Some(from) = items.iter().position(|i| i.path == path) else { return };
        let end = at.min(items.len());
        if from == end || from + 1 == end {
            return;
        }
        if from < end {
            items[from..end].rotate_left(1)
        } else {
            items[end..=from].rotate_right(1)
        }
        self.order = items.iter().map(|i| i.path.clone()).collect();
        self.sort = Sort::Manual;
        self.descending = false;
    }
}
fn key(p: &Path) -> String {
    p.to_string_lossy().to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Vec<Item> {
        ["z.txt", "a.zip", "b.jpg"]
            .iter()
            .enumerate()
            .map(|(n, p)| Item {
                path: PathBuf::from(p),
                name: p.to_string(),
                is_dir: false,
                icon: None,
                bin_full: None,
                created: [3, 2, 1][n],
                modified: [1, 3, 2][n],
                bytes: 0,
            })
            .collect()
    }
    #[test]
    fn sparse_grid_round_trips_and_swaps_without_moving_files() {
        let mut v = sample();
        let mut o = Options { grid: true, ..Default::default() };
        o.move_cell(&v, 4, Path::new("a.zip"), 11);
        assert_eq!(o.cells(&v, 4), [0, 11, 2]);
        let mut saved: Options = serde_json::from_str(&serde_json::to_string(&o).unwrap()).unwrap();
        v.reverse();
        assert_eq!(saved.cells(&v, 4), [2, 11, 0]);
        assert_eq!(saved.cells(&v, 2).len(), 3);
        saved.move_cell(&v, 4, Path::new("z.txt"), 11);
        assert_eq!(saved.cells(&v, 4), [2, 0, 11]);
        saved.view = View::List;
        assert!(saved.cells(&v, 4).is_empty());
        saved.view = View::Icons;
        assert_eq!(saved.cells(&v, 4), [2, 0, 11]);
    }
    #[test]
    fn folder_order_survives_refresh_and_resorts() {
        let mut v = sample();
        let mut o = Options::default();
        o.reorder(&mut v, Path::new("b.jpg"), 0);
        assert_eq!(v[0].name, "b.jpg");
        let mut fresh = sample();
        o.sort_items(&mut fresh);
        assert_eq!(fresh[1].name, "z.txt");
        for (sort, first) in [(Sort::Name, "a.zip"), (Sort::Type, "b.jpg"), (Sort::Created, "b.jpg"), (Sort::Modified, "z.txt")] {
            o.sort = sort;
            o.sort_items(&mut fresh);
            assert_eq!(fresh[0].name, first);
        }
        o.descending = true;
        o.sort_items(&mut fresh);
        assert_eq!(fresh[0].name, "a.zip");
    }
}

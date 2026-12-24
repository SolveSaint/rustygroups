//! The zone's geometry, in device pixels relative to the window. Pure.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}

pub const MIN_H: i32 = 72;
use crate::options::View;

impl Rect {
    /// The saved rectangle always describes the expanded zone.
    pub fn visible(self, height: i32, bottom: bool) -> Self {
        Self { y: if bottom { self.y + self.h - height } else { self.y }, h: height, ..self }
    }
}

/// Which edges a resize moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Edges {
    pub left: bool,
    pub top: bool,
    pub right: bool,
    pub bottom: bool,
}

impl Edges {
    pub fn any(&self) -> bool {
        self.left || self.top || self.right || self.bottom
    }
}

impl Hit {
    /// The same place on a zone rolled up to its title: its height is not the user's to change there.
    pub fn rolled(self) -> Hit {
        match self {
            Hit::Edge(e) if e.left || e.right => Hit::Edge(Edges { top: false, bottom: false, ..e }),
            Hit::Edge(_) => Hit::Title,
            h => h,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Edge(Edges),
    Title,
    Item(usize),
    Column(usize),
    Scroll,
    Empty,
}

/// How a zone of `w` x `h` lays out `count` items at `scale` (1.0 = 96 dpi).
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub columns: [i32; 3],
    pub column_height: i32,
    pub bottom: bool,
    pub locked: bool,
    pub view: View,
    pub gap: Option<i32>,
    pub custom_width: Option<i32>,
    pub header: Option<i32>,
    pub w: i32,
    pub h: i32,
    pub scale: f32,
    /// The size of the pictures at 96 dpi: the desktop's own.
    pub icon: i32,
    /// The size of the text, in percent of the usual.
    pub text: i32,
    pub count: usize,
    pub scroll: i32,
}

impl Layout {
    pub fn px(&self, v: i32) -> i32 {
        (v as f32 * self.scale).round() as i32
    }
    /// `v` that does not change with the text, and `t` that does.
    pub fn with_text(&self, v: i32, t: i32) -> i32 {
        ((v as f32 + t as f32 * self.text as f32 / 100.0) * self.scale).round() as i32
    }
    pub fn title_h(&self) -> i32 {
        self.header.map(|v| self.px(v.clamp(20, 80))).unwrap_or_else(|| self.with_text(14, 18)).min(self.h)
    }
    pub fn title_y(&self) -> i32 {
        if self.bottom {
            self.h - self.title_h()
        } else {
            0
        }
    }
    pub fn body(&self) -> i32 {
        if self.bottom {
            0
        } else {
            self.title_h()
        }
    }
    pub fn header_h(&self) -> i32 {
        if self.view == View::Details {
            self.px(self.column_height.clamp(18, 64)).min(self.h - self.title_h())
        } else {
            0
        }
    }
    pub fn top(&self) -> i32 {
        self.body() + self.header_h()
    }
    pub fn end(&self) -> i32 {
        self.body() + self.h - self.title_h()
    }
    pub fn details(&self) -> [Rect; 3] {
        let space = (self.w - self.px(16)).max(3);
        let [name, size, date] = self.columns.map(|x| self.px(x.clamp(30, 2000)));
        let mut sizes = [name, size, date];
        let total = name + size + date;
        if total > space {
            let a = space * name / total;
            let b = space * size / total;
            sizes = [a, b, space - a - b];
        } else {
            sizes[0] += space - total;
        }
        let mut x = 0;
        sizes.map(|w| {
            let r = Rect { x, y: self.body(), w, h: self.header_h() };
            x += w;
            r
        })
    }
    pub fn thumb(&self) -> Option<Rect> {
        let track = self.end() - self.top();
        let max = self.max_scroll();
        if track <= self.px(16) || max <= 0 {
            return None;
        }
        let height = (track * track / (track + max)).max(self.px(16)).min(track - 1);
        let offset = (self.scroll as i64 * (track - height) as i64 / max as i64) as i32;
        Some(Rect { x: self.w - self.px(14), y: self.top() + offset, w: self.px(8), h: height })
    }
    pub fn scroll_to(&self, y: i32, grab: i32) -> i32 {
        let Some(t) = self.thumb() else { return 0 };
        let range = (self.end() - self.top() - t.h).max(1);
        ((y - self.top() - grab).clamp(0, range) as i64 * self.max_scroll() as i64 / range as i64) as i32
    }
    pub fn gap_px(&self) -> i32 {
        self.px(self.gap.unwrap_or(6).clamp(0, 40))
    }
    pub fn icon(&self) -> i32 {
        self.px(self.icon)
    }
    fn pad(&self) -> i32 {
        self.gap.map(|_| self.gap_px()).unwrap_or(self.px(8))
    }
    /// Around the picture there is as much room as on the desktop of rustyfiles (76 x 82 for a picture of 32).
    pub fn cell_h(&self) -> i32 {
        if self.view != View::Icons {
            return self.icon().max(self.with_text(0, 18)) + self.gap_px() * 2;
        }
        if self.gap.is_some() {
            return self.icon() + self.with_text(0, 33) + 2 * self.gap_px();
        }
        self.with_text(self.icon + 15, 35)
    }
    pub fn cols(&self) -> i32 {
        if self.view != View::Icons {
            return 1;
        }
        ((self.w - 2 * self.pad()) / self.cell_w()).max(1)
    }
    fn cell_w(&self) -> i32 {
        let available = (self.w - 2 * self.pad()).max(1);
        if self.view != View::Icons {
            return available;
        }
        if let Some(w) = self.custom_width {
            return (self.px(w.clamp(24, 300)).max(self.icon()) + 2 * self.gap_px()).min(available);
        }
        if self.gap.is_some() {
            return (self.icon().max(self.with_text(0, 58)) + 2 * self.gap_px()).min(available);
        }
        self.with_text(self.icon, 44)
    }
    /// The width that `cols` columns fill, with nothing left over.
    #[cfg(test)]
    pub fn width(&self, cols: i32) -> i32 {
        2 * self.pad() + cols.max(1) * self.cell_w()
    }
    /// The width nearest to `w` that columns fill.
    #[cfg(test)]
    pub fn snap(&self, w: i32) -> i32 {
        self.width((w - 2 * self.pad() + self.cell_w() / 2) / self.cell_w())
    }
    /// Where something let go at (`x`, `y`) goes: before which item (`count`: after the last), and the line that shows it.
    pub fn grid_at(&self, x: i32, y: i32) -> usize {
        let col = ((x - self.pad()) / self.cell_w()).clamp(0, self.cols() - 1);
        let row = (y - self.top() + self.scroll).max(0) / self.cell_h();
        (row * self.cols() + col) as usize
    }
    pub fn slot(&self, x: i32, y: i32) -> (usize, Rect) {
        let (cols, cw, ch, n) = (self.cols(), self.cell_w(), self.cell_h(), self.count as i32);
        let down = y - self.top() + self.scroll;
        let top = |row: i32| self.top() + row * ch - self.scroll;
        let thick = self.px(3).max(2);
        if cols == 1 {
            // one under the other: above or below, not left or right
            let row = (down + ch / 2).div_euclid(ch).clamp(0, n);
            return (row as usize, Rect { x: self.pad(), y: top(row) - if row == 0 { 0 } else { thick / 2 }, w: cw, h: thick });
        }
        let row = down.div_euclid(ch).clamp(0, (n - 1).max(0) / cols);
        let col = (x - self.pad() + cw / 2).div_euclid(cw).clamp(0, cols.min(n - row * cols));
        ((row * cols + col) as usize, Rect { x: self.pad() + col * cw - thick / 2, y: top(row) + self.px(4), w: thick, h: ch - self.px(8) })
    }
    pub fn max_scroll(&self) -> i32 {
        let rows = (self.count as i32 + self.cols() - 1) / self.cols();
        (rows * self.cell_h() + self.pad() - (self.end() - self.top())).max(0)
    }
    pub fn cell(&self, i: usize) -> Rect {
        let (col, row) = (i as i32 % self.cols(), i as i32 / self.cols());
        Rect { x: self.pad() + col * self.cell_w(), y: self.top() + row * self.cell_h() - self.scroll, w: self.cell_w(), h: self.cell_h() }
    }
    pub fn hit(&self, x: i32, y: i32) -> Hit {
        let e = self.px(6);
        let edges = Edges { left: x < e, top: y < e, right: x >= self.w - e, bottom: y >= self.h - e };
        if !self.locked && edges.any() {
            return Hit::Edge(edges);
        }
        if y >= self.body() && y < self.top() {
            return self.details().iter().position(|r| r.contains(x, y)).map(Hit::Column).unwrap_or(Hit::Empty);
        }
        if y < self.top() || y >= self.end() {
            return Hit::Title;
        }
        if x >= self.w - self.px(16) && self.thumb().is_some() {
            return Hit::Scroll;
        }
        let i = self.grid_at(x, y);
        if i < self.count && self.cell(i).contains(x, y) {
            Hit::Item(i)
        } else {
            Hit::Empty
        }
    }
}

/// `start` after the pointer moved by (`dx`, `dy`) with `edges` held; the opposite edge never moves, not even at the smallest size.
pub fn resize(start: Rect, edges: Edges, dx: i32, dy: i32, min_w: i32, min_h: i32) -> Rect {
    let mut r = start;
    if edges.right {
        r.w = (start.w + dx).max(min_w);
    }
    if edges.bottom {
        r.h = (start.h + dy).max(min_h);
    }
    if edges.left {
        r.w = (start.w - dx).max(min_w);
        r.x = start.x + start.w - r.w;
    }
    if edges.top {
        r.h = (start.h - dy).max(min_h);
        r.y = start.y + start.h - r.h;
    }
    r
}

/// Brings `r` wholly inside `area` (a monitor that went away or became smaller), shrinking it only when it cannot fit.
pub fn clamp(r: Rect, area: Rect) -> Rect {
    let (w, h) = (r.w.min(area.w), r.h.min(area.h));
    Rect { x: r.x.clamp(area.x, area.x + area.w - w), y: r.y.clamp(area.y, area.y + area.h - h), w, h }
}

/// The nearest of `to` to `v`, when it is within `reach`; else `v`.
fn pull(v: i32, reach: i32, to: impl Iterator<Item = i32>) -> i32 {
    to.filter(|t| (t - v).abs() <= reach).min_by_key(|t| (t - v).abs()).unwrap_or(v)
}

/// Whether two stretches meet, or nearly.
fn meet(a: i32, a_len: i32, b: i32, b_len: i32, reach: i32) -> bool {
    a <= b + b_len + reach && b <= a + a_len + reach
}

/// A moved zone sticks to the edges of `area` and of the zones beside it, and lines up with those. `rest`: its height when the pointer
/// is away (a rolled up zone is only a title then); `others` have theirs.
pub fn stick(r: Rect, rest: i32, area: Rect, others: &[Rect], reach: i32) -> Rect {
    let mut r = r;
    let beside = others.iter().filter(|o| meet(r.y, rest, o.y, o.h, reach));
    let xs = beside.flat_map(|o| [o.x + o.w, o.x - r.w, o.x, o.x + o.w - r.w]).chain([area.x, area.x + area.w - r.w]);
    r.x = pull(r.x, reach, xs);
    let near = others.iter().filter(|o| meet(r.x, r.w, o.x, o.w, reach));
    let ys = near.flat_map(|o| [o.y + o.h, o.y - rest, o.y, o.y + o.h - rest]).chain([area.y, area.y + area.h - r.h]);
    r.y = pull(r.y, reach, ys);
    r
}

/// The same for the top or bottom edge a resize moves. (The width goes from column to column.)
pub fn stick_edge(r: Rect, edges: Edges, area: Rect, others: &[Rect], reach: i32, min_h: i32) -> Rect {
    let near = others.iter().filter(|o| meet(r.x, r.w, o.x, o.w, reach));
    let ys = near.flat_map(|o| [o.y, o.y + o.h]).chain([area.y, area.y + area.h]);
    let end = r.y + r.h;
    if edges.top {
        let y = pull(r.y, reach, ys.filter(|y| end - y >= min_h));
        Rect { y, h: end - y, ..r }
    } else if edges.bottom {
        Rect { h: pull(end, reach, ys.filter(|y| y - r.y >= min_h)) - r.y, ..r }
    } else {
        r
    }
}

/// Where a new zone of `w` x `h` goes: the first place from the top left that touches none of `taken`; with none free, a step away
/// from the last one.
pub fn free_place(area: Rect, taken: &[Rect], w: i32, h: i32, gap: i32) -> Rect {
    let clear = |r: &Rect| {
        taken.iter().all(|t| r.x >= t.x + t.w + gap || t.x >= r.x + r.w + gap || r.y >= t.y + t.h + gap || t.y >= r.y + r.h + gap)
    };
    // the left edge is where the desktop's own icons stand: begun a little in from it
    let start = area.x + area.w / 5;
    let step = gap.max(8) as usize;
    for y in (area.y + gap..=area.y + area.h - h - gap).step_by(step) {
        for x in (start..=area.x + area.w - w - gap).step_by(step) {
            let r = Rect { x, y, w, h };
            if clear(&r) {
                return r;
            }
        }
    }
    let last = taken.last().copied().unwrap_or(area);
    clamp(Rect { x: last.x + 40, y: last.y + 40, w, h }, area)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(count: usize) -> Layout {
        Layout {
            columns: [200, 75, 150],
            column_height: 20,
            bottom: false,
            locked: false,
            view: View::Icons,
            gap: None,
            custom_width: None,
            header: None,
            w: 360,
            h: 240,
            scale: 1.0,
            icon: 32,
            text: 100,
            count,
            scroll: 0,
        }
    }

    #[test]
    fn bottom_title_is_stationary_and_does_not_steal_item_clicks() {
        let full = Rect { x: -500, y: 600, w: 441, h: 432 };
        for h in [432, 379, 166, 32] {
            let r = full.visible(h, true);
            let l = Layout { bottom: true, locked: true, h, ..layout(20) };
            assert_eq!(r.y + l.title_y(), 1000);
            assert_eq!(l.hit(1, h - 2), Hit::Title);
            if h > 32 {
                assert_eq!(l.hit(20, 10), Hit::Item(0));
            }
            assert_eq!(full.visible(h, false).y, 600);
        }
    }
    #[test]
    fn details_header_and_thumb_stay_out_of_rows() {
        let l = Layout { view: View::Details, bottom: true, locked: true, w: 465, h: 558, icon: 48, gap: Some(3), ..layout(20) };
        assert_eq!(l.hit(120, 10), Hit::Column(0));
        assert_eq!(l.hit(235, 10), Hit::Column(1));
        assert_eq!(l.hit(310, 10), Hit::Column(2));
        assert_eq!(l.cell(0).y, 20);
        assert_eq!(l.cell_h(), 54);
        assert_eq!(l.hit(100, 55), Hit::Item(0));
        assert_eq!(l.hit(12, 550), Hit::Title);
        assert_eq!(l.scroll_to(558, 0), l.max_scroll());
        assert_eq!(l.hit(455, 80), Hit::Scroll);
    }
    #[test]
    fn every_cell_is_hit_at_its_middle_and_stays_in_the_window() {
        for (scale, icon) in [(1.0, 32), (1.25, 48), (1.5, 32), (2.0, 48), (1.0, 96)] {
            let l = Layout { w: 700, h: 900, scale, icon, ..layout(9) };
            for i in 0..l.count {
                let c = l.cell(i);
                assert!(c.x >= 0 && c.x + c.w <= l.w, "{c:?}");
                assert_eq!(l.hit(c.x + c.w / 2, c.y + c.h / 2), Hit::Item(i));
            }
        }
    }

    #[test]
    fn columns_fill_the_width() {
        for (scale, text) in [(1.0, 100), (1.25, 100), (1.5, 100), (1.0, 87), (1.25, 112), (1.5, 125)] {
            let l = Layout { scale, text, ..layout(9) };
            for w in 0..900 {
                let fit = Layout { w: l.snap(w), ..l };
                assert_eq!(fit.width(fit.cols()), fit.w);
                assert!(w < fit.width(1) || (fit.w - w).abs() <= l.cell_w() / 2 + 1);
            }
        }
        assert_eq!(layout(1).width(1), 92);
        let large = Layout { text: 125, ..layout(1) };
        assert_eq!((layout(1).title_h(), layout(1).cell_h(), large.title_h(), large.cell_h()), (32, 82, 37, 91));
    }

    #[test]
    fn a_drop_goes_between_the_items_it_is_let_go_between() {
        // 3 columns: 0 1 2 / 3 4
        let l = Layout { w: 244, ..layout(5) };
        let at = |i: usize, right: bool| {
            let c = l.cell(i);
            l.slot(c.x + if right { c.w - 5 } else { 5 }, c.y + 20).0
        };
        assert_eq!((at(0, false), at(0, true), at(1, false), at(2, true)), (0, 1, 1, 3));
        assert_eq!((at(3, false), at(4, true)), (3, 5));
        assert_eq!(l.slot(230, 239).0, 5, "the empty end of the last row");
        // one column: by height
        let l = Layout { w: 92, h: 400, ..layout(3) };
        let c = l.cell(1);
        assert_eq!((l.slot(80, c.y + 5).0, l.slot(5, c.y + c.h - 5).0, l.slot(40, 390).0), (1, 2, 3));
        assert_eq!(Layout { w: 92, ..layout(0) }.slot(40, 100).0, 0);
        assert_eq!(layout(0).slot(40, 100).0, 0);
    }

    #[test]
    fn title_edges_and_empty_space() {
        let l = layout(1);
        assert_eq!(l.hit(100, 15), Hit::Title);
        assert_eq!(l.hit(300, 200), Hit::Empty);
        assert_eq!(l.hit(359, 239), Hit::Edge(Edges { right: true, bottom: true, ..Default::default() }));
    }

    #[test]
    fn a_rolled_up_zone_changes_only_its_width() {
        let l = Layout { h: 32, ..layout(5) };
        assert_eq!(l.hit(100, 30).rolled(), Hit::Title);
        assert_eq!(l.hit(100, 1).rolled(), Hit::Title);
        assert_eq!(l.hit(359, 30).rolled(), Hit::Edge(Edges { right: true, ..Default::default() }));
        assert!((0..32).all(|y| !matches!(l.hit(50, y).rolled(), Hit::Item(_))));
    }

    #[test]
    fn an_item_scrolled_under_the_title_is_not_hit_there() {
        let l = Layout { scroll: 60, ..layout(40) };
        assert_eq!(l.hit(50, 15), Hit::Title);
    }

    #[test]
    fn scrolling_ends_with_the_last_row() {
        assert_eq!(layout(3).max_scroll(), 0);
        let mut l = layout(40);
        l.scroll = l.max_scroll();
        let last = l.cell(39);
        assert!(l.scroll > 0 && last.y + last.h <= l.h);
    }

    #[test]
    fn resizing_keeps_the_opposite_edge() {
        let s = Rect { x: 100, y: 100, w: 300, h: 200 };
        let left = Edges { left: true, top: true, ..Default::default() };
        assert_eq!(resize(s, left, 50, 20, 160, 110), Rect { x: 150, y: 120, w: 250, h: 180 });
        let r = resize(s, left, 900, 900, 160, 110);
        assert_eq!((r.x + r.w, r.y + r.h, r.w, r.h), (400, 300, 160, 110));
    }

    #[test]
    fn new_zones_do_not_cover_each_other_until_the_screen_is_full() {
        let a = Rect { x: 0, y: 0, w: 1920, h: 1040 };
        let mut all: Vec<Rect> = vec![Rect { x: 534, y: 0, w: 380, h: 300 }];
        for _ in 0..6 {
            let r = free_place(a, &all, 380, 220, 16);
            assert!(all.iter().all(|t| r.x >= t.x + t.w || t.x >= r.x + r.w || r.y >= t.y + t.h || t.y >= r.y + r.h), "{r:?} in {all:?}");
            assert_eq!(clamp(r, a), r);
            all.push(r);
        }
        let full = free_place(a, &[a], 380, 220, 16);
        assert_eq!(clamp(full, a), full);
    }

    #[test]
    fn a_moved_zone_sticks_to_the_screen_and_to_its_neighbours() {
        let a = Rect { x: 0, y: 0, w: 1920, h: 1040 };
        let o = [Rect { x: 500, y: 300, w: 244, h: 200 }];
        let put = |x, y| {
            let r = stick(Rect { x, y, w: 100, h: 150 }, 150, a, &o, 12);
            (r.x, r.y, r.w, r.h)
        };
        assert_eq!(put(9, -8), (0, 0, 100, 150));
        assert_eq!(put(1812, 899), (1820, 890, 100, 150));
        assert_eq!(put(752, 306), (744, 300, 100, 150), "at its right, tops in line");
        assert_eq!(put(394, 340), (400, 350, 100, 150), "at its left, bottoms in line");
        assert_eq!(put(508, 507), (500, 500, 100, 150), "under it");
        assert_eq!(put(757, 400), (757, 400, 100, 150), "out of reach");
        assert_eq!(put(752, 700), (752, 700, 100, 150), "beside nothing there");
        // rolled up, it goes above a neighbour by its title alone
        assert_eq!(stick(Rect { x: 500, y: 262, w: 100, h: 150 }, 32, a, &o, 12).y, 268);
    }

    #[test]
    fn a_resized_zone_sticks_with_the_moved_edge_only() {
        let a = Rect { x: 0, y: 0, w: 1920, h: 1040 };
        let o = [Rect { x: 500, y: 300, w: 244, h: 200 }];
        let (top, bottom) = (Edges { top: true, ..Default::default() }, Edges { bottom: true, ..Default::default() });
        let r = Rect { x: 744, y: 200, w: 100, h: 292 };
        assert_eq!(stick_edge(r, bottom, a, &o, 12, 110), Rect { h: 300, ..r });
        assert_eq!(stick_edge(Rect { y: 5, ..r }, top, a, &o, 12, 110), Rect { y: 0, h: 297, ..r });
        assert_eq!(stick_edge(r, Edges { right: true, ..Default::default() }, a, &o, 12, 110), r);
        let small = Rect { y: 190, h: 112, ..r };
        assert_eq!(stick_edge(small, bottom, a, &o, 12, 111), small, "never below the least height");
    }

    #[test]
    fn a_zone_off_the_screen_comes_back() {
        let a = Rect { x: 0, y: 0, w: 1920, h: 1080 };
        assert_eq!(clamp(Rect { x: 3000, y: -50, w: 300, h: 200 }, a), Rect { x: 1620, y: 0, w: 300, h: 200 });
        assert_eq!(clamp(Rect { x: 0, y: 0, w: 5000, h: 200 }, a).w, 1920);
    }
}

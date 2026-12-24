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

pub const MIN_H: i32 = 110;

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
    Empty,
}

/// How a zone of `w` x `h` lays out `count` items at `scale` (1.0 = 96 dpi).
#[derive(Clone, Copy, Debug)]
pub struct Layout {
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
        self.with_text(14, 18)
    }
    pub fn icon(&self) -> i32 {
        self.px(self.icon)
    }
    fn pad(&self) -> i32 {
        self.px(8)
    }
    /// Around the picture there is as much room as on the desktop of rustyfiles (76 x 82 for a picture of 32).
    pub fn cell_h(&self) -> i32 {
        self.with_text(self.icon + 15, 35)
    }
    pub fn cols(&self) -> i32 {
        ((self.w - 2 * self.pad()) / self.cell_w()).max(1)
    }
    fn cell_w(&self) -> i32 {
        self.with_text(self.icon, 44)
    }
    /// The width that `cols` columns fill, with nothing left over.
    pub fn width(&self, cols: i32) -> i32 {
        2 * self.pad() + cols.max(1) * self.cell_w()
    }
    /// The width nearest to `w` that columns fill.
    pub fn snap(&self, w: i32) -> i32 {
        self.width((w - 2 * self.pad() + self.cell_w() / 2) / self.cell_w())
    }
    /// Where something let go at (`x`, `y`) goes: before which item (`count`: after the last), and the line that shows it.
    pub fn slot(&self, x: i32, y: i32) -> (usize, Rect) {
        let (cols, cw, ch, n) = (self.cols(), self.cell_w(), self.cell_h(), self.count as i32);
        let down = y - self.title_h() + self.scroll;
        let top = |row: i32| self.title_h() + row * ch - self.scroll;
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
        (rows * self.cell_h() + self.pad() - (self.h - self.title_h())).max(0)
    }
    pub fn cell(&self, i: usize) -> Rect {
        let (col, row) = (i as i32 % self.cols(), i as i32 / self.cols());
        Rect {
            x: self.pad() + col * self.cell_w(),
            y: self.title_h() + row * self.cell_h() - self.scroll,
            w: self.cell_w(),
            h: self.cell_h(),
        }
    }
    pub fn hit(&self, x: i32, y: i32) -> Hit {
        let e = self.px(6);
        let edges = Edges { left: x < e, top: y < e, right: x >= self.w - e, bottom: y >= self.h - e };
        if edges.any() {
            return Hit::Edge(edges);
        }
        if y < self.title_h() {
            return Hit::Title;
        }
        (0..self.count).find(|&i| self.cell(i).contains(x, y)).map_or(Hit::Empty, Hit::Item)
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
        Layout { w: 360, h: 240, scale: 1.0, icon: 32, text: 100, count, scroll: 0 }
    }

    #[test]
    fn every_cell_is_hit_at_its_middle_and_stays_in_the_window() {
        for (scale, icon) in [(1.0, 32), (1.25, 48), (1.5, 32), (2.0, 48), (1.0, 96)] {
            let l = Layout { w: 700, h: 900, scale, icon, text: 100, count: 9, scroll: 0 };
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

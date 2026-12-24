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
    /// Resolve Auto from the expanded bounds, so the moving title cannot switch
    /// direction during an animation. Full-height and floating groups follow the title.
    pub fn collapses_down(self, area: Rect, screen: Rect, options: &crate::options::Options) -> bool {
        if let Some(down) = options.collapse_down {
            return down;
        }
        let top = [area, screen].iter().any(|r| self.y.abs_diff(r.y) <= 1);
        let bottom = [area, screen].iter().any(|r| (self.y + self.h).abs_diff(r.y + r.h) <= 1);
        if top == bottom {
            options.bottom
        } else {
            bottom
        }
    }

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
    Divider(i32, usize),
    Scroll,
    Empty,
}

/// How a zone of `w` x `h` lays out `count` items at `scale` (1.0 = 96 dpi).
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub columns: [i32; 3],
    /// Widest display name at the current font and DPI, in device pixels.
    pub name_width: i32,
    /// Native Windows icon-title line height, in device pixels.
    pub desktop_line: Option<i32>,
    pub manual: Option<[i32; 3]>,
    pub column_height: i32,
    pub bottom: bool,
    pub locked: bool,
    pub view: View,
    pub gap: Option<i32>,
    pub vertical_padding: Option<i32>,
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
    pub fn label_left(&self) -> i32 {
        self.icon() + self.px(if self.view == View::List { 7 } else { 11 })
    }
    pub fn label_right(&self) -> i32 {
        self.px(if self.view == View::List { 4 } else { 9 })
    }
    fn preferred_widths(&self) -> [i32; 3] {
        let name = self.label_left() + self.name_width + self.label_right();
        let min_name = self.icon() + self.px(28);
        if self.view == View::List {
            return [self.manual.map_or(name, |m| self.px(m[0].clamp(32, 4096))).max(min_name), 0, 0];
        }
        if let Some(m) = self.manual {
            let [a, b, c] = m.map(|n| self.px(n.clamp(30, 4096)));
            return [a.max(min_name), b, c];
        }
        let [_, size, date] = self.columns.map(|x| self.with_text(0, x.clamp(30, 2000)));
        [name.max(min_name), size, date]
    }
    pub fn details(&self, col: i32) -> [Rect; 3] {
        let space = self.cell_w().max(3);
        let [name, size, date] = self.preferred_widths();
        // A long filename may prevent a second set of fields, but must
        // not squeeze Size and Modified out of the only remaining set.
        let name = if self.manual.is_none() { name.min(self.px(self.columns[0].clamp(80, 320))) } else { name };
        let total = name + size + date;
        let sizes = if total > space {
            let a = ((space as i64 * name as i64 / total as i64) as i32).clamp(1, space - 2);
            let b = ((space as i64 * size as i64 / total as i64) as i32).clamp(1, space - a - 1);
            [a, b, space - a - b]
        } else {
            [space - size - date, size, date]
        };
        let mut x = self.pad() + col * self.cell_w();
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
    /// Match the desktop selection without changing the saved grid or its hit targets.
    pub fn icon_highlight(&self, cell: Rect, spacing: i32) -> Rect {
        let edge = self.px(1);
        let available = (self.w - 2 * edge).max(1);
        // A compact grid can use the empty space between pictures, up to the next icon.
        let width = spacing.max(self.icon()).min(2 * cell.w - self.icon()).clamp(1, available);
        // Allow for rounding when the font and icon scale separately at high DPI.
        let height = (self.icon() + self.px(42)).min(cell.h + self.gap_px().min(self.px(1)));
        let x = (cell.x + (cell.w - width).div_euclid(2)).clamp(edge, edge + available - width);
        Rect { x, y: cell.y + (cell.h - height) / 2, w: width, h: height }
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
    /// Extra space outside the first and last rows. Credit the room already
    /// inside each cell, including the descent below the last label baseline.
    /// This must not depend on the column count (flow uses these insets).
    fn vertical_insets(&self) -> (i32, i32) {
        let Some(padding) = self.vertical_padding else { return (0, 0) };
        if self.count == 0 {
            return (0, 0);
        }
        let target = self.px(padding);
        let gap = self.gap_px();
        let (above, below) = if self.view == View::Icons {
            let descent = self.desktop_line.map_or_else(|| self.with_text(0, 3), |line| line / 5);
            let label = self.desktop_line.map_or_else(|| self.px(2) + self.with_text(0, 33), |line| self.px(1) + 2 * line);
            (gap, (self.cell_h() - self.icon() - gap - label + descent).max(0))
        } else {
            let margin = (self.cell_h() - self.icon()) / 2;
            (margin, margin)
        };
        ((target - above).max(0), (target - below).max(0))
    }
    /// Separate the first icon row from the frame. Use existing slack before
    /// adding scroll range, so a single short row can still fit exactly.
    fn row_inset(&self) -> i32 {
        if self.vertical_padding.is_some() {
            return self.vertical_insets().0;
        }
        if self.view != View::Icons || self.count == 0 {
            return 0;
        }
        let desired = (self.px(8) - self.gap_px()).max(0);
        let spare = self.end() - self.top() - self.rows_height();
        if spare >= 0 {
            desired.min(spare)
        } else {
            desired
        }
    }
    fn rows_height(&self) -> i32 {
        self.rows() * self.cell_h()
    }
    fn rows(&self) -> i32 {
        let cols = self.cols();
        (self.count as i32 + cols - 1) / cols
    }
    fn first_row(&self) -> i32 {
        self.top() + self.row_inset() - self.scroll
    }
    /// Around the picture there is as much room as on the desktop of rustyfiles (76 x 82 for a picture of 32).
    pub fn cell_h(&self) -> i32 {
        if let Some(line) = self.desktop_line {
            if self.view != View::Icons {
                return self.icon().max(line) + 2 * self.gap_px();
            }
            return self.icon() + self.gap_px() + self.px(1) + 2 * line + (self.gap_px() - self.px(3)).max(0);
        }
        if self.view != View::Icons {
            return self.icon().max(self.with_text(0, 18)) + self.gap_px() * 2;
        }
        if self.gap.is_some() {
            return self.icon() + self.with_text(0, 33) + 2 * self.gap_px();
        }
        self.with_text(self.icon + 15, 35)
    }
    /// List and Details flow down each column. Check the full width first:
    /// fitting an extra column may eliminate the need for a scrollbar.
    fn flow(&self) -> (i32, i32) {
        // Leave the outer resize grip accessible beside the last divider.
        let mut width = (self.w - self.pad() - self.pad().max(self.px(7))).max(1);
        let needed: i32 = self.preferred_widths().iter().sum();
        let count = self.count as i32;
        let fit = |w: i32| (w / needed.max(1)).clamp(1, count.max(1));
        let mut cols = fit(width);
        let rows = (count + cols - 1) / cols;
        let (top, bottom) = self.vertical_insets();
        if rows * self.cell_h() + top + bottom > self.end() - self.top() {
            width = (self.w - self.pad() - self.pad().max(self.px(20))).max(1);
            cols = fit(width);
        }
        let cell = if self.manual.is_some() { needed.min(width) } else { width / cols };
        (cols, cell)
    }
    pub fn cols(&self) -> i32 {
        if self.view != View::Icons {
            return self.flow().0;
        }
        ((self.w - 2 * self.pad()) / self.cell_w()).max(1)
    }
    fn cell_w(&self) -> i32 {
        let available = (self.w - 2 * self.pad()).max(1);
        if self.view != View::Icons {
            return self.flow().1;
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
        let row = (y - self.first_row()).max(0) / self.cell_h();
        if self.view != View::Icons {
            let rows = self.rows();
            return if row >= rows { self.count } else { (col * rows + row) as usize };
        }
        (row * self.cols() + col) as usize
    }
    pub fn slot(&self, x: i32, y: i32) -> (usize, Rect) {
        let (cols, cw, ch, n) = (self.cols(), self.cell_w(), self.cell_h(), self.count as i32);
        let down = y - self.first_row();
        let top = |row: i32| self.first_row() + row * ch;
        let thick = self.px(3).max(2);
        if cols == 1 || self.view != View::Icons {
            let col = ((x - self.pad()) / cw).clamp(0, cols - 1);
            let first = (col * self.rows()).min(n);
            let row = (down + ch / 2).div_euclid(ch).clamp(0, self.rows().min(n - first));
            return (
                (first + row) as usize,
                Rect { x: self.pad() + col * cw, y: top(row) - if row == 0 { 0 } else { thick / 2 }, w: cw, h: thick },
            );
        }
        let row = down.div_euclid(ch).clamp(0, (n - 1).max(0) / cols);
        let col = (x - self.pad() + cw / 2).div_euclid(cw).clamp(0, cols.min(n - row * cols));
        ((row * cols + col) as usize, Rect { x: self.pad() + col * cw - thick / 2, y: top(row) + self.px(4), w: thick, h: ch - self.px(8) })
    }
    pub fn max_scroll(&self) -> i32 {
        if self.vertical_padding.is_some() {
            let (top, bottom) = self.vertical_insets();
            return (self.rows_height() + top + bottom - (self.end() - self.top())).max(0);
        }
        let extra = self.rows_height() + self.row_inset() - (self.end() - self.top());
        if extra <= 0 {
            0
        } else {
            (extra + self.pad()).max(0)
        }
    }
    pub fn cell(&self, i: usize) -> Rect {
        let (col, row) = if self.view == View::Icons {
            (i as i32 % self.cols(), i as i32 / self.cols())
        } else {
            let rows = self.rows().max(1);
            (i as i32 / rows, i as i32 % rows)
        };
        Rect { x: self.pad() + col * self.cell_w(), y: self.first_row() + row * self.cell_h(), w: self.cell_w(), h: self.cell_h() }
    }
    pub fn divider_x(&self, col: i32) -> i32 {
        self.pad() + (col + 1) * self.cell_w()
    }
    pub fn column_widths(&self) -> [i32; 3] {
        if self.view == View::List {
            [self.cell_w(), 0, 0]
        } else {
            self.details(0).map(|r| r.w)
        }
    }
    /// Resize from the button-down dimensions, independent of any reflow during the drag.
    pub fn drag_widths(&self, mut widths: [i32; 3], col: i32, field: usize, dx: i32) -> [i32; 3] {
        let min = [self.icon() + self.px(28), self.px(30), self.px(30)];
        if self.view == View::Details && field < 2 {
            let delta = dx.clamp((min[field] - widths[field]).min(0), (widths[field + 1] - min[field + 1]).max(0));
            widths[field] += delta;
            widths[field + 1] -= delta;
        } else {
            let limit = self.w - self.pad() - self.pad().max(self.px(7)) - widths[..field].iter().sum::<i32>();
            widths[field] = (widths[field] + dx / (col + 1)).clamp(min[field], limit.max(min[field]));
        }
        widths.map(|n| (n as f32 / self.scale).round() as i32)
    }
    pub fn hit(&self, x: i32, y: i32) -> Hit {
        let e = self.px(6);
        let edges = Edges { left: x < e, top: y < e, right: x >= self.w - e, bottom: y >= self.h - e };
        if !self.locked && edges.any() {
            return Hit::Edge(edges);
        }
        let near = |end: i32| (x - end).abs() <= self.px(4);
        if y >= self.body() && y < self.top() {
            for col in 0..self.cols() {
                let fields = self.details(col);
                if let Some(i) = fields.iter().position(|r| near(r.x + r.w)) {
                    return Hit::Divider(col, i);
                }
                if let Some(i) = fields.iter().position(|r| r.contains(x, y)) {
                    return Hit::Column(i);
                }
            }
            return Hit::Empty;
        }
        if y < self.top() || y >= self.end() {
            return Hit::Title;
        }
        if x >= self.w - self.px(16) && self.thumb().is_some() {
            return Hit::Scroll;
        }
        if self.view == View::List {
            if let Some(col) = (0..self.cols()).find(|&col| near(self.divider_x(col))) {
                return Hit::Divider(col, 0);
            }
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

/// A monitor's inset work-area sides belong to the taskbar (or another
/// reserved app bar). The other sides coincide with the screen edges.
pub struct SnapTargets<'a> {
    pub area: Rect,
    pub screen: Rect,
    pub others: &'a [Rect],
    pub reach: i32,
}

impl SnapTargets<'_> {
    fn sides(&self, options: &crate::options::Options) -> Edges {
        let (a, s) = (self.area, self.screen);
        let enabled = |work, edge| if work == edge { !options.no_snap_screen } else { !options.no_snap_taskbar };
        Edges {
            left: enabled(a.x, s.x),
            right: enabled(a.x + a.w, s.x + s.w),
            top: enabled(a.y, s.y),
            bottom: enabled(a.y + a.h, s.y + s.h),
        }
    }

    fn active(&self, options: &crate::options::Options) -> (Rect, Edges, &[Rect], i32) {
        (self.area, self.sides(options), if options.no_snap_groups { &[] } else { self.others }, self.reach)
    }

    /// Use the visible rectangle at rest, including the correct anchor for a collapsed title.
    pub fn stick(&self, r: Rect, options: &crate::options::Options) -> Rect {
        let (area, sides, others, reach) = self.active(options);
        let mut r = r;
        let beside = others.iter().filter(|o| meet(r.y, r.h, o.y, o.h, reach));
        let xs = beside
            .flat_map(|o| [o.x + o.w, o.x - r.w, o.x, o.x + o.w - r.w])
            .chain(sides.left.then_some(area.x))
            .chain(sides.right.then_some(area.x + area.w - r.w));
        r.x = pull(r.x, reach, xs);
        let near = others.iter().filter(|o| meet(r.x, r.w, o.x, o.w, reach));
        let ys = near
            .flat_map(|o| [o.y + o.h, o.y - r.h, o.y, o.y + o.h - r.h])
            .chain(sides.top.then_some(area.y))
            .chain(sides.bottom.then_some(area.y + area.h - r.h));
        r.y = pull(r.y, reach, ys);
        r
    }

    /// Snap only the edges being dragged, preserving the opposite edges and minimum size.
    pub fn stick_edge(&self, mut r: Rect, edges: Edges, min_w: i32, min_h: i32, options: &crate::options::Options) -> Rect {
        let (area, sides, others, reach) = self.active(options);
        let right = r.x + r.w;
        let beside = others.iter().filter(|o| meet(r.y, r.h, o.y, o.h, reach));
        let xs = beside.flat_map(|o| [o.x, o.x + o.w]).chain(sides.left.then_some(area.x)).chain(sides.right.then_some(area.x + area.w));
        if edges.left {
            r.x = pull(r.x, reach, xs.filter(|x| right - x >= min_w));
            r.w = right - r.x;
        } else if edges.right {
            r.w = pull(right, reach, xs.filter(|x| x - r.x >= min_w)) - r.x;
        }
        let near = others.iter().filter(|o| meet(r.x, r.w, o.x, o.w, reach));
        let ys = near.flat_map(|o| [o.y, o.y + o.h]).chain(sides.top.then_some(area.y)).chain(sides.bottom.then_some(area.y + area.h));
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
}

/// Work-area edges stay flush. Neighbours share a single outline only
/// along the part where their visible rectangles meet.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Contacts {
    pub work: Edges,
    pub shared: Vec<Join>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Join {
    Left(std::ops::Range<i32>),
    Top(std::ops::Range<i32>),
    Right(std::ops::Range<i32>),
    Bottom(std::ops::Range<i32>),
}

pub fn contacts(r: Rect, area: Rect, others: &[Rect]) -> Contacts {
    let (right, bottom) = (r.x + r.w, r.y + r.h);
    let work = Edges { left: r.x == area.x, top: r.y == area.y, right: right == area.x + area.w, bottom: bottom == area.y + area.h };
    let mut shared = Vec::new();
    for o in others {
        let y = (o.y - r.y).max(0)..(o.y + o.h - r.y).min(r.h);
        if !y.is_empty() {
            if r.x == o.x + o.w {
                shared.push(Join::Left(y));
            } else if right == o.x {
                shared.push(Join::Right(y));
            }
        }
        let x = (o.x - r.x).max(0)..(o.x + o.w - r.x).min(r.w);
        if !x.is_empty() {
            if r.y == o.y + o.h {
                shared.push(Join::Top(x));
            } else if bottom == o.y {
                shared.push(Join::Bottom(x));
            }
        }
    }
    Contacts { work, shared }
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
            name_width: 150,
            desktop_line: None,
            vertical_padding: None,
            manual: None,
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
    fn shared_padding_matches_applications_and_preserves_columns() {
        for bottom in [false, true] {
            for scale in [1., 2.] {
                let n = scale as i32;
                let l = Layout {
                    w: 672 * n,
                    h: 223 * n,
                    icon: 48,
                    desktop_line: Some(20 * n),
                    custom_width: Some(60),
                    gap: Some(3),
                    header: Some(30),
                    vertical_padding: Some(8),
                    locked: true,
                    bottom,
                    scale,
                    ..layout(20)
                };
                assert_eq!(l.cols(), 10);
                assert_eq!(l.max_scroll(), 0);
                assert_eq!(l.cell(0).y + l.gap_px() - l.top(), 8 * n);
                assert_eq!(l.end() - (l.cell(19).y + l.cell_h() - 4 * n), 8 * n);
                assert_eq!(l.hit(30 * n, l.top() + n), Hit::Empty);
                assert_eq!(l.hit(30 * n, l.top() + 10 * n), Hit::Item(0));
                let old = Layout { vertical_padding: None, h: 214 * n, ..l };
                assert_eq!(old.max_scroll(), 0);
                assert_eq!(old.cell(0).y, old.top());
            }
        }
    }

    #[test]
    fn list_and_details_pad_both_ends_of_a_scrollable_column() {
        for view in [View::List, View::Details] {
            let mut l = Layout {
                w: 180,
                h: 210,
                icon: 48,
                desktop_line: Some(20),
                view,
                locked: true,
                gap: Some(3),
                vertical_padding: Some(8),
                ..layout(12)
            };
            assert_eq!(l.cols(), 1);
            assert_eq!(l.cell(0).y + 3 - l.top(), 8);
            l.scroll = l.max_scroll();
            assert!(l.scroll > 0);
            let last = l.cell(11);
            assert_eq!(l.end() - (last.y + 3 + l.icon()), 8);
            assert_eq!(l.hit(last.x + 10, last.y + 20), Hit::Item(11));
            assert_eq!(Layout { count: 0, ..l }.max_scroll(), 0);
        }
    }

    #[test]
    fn desktop_labels_keep_two_lines_in_compact_groups() {
        for (w, h, count, bottom) in [(802, 218, 24, false), (672, 214, 20, true), (314, 123, 4, false), (226, 239, 4, false)] {
            let l = Layout {
                w,
                h,
                bottom,
                icon: 48,
                custom_width: Some(60),
                gap: Some(3),
                header: Some(30),
                desktop_line: Some(20),
                ..layout(count)
            };
            assert_eq!(l.max_scroll(), 0);
            assert_eq!(l.cell(1).x - l.cell(0).x, 66);
            assert!(l.cell(count - 1).y + 48 + 3 + 1 + 40 <= l.end());
        }
    }

    #[test]
    fn desktop_selection_fits_the_compact_grid_without_moving_icons() {
        let l = Layout { icon: 48, text: 108, custom_width: Some(60), gap: Some(3), ..layout(5) };
        for index in 0..5 {
            let cell = l.cell(index);
            let highlight = l.icon_highlight(cell, 75);
            assert_eq!((highlight.w, highlight.h), (75, 90));
            assert!(highlight.x >= 1 && highlight.x + highlight.w < l.w);
            assert_eq!(l.hit(cell.x + 33, cell.y + 24), Hit::Item(index));
        }
        let large = Layout { scale: 2.0, w: 720, h: 480, ..l };
        let r = large.icon_highlight(large.cell(1), 150);
        assert_eq!((r.w, r.h), (150, 180));
    }

    #[test]
    fn automatic_collapse_uses_the_current_screen_or_taskbar_edge_unless_overridden() {
        let screen = Rect { x: -1920, y: -1080, w: 1920, h: 1080 };
        let area = Rect { y: -1040, h: 992, ..screen };
        let group = |y| Rect { x: -540, y, w: 300, h: 200 };
        for bottom in [false, true] {
            let mut o = crate::options::Options { bottom, ..Default::default() };
            for (y, auto) in [(-1080, false), (-1040, false), (-800, bottom), (-249, true), (-248, true), (-200, true)] {
                o.collapse_down = None;
                assert_eq!(group(y).collapses_down(area, screen, &o), auto);
                for down in [true, false] {
                    o.collapse_down = Some(down);
                    assert_eq!(group(y).collapses_down(area, screen, &o), down);
                }
            }
            o.collapse_down = None;
            assert_eq!(area.collapses_down(area, screen, &o), bottom);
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
    fn lists_flow_down_then_across_and_preserve_clicks_and_insertion_points() {
        for (view, w) in [(View::List, 486), (View::Details, 960)] {
            let l = Layout { view, bottom: true, locked: true, w, h: 558, icon: 48, gap: Some(3), name_width: 179, ..layout(17) };
            assert_eq!(l.cols(), 2);
            assert_eq!(l.max_scroll(), 0);
            assert_eq!(l.cell(9).y, l.top());
            assert_eq!(l.cell(8).x, l.cell(0).x);
            assert!(l.cell(9).x > l.cell(0).x);
            assert_eq!(Layout { w: w / 2, ..l }.cols(), 1);
            assert_eq!(Layout { name_width: 200, ..l }.cols(), 1);
            for i in 0..17 {
                let c = l.cell(i);
                assert_eq!(l.hit(c.x + 12, c.y + 12), Hit::Item(i));
                assert_eq!(l.slot(c.x + 12, c.y + 12).0, i);
                assert_eq!(l.slot(c.x + 12, c.y + c.h - 5).0, i + 1);
            }
            assert_eq!(l.hit(l.cell(17).x + 15, l.cell(17).y + 15), Hit::Empty);
            if view == View::Details {
                for (i, field) in l.details(1).iter().enumerate() {
                    assert_eq!(l.hit(field.x + field.w / 2, 10), Hit::Column(i));
                    assert_eq!(l.hit(field.x + field.w, 10), Hit::Divider(1, i));
                }
            } else {
                assert_eq!(l.hit(l.divider_x(0), 100), Hit::Divider(0, 0));
            }
        }
    }

    #[test]
    fn manual_widths_scale_and_stay_independent_of_longer_names() {
        let l = Layout { view: View::List, w: 550, h: 600, manual: Some([120, 0, 0]), name_width: 900, ..layout(18) };
        assert_eq!(l.cols(), 4);
        assert_eq!(l.drag_widths(l.column_widths(), 1, 0, 40), [140, 0, 0]);
        assert_eq!(Layout { scale: 1.5, ..l }.cell_w(), 180);
        let d = Layout { view: View::Details, manual: Some([200, 75, 150]), ..l };
        let w = d.column_widths();
        assert_eq!(w, [200, 75, 150]);
        assert_eq!(d.drag_widths(w, 0, 0, 10), [210, 65, 150]);
        assert_eq!(d.drag_widths(w, 0, 1, -100), [200, 30, 195]);
        assert_eq!(d.drag_widths(w, 0, 2, -30), [200, 75, 120]);
        let long = Layout { w: 470, name_width: 1458, manual: None, ..d };
        assert_eq!(long.cols(), 1);
        assert_eq!(&long.column_widths()[1..], &[75, 150]);
        let tiny = Layout { w: 100, ..d };
        assert!(tiny.details(0)[2].x + tiny.details(0)[2].w <= 100);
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
    fn top_padding_keeps_short_groups_scroll_free_and_hit_tests_aligned() {
        for (w, h, count, bottom) in [(672, 214, 20, true), (314, 123, 4, false)] {
            let l =
                Layout { w, h, bottom, locked: true, custom_width: Some(60), gap: Some(3), header: Some(30), icon: 48, ..layout(count) };
            assert_eq!(l.cell(0).y + l.gap_px(), l.top() + 8);
            assert_eq!(l.max_scroll(), 0);
            for i in 0..count {
                let cell = l.cell(i);
                assert!(cell.y + cell.h <= l.end());
                assert_eq!(l.hit(cell.x + 10, cell.y), Hit::Item(i));
                assert_eq!(l.slot(cell.x, cell.y).0, i);
            }
        }
    }

    #[test]
    fn taskbar_and_screen_targets_are_independent_on_secondary_monitors() {
        let screen = Rect { x: -1920, y: 0, w: 1920, h: 1080 };
        let area = Rect { h: 1032, ..screen };
        let t = SnapTargets { area, screen, others: &[], reach: 12 };
        let mut opt = crate::options::Options::default();
        let r = Rect { x: -1914, y: 904, w: 314, h: 123 };
        let edges = Edges { left: true, bottom: true, ..Default::default() };
        assert_eq!(t.stick(r, &opt), Rect { x: -1920, y: 909, ..r });
        assert_eq!(t.stick_edge(r, edges, 88, 72, &opt), Rect { x: -1920, w: 320, h: 128, ..r });
        opt.no_snap_taskbar = true;
        assert_eq!(t.stick(r, &opt), Rect { x: -1920, ..r });
        opt.no_snap_screen = true;
        assert_eq!(t.stick_edge(r, edges, 88, 72, &opt), r);
        opt.no_snap_taskbar = false;
        assert_eq!(t.stick(r, &opt), Rect { y: 909, ..r });
        for (area, side) in [
            (Rect { x: -1872, w: 1872, ..screen }, Edges { left: true, ..Default::default() }),
            (Rect { w: 1872, ..screen }, Edges { right: true, ..Default::default() }),
            (Rect { y: 48, h: 1032, ..screen }, Edges { top: true, ..Default::default() }),
            (area, Edges { bottom: true, ..Default::default() }),
        ] {
            assert_eq!(SnapTargets { area, ..t }.sides(&opt), side);
        }
    }

    #[test]
    fn neighbouring_groups_meet_on_all_sides_when_moving_and_resizing() {
        let area = Rect { x: 0, y: 0, w: 1920, h: 1032 };
        let center = Rect { x: 500, y: 300, w: 200, h: 200 };
        let t = SnapTargets { area, screen: area, others: &[center], reach: 12 };
        let off = crate::options::Options { no_snap_groups: true, ..Default::default() };
        for (x, y, side) in [
            (395, 350, Edges { right: true, ..Default::default() }),
            (705, 350, Edges { left: true, ..Default::default() }),
            (550, 195, Edges { bottom: true, ..Default::default() }),
            (550, 505, Edges { top: true, ..Default::default() }),
        ] {
            let r = Rect { x, y, w: 100, h: 100 };
            assert_eq!(t.stick(r, &off), r);
            assert_eq!(t.stick_edge(r, side, 88, 72, &off), r);
            let moved = t.stick(r, &Default::default());
            let sized = t.stick_edge(r, side, 88, 72, &Default::default());
            for result in [moved, sized] {
                let expected = if side.left {
                    Join::Left(0..result.h)
                } else if side.right {
                    Join::Right(0..result.h)
                } else if side.top {
                    Join::Top(0..result.w)
                } else {
                    Join::Bottom(0..result.w)
                };
                assert_eq!(contacts(result, area, t.others).shared, [expected]);
            }
        }
        let corner_only = Rect { x: 300, y: 100, ..center };
        assert!(contacts(corner_only, area, t.others).shared.is_empty());
        let narrow = Rect { x: 417, y: 350, w: 89, h: 100 };
        assert_eq!(t.stick_edge(narrow, Edges { right: true, ..Default::default() }, 88, 72, &Default::default()), narrow);
    }

    #[test]
    fn a_moved_zone_sticks_to_the_screen_and_to_its_neighbours() {
        let a = Rect { x: 0, y: 0, w: 1920, h: 1040 };
        let o = [Rect { x: 500, y: 300, w: 244, h: 200 }];
        let targets = SnapTargets { area: a, screen: a, others: &o, reach: 12 };
        let opt = Default::default();
        let put = |x, y| {
            let r = targets.stick(Rect { x, y, w: 100, h: 150 }, &opt);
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
        assert_eq!(targets.stick(Rect { x: 500, y: 262, w: 100, h: 32 }, &opt).y, 268);
    }

    #[test]
    fn a_resized_zone_sticks_with_the_moved_edge_only() {
        let a = Rect { x: 0, y: 0, w: 1920, h: 1040 };
        let o = [Rect { x: 500, y: 300, w: 244, h: 200 }];
        let targets = SnapTargets { area: a, screen: a, others: &o, reach: 12 };
        let opt = Default::default();
        let (top, bottom) = (Edges { top: true, ..Default::default() }, Edges { bottom: true, ..Default::default() });
        let r = Rect { x: 744, y: 200, w: 100, h: 292 };
        assert_eq!(targets.stick_edge(r, bottom, 88, 110, &opt), Rect { h: 300, ..r });
        assert_eq!(targets.stick_edge(Rect { y: 5, ..r }, top, 88, 110, &opt), Rect { y: 0, h: 297, ..r });
        assert_eq!(targets.stick_edge(r, Edges { right: true, ..Default::default() }, 88, 110, &opt), r);
        let small = Rect { y: 190, h: 112, ..r };
        assert_eq!(targets.stick_edge(small, bottom, 88, 111, &opt), small, "never below the least height");
    }

    #[test]
    fn a_zone_off_the_screen_comes_back() {
        let a = Rect { x: 0, y: 0, w: 1920, h: 1080 };
        assert_eq!(clamp(Rect { x: 3000, y: -50, w: 300, h: 200 }, a), Rect { x: 1620, y: 0, w: 300, h: 200 });
        assert_eq!(clamp(Rect { x: 0, y: 0, w: 5000, h: 200 }, a).w, 1920);
    }
}

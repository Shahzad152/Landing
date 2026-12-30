//! Which edge of the screen the dock stands on. All its sums are made as if that was the bottom one: `x` runs along the
//! edge, `y` down towards it. Only what is drawn or pressed is turned, here.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Edge {
    Bottom,
    Top,
    Left,
    Right,
}
pub const EDGES: [(&str, Edge); 4] = [("bottom", Edge::Bottom), ("top", Edge::Top), ("left", Edge::Left), ("right", Edge::Right)];
impl Edge {
    pub fn named(s: Option<&str>) -> Edge {
        EDGES.iter().find(|e| Some(e.0) == s).map_or(Edge::Bottom, |e| e.1)
    }
    /// It stands upright, and everything on it is as narrow as the dock.
    pub fn side(self) -> bool {
        matches!(self, Edge::Left | Edge::Right)
    }
    /// A size as it is here, or back.
    pub fn turn(self, (w, h): (f32, f32)) -> (f32, f32) {
        if self.side() { (h, w) } else { (w, h) }
    }
    /// Where a place of the sums is on the screen, which is `w`×`h`.
    pub fn real(self, r: Rect, (w, h): (f32, f32)) -> Rect {
        match self {
            Edge::Bottom => r,
            Edge::Top => rect(r.x, h - r.bottom(), r.w, r.h),
            Edge::Left => rect(w - r.bottom(), r.x, r.h, r.w),
            Edge::Right => rect(r.y, r.x, r.h, r.w),
        }
    }
    /// And the other way round.
    pub fn sums(self, r: Rect, (w, h): (f32, f32)) -> Rect {
        match self {
            Edge::Bottom => r,
            Edge::Top => rect(r.x, h - r.bottom(), r.w, r.h),
            Edge::Left => rect(r.y, w - r.right(), r.h, r.w),
            Edge::Right => rect(r.y, r.x, r.h, r.w),
        }
    }
    /// What of a screen is between these two places, in pixels: left, top, right, bottom.
    pub fn band(self, from: f32, to: f32, room: (f32, f32), k: f32) -> [i32; 4] {
        let r = self.real(rect(0.0, from, self.turn(room).0, to - from), room).scale(k);
        [r.x, r.y, r.right(), r.bottom()].map(|v| (v + 0.01) as i32)
    }
    /// The way to the edge: what is moved, and in which direction.
    pub fn out(self) -> (&'static HSTRING, f32) {
        match self {
            Edge::Bottom => (h!("Offset.Y"), 1.0),
            Edge::Top => (h!("Offset.Y"), -1.0),
            Edge::Left => (h!("Offset.X"), -1.0),
            Edge::Right => (h!("Offset.X"), 1.0),
        }
    }
}

impl Dock {
    /// The screen in units, as it is and as the sums see it.
    pub fn room(&self) -> (f32, f32) {
        ((self.screen.right - self.screen.left) as f32 / self.scale, (self.screen.bottom - self.screen.top) as f32 / self.scale)
    }
    pub fn span(&self) -> (f32, f32) {
        self.set.edge.turn(self.room())
    }
    pub fn real(&self, r: Rect) -> Rect {
        self.set.edge.real(r, self.room())
    }
    pub fn sums(&self, r: Rect) -> Rect {
        self.set.edge.sums(r, self.room())
    }
    /// A place on the screen in units from its corner, and in the sums.
    pub fn spot(&self, p: POINT) -> (f32, f32) {
        ((p.x - self.screen.left) as f32 / self.scale, (p.y - self.screen.top) as f32 / self.scale)
    }
    pub fn units(&self, p: POINT) -> (f32, f32) {
        let (x, y) = self.spot(p);
        let r = self.sums(rect(x, y, 0.0, 0.0));
        (r.x, r.y)
    }
    /// The pixel of the screen at this place of the sums.
    pub fn pixel(&self, (x, y): (f32, f32)) -> POINT {
        let r = self.real(rect(x, y, 0.0, 0.0));
        POINT { x: self.screen.left + (r.x * self.scale) as i32, y: self.screen.top + (r.y * self.scale) as i32 }
    }
    /// The corner of the window that shows the dock.
    pub fn corner(&self) -> (f32, f32) {
        let (w, h) = self.span();
        let r = self.real(rect(0.0, self.top, w, h - self.top));
        (r.x, r.y)
    }
    /// The middle of the dock, along its edge.
    pub fn middle(&self) -> f32 {
        let b = self.boxes();
        (b[0].x + b[b.len() - 1].right()) / 2.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn there_and_back() {
        let (screen, r) = ((1920.0, 1080.0), rect(300.0, 1004.0, 500.0, 68.0));
        for (e, w, h) in [(Edge::Bottom, 1920.0, 1080.0), (Edge::Top, 1920.0, 1080.0), (Edge::Left, 1080.0, 1920.0), (Edge::Right, 1080.0, 1920.0)] {
            assert_eq!(e.turn(screen), (w, h));
            assert_eq!(e.sums(e.real(r, screen), screen), r);
        }
        // eight from its edge, wherever that is
        let r = |e: Edge| e.real(rect(300.0, e.turn(screen).1 - 76.0, 500.0, 68.0), screen);
        assert_eq!([r(Edge::Bottom), r(Edge::Top)], [rect(300.0, 1004.0, 500.0, 68.0), rect(300.0, 8.0, 500.0, 68.0)]);
        assert_eq!([r(Edge::Left), r(Edge::Right)], [rect(8.0, 300.0, 68.0, 500.0), rect(1844.0, 300.0, 68.0, 500.0)]);
    }
}

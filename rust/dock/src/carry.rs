//! Moving what stands on the dock: a widget or an app that is held follows the pointer, the others make room at once,
//! and where it is let go it stays.
use super::*;

pub enum Held {
    Tile(usize),
    /// An app, by its target. (Start has no place among them: it moves the whole row.)
    App(String),
}
pub struct Carry {
    held: Held,
    from: POINT,
    /// Where on it it was taken, and where the pointer is, in units.
    grab: f32,
    hand: f32,
    moved: bool,
    /// It stands somewhere else already.
    changed: bool,
    /// The icon that is pressed, also Start.
    icon: Option<String>,
}
impl Carry {
    /// One that comes from elsewhere, already on its way.
    pub fn fresh(i: usize, from: POINT, grab: f32, hand: f32) -> Carry {
        Carry { held: Held::Tile(i), from, grab, hand, moved: true, changed: true, icon: None }
    }
    /// What answers to being pressed, before it is moved: a widget, an icon.
    pub fn tile(&self) -> Option<usize> {
        match self.held { Held::Tile(i) => Some(i), _ => None }
    }
    pub fn icon(&self) -> Option<&String> {
        self.icon.as_ref().filter(|_| !self.moved)
    }
}

/// How far past the end of the dock a widget gets its own pill.
const PAST: f32 = 44.0;
/// Before which of the others something belongs whose left edge is at `left`: where it would stand nearest to that.
fn place_for(left: f32, start: f32, others: &[f32]) -> usize {
    let (mut x, mut best) = (start, (0, (start - left).abs()));
    for (i, w) in others.iter().enumerate() {
        x += w;
        if (x - left).abs() < best.1 {
            best = (i + 1, (x - left).abs());
        }
    }
    best.0
}
/// Past the ends it follows only a little.
fn soft(x: f32, from: f32, to: f32) -> f32 {
    let on = x.clamp(from, to.max(from));
    on + (x - on) * 0.2
}

impl Dock {
    /// What is held once the button goes down here.
    pub fn take_up(&self, p: POINT) -> Option<Carry> {
        let at = self.units(p);
        let i = self.tile_at(at)?;
        // (by a line between them, or while the widgets are changed, all apps of a kind are taken)
        let (rows, lines) = (self.rows(), self.flow().1);
        let line = (0..2).find(|n| lines[*n].is_some_and(|x| (rows[*n] + x - at.0).abs() <= 7.0 + self.z.gap / 2.0));
        let whole = |i: usize| Carry { held: Held::Tile(i), from: p, grab: at.0 - self.tiles[i].x, hand: at.0, moved: false, changed: false, icon: None };
        if let Some(i) = line.filter(|_| self.tiles[i].w.what.icons()).and_then(|n| self.group(n)) {
            return Some(whole(i));
        }
        if self.edits() {
            return Some(whole(i));
        }
        let app = if self.tiles[i].w.what.icons() { self.app_at(at.0) } else { None };
        let icon = app.map(|a| a.id.clone());
        let (held, grab) = match app.filter(|a| !a.start) {
            Some(a) => (Held::App(a.id.clone()), (at.0 - a.x) / a.s),
            None => (Held::Tile(i), at.0 - self.tiles[i].x),
        };
        Some(Carry { held, from: p, grab, hand: at.0, moved: false, changed: false, icon })
    }
    /// The widget that is being moved; or the app.
    pub fn held_tile(&self) -> Option<usize> {
        match self.carry.as_ref().filter(|c| c.moved)?.held { Held::Tile(i) => Some(i), _ => None }
    }
    pub fn held_app(&self) -> Option<usize> {
        match &self.carry.as_ref().filter(|c| c.moved)?.held { Held::App(t) => self.apps.iter().position(|a| a.id == *t), _ => None }
    }
    /// What is held follows the pointer once it is more than a click.
    pub fn carried(&mut self, p: POINT) -> bool {
        let at = self.units(p).0;
        let Some(c) = &mut self.carry else { return false };
        let first = !c.moved;
        if first && unsafe { (p.x - c.from.x).abs() <= GetSystemMetrics(SM_CXDRAG) && (p.y - c.from.y).abs() <= GetSystemMetrics(SM_CYDRAG) } {
            return false;
        }
        (c.moved, c.hand) = (true, at);
        if first {
            log("take up", self.lift());
        }
        if let Some(i) = self.held_tile() {
            self.make_room(i);
        } else if let Some(i) = self.held_app() {
            // (one that is pulled away from the open ones takes them all along)
            let away = |t: &Tile, by: f32| at < t.x - by || at > t.x + t.wide + by;
            let all = self.group(1).filter(|o| self.apps[i].rank() == 2 && self.apps[i].pin.is_none() && away(&self.tiles[*o], PAST / 2.0) && self.group(0).is_none_or(|p| away(&self.tiles[p], self.z.gap)));
            if let (Some(o), Some(c)) = (all, &mut self.carry) {
                (c.held, c.grab, c.icon) = (Held::Tile(o), at - self.tiles[o].x, None);
                log("take up", self.lift());
                self.make_room(o);
            } else {
                self.make_way(i);
            }
        }
        self.moving = true;
        true
    }
    /// It comes to the front, and nothing else answers to the pointer.
    fn lift(&mut self) -> Result<()> {
        unsafe { let _ = KillTimer(Some(self.input), T_HOVER); }
        (self.mouse, self.over, self.under, self.key) = (None, None, None, None);
        // (Settings may stay: it shows the same widgets)
        if self.float.as_ref().is_some_and(|f| f.settings().is_none()) {
            self.close_float(true)?;
        }
        self.on_top = self.held_tile();
        let front = if let Some(i) = self.held_app() {
            [&self.apps[i].dot, &self.apps[i].layer]
        } else if let Some(t) = self.held_tile().map(|i| &self.tiles[i]).filter(|t| !t.w.what.icons()) {
            if t.w.what == What::Weather { [&t.layer, &t.glow] } else { [&t.glow, &t.layer] }
        } else {
            return Ok(());
        };
        let kids = self.stage.Children()?;
        for l in front {
            kids.Remove(&l.visual)?;
            kids.InsertAtTop(&l.visual)?;
        }
        if let Some(i) = self.held_tile() {
            kids.Remove(&self.tiles[i].minus.visual)?;
            kids.InsertAtTop(&self.tiles[i].minus.visual)?;
        }
        self.tell()?;
        self.light()
    }
    /// The widgets stand in the order they would be left in now.
    fn make_room(&mut self, i: usize) {
        let Some(c) = &self.carry else { return };
        let ((boxes, was), wide) = (self.layout(), self.tiles[i].wide);
        let left = c.hand - c.grab;
        let mid = left + wide / 2.0;
        let far = |p: &usize| (boxes[*p].x - mid).max(mid - boxes[*p].right()).max(0.0);
        let Some(mut pill) = (0..boxes.len()).min_by(|a, b| far(a).total_cmp(&far(b))) else { return };
        // (pulled out past the end it gets a pill of its own there, unless it is alone on the last one already)
        let end = if c.hand < boxes[0].x - PAST { Some(0) } else if c.hand > boxes[boxes.len() - 1].right() + PAST { Some(boxes.len()) } else { None };
        let shared = self.tiles.iter().enumerate().any(|(j, t)| j != i && t.pill == pill);
        let own = end.filter(|_| shared && self.pills.len() < win::MOST_PILLS);
        if let Some(at) = own {
            match self.new_pill() {
                Ok(p) => self.pills.insert(at, p),
                Err(e) => return eprintln!("pill: {e}"),
            }
            if at == 0 {
                self.tiles.iter_mut().for_each(|t| t.pill += 1);
            }
            pill = at;
        }
        let begin = boxes.get(pill).map_or(0.0, |b| b.x) + 8.0;
        let others: Vec<f32> = self.tiles.iter().enumerate().filter(|(j, t)| *j != i && t.pill == pill).map(|(_, t)| if t.wide > 0.0 { t.wide + self.z.gap } else { 0.0 }).collect();
        let to = self.tiles.iter().enumerate().filter(|(j, t)| *j != i && t.pill < pill).count() + place_for(left, begin, &others);
        if own.is_none() && (to, pill) == (i, self.tiles[i].pill) {
            return;
        }
        // (each glides from where it is seen now to its new place)
        self.tiles.iter_mut().zip(was).for_each(|(t, x)| (t.x, t.off) = (x, 0.0));
        let (mut t, w) = (self.tiles.remove(i), self.set.widgets.remove(i));
        t.pill = pill;
        self.tiles.insert(to, t);
        self.set.widgets.insert(to, w);
        self.tiles.iter_mut().zip(&mut self.set.widgets).for_each(|(t, w)| (t.w.zone, w.zone) = (t.pill as u8, t.pill as u8));
        self.on_top = Some(to);
        let new = self.layout().1;
        self.tiles.iter_mut().zip(new).for_each(|(t, x)| t.off = t.x - x);
        if let Some(c) = &mut self.carry {
            (c.held, c.changed) = (Held::Tile(to), true);
        }
        if own.is_some() {
            log("pill", self.frost(&win::windows()));
        }
    }
    /// How far this place is from the icons of a group: 0 the pinned ones after Start, 1 the open ones.
    fn far(&self, at: &[f32], n: usize, left: f32) -> f32 {
        let own = |j: &usize| self.apps[*j].rank() / 2 == n && self.apps[*j].dying.is_none();
        let (first, last) = (0..at.len()).filter(own).fold((f32::MAX, f32::MIN), |(a, b), j| (a.min(at[j]), b.max(at[j])));
        (first - left).max(left - last).max(0.0)
    }
    /// The icons of a group that can change places.
    fn others(&self, n: usize) -> Vec<usize> {
        (0..self.apps.len()).filter(|j| { let a = &self.apps[*j]; a.rank() / 2 == n && !a.start && a.dying.is_none() }).collect()
    }
    /// The same for the apps, within their group or over to the other one. (An open one that is taken to the pinned ones is
    /// pinned there; a pinned one among the open ones stays pinned.)
    fn make_way(&mut self, i: usize) {
        let Some(c) = &self.carry else { return };
        let (at, a) = (self.spots(), &self.apps[i]);
        if a.start || a.dying.is_some() {
            return;
        }
        let (left, own) = (c.hand - c.grab * a.s, a.rank() / 2);
        let over = self.far(&at, 1 - own, left);
        if over < self.far(&at, own, left) && over < self.z.app && !a.exe.is_empty() {
            let to = self.others(1 - own).iter().filter(|j| at[**j] + self.z.app / 2.0 < left).count();
            return self.settle_app(i, 1 - own, to);
        }
        let all = self.others(own);
        let near = |j: usize| (at[j] - left).abs();
        if let Some(to) = (0..all.len()).min_by(|a, b| near(all[*a]).total_cmp(&near(all[*b]))).filter(|to| all[*to] != i) {
            self.settle_app(i, own, to);
        }
    }
    /// Gives an app its place in a group; each glides from where it is seen now.
    fn settle_app(&mut self, i: usize, group: usize, to: usize) {
        let was = self.spots();
        self.apps.iter_mut().zip(was).for_each(|(a, x)| a.off += x);
        let mut a = self.apps.remove(i);
        a.beside = group == 1;
        if group == 0 && a.pin.is_none() {
            a.pin = Some(self.set.pins.len());
            self.set.pins.push(Pin { name: a.name.clone(), target: a.target.clone(), exe: a.exe.clone(), open: false });
        }
        let all = self.others(group);
        let first = if group == 0 { self.apps.iter().filter(|a| a.start).count() } else { self.apps.len() };
        let at = all.get(to).copied().or(all.last().map(|l| l + 1)).unwrap_or(first);
        let pinned = a.pin.is_some();
        self.apps.insert(at, a);
        self.count_pins();
        self.sort();
        if let Some(c) = &mut self.carry {
            c.changed |= pinned;
        }
        let at = self.spots();
        self.apps.iter_mut().zip(at).for_each(|(a, x)| a.off -= x);
    }
    /// The pins, in the order their icons stand in.
    pub fn count_pins(&mut self) {
        if !self.has_apps() {
            return;
        }
        let old = std::mem::take(&mut self.set.pins);
        for a in self.apps.iter_mut().filter(|a| a.dying.is_none()) {
            if let Some(p) = a.pin.and_then(|i| old.get(i)) {
                a.pin = Some(self.set.pins.len());
                self.set.pins.push(Pin { open: a.beside, ..p.clone() });
            }
        }
    }
    /// The app that was pinned last belongs where it was let go.
    pub fn land(&mut self, x: f32) {
        let Some(i) = self.apps.iter().position(|a| a.pin.is_some_and(|p| p + 1 == self.set.pins.len()) && a.dying.is_none()) else { return };
        // (its own place isn't one of the others', and it isn't wide yet)
        let (at, left) = (self.spots(), x - self.z.app / 2.0);
        let mine = self.apps[i].dying.replace(Instant::now());
        let group = (self.far(&at, 1, left) < self.far(&at, 0, left)) as usize;
        let to = self.others(group).iter().filter(|j| at[**j] < left).count();
        self.apps[i].dying = mine;
        self.settle_app(i, group, to);
    }
    /// Keeps what is held under the pointer, whatever changed around it.
    pub fn follow(&mut self) {
        let Some(c) = &self.carry else { return };
        if let Some(i) = self.held_tile() {
            let (b, begin) = self.layout();
            let to = soft(c.hand - c.grab, b[0].x + 8.0, b[b.len() - 1].right() - 8.0 - self.tiles[i].wide);
            self.tiles[i].off += to - begin[i];
        } else if let Some(i) = self.held_app() {
            let at = self.spots();
            let (first, last) = [0, 1].into_iter().flat_map(|n| self.others(n)).fold((at[i], at[i]), |(a, b), j| (a.min(at[j]), b.max(at[j])));
            self.apps[i].off = soft(c.hand - c.grab * self.apps[i].s, first, last) - at[i];
        }
    }
    /// The others, and what was let go, glide to their places; whether any still does.
    pub fn glide_home(&mut self, dt: f32) -> bool {
        let (tile, app) = (self.held_tile(), self.held_app());
        let offs = self.tiles.iter_mut().map(|t| &mut t.off).enumerate().filter(|o| Some(o.0) != tile);
        let all = offs.chain(self.apps.iter_mut().map(|a| &mut a.off).enumerate().filter(|o| Some(o.0) != app)).map(|o| o.1).filter(|o| **o != 0.0);
        let (mut moving, mut keep) = (false, None);
        for o in all {
            *o *= *keep.get_or_insert_with(|| if win::calm() { 0.0 } else { 0.76f32.powf(dt * 60.0) });
            if o.abs() < 0.3 { *o = 0.0 } else { moving = true }
        }
        moving
    }
    /// It is let go: the new order is saved. Whether it was moved at all.
    pub fn put_down(&mut self) -> bool {
        let Some(c) = self.carry.take() else { return false };
        self.moving = true;
        log("light", self.light());
        if !c.changed {
            return c.moved;
        }
        let saved = match c.held {
            Held::Tile(_) => win::save_order(&self.tiles.iter().map(|t| (t.w.uid.clone(), t.w.zone)).collect::<Vec<_>>()),
            Held::App(_) => win::save_pins(&self.set.pins),
        };
        saved.unwrap_or_else(|e| eprintln!("order: {e}"));
        // (a pill with nothing on it goes)
        self.adopt();
        true
    }
    /// Takes the settings as they were just saved.
    pub fn adopt(&mut self) {
        self.config = win::config_stamp();
        match self.change(win::settings()) {
            Ok(true) => log("settings", self.tell_setup()),
            Ok(false) => unsafe { let _ = PostMessageW(Some(self.input), WM_REBUILD, WPARAM(0), LPARAM(0)); },
            Err(e) => eprintln!("change: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nearest_place() {
        // a small, a very wide and a small one: it goes past the wide one half way
        let at = |left| place_for(left, 100.0, &[50.0, 400.0, 50.0]);
        assert_eq!([0.0, 124.0, 126.0, 340.0, 360.0, 574.0, 576.0, 900.0].map(at), [0, 0, 1, 1, 2, 2, 3, 3]);
        assert_eq!(place_for(7.0, 100.0, &[]), 0);
        assert_eq!([soft(50.0, 100.0, 200.0), soft(150.0, 100.0, 200.0), soft(210.0, 100.0, 200.0), soft(5.0, 10.0, 0.0)], [90.0, 150.0, 202.0, 9.0]);
    }
}

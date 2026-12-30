//! A widget is pulled out of Settings onto the dock: it follows the pointer as a small piece of glass, and over the dock
//! it stands there already, the others make room (carry.rs), and where it is let go it stays.
use super::*;

/// So far above the dock it counts as on it.
const NEAR: f32 = 14.0;
pub struct Fresh {
    kind: &'static str,
    w: Widget,
    face: tiles::Face,
    from: POINT,
    moved: bool,
    ghost: Option<Ghost>,
}
/// What is seen on the way.
struct Ghost {
    show: HWND,
    window: DesktopWindowTarget,
    _layer: Layer,
    size: (i32, i32),
}
impl Drop for Ghost {
    fn drop(&mut self) {
        let _ = self.window.Close();
        unsafe { let _ = DestroyWindow(self.show); }
    }
}

impl Dock {
    /// A card with a widget to add is pressed.
    pub fn hold_card(&mut self, h: HWND, p: POINT) {
        let Some(f) = self.float.as_ref().filter(|f| f.input == h) else { return };
        if let Some((kind, w, face)) = f.down.zip(f.settings()).and_then(|(id, s)| s.card(id)) {
            self.fresh = Some(Fresh { kind, w, face, from: p, moved: false, ghost: None });
            unsafe { SetCapture(h); }
        }
    }
    fn ghost(&self, w: &Widget, face: &tiles::Face) -> Result<Ghost> {
        let (z, k, tone, shared) = (&self.z, self.scale, Tone::new(self.black_ink), self.gfx.shared.clone());
        let measure = |s: &str, size: f32, weight: u16| shared.measure(s, size, weight, None).0;
        let name = setup::title(w.what).0;
        let apps = *face == tiles::Face::Apps;
        let wide = if apps { measure(name, 13.5, 600) } else { tiles::width(face, z, &measure) }.max(20.0) + 16.0;
        let layer = self.gfx.layer()?;
        layer.paint(wide, z.bar, k, |p| {
            let a = p.area();
            p.fill(a, z.radius, tone.over);
            p.stroke(a, z.radius, 1.5, Color::WHITE.alpha(0.35));
            if apps {
                p.text(name, a, TextStyle { size: 13.5, weight: 600, align: Align::Center, color: tone.fg, wrap: false });
            } else {
                p.inner(rect(8.0, 0.0, wide - 16.0, z.bar), |p| tiles::paint(face, z, tone, &self.own, p));
            }
        })?;
        let size = ((wide * k).ceil() as i32, (z.bar * k).ceil() as i32);
        unsafe {
            let base = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED;
            let show = CreateWindowExW(base, w!("NimbusRustShow"), None, WS_POPUP, 0, 0, size.0, size.1, None, None, Some(GetModuleHandleW(None)?.into()), None)?;
            float::see_through(show)?;
            let window = self.gfx.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(show, true)?;
            window.SetRoot(&layer.visual)?;
            Ok(Ghost { show, window, _layer: layer, size })
        }
    }
    /// The held card follows the pointer once it is more than a click.
    pub fn brought(&mut self, p: POINT) -> bool {
        let (at, y) = (self.units(p), self.y - NEAR);
        let inside = self.fresh_tile().is_some();
        let Some(n) = &mut self.fresh else { return false };
        if !n.moved && unsafe { (p.x - n.from.x).abs() <= GetSystemMetrics(SM_CXDRAG) && (p.y - n.from.y).abs() <= GetSystemMetrics(SM_CYDRAG) } {
            return true;
        }
        n.moved = true;
        // (a row of apps needs a new dock: it comes when it is let go)
        let over = at.1 >= y && n.w.what != What::Apps;
        if over && !inside {
            if n.w.uid.is_empty() {
                n.w.uid = format!("w{}", win::now_ms());
            }
            n.ghost = None;
            log("bring", self.stand(p));
        } else if !over && inside {
            self.take_back();
        }
        if over {
            self.carried(p);
        } else if let Some(n) = &self.fresh {
            if n.ghost.is_none() {
                let g = self.ghost(&n.w, &n.face);
                if let (Some(n), Ok(g)) = (&mut self.fresh, g) {
                    n.ghost = Some(g);
                }
            }
            if let Some(g) = self.fresh.as_ref().and_then(|n| n.ghost.as_ref()) {
                unsafe { let _ = SetWindowPos(g.show, Some(HWND_TOPMOST), p.x - g.size.0 / 2, p.y - g.size.1 / 2, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW); }
            }
        }
        true
    }
    /// Which tile it is, while it stands on the dock.
    fn fresh_tile(&self) -> Option<usize> {
        let uid = &self.fresh.as_ref()?.w.uid;
        self.tiles.iter().position(|t| !uid.is_empty() && t.w.uid == *uid)
    }
    /// It is on the dock, held under the pointer.
    fn stand(&mut self, p: POINT) -> Result<()> {
        let Some(mut w) = self.fresh.as_ref().map(|n| n.w.clone()) else { return Ok(()) };
        w.zone = self.pills.len() as u8 - 1;
        let t = Tile::new(&w, w.zone as usize, &self.gfx, &self.stage)?;
        // (an empty pill is one no longer)
        self.tiles.push(t);
        self.set.widgets.push(w);
        self.mark()?;
        let i = self.tiles.len() - 1;
        self.tiles[i].minus.visual.SetOpacity(0.0)?;
        self.carry = Some(carry::Carry::fresh(i, p, self.tiles[i].wide / 2.0, self.units(p).0));
        (self.on_top, self.moving) = (Some(i), true);
        self.ask_use();
        Ok(())
    }
    /// It was pulled off again: the dock is as it is in the settings.
    fn take_back(&mut self) {
        self.carry = None;
        self.adopt();
        self.moving = true;
    }
    /// It is let go: on the dock it stays where it is, anywhere else nothing happens. Whether it was moved at all.
    pub fn let_in(&mut self) -> bool {
        let there = self.fresh_tile();
        let Some(n) = self.fresh.take() else { return false };
        if !n.moved {
            return false;
        }
        if let Some(f) = &mut self.float {
            f.down = None;
        }
        self.carry = None;
        if there.is_some() {
            let look = looks::names(n.w.what).get(n.w.look).copied().unwrap_or_default();
            // (an empty pill it stands on is none any more)
            let zone = there.map_or(0, |i| self.tiles[i].w.zone);
            let order: Vec<_> = self.tiles.iter().filter(|t| t.w.what != What::Pill || t.w.zone != zone).map(|t| (t.w.uid.clone(), t.w.zone)).collect();
            if let Err(e) = win::add_there(n.kind, look, &n.w.uid, &order) {
                eprintln!("add: {e}");
            }
            // (its minus is seen from now on)
            self.tiles.iter_mut().filter(|t| t.w.uid == n.w.uid).for_each(|t| t.marked = false);
            self.adopt();
            self.moving = true;
        } else if n.w.what == What::Apps && self.over_dock() {
            log("add", win::add_widget(n.kind, "", self.pills.len() as u8 - 1).map_err(|e| Error::new(E_FAIL, e.to_string())));
            self.adopt();
        }
        log("light", self.light());
        true
    }
    fn over_dock(&self) -> bool {
        let mut p = POINT::default();
        unsafe { let _ = GetCursorPos(&mut p); }
        self.units(p).1 >= self.y - NEAR
    }
    /// Windows took the pointer away.
    pub fn drop_card(&mut self) {
        let there = self.fresh_tile().is_some();
        if self.fresh.take().is_some() && there {
            self.take_back();
        }
    }
}

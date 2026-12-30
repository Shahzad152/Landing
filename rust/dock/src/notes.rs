//! Cards at the bottom right (core/notify.js): a screenshot or a recording was saved, a download has come. Each with its
//! picture, which can be dragged away, and what is done most. They leave by themselves (not while the pointer is on them) or
//! are pushed out to the right. Those of one kind that come together share a card; in full screen and calls they wait.
use super::*;
use crate::kit::{Icon, Ui, BOLD, MD, MEDIUM, REGULAR, SEMIBOLD, SM, XS};
use crate::shelf::File;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use windows::Win32::UI::Shell::SIIGBF_RESIZETOFIT;

pub const CLASS: PCWSTR = w!("LandingNote");
const WIDE: f32 = 320.0;
const EDGE: f32 = 36.0;
const TALL: f32 = 266.0;
const MOST: usize = 3;
const CARD: usize = 1;
const CLOSE: usize = 2;
const OPEN: usize = 3;
const FOLDER: usize = 4;
const COPY: usize = 5;
const RECENTS: usize = 6;
const PICTURE: usize = 7;

struct Note {
    files: Vec<File>,
    kind: usize,
    /// When the last file came; how long it still stays, and since when that runs (not while it is looked at).
    at: Instant,
    left: Duration,
    runs: Option<Instant>,
    show: HWND,
    input: HWND,
    window: DesktopWindowTarget,
    stage: ContainerVisual,
    pill: Pill,
    face: Layer,
    line: Layer,
    low: f32,
    hits: Vec<(Rect, usize)>,
    hot: Option<usize>,
    copied: bool,
    /// Where it was taken, when, and how far it was pushed.
    hold: Option<(POINT, Instant)>,
    push: f32,
    gone: Option<Instant>,
}
impl Drop for Note {
    fn drop(&mut self) {
        let _ = self.window.Close();
        unsafe {
            let _ = DestroyWindow(self.input);
            let _ = DestroyWindow(self.show);
        }
    }
}
#[derive(Default)]
pub struct Notes {
    list: Vec<Note>,
    /// What was there already; nothing before the first look.
    known: Option<Vec<PathBuf>>,
    waits: Vec<(usize, File)>,
}
type Seen = HashMap<String, Option<Arc<recents::Pixels>>>;
static PICS: Mutex<Option<Seen>> = Mutex::new(None);
/// The picture of a file, read on another thread; the dock hears when it is there.
fn picture(f: &File, dock: HWND) -> Option<Rc<Bitmap>> {
    let key = f.seen();
    let mut p = PICS.lock().ok()?;
    let p = p.get_or_insert_default();
    if let Some(p) = p.get(&key) {
        return p.as_ref().map(|p| Bitmap::new(p.0, p.1, p.2.clone()));
    }
    p.insert(key.clone(), None);
    let (path, dock) = (f.path.to_string_lossy().into_owned(), dock.0 as isize);
    std::thread::spawn(move || {
        unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
        if let Ok(px) = win::pixels(&path, 480, SIIGBF_RESIZETOFIT) {
            if let Some(p) = PICS.lock().ok().as_mut().and_then(|p| p.as_mut()) {
                p.insert(key, Some(Arc::new(px)));
            }
            unsafe { let _ = PostMessageW(Some(win::hwnd(dock)), sense::WM_SENSE, WPARAM(0), LPARAM(0)); }
        }
        unsafe { CoUninitialize(); }
    });
    None
}
const SAVED: [&str; 3] = ["Downloaded", "Screenshot saved", "Recording saved"];
const MANY: [&str; 3] = ["downloads", "screenshots", "recordings"];
impl Note {
    fn tall(&self) -> f32 {
        if self.files.len() == 1 { TALL } else { 136.0 }
    }
    fn life(&self) -> Duration {
        Duration::from_secs(14)
    }
}

impl Dock {
    /// Looks through what was found lately for something that has just come.
    pub fn feed_notes(&mut self) {
        if !self.set.notes || (test("nofocus").is_some() && test("notes").is_none()) {
            self.notes = Notes::default();
            return;
        }
        let all = self.now.recents.files();
        let Some(all) = all else { return };
        let new: Vec<(usize, File)> = match &self.notes.known {
            // (a test has all of them come now)
            None if test("notes").is_some() => all.iter().take(test("notes").unwrap_or(1.0) as usize).cloned().collect(),
            None => vec![],
            Some(k) => all.iter().filter(|f| !k.contains(&f.1.path) && win::now_ms().saturating_sub(f.1.when) < 60_000 && f.1.size.is_some() && !grab::own(&f.1.name)).cloned().collect(),
        };
        self.notes.known = Some(all.iter().map(|f| f.1.path.clone()).collect());
        self.notes.waits.extend(new.into_iter().take(12).rev());
        // (quiet while a film, a game or a call is on)
        if self.hidden || self.acts.calls() {
            return self.renew_notes();
        }
        let waits = std::mem::take(&mut self.notes.waits);
        for (kind, f) in waits {
            log("note", self.add_note(kind, f));
        }
        self.renew_notes();
    }
    /// Pictures that were read since are drawn.
    fn renew_notes(&mut self) {
        for i in 0..self.notes.list.len() {
            log("note", self.paint_note(i));
        }
    }
    fn add_note(&mut self, kind: usize, f: File) -> Result<()> {
        self.sound_of(sounds::Kind::Done);
        if let Some(i) = self.notes.list.iter().position(|n| n.gone.is_none() && n.kind == kind && n.at.elapsed() < Duration::from_secs(12)) {
            let n = &mut self.notes.list[i];
            n.files.push(f);
            (n.at, n.left, n.copied) = (Instant::now(), n.life(), false);
            if n.runs.is_some() { n.runs = Some(Instant::now()) }
            self.paint_note(i)?;
            self.run_line(i)?;
            return self.stack_notes();
        }
        let n = self.new_note(kind, f)?;
        self.notes.list.push(n);
        let i = self.notes.list.len() - 1;
        self.paint_note(i)?;
        self.run_line(i)?;
        if self.notes.list.iter().filter(|n| n.gone.is_none()).count() > MOST {
            if let Some(i) = self.notes.list.iter().position(|n| n.gone.is_none()) {
                self.shut_note(i)?;
            }
        }
        self.stack_notes()?;
        let (n, k) = (&self.notes.list[i.min(self.notes.list.len() - 1)], self.scale);
        if win::calm() {
            fade(&n.stage, Some(0.0), 1.0, Duration::from_millis(200), Duration::ZERO)?;
        } else {
            float::spring(&n.stage, h!("Offset.X"), (WIDE + EDGE) * k, 0.0)?;
        }
        unsafe {
            let _ = ShowWindow(n.show, SW_SHOWNOACTIVATE);
            let _ = ShowWindow(n.input, SW_SHOWNOACTIVATE);
            SetTimer(Some(self.input), T_NOTES, 250, None);
        }
        Ok(())
    }
    fn new_note(&self, kind: usize, f: File) -> Result<Note> {
        unsafe {
            let k = self.scale;
            let inst = GetModuleHandleW(None)?.into();
            let base = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let (w, h) = (((WIDE + 2.0 * EDGE) * k).ceil(), ((TALL + 2.0 * EDGE) * k).ceil());
            let show = CreateWindowExW(base | WS_EX_TRANSPARENT | WS_EX_LAYERED, w!("NimbusRustShow"), None, WS_POPUP, 0, 0, w as i32, h as i32, None, None, Some(inst), None)?;
            float::see_through(show)?;
            let input = CreateWindowExW(base, CLASS, None, WS_POPUP, 0, 0, 1, 1, None, None, Some(inst), None)?;
            let window = self.gfx.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(show, false)?;
            let root = self.gfx.compositor.CreateContainerVisual()?;
            window.SetRoot(&root)?;
            let stage = self.gfx.compositor.CreateContainerVisual()?;
            root.Children()?.InsertAtTop(&stage)?;
            let mut pill = Pill::new(&self.gfx, &self.style, (w, h), Tone::new(self.black_ink).coat, self.black_ink, &stage)?;
            pill.set_frosted(true)?;
            let (face, line) = (self.gfx.layer()?, self.gfx.layer()?);
            stage.Children()?.InsertAtTop(&face.visual)?;
            stage.Children()?.InsertAtTop(&line.visual)?;
            line.paint(WIDE - 40.0, 2.0, k, |p| p.fill(p.area(), 1.0, Tone::new(self.black_ink).accent))?;
            let life = Duration::from_secs(14);
            Ok(Note { files: vec![f], kind, at: Instant::now(), left: life, runs: Some(Instant::now()), show, input, window, stage, pill, face, line, low: 0.0, hits: vec![], hot: None, copied: false, hold: None, push: 0.0, gone: None })
        }
    }
    /// The line that says how long it stays gets shorter until then.
    fn run_line(&mut self, i: usize) -> Result<()> {
        let n = &self.notes.list[i];
        let (part, run) = (n.left.as_secs_f32() / n.life().as_secs_f32(), n.runs.is_some());
        let v = &n.line.visual;
        v.StopAnimation(h!("Scale.X"))?;
        v.SetScale(Vector3 { X: part, Y: 1.0, Z: 1.0 })?;
        if run {
            float::animate(&v.cast()?, h!("Scale.X"), Some(part), 0.0, (n.left.as_secs_f32().max(0.05), [0.0, 0.0, 1.0, 1.0]))?;
        }
        Ok(())
    }
    /// Each stands over the one that came after it, above the dock.
    pub fn stack_notes(&mut self) -> Result<()> {
        let k = self.scale;
        let (mut sw, sh) = self.room();
        // (always at the screen's bottom right, clear of the dock)
        let mut low = sh - 12.0;
        match self.set.edge {
            _ if self.tucked || self.hidden => {}
            Edge::Bottom => low = self.y - 12.0,
            Edge::Right => sw = self.y,
            _ => {}
        }
        for n in self.notes.list.iter_mut().rev().filter(|n| n.gone.is_none()) {
            let tall = n.tall();
            let (x, y) = (sw - 12.0 - WIDE - n.push.min(0.0), low - tall);
            unsafe {
                let px = |v: f32| (v * k).round() as i32;
                let _ = SetWindowPos(n.show, Some(HWND_TOPMOST), self.screen.left + px(x - EDGE), self.screen.top + px(y - EDGE), 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
                let _ = SetWindowPos(n.input, Some(HWND_TOPMOST), self.screen.left + px(x), self.screen.top + px(y), px(WIDE), px(tall), SWP_NOACTIVATE);
            }
            if n.low != 0.0 && n.low != low && !win::calm() {
                float::animate(&n.stage, h!("Offset.Y"), Some((n.low - low) * k), 0.0, (0.32, STRONG))?;
            }
            n.pill.frost.move_to(Shape { rect: rect(EDGE, EDGE, WIDE, tall).scale(k), radius: 20.0 * k }, None)?;
            n.low = low;
            low -= tall + 10.0;
        }
        Ok(())
    }
    fn paint_note(&mut self, i: usize) -> Result<()> {
        let (k, tone, input) = (self.scale, Tone::new(self.black_ink), self.input);
        let n = &mut self.notes.list[i];
        let (tall, one) = (n.tall(), n.files.len() == 1);
        let last = n.files[n.files.len() - 1].clone();
        let pics: Vec<_> = n.files.iter().rev().take(if one { 1 } else { 3 }).map(|f| (f.icon, picture(f, input))).collect();
        let (kind, many, hot, copied) = (n.kind.min(2), n.files.len(), n.hot, n.copied);
        let mut hits = vec![];
        n.face.paint(WIDE, tall, k, |p| {
            let mut ui = Ui { p, t: tone, hits: vec![], hot, down: None, keys: false, focus: None };
            let t = ui.t;
            ui.hit(CARD, rect(0.0, 0.0, WIDE, tall));
            if one {
                let r = rect(8.0, 8.0, WIDE - 16.0, 168.0);
                ui.p.fill(r, 14.0, t.module);
                match &pics[0] {
                    (_, Some(b)) => ui.p.image(b, r, 14.0, 1.0),
                    (icon, _) => ui.icon(*icon, r.cx(), r.cy(), 40.0, 1.8, t.fg2),
                }
                ui.hit(PICTURE, r);
                let w = ui.p.measure(SAVED[kind], XS, SEMIBOLD) + 30.0;
                let tag = rect(r.x + 8.0, r.y + 8.0, w, 22.0);
                ui.p.fill(tag, 11.0, Color::BLACK.alpha(0.55));
                ui.icon(Icon::Check, tag.x + 13.0, tag.cy(), 11.0, 3.2, rgb(0x30d158));
                ui.text(SAVED[kind], rect(tag.x + 22.0, tag.y, w, tag.h), XS, SEMIBOLD, Color::WHITE, Align::Left);
                ui.text(&last.name, rect(16.0, 183.0, WIDE - 32.0, 18.0), MD, BOLD, t.fg, Align::Left);
                let size = last.size.map_or(String::new(), |s| panels::bytes(s, 1) + " · ");
                let ago = start::ago(last.when);
                ui.text(&format!("{size}{}", if ago == "Now" { "just now".into() } else { ago }), rect(16.0, 201.0, WIDE - 32.0, 16.0), XS, REGULAR, t.fg2, Align::Left);
                let b = rect(12.0, 224.0, WIDE - 24.0 - 2.0 * 40.0, 32.0);
                ui.p.fill(b, 16.0, t.fill);
                if ui.is_hot(OPEN) {
                    ui.p.fill(b, 16.0, Color::WHITE.alpha(0.14));
                }
                ui.icon(Icon::Open, b.cx() - 24.0, b.cy(), 14.0, 2.2, Color::WHITE);
                ui.text("Open", rect(b.cx() - 10.0, b.y, 60.0, b.h), SM, SEMIBOLD, Color::WHITE, Align::Left);
                ui.hit(OPEN, b);
                for (i, (id, icon)) in [(FOLDER, Icon::Folder), (COPY, if copied { Icon::Check } else { Icon::Copy })].into_iter().enumerate() {
                    let b = rect(WIDE - 12.0 - 32.0 - (1 - i) as f32 * 40.0, 224.0, 32.0, 32.0);
                    ui.button(id, b, icon, 15.0);
                }
                // (what the round ones do)
                if let Some(say) = match hot { Some(FOLDER) => Some("Show in folder"), Some(COPY) => Some(if copied { "Copied" } else { "Copy" }), _ => None } {
                    ui.text(say, rect(120.0, 201.0, WIDE - 136.0, 16.0), XS, MEDIUM, t.fg, Align::Right);
                }
            } else {
                for (i, (icon, b)) in pics.iter().enumerate().rev() {
                    let r = rect(14.0 + 10.0 * (pics.len() - 1 - i) as f32, 14.0 + 10.0 * (pics.len() - 1 - i) as f32, 48.0, 48.0);
                    ui.p.fill(r.inset(-1.5, -1.5), 11.5, t.over);
                    ui.p.fill(r, 10.0, t.module_hover);
                    match b { Some(b) => ui.p.image(b, r, 10.0, 1.0), None => ui.icon(*icon, r.cx(), r.cy(), 20.0, 2.0, t.fg2) }
                }
                ui.text(&format!("{many} {}", MANY[kind]), rect(96.0, 26.0, WIDE - 140.0, 20.0), MD, BOLD, t.fg, Align::Left);
                ui.text(&format!("{} and {} more", last.name, many - 1), rect(96.0, 46.0, WIDE - 112.0, 16.0), XS, REGULAR, t.fg2, Align::Left);
                ui.action(RECENTS, rect(12.0, 92.0, (WIDE - 32.0) / 2.0, 32.0), Icon::History, "In Recents");
                ui.action(FOLDER, rect(20.0 + (WIDE - 32.0) / 2.0, 92.0, (WIDE - 32.0) / 2.0, 32.0), Icon::Folder, "Newest");
            }
            let x = if one { rect(WIDE - 16.0 - 26.0, 14.0, 26.0, 26.0) } else { rect(WIDE - 12.0 - 26.0, 12.0, 26.0, 26.0) };
            ui.p.fill(x, 13.0, if one { Color::BLACK.alpha(if hot == Some(CLOSE) { 0.8 } else { 0.55 }) } else if hot == Some(CLOSE) { t.module_hover } else { t.module });
            ui.icon(Icon::Close, x.cx(), x.cy(), 12.0, 2.6, if one { Color::WHITE } else { t.fg });
            ui.hit(CLOSE, x);
            hits = ui.hits;
        })?;
        n.hits = hits;
        n.face.visual.SetOffset(Vector3 { X: (EDGE * k).round(), Y: (EDGE * k).round(), Z: 0.0 })?;
        n.line.visual.SetOffset(Vector3 { X: ((EDGE + 20.0) * k).round(), Y: ((EDGE + tall - 4.0) * k).round(), Z: 0.0 })
    }
    fn shut_note(&mut self, i: usize) -> Result<()> {
        let k = self.scale;
        let n = &mut self.notes.list[i];
        if n.gone.replace(Instant::now()).is_some() {
            return Ok(());
        }
        unsafe { let _ = ShowWindow(n.input, SW_HIDE); }
        if !win::calm() {
            float::animate(&n.stage, h!("Offset.X"), Some(n.push * k), (WIDE + EDGE) * k, (0.24, [0.4, 0.0, 1.0, 1.0]))?;
        }
        fade(&n.stage, None, 0.0, Duration::from_millis(220), Duration::ZERO)?;
        self.stack_notes()
    }
    pub fn tick_notes(&mut self) {
        let old: Vec<usize> = self.notes.list.iter().enumerate().filter(|n| n.1.gone.is_none() && n.1.runs.is_some_and(|r| r.elapsed() >= n.1.left)).map(|n| n.0).collect();
        for i in old {
            log("note", self.shut_note(i));
        }
        self.notes.list.retain(|n| n.gone.is_none_or(|g| g.elapsed() < Duration::from_millis(300)));
        if self.notes.list.is_empty() {
            unsafe { let _ = KillTimer(Some(self.input), T_NOTES); }
            if let Ok(mut p) = PICS.lock() { *p = None }
            self.gfx.trim();
        }
    }
    fn note_of(&self, h: HWND) -> Option<usize> {
        self.notes.list.iter().position(|n| n.input == h && n.gone.is_none())
    }
    fn note_point(&mut self, h: HWND, at: Option<(f32, f32)>, held: bool) {
        let Some(i) = self.note_of(h) else { return };
        let k = self.scale;
        let n = &mut self.notes.list[i];
        if let (Some((from, _)), true) = (n.hold, held) {
            // (it follows a hand that pushes it to the right)
            let mut p = POINT::default();
            unsafe { let _ = GetCursorPos(&mut p); }
            n.push = ((p.x - from.x) as f32 / k).max(0.0);
            if n.push > 4.0 {
                let _ = n.stage.StopAnimation(h!("Offset.X"));
                let _ = n.stage.SetOffset(Vector3 { X: n.push * k, Y: 0.0, Z: 0.0 });
                let _ = n.stage.SetOpacity((1.0 - n.push / 320.0).max(0.2));
            }
            return;
        }
        // (the time stands still while it is looked at)
        if at.is_some() == n.runs.is_some() {
            match n.runs.take() {
                Some(r) => n.left = n.left.saturating_sub(r.elapsed()).max(Duration::from_millis(1200)),
                None => n.runs = Some(Instant::now()),
            }
            log("line", self.run_line(i));
        }
        let n = &mut self.notes.list[i];
        let hot = at.and_then(|(x, y)| n.hits.iter().rev().find(|h| h.0.contains(x, y)).map(|h| h.1));
        if std::mem::replace(&mut n.hot, hot) != hot {
            log("note", self.paint_note(i));
        }
    }
    /// The picture is pulled: the file comes along.
    fn note_pull(&mut self, h: HWND, p: POINT) -> Option<drag::Grab> {
        let i = self.note_of(h)?;
        let n = &mut self.notes.list[i];
        let (from, _) = n.hold.filter(|_| n.hot == Some(PICTURE))?;
        if (p.x - from.x).abs().max((p.y - from.y).abs()) <= unsafe { GetSystemMetrics(SM_CXDRAG) } {
            return None;
        }
        n.hold = None;
        Some(drag::Grab { paths: vec![n.files.last()?.path.to_string_lossy().into_owned()], app: false, pin: None })
    }
    fn note_press(&mut self, h: HWND) -> Option<Box<dyn FnOnce()>> {
        let i = self.note_of(h)?;
        let n = &mut self.notes.list[i];
        let (_, since) = n.hold.take()?;
        if n.push > 4.0 {
            if n.push > 90.0 || n.push > 24.0 && n.push / since.elapsed().as_secs_f32().max(0.001) > 600.0 {
                log("note", self.shut_note(i));
            } else {
                let (push, k) = (std::mem::take(&mut n.push), self.scale);
                let _ = n.stage.SetOpacity(1.0);
                log("note", float::spring(&n.stage, h!("Offset.X"), push * k, 0.0));
            }
            return None;
        }
        let path = n.files.last()?.path.to_string_lossy().into_owned();
        let what: Box<dyn FnOnce()> = match n.hot? {
            CLOSE => Box::new(|| {}),
            OPEN | PICTURE => Box::new(move || extra::ask(&path)),
            FOLDER => Box::new(move || if test("nofocus").is_some() { eprintln!("reveal") } else { win::reveal(&path) }),
            COPY => {
                n.copied = true;
                log("note", self.paint_note(i));
                return Some(Box::new(move || copied(win::copy_files(&[path], false))));
            }
            RECENTS => {
                log("note", self.shut_note(i));
                let i = self.tiles.iter().position(|t| t.w.what == What::Recents)?;
                let kind = Kind::Recents(recents::Recents::new(self.shelf.clone(), self.now.recents.clone(), self.scale * self.z.panel));
                log("recents", self.open_float(kind, Some(i), self.tiles[i].x + self.tiles[i].wide / 2.0, 0.0));
                return None;
            }
            _ => return None,
        };
        log("note", self.shut_note(i));
        Some(what)
    }
}
pub extern "system" fn wndproc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => {
            let mut p = POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 };
            let at = (p.x, p.y);
            unsafe { let _ = ClientToScreen(h, &mut p); }
            if w.0 & 1 != 0 {
                if let Some(what) = dock(|d| d.note_pull(h, p)).flatten() {
                    unsafe { let _ = ReleaseCapture(); }
                    drag::out(h, what);
                    return LRESULT(0);
                }
            }
            dock(|d| { let k = d.scale; d.note_point(h, Some((at.0 as f32 / k, at.1 as f32 / k)), w.0 & 1 != 0) });
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            if test("hover").is_none() {
                unsafe { let _ = TrackMouseEvent(&mut t); }
            }
        }
        WM_MOUSELEAVE => { dock(|d| d.note_point(h, None, false)); }
        WM_LBUTTONDOWN => {
            let mut p = POINT::default();
            unsafe {
                p.x = l.0 as i16 as i32;
                p.y = (l.0 >> 16) as i16 as i32;
                let _ = ClientToScreen(h, &mut p);
                SetCapture(h);
            }
            dock(|d| if let Some(i) = d.note_of(h) { d.notes.list[i].hold = Some((p, Instant::now())) });
        }
        WM_LBUTTONUP => {
            let then = dock(|d| d.note_press(h)).flatten();
            unsafe { let _ = ReleaseCapture(); }
            if let Some(then) = then { then() }
        }
        _ => return unsafe { DefWindowProcW(h, msg, w, l) },
    }
    LRESULT(0)
}

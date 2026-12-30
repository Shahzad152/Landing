//! Dragging an app or files out of Start and Recents, as from Windows' own: Windows shows it under the pointer and brings it where it
//! is let go. The dock itself takes an app too, and pins it there.
use super::*;
use std::cell::Cell;
use windows::Win32::Foundation::POINTL;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::*;

/// What is taken out of Start.
pub struct Grab {
    pub paths: Vec<String>,
    /// An app: elsewhere it becomes a shortcut.
    pub app: bool,
    /// What the dock pins, if it can and hasn't yet.
    pub pin: Option<Pin>,
}
thread_local! {
    static HELD: RefCell<Option<Pin>> = const { RefCell::new(None) };
    /// Where on the dock it was let go, in pixels of the screen.
    static LET_GO: Cell<Option<POINT>> = const { Cell::new(None) };
    /// The files that are held over the dock, and the app they are over since then.
    static FILES: RefCell<Vec<String>> = const { RefCell::new(vec![]) };
    static OVER: RefCell<Option<(String, Instant, bool)>> = const { RefCell::new(None) };
}
/// The files something dragged brings, by their places.
fn files(d: Option<&IDataObject>) -> Vec<String> {
    let read = || unsafe {
        let all: IShellItemArray = SHCreateShellItemArrayFromDataObject(d?).ok()?;
        Some((0..all.GetCount().ok()?.min(200)).filter_map(|i| {
            let name = all.GetItemAt(i).ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
            let s = name.to_string().ok();
            CoTaskMemFree(Some(name.0 as _));
            s
        }).collect())
    };
    read().unwrap_or_default()
}

fn data(paths: &[String]) -> Result<IDataObject> {
    unsafe {
        let mut ids = Vec::new();
        for p in paths {
            let mut id = std::ptr::null_mut();
            // (one that is gone by now is left out)
            if SHParseDisplayName(&HSTRING::from(p.as_str()), None, &mut id, 0, None).is_ok() {
                ids.push(id as *const _);
            }
        }
        let all = SHCreateShellItemArrayFromIDLists(&ids);
        ids.iter().for_each(|i| CoTaskMemFree(Some(*i as _)));
        all?.BindToHandler(None, &BHID_DataObject)
    }
}
/// A file is copied or linked, never moved away from where it is.
fn may(app: bool) -> DROPEFFECT {
    if app { DROPEFFECT_LINK } else { DROPEFFECT_COPY | DROPEFFECT_LINK }
}
/// Comes back when it was let go; the dock must not be busy meanwhile, for it goes on living.
pub fn out(h: HWND, what: Grab) {
    LET_GO.set(None);
    let can = what.pin.is_some();
    HELD.set(what.pin);
    let done = if test("nofocus").is_some() {
        // (a real drag follows the user's own pointer; "drop=960" lets it go over the dock there)
        eprintln!("drag: {}, pin {can}", what.paths.join(" | "));
        LET_GO.set(test("drop").and_then(|x| dock(|d| d.pixel((x / d.scale, d.y)))));
        Ok(if LET_GO.get().is_some() { DROPEFFECT_LINK } else { DROPEFFECT_NONE })
    } else {
        data(&what.paths).and_then(|d| unsafe { SHDoDragDrop(Some(h), &d, None, may(what.app)) })
    };
    let pin = HELD.take();
    match done {
        Ok(DROPEFFECT_NONE) => {} // (given up, or nothing there takes it: Start stays)
        Ok(_) => { dock(|d| log("close", d.close_float(true))); }
        Err(e) => say(h, &format!("Couldn't take it along: {e}")),
    }
    if let (Some(x), Some(pin)) = (LET_GO.take(), pin) {
        keep_pins(h, Some(x), |pins| pins.push(pin));
    }
}

/// The dock and Start under something dragged. Without it Windows' picture of the thing disappears over them.
#[implement(IDropTarget)]
struct Under {
    h: HWND,
    dock: bool,
    picture: IDropTargetHelper,
}
pub fn accept(h: HWND, dock: bool) -> Result<()> {
    unsafe {
        let picture = CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER)?;
        RegisterDragDrop(h, &IDropTarget::from(Under { h, dock, picture }))
    }
}
impl Under {
    fn takes(&self, p: &POINTL) -> DROPEFFECT {
        if !self.dock {
            return DROPEFFECT_NONE;
        }
        if HELD.with_borrow(Option::is_some) {
            return DROPEFFECT_LINK;
        }
        if FILES.with_borrow(|f| f.is_empty()) {
            return DROPEFFECT_NONE;
        }
        // (over an app: after a moment its window comes to the front, to drop them into it; on the icon it opens them)
        let app = dock(|d| d.app_at(d.units(point(p)).0).filter(|a| !a.start).map(|a| (a.target.clone(), a.exe.clone(), a.windows.first().copied()))).flatten();
        OVER.with_borrow_mut(|o| match &app {
            Some((t, _, w)) => {
                if o.as_ref().is_none_or(|o| o.0 != *t) {
                    *o = Some((t.clone(), Instant::now(), false));
                }
                if let (Some(o), Some(w)) = (o, w) {
                    if !o.2 && o.1.elapsed() > Duration::from_millis(700) {
                        o.2 = true;
                        win::activate(win::hwnd(*w));
                    }
                }
            }
            None => *o = None,
        });
        if app.is_some_and(|a| win::opens_files(&a.1)) { DROPEFFECT_COPY } else { DROPEFFECT_NONE }
    }
}
fn point(p: &POINTL) -> POINT {
    POINT { x: p.x, y: p.y }
}
impl IDropTarget_Impl for Under_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, p: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        unsafe {
            FILES.set(if self.dock && HELD.with_borrow(Option::is_none) { files(data.as_ref()) } else { vec![] });
            *effect = self.takes(p);
            self.picture.DragEnter(self.h, data.as_ref(), &point(p), *effect)
        }
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, p: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        unsafe {
            *effect = self.takes(p);
            self.picture.DragOver(&point(p), *effect)
        }
    }
    fn DragLeave(&self) -> Result<()> {
        FILES.take();
        OVER.set(None);
        unsafe { self.picture.DragLeave() }
    }
    fn Drop(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, p: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        unsafe {
            *effect = self.takes(p);
            if *effect == DROPEFFECT_COPY {
                let exe = dock(|d| d.app_at(d.units(point(p)).0).map(|a| a.exe.clone())).flatten();
                if let Some(exe) = exe {
                    win::open_files(&exe, &FILES.take());
                }
            } else if *effect != DROPEFFECT_NONE {
                LET_GO.set(Some(point(p))); // (pinned once Windows is done with it)
            }
            self.picture.Drop(data.as_ref(), &point(p), *effect)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Lets things go over a folder as Windows would, without a pointer: `cargo test dropped -- --ignored`
    #[test]
    #[ignore]
    fn dropped_in_a_folder() {
        unsafe {
            OleInitialize(None).unwrap();
            let base = std::env::temp_dir().join("nimbus-drop");
            let _ = std::fs::remove_dir_all(&base);
            let (from, to) = (base.join("from"), base.join("to"));
            std::fs::create_dir_all(&from).and(std::fs::create_dir_all(&to)).unwrap();
            std::fs::write(from.join("Ü note.txt"), "hello").unwrap();
            let folder: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(to.to_str().unwrap()), None).unwrap();
            let target: IDropTarget = folder.BindToHandler(None, &BHID_SFUIObject).unwrap();
            let left = MODIFIERKEYS_FLAGS(1);
            for (path, app) in [(from.join("Ü note.txt").to_str().unwrap(), false), ("shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", true)] {
                let (d, at) = (data(&[path.into()]).unwrap(), POINTL::default());
                let mut effect = may(app);
                target.DragEnter(&d, left, at, &mut effect).unwrap();
                assert_eq!(effect, if app { DROPEFFECT_LINK } else { DROPEFFECT_COPY });
                effect = may(app);
                target.Drop(&d, left, at, &mut effect).unwrap();
            }
            // (Windows may do it a moment later)
            let mut m = MSG::default();
            let mut seen = vec![];
            for _ in 0..50 {
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); }
                seen = std::fs::read_dir(&to).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
                if seen.len() == 2 { break; }
                std::thread::sleep(Duration::from_millis(100));
            }
            println!("{seen:?}");
            assert!(seen.iter().any(|n| n == "Ü note.txt") && seen.iter().any(|n| n.ends_with(".lnk")), "{seen:?}");
            // over the dock: an app it doesn't have is taken, all else isn't; Start itself takes nothing
            for (dock, held, takes) in [(true, true, true), (true, false, false), (false, true, false)] {
                HELD.set(held.then(|| Pin { name: "a".into(), target: "a".into(), exe: "a".into(), open: true }));
                LET_GO.set(None);
                let t: IDropTarget = Under { h: HWND::default(), dock, picture: CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).unwrap() }.into();
                let (d, mut effect) = (data(&["shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into()]).unwrap(), DROPEFFECT_LINK);
                let _ = t.Drop(&d, left, POINTL { x: 7, y: 7 }, &mut effect); // (no window here for the picture)
                assert_eq!((effect == DROPEFFECT_LINK, LET_GO.get()), (takes, takes.then_some(POINT { x: 7, y: 7 })));
            }
            assert_eq!(std::fs::read_to_string(from.join("Ü note.txt")).unwrap(), "hello"); // (still where it was)
            std::fs::remove_dir_all(&base).unwrap();
        }
    }
}

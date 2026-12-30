//! Landing's logo (from the brand kit), and pictures that are made once and drawn often.
use crate::win;
use smooth_compose::{Bitmap, Painter};
use smooth_shapes::Rect;
use std::cell::RefCell;
use std::rc::Rc;

const LOGO: &[u8] = include_bytes!("../logo.png");
thread_local!(static SEEN: RefCell<Vec<(&'static str, Rc<Bitmap>)>> = const { RefCell::new(vec![]) });

/// A dock that is built anew, or goes, lets go of the pictures the old one drew.
pub fn renew() {
    SEEN.with_borrow_mut(|s| s.clear());
}
/// A picture that is made once and drawn often.
pub fn picture(name: &'static str, make: impl FnOnce() -> Option<Rc<Bitmap>>) -> Option<Rc<Bitmap>> {
    if let Some(b) = SEEN.with_borrow(|s| s.iter().find(|s| s.0 == name).map(|s| s.1.clone())) {
        return Some(b);
    }
    let b = make()?;
    SEEN.with_borrow_mut(|s| s.push((name, b.clone())));
    Some(b)
}
pub fn logo(p: &Painter, r: Rect) {
    let b = picture("logo", || win::decode(LOGO, 128, 128).map_err(|e| eprintln!("logo: {e}")).ok().map(|(w, h, px)| Bitmap::new(w, h, px)));
    if let Some(b) = b {
        p.image_fit(&b, r, 1.0);
    }
}

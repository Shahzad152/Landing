//! Whole docks to choose from: which widgets stand on them, in which order, look and on how many pills. The user's own dock
//! is one of them ("Mine"), and what is changed on any of them is there again when it comes back.
use crate::win::{self, What, Widget};
use serde_json::{json, Map, Value};

type All = Map<String, Value>;
/// A widget as the settings call it, its look, and whether its number (or words) is written out.
type Item = (&'static str, &'static str, bool);
pub struct Style {
    pub name: &'static str,
    pub say: &'static str,
    pills: &'static [&'static [Item]],
}
pub const MINE: &str = "Mine";
pub const STYLES: [Style; 6] = [
    Style { name: "Classic", say: "Everything on one pill", pills: &[&[
        ("weather", "Sky", true), ("system", "Dots", false), ("apps", "", false), ("downloads", "Gallery", false), ("nowplaying", "Artwork", false), ("volume", "Icon", false), ("battery-ring", "Dots", false), ("tray", "Arrow", false), ("clock", "Classic", false),
    ]] },
    Style { name: "Calm", say: "Apps, battery and the time", pills: &[&[("apps", "", false)], &[("battery-ring", "Upright", true), ("clock", "Classic", false)]] },
    Style { name: "Islands", say: "Apps in the middle, the rest beside them", pills: &[
        &[("weather", "Sky", true), ("system", "Dots", false)], &[("apps", "", false), ("downloads", "Gallery", false)], &[("volume", "Icon", false), ("battery-ring", "Dots", false), ("tray", "Arrow", false), ("clock", "Classic", false)],
    ] },
    Style { name: "Music", say: "What plays comes first", pills: &[&[("nowplaying", "Record", false), ("volume", "Slider", false)], &[("apps", "", false), ("downloads", "Fan", false)], &[("clock", "Round the edge", false)]] },
    Style { name: "Work", say: "The day ahead, and how the PC is doing", pills: &[
        &[("clock", "Next up", false), ("weather", "Next change", false)], &[("apps", "", false), ("downloads", "Latest", false)], &[("system", "Last minute", false), ("battery-ring", "Lasts until", false)], &[("volume", "Icon", false), ("tray", "Arrow", false)],
    ] },
    Style { name: "Beads", say: "A pill for each", pills: &[&[("weather", "Sky", false)], &[("apps", "", false)], &[("downloads", "Pocket", false)], &[("volume", "Dial", false)], &[("battery-ring", "Upright", false)], &[("clock", "Classic", false)]] },
];

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
/// The one that is worn.
fn worn(all: &All) -> String {
    all.get("styles").and_then(|s| s["now"].as_str()).unwrap_or(MINE).into()
}
/// Makes `name` the dock; `fresh`: as it comes, without what was changed on it. A widget keeps all its own settings, also
/// while it is on no dock.
fn wear(all: &mut All, name: &str, fresh: bool) {
    let now = list(&all["widgets"]);
    let mut s = all.get("styles").filter(|s| s.is_object()).cloned().unwrap_or_else(|| json!({ "docks": {}, "aside": [] }));
    s["docks"][worn(all)] = now.clone().into();
    let mut pool = now;
    pool.extend(list(&s["aside"]));
    // (one the user saved comes as it was saved)
    let own = list(&s["own"]).iter().find(|o| o["name"] == name).map(|o| list(&o["widgets"]));
    let saved = s["docks"].get(name).filter(|_| !fresh).map(list).or(own);
    let new: Vec<Value> = match (saved, STYLES.iter().find(|s| s.name == name)) {
        (Some(l), _) => l.into_iter().map(|was| {
            let Some(i) = pool.iter().position(|w| w["uid"] == was["uid"]) else { return was };
            // (its own settings are the newest; where it stands and its look are this dock's)
            let mut w = pool.remove(i);
            put(&mut w, "zone", was.get("zone"));
            if let Some(s) = w.get_mut("settings") {
                ["tileLook", "barNum"].into_iter().for_each(|k| put(s, k, was["settings"].get(k)));
            }
            w
        }).collect(),
        (None, Some(style)) => {
            let made = win::now_ms();
            style.pills.iter().enumerate().flat_map(|(z, l)| l.iter().map(move |i| (z, i))).enumerate().map(|(n, (z, (kind, look, num)))| {
                let same = |w: &Value| w["type"] == *kind || Widget::read(w, &Value::Null).is_some_and(|w| Widget::read(&json!({ "type": kind }), &Value::Null).is_some_and(|k| k.what == w.what));
                let mut w = pool.iter().position(same).map_or_else(|| json!({ "uid": format!("w{made}-{n}"), "type": kind, "settings": {} }), |i| pool.remove(i));
                w["zone"] = win::zone(z as u8);
                w["settings"]["tileLook"] = (*look).into();
                w["settings"]["barNum"] = (*num).into();
                w
            }).collect()
        }
        _ => return,
    };
    pool.retain(|w| w["type"] != "pill");
    (s["aside"], s["now"]) = (pool.into(), name.into());
    all.insert("widgets".into(), new.into());
    all.insert("styles".into(), s);
}
fn put(o: &mut Value, k: &str, v: Option<&Value>) {
    if let Some(o) = o.as_object_mut() {
        match v { Some(v) => { o.insert(k.into(), v.clone()); } None => { o.remove(k); } }
    }
}
pub fn choose(name: &str, fresh: bool) -> std::io::Result<()> {
    win::change(|all| wear(all, name, fresh))
}

/// The styles the user saved, by name.
fn own(all: &All) -> Vec<String> {
    all.get("styles").map_or(vec![], |s| list(&s["own"])).iter().filter_map(|o| o["name"].as_str().map(String::from)).collect()
}
/// Whether a style may have this name; saving one of the user's own again is fine.
pub fn free(name: &str) -> bool {
    !name.is_empty() && name.chars().count() <= 24 && !name.eq_ignore_ascii_case(MINE) && STYLES.iter().all(|s| !s.name.eq_ignore_ascii_case(name))
}
fn save_in(all: &mut All, name: &str) {
    let now = all.get("widgets").cloned().unwrap_or_default();
    let mut s = all.get("styles").filter(|s| s.is_object()).cloned().unwrap_or_else(|| json!({ "docks": {}, "aside": [] }));
    let mut l = list(&s["own"]);
    l.retain(|o| o["name"] != name);
    l.push(json!({ "name": name, "widgets": now }));
    s["docks"][worn(all)] = now.clone();
    s["docks"][name] = now;
    (s["own"], s["now"]) = (l.into(), name.into());
    all.insert("styles".into(), s);
}
/// Keeps the dock as it is now under this name, and wears that.
pub fn save(name: &str) -> std::io::Result<()> {
    win::change(|all| save_in(all, name))
}
fn drop_in(all: &mut All, name: &str) {
    // (who takes away what is worn wears the own dock again)
    if worn(all) == name {
        wear(all, MINE, false);
    }
    if let Some(s) = all.get_mut("styles") {
        s["own"] = list(&s["own"]).into_iter().filter(|o| o["name"] != name).collect();
        if let Some(d) = s["docks"].as_object_mut() {
            d.remove(name);
        }
    }
}
pub fn forget(name: &str) -> std::io::Result<()> {
    win::change(|all| drop_in(all, name))
}

/// A dock that can be chosen, as it would stand there.
#[derive(Clone)]
pub struct Plan {
    pub name: String,
    pub say: &'static str,
    /// The user saved it.
    pub own: bool,
    pub widgets: Vec<Widget>,
    pub on: bool,
    /// It isn't as it came any more.
    pub changed: bool,
}
/// The user's own first and what they saved, then the styles.
pub fn plans() -> Vec<Plan> {
    let Value::Object(all) = win::all() else { return vec![] };
    let worn = worn(&all);
    let look = |name: &str, fresh: bool| {
        let mut all = all.clone();
        if fresh || name != worn {
            wear(&mut all, name, fresh);
        }
        win::widgets(&list(&all["widgets"]), &all.get("widgetData").cloned().unwrap_or_default()).into_iter().filter(|w| w.what != What::Open).collect::<Vec<_>>()
    };
    let stands = |l: &[Widget]| l.iter().map(|w| (w.what, w.zone, w.look, w.num && crate::looks::counts(w))).collect::<Vec<_>>();
    let mine = std::iter::once((MINE.to_string(), "As you arranged it", false)).chain(own(&all).into_iter().map(|n| (n, "Saved by you", true)));
    mine.chain(STYLES.iter().map(|s| (s.name.to_string(), s.say, false))).map(|(name, say, own)| {
        let widgets = look(&name, false);
        Plan { say, own, on: name == worn, changed: name != MINE && stands(&widgets) != stands(&look(&name, true)), widgets, name }
    }).collect()
}
/// How many pills these stand on.
pub fn pills(l: &[Widget]) -> usize {
    l.last().map_or(1, |w| w.zone as usize + 1)
}
/// "3 pills, 7 widgets"
pub fn count(l: &[Widget]) -> String {
    let many = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    format!("{}, {}", many(pills(l), "pill"), many(l.iter().filter(|w| w.what != What::Pill).count(), "widget"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nothing_is_lost() {
        let mine = json!([
            { "uid": "a", "type": "weather", "settings": { "city": "Oslo", "iconOnly": true } }, { "uid": "n", "type": "network" }, { "uid": "b", "type": "apps", "settings": { "showStart": true } },
            { "uid": "k", "type": "wallpapers", "zone": "right", "settings": {} },
        ]);
        let mut all = json!({ "widgets": mine, "size": 80 }).as_object().unwrap().clone();
        let of = |all: &All| win::widgets(&list(&all["widgets"]), &Value::Null);
        for s in &STYLES {
            // every look and widget named here is there
            for (kind, look, _) in s.pills.iter().flat_map(|p| p.iter()) {
                let w = Widget::read(&json!({ "type": kind }), &Value::Null).unwrap();
                assert!(look.is_empty() || crate::looks::names(w.what).contains(look), "{kind} {look}");
            }
            wear(&mut all, s.name, false);
            let l = of(&all);
            assert_eq!((pills(&l), l.len(), worn(&all).as_str()), (s.pills.len(), s.pills.iter().map(|p| p.len()).sum(), s.name));
            assert!(l.iter().any(|w| w.uid == "b"));
            assert!(l.iter().filter(|w| w.what == What::Weather).all(|w| w.uid == "a" && w.place.0 == "Oslo"));
        }
        // changed on a style, and there again; or as it came
        wear(&mut all, "Calm", false);
        all["widgets"].as_array_mut().unwrap().remove(1);
        wear(&mut all, "Beads", false);
        all["widgets"][0]["settings"]["city"] = "Rome".into();
        wear(&mut all, "Calm", false);
        assert_eq!(of(&all).len(), 2);
        wear(&mut all, "Calm", true);
        assert_eq!(of(&all).len(), 3);
        // saved under a name, changed, put back as it was saved, and taken away while it is worn
        save_in(&mut all, "Night");
        all["widgets"].as_array_mut().unwrap().remove(0);
        wear(&mut all, "Beads", false);
        wear(&mut all, "Night", false);
        assert_eq!((of(&all).len(), worn(&all).as_str(), own(&all)), (2, "Night", vec!["Night".to_string()]));
        wear(&mut all, "Night", true);
        assert_eq!(of(&all).len(), 3);
        drop_in(&mut all, "Night");
        assert_eq!((worn(&all).as_str(), own(&all).len(), all["styles"]["docks"].get("Night")), (MINE, 0, None));
        assert!(free("Night 2") && !free("calm") && !free("mine") && !free(""));
        // the own dock as it was, with the city that was set meanwhile
        wear(&mut all, MINE, false);
        let mut same = mine;
        same[0]["settings"]["city"] = "Rome".into();
        assert_eq!(all["widgets"], same);
    }
}

//! Puts the logo and the name into the program, where Windows looks for them. (The compiler in use has no tool for
//! it, so this writes the small object file such a tool would.)
use std::{env, fs, path::Path};

const NAME: &str = "Landing";
const ICON: &str = "../../assets/icon.ico";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={ICON}");
    let ico = fs::read(ICON).expect("the logo");
    let u16_at = |i: usize| u16::from_le_bytes([ico[i], ico[i + 1]]);
    let u32_at = |i: usize| u32::from_le_bytes(ico[i..i + 4].try_into().unwrap()) as usize;
    // (kind, id, bytes), in that order: 3 the pictures, 14 the list of them, 16 the name and version
    let mut parts = Vec::new();
    let mut list = ico[..6].to_vec();
    for i in 0..u16_at(4) as usize {
        let e = 6 + i * 16;
        list.extend(&ico[e..e + 12]);
        list.extend((i as u16 + 1).to_le_bytes());
        parts.push((3, i as u32 + 1, ico[u32_at(e + 12)..][..u32_at(e + 8)].to_vec()));
    }
    parts.push((14, 1, list));
    parts.push((16, 1, version(&env::var("CARGO_PKG_VERSION").unwrap())));
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("landing.o");
    fs::write(&out, object(&parts)).unwrap();
    println!("cargo:rustc-link-arg-bins={}", out.display());
}

fn pad(b: &mut Vec<u8>, to: usize) {
    b.resize(b.len().next_multiple_of(to), 0);
}
fn wide(s: &str) -> Vec<u8> {
    s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}
/// A block of VERSIONINFO: its length, its value's, whether that is text, its key, its value, what is inside it.
fn block(key: &str, value: &[u8], text: bool, inside: &[Vec<u8>]) -> Vec<u8> {
    let mut b = vec![0, 0];
    b.extend(((if text { value.len() / 2 } else { value.len() }) as u16).to_le_bytes());
    b.extend((text as u16).to_le_bytes());
    b.extend(wide(key));
    pad(&mut b, 4);
    b.extend(value);
    for i in inside {
        pad(&mut b, 4);
        b.extend(i);
    }
    let len = (b.len() as u16).to_le_bytes();
    b[..2].copy_from_slice(&len);
    b
}
fn version(v: &str) -> Vec<u8> {
    let n: Vec<u32> = v.split('.').map(|p| p.parse().unwrap_or(0)).collect();
    let (hi, lo) = (n[0] << 16 | n[1], n[2] << 16);
    let fixed: Vec<u8> = [0xfeef04bd, 0x10000, hi, lo, hi, lo, 0x3f, 0, 0x40004, 1, 0, 0, 0].iter().flat_map(|n: &u32| n.to_le_bytes()).collect();
    let file = format!("{}.exe", NAME.to_lowercase());
    let words = [("CompanyName", NAME), ("FileDescription", NAME), ("FileVersion", v), ("InternalName", NAME), ("OriginalFilename", &file), ("ProductName", NAME), ("ProductVersion", v)];
    let words: Vec<_> = words.iter().map(|(k, v)| block(k, &wide(v), true, &[])).collect();
    let text = block("StringFileInfo", &[], true, &[block("040904b0", &[], true, &words)]);
    let lang = block("VarFileInfo", &[], true, &[block("Translation", &[0x09, 0x04, 0xb0, 0x04], false, &[])]);
    block("VS_VERSION_INFO", &fixed, false, &[text, lang])
}

/// An object file with only resources: folders by kind, by id and by language, then the parts themselves.
fn object(parts: &[(u32, u32, Vec<u8>)]) -> Vec<u8> {
    const FOLDER: u32 = 1 << 31;
    let mut kinds: Vec<u32> = parts.iter().map(|p| p.0).collect();
    kinds.dedup();
    let size = |n: usize| 16 + 8 * n as u32;
    let folder = |b: &mut Vec<u8>, l: &[(u32, u32)]| {
        b.extend([0; 14]);
        b.extend((l.len() as u16).to_le_bytes());
        l.iter().for_each(|(id, at)| b.extend([id.to_le_bytes(), at.to_le_bytes()].concat()));
    };
    let of = |k: u32| parts.iter().filter(move |p| p.0 == k);
    let langs = size(kinds.len()) + kinds.iter().map(|k| size(of(*k).count())).sum::<u32>();
    let entries = langs + size(1) * parts.len() as u32;

    let mut b = Vec::new();
    let mut at = size(kinds.len());
    folder(&mut b, &kinds.iter().map(|k| { let e = (*k, FOLDER | at); at += size(of(*k).count()); e }).collect::<Vec<_>>());
    let mut at = langs;
    for k in &kinds {
        folder(&mut b, &of(*k).map(|p| { let e = (p.1, FOLDER | at); at += size(1); e }).collect::<Vec<_>>());
    }
    (0..parts.len() as u32).for_each(|i| folder(&mut b, &[(0x409, entries + 16 * i)]));
    let mut at = (entries + 16 * parts.len() as u32).next_multiple_of(8);
    for p in parts {
        b.extend([at.to_le_bytes(), (p.2.len() as u32).to_le_bytes(), [0; 4], [0; 4]].concat());
        at = (at + p.2.len() as u32).next_multiple_of(8);
    }
    for p in parts {
        pad(&mut b, 8);
        b.extend(&p.2);
    }
    pad(&mut b, 8);

    // the file round it: one section, and where the linker has to fill in addresses
    let (raw, n) = (60u32, parts.len() as u32);
    let relocs = raw + b.len() as u32;
    let mut o = Vec::new();
    o.extend([0x64, 0x86, 1, 0, 0, 0, 0, 0]);
    o.extend([(relocs + 10 * n).to_le_bytes(), 1u32.to_le_bytes(), [0; 4]].concat());
    o.extend(b".rsrc\0\0\0");
    o.extend([0, 0, b.len() as u32, raw, relocs, 0, n, 0x4030_0040].iter().flat_map(|v: &u32| v.to_le_bytes()));
    o.extend(b);
    for i in 0..n {
        o.extend([(entries + 16 * i).to_le_bytes(), [0; 4]].concat());
        o.extend([3, 0]);
    }
    o.extend(b".rsrc\0\0\0");
    o.extend([0, 0, 0, 0, 1, 0, 0, 0, 3, 0]);
    o.extend(4u32.to_le_bytes());
    o
}

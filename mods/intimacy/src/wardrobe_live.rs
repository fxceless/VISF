//! The game's own wardrobe list, read while it runs: which sections there are, their names and order, what is
//! in them, and the ways a piece can be worn ("Wear Style"). Nothing is written, and every read is checked, so
//! another game version gives an empty list instead of a crash.
//!
//! Layout: VISE's notes on the wardrobe (letilav0/VISE, MIT) and Modmee's on the item list (GPL-3.0-or-later).

use crate::rva;
use std::ffi::c_void;
use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// Pointer to the item sets, and the wardrobe menu's set for women.
const RVA_ITEM_SETS: usize = 0x0ABB_8E50;
const WARDROBE_WOMEN: u32 = 0xD1F7_F979;
const SET_SIZE: usize = 0x28;
const ENTRY_SIZE: usize = 0x18;
/// `const char* (u32 text, bool empty_if_missing)`: the words of a text key.
const RVA_TEXT: usize = 0x010F_BF80;
const ENTRY_TEXT: [u8; 13] = [0x48, 0x83, 0xEC, 0x28, 0x41, 0x89, 0xD0, 0x89, 0xCA, 0x48, 0x8D, 0x4C, 0x24];
/// One way to wear a piece: its name at 0, its model at 8.
const STATE_SIZE: usize = 0xB8;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Section {
    pub name: String,
    pub items: Vec<u32>,
    pub parts: Vec<Section>,
}

/// Reads this process's memory, or something like it in the tests.
pub trait Memory {
    fn bytes(&self, at: usize, out: &mut [u8]) -> bool;

    fn u16(&self, at: usize) -> Option<u16> {
        let mut b = [0; 2];
        self.bytes(at, &mut b).then(|| u16::from_le_bytes(b))
    }
    fn u32(&self, at: usize) -> Option<u32> {
        let mut b = [0; 4];
        self.bytes(at, &mut b).then(|| u32::from_le_bytes(b))
    }
    fn u64(&self, at: usize) -> Option<u64> {
        let mut b = [0; 8];
        self.bytes(at, &mut b).then(|| u64::from_le_bytes(b))
    }
    fn ptr(&self, at: usize) -> Option<usize> {
        self.u64(at).map(|p| p as usize).filter(|&p| rva::is_valid_ptr(p))
    }
}

struct Live;

impl Memory for Live {
    fn bytes(&self, at: usize, out: &mut [u8]) -> bool {
        let mut got = 0;
        rva::is_valid_ptr(at)
            && unsafe {
                ReadProcessMemory(GetCurrentProcess(), at as *const c_void, out.as_mut_ptr().cast(), out.len(), &mut got)
            } != 0
            && got == out.len()
    }
}

/// Script thread, under the natives lock. Empty when it isn't what is expected.
pub fn sections() -> Vec<Section> {
    let b = rva::base();
    if b == 0 {
        return Vec::new();
    }
    read_sections(&Live, b + RVA_ITEM_SETS, &text).unwrap_or_default()
}

fn read_sections(m: &impl Memory, sets_at: usize, text: &impl Fn(u32) -> Option<String>) -> Option<Vec<Section>> {
    let db = m.ptr(sets_at)?;
    let (sets, n) = (m.ptr(db + 0x10)?, m.u16(db + 0x18)? as usize);
    let set = (0..n).map(|i| sets + i * SET_SIZE).find(|&s| m.u32(s) == Some(WARDROBE_WOMEN))?;
    let mut left = 2000;
    let mut top = nodes(m, set + 8, text, 0, &mut left)?;
    // Everything hangs under one "Wardrobe".
    if top.len() == 1 && !top[0].parts.is_empty() {
        top = top.remove(0).parts;
    }
    Some(top)
}

fn nodes(
    m: &impl Memory, list: usize, text: &impl Fn(u32) -> Option<String>, depth: u8, left: &mut usize,
) -> Option<Vec<Section>> {
    let n = m.u16(list + 8)? as usize;
    if n == 0 {
        return Some(Vec::new());
    }
    let at = m.ptr(list)?;
    if depth > 6 || n > *left {
        return None;
    }
    *left -= n;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let node = m.ptr(at + i * 8)?;
        let entries = m.u16(node + 0x30)? as usize;
        let mut raw = vec![0; entries * ENTRY_SIZE];
        if entries > 0 && !m.bytes(m.ptr(node + 0x28)?, &mut raw) {
            return None;
        }
        let name = [0, 4].iter().find_map(|o| text(m.u32(node + o).filter(|&k| k != 0)?)).unwrap_or_default();
        out.push(Section {
            name,
            items: raw.chunks(ENTRY_SIZE).map(|e| u32::from_le_bytes([e[0], e[1], e[2], e[3]])).collect(),
            parts: nodes(m, node + 0x18, text, depth + 1, left)?,
        });
    }
    Some(out)
}

fn text(key: u32) -> Option<String> {
    let at = rva::base() + RVA_TEXT;
    let mut entry = [0; ENTRY_TEXT.len()];
    if !Live.bytes(at, &mut entry) || entry != ENTRY_TEXT {
        return None;
    }
    let words: extern "win64" fn(u32, u8) -> usize = unsafe { std::mem::transmute(at) };
    let p = words(key, 0);
    let mut out = Vec::new();
    let mut b = [0];
    while out.len() < 64 && Live.bytes(p + out.len(), &mut b) && b[0] != 0 {
        out.push(b[0]);
    }
    String::from_utf8(out).ok().filter(|s| !s.trim().is_empty() && !s.contains(['~', '<']))
}

/// The ways `item` can be worn, in the game's order. Two that look the same count once.
pub fn styles(item: u32) -> Vec<u32> {
    rva::item_def(item).map(|def| read_styles(&Live, def)).unwrap_or_default()
}

fn read_styles(m: &impl Memory, def: usize) -> Vec<u32> {
    let (Some(n @ 1..=64), Some(at)) = (m.u32(def + 8), m.ptr(def + 0x10)) else { return Vec::new() };
    let mut seen: Vec<(u32, u64)> = Vec::new();
    for s in (0..n as usize).map(|i| at + i * STATE_SIZE) {
        let (Some(name), Some(model)) = (m.u32(s), m.u64(s + 8)) else { return Vec::new() };
        if name != 0 && model != 0 && !seen.iter().any(|x| x.0 == name || x.1 == model) {
            seen.push((name, model));
        }
    }
    seen.into_iter().map(|s| s.0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// Memory made of 8-byte words.
    #[derive(Default)]
    struct Fake(HashMap<usize, u8>);

    impl Fake {
        fn put(&mut self, at: usize, bytes: &[u8]) {
            for (i, &b) in bytes.iter().enumerate() {
                self.0.insert(at + i, b);
            }
        }
        fn node(&mut self, at: usize, key: u32, parts: &[usize], items: &[u32]) {
            self.put(at, &[0; 0x38]);
            self.put(at, &key.to_le_bytes());
            self.put(at + 0x18, &(at + 0x1000).to_le_bytes());
            self.put(at + 0x20, &(parts.len() as u16).to_le_bytes());
            self.put(at + 0x28, &(at + 0x2000).to_le_bytes());
            self.put(at + 0x30, &(items.len() as u16).to_le_bytes());
            for (i, p) in parts.iter().enumerate() {
                self.put(at + 0x1000 + i * 8, &p.to_le_bytes());
            }
            for (i, item) in items.iter().enumerate() {
                self.put(at + 0x2000 + i * ENTRY_SIZE, &[0; ENTRY_SIZE]);
                self.put(at + 0x2000 + i * ENTRY_SIZE, &item.to_le_bytes());
            }
        }
    }

    impl Memory for Fake {
        fn bytes(&self, at: usize, out: &mut [u8]) -> bool {
            out.iter_mut().enumerate().all(|(i, o)| self.0.get(&(at + i)).map(|b| *o = *b).is_some())
        }
    }

    fn wardrobe() -> Fake {
        let mut m = Fake::default();
        let (db, sets) = (0x10_0000usize, 0x11_0000usize);
        m.put(0x20_0000, &db.to_le_bytes());
        m.put(db + 0x10, &sets.to_le_bytes());
        m.put(db + 0x18, &2u16.to_le_bytes());
        m.put(sets, &[0; 2 * SET_SIZE]);
        m.put(sets, &5u32.to_le_bytes());
        m.put(sets + SET_SIZE, &WARDROBE_WOMEN.to_le_bytes());
        m.put(sets + SET_SIZE + 8, &0x12_0000usize.to_le_bytes());
        m.put(sets + SET_SIZE + 16, &1u16.to_le_bytes());
        m.put(0x12_0000, &0x30_0000usize.to_le_bytes());
        m.node(0x30_0000, 1, &[0x31_0000], &[]);
        m.node(0x31_0000, 2, &[0x32_0000, 0x33_0000], &[]);
        m.node(0x32_0000, 3, &[], &[30, 31]);
        m.node(0x33_0000, 4, &[], &[40]);
        m
    }

    fn names(key: u32) -> Option<String> {
        ["Wardrobe", "Tops", "Hoodies"].get(key as usize - 1).map(|s| s.to_string())
    }

    #[test]
    fn sections_keep_the_games_order_and_names() {
        let got = read_sections(&wardrobe(), 0x20_0000, &names).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].name, "Tops");
        assert_eq!(got[0].parts[0], Section { name: "Hoodies".into(), items: vec![30, 31], parts: vec![] });
        assert_eq!(got[0].parts[1], Section { name: String::new(), items: vec![40], parts: vec![] });
    }

    #[test]
    fn a_list_that_isnt_right_is_refused() {
        let mut m = wardrobe();
        m.put(0x31_1000, &0x99_0000usize.to_le_bytes()); // points nowhere
        assert_eq!(read_sections(&m, 0x20_0000, &names), None);
        let mut m = wardrobe();
        m.put(0x31_1000, &0x31_0000usize.to_le_bytes()); // runs in a circle
        assert_eq!(read_sections(&m, 0x20_0000, &names), None);
        assert_eq!(read_sections(&Fake::default(), 0x20_0000, &names), None);
    }

    #[test]
    fn styles_that_look_the_same_count_once() {
        let mut m = Fake::default();
        m.put(0x20_0000, &[0; 0x58]);
        m.put(0x20_0008, &3u32.to_le_bytes());
        m.put(0x20_0010, &0x21_0000usize.to_le_bytes());
        for (i, (name, model)) in [(7u32, 70u64), (8, 80), (9, 70)].iter().enumerate() {
            m.put(0x21_0000 + i * STATE_SIZE, &[0; 16]);
            m.put(0x21_0000 + i * STATE_SIZE, &name.to_le_bytes());
            m.put(0x21_0000 + i * STATE_SIZE + 8, &model.to_le_bytes());
        }
        assert_eq!(read_styles(&m, 0x20_0000), [7, 8]);
        m.put(0x20_0008, &900u32.to_le_bytes());
        assert!(read_styles(&m, 0x20_0000).is_empty());
    }
}

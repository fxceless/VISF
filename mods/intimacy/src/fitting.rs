//! **Changing room** for a saved stranger: every named garment, hair, make-up, tattoo and jewellery piece
//! of the game and her body controls, on a screen like the game's own wardrobe: tabs, a list, then the
//! pieces with their colours. Asked for on her card in the Strangers app, opened when she is with the
//! player. As in the wardrobe, what she leaves with is kept.
//!
//! Same split as `strangers_studio`: the frame tick reads input, the script pump touches her, the camera
//! hook reads the framing, and `fitting_panel` draws in a window of its own.

use crate::dressing::Fit;
use crate::fitting_panel::{self, DPAD, Prompt, Row, Swatch, View};
use crate::math::Vec3;
use crate::pose;
use crate::rva::{self, entity_handle, is_ped_live};
use crate::strangers::{self, BODY_RANGE, Body};
use crate::strangers_studio::{self as studio, Framing, Input};
use crate::undress::{self, Piece};
use crate::wardrobe_live;
use crate::wardrobe_table::{BODY, KINDS, PIECES};
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};
use std::sync::atomic::{AtomicU8, Ordering};

const IDLE: u8 = 0;
const WAITING: u8 = 1;
const OPEN: u8 = 2;
const RELEASE: u8 = 3;

const WAIT_LIMIT_MS: u64 = 20 * 60_000;
/// A row has to stay chosen this long before she tries it on.
const TRY_DELAY_MS: u64 = 280;
const BODY_STEP: f32 = 0.05;

/// What a kind covers, so a dress replaces top and trousers and the other way round.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Cover {
    /// Underwear, bikinis, tights: under all the others.
    Under,
    Upper,
    Lower,
    Full,
    Extra,
}

static PIECES_BY_ITEM: LazyLock<HashMap<u32, usize>> =
    LazyLock::new(|| PIECES.iter().enumerate().map(|(i, p)| (p.3, i)).collect());

fn cover(kind: u8) -> Cover {
    match kind {
        6 | 13 => Cover::Under,
        0..=5 => Cover::Upper,
        10..=14 => Cover::Lower,
        7..=9 | 29 => Cover::Full,
        _ => Cover::Extra,
    }
}

const SWIMSUITS: u8 = 7;
const LEGGINGS: u8 = 14;

/// Putting on something of the kind `new` takes off something of the kind `old` elsewhere on the body.
fn replaces(new: u8, old: u8) -> bool {
    match (cover(new), cover(old)) {
        (Cover::Full, Cover::Upper | Cover::Lower | Cover::Full) | (Cover::Upper | Cover::Lower, Cover::Full) => true,
        // Pants, shorts or a skirt. Leggings go with each of them.
        (Cover::Lower, Cover::Lower) => new != LEGGINGS && old != LEGGINGS,
        (Cover::Under, Cover::Full) => old == SWIMSUITS,
        (Cover::Full, Cover::Under) => new == SWIMSUITS,
        _ => false,
    }
}

/// Something of the kind `over` hides underwear of the kind `under`.
fn hides(over: u8, under: u8) -> bool {
    cover(under) == Cover::Under
        && match cover(over) {
            Cover::Full => over != SWIMSUITS,
            Cover::Upper => under == 6,
            Cover::Lower => under == 13,
            _ => false,
        }
}

/// What one piece is called on a button.
fn word(kind: Option<u8>, name: &str) -> &'static str {
    let is = |w| name.contains(w);
    match kind {
        Some(0) if is("Tank") => "TANK TOP",
        Some(0) if is("T-Shirt") || name.is_empty() => "T-SHIRT",
        Some(0) => "TOP",
        Some(1) => "SHIRT",
        Some(2) => "SWEATSHIRT",
        Some(3) => "HOODIE",
        Some(4) => "JACKET",
        Some(6) if is("Bikini") => "BIKINI TOP",
        Some(6) if is("Bra") || name.is_empty() => "BRA",
        Some(6) => "TOP",
        Some(SWIMSUITS) if is("Swimsuit") => "SWIMSUIT",
        Some(SWIMSUITS) => "BODYSUIT",
        Some(8) if is("Jumpsuit") => "JUMPSUIT",
        Some(8) if is("Romper") => "ROMPER",
        Some(8) => "DRESS",
        Some(9) => "SUIT",
        Some(10) => "PANTS",
        Some(11) => "SHORTS",
        Some(12) => "SKIRT",
        Some(13) if is("Leggings") => "LEGGINGS",
        Some(13) if is("Tights") => "TIGHTS",
        Some(13) if is("Bikini") => "BIKINI BOTTOMS",
        Some(13) => "UNDERWEAR",
        Some(LEGGINGS) => "LEGGINGS",
        Some(15) => "SHOES",
        Some(16) => "SOCKS",
        Some(17) => "HAT",
        Some(18) => "HELMET",
        Some(19) => "MASK",
        Some(20) => "GLASSES",
        Some(21) => "HEADPHONES",
        Some(22) => "NECKLACE",
        Some(23) => "WATCH",
        Some(24) => "BRACELET",
        Some(25) => "RING",
        Some(26) => "GLOVES",
        Some(27) => "BAG",
        Some(28) => "ARMOR",
        Some(29) => "OUTFIT",
        Some(31) => "HAIR",
        Some(32) => "HAIR COLOR",
        Some(36) => "MAKEUP",
        Some(37) => "NAILS",
        Some(38) => "TATTOO",
        Some(39) => "PIERCING",
        Some(40) => "GRILL",
        _ => "THIS",
    }
}

/// The tabs along the top: the wardrobe's own, then what it doesn't have.
const GROUPS: [&str; 8] =
    ["OUTFITS", "ONE PIECES", "TOPS", "BOTTOMS", "FOOTWEAR", "ACCESSORIES", "HAIR & SKIN", "BODY"];
const BODY_GROUP: usize = GROUPS.len() - 1;
const BODY_PARTS: [&str; 6] =
    ["Chest", "Belly and waist", "Hips and butt", "Legs", "Arms and shoulders", "Neck and back"];

/// The kinds on each tab, in the wardrobe's order. For what the game's own list doesn't have, and for all
/// of it when that list can't be read.
const KINDS_ON: [&[u8]; 7] = [
    &[29, 30],
    &[8, 7, 9],
    &[3, 2, 4, 1, 0, 6],
    &[10, 11, 12, 14, 13],
    &[15, 16],
    &[17, 18, 19, 20, 22, 39, 24, 25, 23, 26, 27, 21, 40, 28],
    &[31, 32, 36, 37, 38],
];

const ACCESSORIES: usize = 5;
/// The line that opens everything she has on.
const WORN: &str = "Wearing Now";
/// Places on the body nothing in the catalog goes to, and what is worn there.
const ELSEWHERE: [(u32, &str); 13] = [
    (0x7A4C_DFC3, "GOGGLES"),
    (0x5FC2_9285, "NECKWEAR"),
    (0xC612_EE21, "ANKLET"),
    (0x5438_003C, "ACCESSORY"),
    (0x8009_30D2, "BODY PIERCING"),
    (0xA0D2_7180, "BACKPACK"),
    (0x3F7F_3587, "BADGE"),
    (0x76F0_E272, "APRON"),
    (0xD26C_92CC, "CAPE"),
    (0x485E_E834, "VEST"),
    (0xE06D_30CE, "COAT"),
    (0x1F46_FAEE, "SWEATER"),
    (0xB26E_035D, "LINGERIE"),
];

fn elsewhere(slot: u32) -> Option<&'static str> {
    ELSEWHERE.iter().find(|e| e.0 == slot).map(|e| e.1)
}

fn group(kind: u8) -> usize {
    KINDS_ON.iter().position(|k| k.contains(&kind)).unwrap_or(ACCESSORIES)
}

fn kind_name(kind: u8) -> &'static str {
    KINDS.iter().find(|k| k.0 == kind).map_or("Other", |k| k.1)
}

/// One garment with its colours: places in `PIECES`.
#[derive(Clone, Debug, PartialEq)]
struct Garment {
    name: &'static str,
    pieces: Vec<usize>,
}

#[derive(Clone, Debug)]
enum Inside {
    Sections(Vec<Section>),
    Garments(Vec<Garment>),
    /// One of `BODY_PARTS`.
    Body(usize),
    /// What she has on, to take it off.
    Worn,
}

/// A line of a list and what it opens.
#[derive(Clone, Debug)]
struct Section {
    name: String,
    inside: Inside,
}

impl Section {
    fn pieces(&self) -> Vec<usize> {
        match &self.inside {
            Inside::Sections(s) => s.iter().flat_map(Section::pieces).collect(),
            Inside::Garments(g) => g.iter().flat_map(|g| g.pieces.iter().copied()).collect(),
            Inside::Body(_) | Inside::Worn => Vec::new(),
        }
    }
}

/// The colours of one garment under one name, garments in the order they come in.
fn garments(pieces: impl IntoIterator<Item = usize>) -> Vec<Garment> {
    let mut out: Vec<Garment> = Vec::new();
    let mut at: HashMap<&str, usize> = HashMap::new();
    for i in pieces {
        let g = *at.entry(PIECES[i].1).or_insert_with(|| {
            out.push(Garment { name: PIECES[i].1, pieces: Vec::new() });
            out.len() - 1
        });
        out[g].pieces.push(i);
    }
    out
}

struct Room {
    name: &'static str,
    model_key: u64,
    since: u64,
    /// Asked for in her menu: here, however far away she is.
    far: bool,
    ped: (usize, u32),
    player: (usize, u32),
    /// The side the player was on when it opened.
    viewer: Vec3,
    held: bool,
    framing: Framing,
    last_tick: u64,
    /// What is on each tab.
    tabs: [Vec<Section>; GROUPS.len()],
    /// Place on the body of each catalog item the game has, and the kind that lives there.
    slots: HashMap<u32, u32>,
    kinds: HashMap<u32, u8>,
    /// Ways to wear an item, read when it is first looked at.
    styles: HashMap<u32, Vec<u32>>,
    /// Tab along the top, the lines opened one after the other, and the chosen line of the open list.
    group: usize,
    path: Vec<usize>,
    line: usize,
    /// In a list of garments: the one shown, its colour, and the way to wear it when one was chosen.
    garment: usize,
    colour: usize,
    style: Option<u32>,
    /// The shirt under it (or over it) is to be hidden or shown, against how it is now. With underwear on
    /// show: what goes over it is on.
    flip: bool,
    /// The last ones hidden, to show again.
    hidden: Vec<Piece>,
    /// What she had on when she came in, what was picked so far, and what she should have on now.
    before: Vec<Piece>,
    picked: Vec<Piece>,
    want: Vec<Piece>,
    /// What was picked when it last was all on her, and what she really has on.
    good: Vec<Piece>,
    worn: Vec<Piece>,
    /// The piece the player is choosing right now.
    newest: Option<Piece>,
    /// What the game makes of the changes, and of having nothing on.
    fit: Fit,
    bare_fit: Fit,
    changed_ms: u64,
    next_put_ms: u64,
    tries: u8,
    trying: bool,
    body_before: Body,
    body: Body,
    /// The body page shows her without clothes, unless `clothed`.
    bare: Option<undress::Bare>,
    clothed: bool,
    note: String,
    save: bool,
    repeat: studio::Repeat,
    /// The pose menu is open: its tab and line.
    posing: Option<pose::At>,
    man: bool,
    /// Her head for the camera, following slowly: a dance must not shake the picture.
    anchor: Option<Vec3>,
}

static PHASE: AtomicU8 = AtomicU8::new(IDLE);
static ROOM: Mutex<Option<Room>> = Mutex::new(None);

fn phase() -> u8 {
    PHASE.load(Ordering::Acquire)
}

pub fn owns_input() -> bool {
    matches!(phase(), OPEN | RELEASE)
}

pub fn has_script_work() -> bool {
    phase() != IDLE
}

fn toast(text: &str) {
    undress::request_toast("CHANGING ROOM", text, 4.0);
}

/// Asked for on her card, or `far` away in her menu. A second press calls it off.
pub fn request(name: &'static str, model_key: u64, far: bool, now: u64) {
    let Ok(mut room) = ROOM.lock() else { return };
    match phase() {
        IDLE => {}
        WAITING if room.as_ref().is_some_and(|r| r.name == name && r.model_key == model_key) => {
            *room = None;
            PHASE.store(IDLE, Ordering::Release);
            toast("Never mind then.");
            return;
        }
        WAITING => {}
        _ => return,
    }
    *room = Some(Room { far, ..Room::new(name, model_key, now) });
    PHASE.store(WAITING, Ordering::Release);
    drop(room);
    if studio::with_player(name, model_key).is_some() {
        if !rva::is_cellphone_active() {
            return; // it opens right away
        }
        toast(&format!("Put your phone away to change {name}'s outfit and body."));
    } else {
        toast(&format!("Message {name} to meet up. The changing room opens when she's with you."));
    }
}

/// She goes by another name from now on.
pub fn renamed(old: &str, new: &'static str, model_key: u64) {
    if let Ok(mut room) = ROOM.lock()
        && let Some(r) = room.as_mut().filter(|r| r.name == old && r.model_key == model_key)
    {
        r.name = new;
    }
}

impl Room {
    fn new(name: &'static str, model_key: u64, now: u64) -> Self {
        Self {
            name,
            model_key,
            since: now,
            far: false,
            ped: (0, 0),
            player: (0, 0),
            viewer: Vec3::default(),
            held: false,
            framing: Framing::default(),
            last_tick: now,
            tabs: Default::default(),
            slots: HashMap::new(),
            kinds: HashMap::new(),
            styles: HashMap::new(),
            group: 0,
            path: Vec::new(),
            line: 0,
            garment: 0,
            colour: 0,
            style: None,
            flip: false,
            hidden: Vec::new(),
            before: Vec::new(),
            picked: Vec::new(),
            want: Vec::new(),
            good: Vec::new(),
            worn: Vec::new(),
            newest: None,
            fit: Fit::default(),
            bare_fit: Fit::default(),
            changed_ms: now,
            next_put_ms: 0,
            tries: 0,
            trying: false,
            body_before: Vec::new(),
            body: Vec::new(),
            bare: None,
            clothed: false,
            note: String::new(),
            save: false,
            repeat: studio::Repeat::default(),
            posing: None,
            man: false,
            anchor: None,
        }
    }

    /// Fills the tabs: first the game's own sections in its order, then whatever they leave out.
    /// `slot_of` gives the place of an item, `None` when the game doesn't have it.
    fn stock(&mut self, slot_of: impl Fn(u32) -> Option<u32>, own: &[wardrobe_live::Section]) {
        let mut at: HashMap<u32, usize> = HashMap::new();
        for (i, p) in PIECES.iter().enumerate() {
            if let Some(slot) = slot_of(p.3) {
                self.slots.insert(p.3, slot);
                self.kinds.entry(slot).or_insert(p.0);
                at.insert(p.3, i);
            }
        }
        let mut left: Vec<bool> = PIECES.iter().map(|p| at.contains_key(&p.3)).collect();
        for top in own {
            let Some(section) = known(top, &at) else { continue };
            let pieces = section.pieces();
            // The tab it goes on is the one most of its pieces belong to.
            let mut votes = [0; GROUPS.len()];
            for &i in &pieces {
                votes[group(PIECES[i].0)] += 1;
                left[i] = false;
            }
            let tab = (0..GROUPS.len()).max_by_key(|&g| votes[g]).unwrap_or(0);
            match section.inside {
                Inside::Sections(parts) => self.tabs[tab].extend(parts),
                _ => self.tabs[tab].push(section),
            }
        }
        for (tab, kinds) in KINDS_ON.iter().enumerate() {
            let more = !self.tabs[tab].is_empty();
            for &kind in *kinds {
                let rest = garments((0..PIECES.len()).filter(|&i| left[i] && PIECES[i].0 == kind));
                if !rest.is_empty() {
                    let name = kind_name(kind);
                    let name = if more { format!("More {name}") } else { name.into() };
                    self.tabs[tab].push(Section { name, inside: Inside::Garments(rest) });
                }
            }
        }
        self.tabs[ACCESSORIES].insert(0, Section { name: WORN.into(), inside: Inside::Worn });
    }

    fn stock_body(&mut self) {
        self.tabs[BODY_GROUP] = (0..BODY_PARTS.len())
            .filter(|&p| !self.sliders_of(p).is_empty())
            .map(|p| Section { name: BODY_PARTS[p].into(), inside: Inside::Body(p) })
            .collect();
    }

    /// The opened line, `None` on the first page.
    fn open(&self) -> Option<&Section> {
        let (last, folders) = self.path.split_last()?;
        self.list_at(folders).get(*last)
    }

    /// The lines behind `path`.
    fn list_at(&self, path: &[usize]) -> &[Section] {
        path.iter().fold(self.tabs[self.group].as_slice(), |list, &i| match list.get(i).map(|s| &s.inside) {
            Some(Inside::Sections(s)) => s,
            _ => &[],
        })
    }

    /// The lines on screen: empty while garments or sliders are.
    fn lines(&self) -> &[Section] {
        self.list_at(&self.path)
    }

    fn garments(&self) -> Option<&[Garment]> {
        match &self.open()?.inside {
            Inside::Garments(g) => Some(g),
            _ => None,
        }
    }

    /// Her controls that have a slider: `(place in BODY, place in body)`.
    fn sliders_of(&self, part: usize) -> Vec<(usize, usize)> {
        BODY.iter()
            .enumerate()
            .filter(|(_, b)| b.1 == BODY_PARTS[part])
            .filter_map(|(i, b)| Some((i, self.body.iter().position(|c| c.0 == b.0)?)))
            .collect()
    }

    fn sliders(&self) -> Option<Vec<(usize, usize)>> {
        match self.open()?.inside {
            Inside::Body(part) => Some(self.sliders_of(part)),
            _ => None,
        }
    }

    fn on_body_page(&self) -> bool {
        self.group == BODY_GROUP
    }

    /// The piece on show, as a place in `PIECES`.
    fn shown(&self) -> Option<usize> {
        let g = self.garments()?.get(self.garment)?;
        g.pieces.get(self.colour).copied()
    }

    /// How a piece would be worn: the chosen style if it has that one, else its usual one.
    fn style_of(&self, piece: usize) -> u32 {
        let p = &PIECES[piece];
        let usual = undress::wear_variant(p.4);
        match self.styles.get(&p.3) {
            Some(all) if !all.is_empty() => {
                self.style.into_iter().chain([usual]).find(|s| all.contains(s)).unwrap_or(all[0])
            }
            _ => self.style.unwrap_or(usual),
        }
    }

    fn kind_at(&self, p: &Piece) -> Option<u8> {
        PIECES_BY_ITEM.get(&p.item).map(|&i| PIECES[i].0).or_else(|| self.kinds.get(&p.slot).copied())
    }

    /// The picked look with the shown piece instead of whatever is in its way.
    fn tried_on(&self, piece: usize) -> Vec<Piece> {
        let p = &PIECES[piece];
        let new = Piece { item: p.3, variant: self.style_of(piece), slot: self.slots[&p.3] };
        let mut out: Vec<Piece> = self
            .picked
            .iter()
            .filter(|w| w.slot != new.slot && !self.kind_at(w).is_some_and(|old| replaces(p.0, old)))
            .copied()
            .collect();
        out.push(new);
        out
    }

    /// The shirt worn under the shown top, or the one over a T-shirt: `(it, whether it shows now)`.
    fn layer(&self) -> Option<(Piece, bool)> {
        let piece = self.shown()?;
        let (kind, slot) = (PIECES[piece].0, self.slots[&PIECES[piece].3]);
        if kind > 4 {
            return None;
        }
        let other = |p: &Piece| self.kind_at(p).filter(|&k| k <= 4 && k != kind && p.slot != slot);
        let look = self.tried_on(piece);
        let worn = look.iter().filter(|p| other(p).is_some());
        // Nearest first: what is under it, then what is over it.
        let on = worn.max_by_key(|p| other(p).map(|k| if k < kind { 10 + k } else { 4 - k })).copied();
        on.map(|p| (p, true)).or_else(|| {
            let h = self.hidden.iter().find(|h| other(h).is_some() && !look.iter().any(|p| p.slot == h.slot))?;
            Some((*h, false))
        })
    }

    /// With underwear on show, what goes over it: `(that, whether she wears it now)`. It comes off to show the
    /// underwear, and can be put on over it or left off.
    fn over(&self) -> (Vec<Piece>, bool) {
        let Some(under) = self.shown().map(|i| PIECES[i].0) else { return (Vec::new(), false) };
        let over = |list: &[Piece]| -> Vec<Piece> {
            list.iter().filter(|p| self.kind_at(p).is_some_and(|k| hides(k, under))).copied().collect()
        };
        let on = over(&self.picked);
        if on.is_empty() { (over(&self.hidden), false) } else { (on, true) }
    }

    fn word(&self, p: &Piece) -> &'static str {
        match (self.kind_at(p), elsewhere(p.slot)) {
            (None, Some(word)) => word,
            (kind, _) => word(kind, PIECES_BY_ITEM.get(&p.item).map_or("", |&i| PIECES[i].1)),
        }
    }

    /// Her own body, or something nobody knows: it stays on.
    fn hers(&self, p: &Piece) -> bool {
        match self.kind_at(p) {
            Some(31..=38) => !PIECES_BY_ITEM.contains_key(&p.item),
            Some(_) => false,
            None => elsewhere(p.slot).is_none(),
        }
    }

    /// Everything she has on that can come off, accessories first. `None` when that list isn't open.
    fn wearing(&self) -> Option<Vec<Piece>> {
        if !matches!(self.open()?.inside, Inside::Worn) {
            return None;
        }
        // Also what the game keeps on her by itself.
        let own = self.worn.iter().filter(|w| self.fit.insists(w.item) && !self.picked.iter().any(|p| p.item == w.item));
        let mut all: Vec<Piece> = self.fit.goes(&self.picked);
        all.extend(own);
        all.retain(|p| !self.hers(p) && !matches!(self.kind_at(p), Some(31..=38)));
        all.sort_by_key(|p| match self.kind_at(p) {
            Some(k) => {
                let tab = group(k);
                let at = KINDS_ON.get(tab).and_then(|all| all.iter().position(|&x| x == k)).unwrap_or(0);
                (tab != ACCESSORIES, tab, at)
            }
            None => (false, ACCESSORIES, usize::MAX),
        });
        Some(all)
    }

    /// A worn piece on the list: its name when it has one, else what it is.
    fn label(&self, p: &Piece) -> String {
        if let Some(&i) = PIECES_BY_ITEM.get(&p.item) {
            let (name, colour) = (PIECES[i].1, PIECES[i].2);
            return if colour.is_empty() { name.into() } else { format!("{name}, {colour}") };
        }
        let word = self.word(p);
        word[..1].to_owned() + &word[1..].to_lowercase()
    }

    /// What the button for taking something off is about: on a garment what is there now or in its way, in a
    /// list what she wears of the chosen line.
    fn removable(&self) -> Option<Piece> {
        if let Some(all) = self.wearing() {
            return all.get(self.line).copied();
        }
        let lines = self.lines();
        let (items, kind): (Vec<usize>, Option<u8>) = match self.shown() {
            Some(i) => (vec![i], Some(PIECES[i].0)),
            None => (lines.get(self.line)?.pieces(), None),
        };
        let slots: HashSet<u32> = items.iter().map(|&i| self.slots[&PIECES[i].3]).collect();
        let items: HashSet<u32> = items.iter().map(|&i| PIECES[i].3).collect();
        let rank = |p: &Piece| {
            let there = self.kind_at(p)?;
            if self.hers(p) {
                None
            } else if items.contains(&p.item) {
                Some(0)
            } else if slots.contains(&p.slot) {
                Some(1)
            } else if kind == Some(there) {
                Some(2)
            } else {
                kind.is_some_and(|k| replaces(k, there)).then_some(3)
            }
        };
        self.picked.iter().filter_map(|p| Some((rank(p)?, p))).min_by_key(|x| x.0).map(|x| *x.1)
    }

    fn take_off(&mut self) {
        if let Some(p) = self.removable() {
            self.fit.removed(p.item);
            // What the game took off for it is not to come back on by itself.
            self.prune();
            self.picked.retain(|w| w.item != p.item);
            self.newest = None;
            self.settle();
            if let Some(left) = self.wearing() {
                self.line = self.line.min(left.len().saturating_sub(1));
            }
        }
    }

    /// The game has the last word on what goes together: what gave way to something newer is not picked any
    /// more. Her hair and skin are, for when the other thing is gone again.
    fn prune(&mut self) {
        let goes = self.fit.goes(&self.picked);
        let picked = std::mem::take(&mut self.picked);
        self.picked = picked.into_iter().filter(|p| goes.contains(p) || self.hers(p)).collect();
    }

    /// The shown piece goes on her now.
    fn choose(&mut self) {
        let Some(piece) = self.shown() else { return };
        let p = Piece { item: PIECES[piece].3, variant: self.style_of(piece), slot: self.slots[&PIECES[piece].3] };
        if self.newest != Some(p) {
            self.fit.chosen(p);
            self.newest = Some(p);
        }
    }

    /// The game doesn't put it on her: back to what she had on before that.
    fn give_up(&mut self, off: &[Piece], on: &[Piece]) {
        self.tries = 0;
        if let Some(n) = self.newest.take().filter(|n| on.iter().any(|p| p.item == n.item)) {
            if self.picked.iter().any(|p| p.item == n.item) {
                self.picked = self.good.clone();
            }
            (self.want, self.save) = (self.picked.clone(), false);
            self.note = "That one doesn't fit her.".into();
        } else {
            self.fit.accept(off, on);
        }
    }

    /// She wears what is picked, and nothing is being tried on.
    fn settle(&mut self) {
        self.want = self.picked.clone();
        (self.flip, self.trying) = (self.over().1, false);
        self.note.clear();
    }

    fn with_choice(&self) -> Vec<Piece> {
        let Some(piece) = self.shown() else { return self.picked.clone() };
        let mut look = self.tried_on(piece);
        let (over, _) = self.over();
        look.retain(|w| !over.contains(w));
        if self.flip {
            look.extend(over);
        }
        match self.layer().filter(|_| self.flip) {
            Some((p, true)) => look.retain(|w| *w != p),
            Some((p, false)) => look.push(p),
            None => {}
        }
        look
    }

    /// Opens the garments at the one she has on.
    fn find_worn(&mut self) {
        (self.garment, self.colour, self.style, self.flip) = (0, 0, None, false);
        let at = self.garments().and_then(|all| {
            all.iter().enumerate().find_map(|(g, x)| {
                let c = x.pieces.iter().position(|&i| self.has_on(i).is_some())?;
                Some((g, c, self.has_on(x.pieces[c])))
            })
        });
        if let Some((g, c, style)) = at {
            (self.garment, self.colour, self.style) = (g, c, style);
        }
    }

    fn moved(&mut self, now: u64) {
        self.trying = self.garments().is_some();
        self.changed_ms = now;
        self.note.clear();
    }

    fn step(&mut self, dir: usize, now: u64) {
        let onward = dir % 2 == 1;
        let next = |at: usize, n: usize| if onward { (at + 1) % n } else { (at + n - 1) % n };
        if let Some(sliders) = self.sliders() {
            if dir < 2 {
                self.line = next(self.line, sliders.len());
            } else {
                let v = &mut self.body[sliders[self.line].1].1;
                *v = (*v + if onward { BODY_STEP } else { -BODY_STEP }).clamp(BODY_RANGE.0, BODY_RANGE.1);
            }
            self.note.clear();
        } else if let Some(piece) = self.shown() {
            if dir < 2 {
                let Some(all) = self.styles.get(&PIECES[piece].3).filter(|s| s.len() > 1) else { return };
                let at = all.iter().position(|&s| s == self.style_of(piece)).unwrap_or(0);
                // Up is the next one, as in the wardrobe.
                self.style = Some(all[(at + if dir == 0 { 1 } else { all.len() - 1 }) % all.len()]);
            } else {
                // Past the last colour comes the next garment.
                let n = self.garments().unwrap_or_default()[self.garment].pieces.len();
                if self.colour + 1 < n && onward {
                    self.colour += 1;
                } else if self.colour > 0 && !onward {
                    self.colour -= 1;
                } else {
                    self.turn_page(onward);
                    if !onward {
                        self.colour = self.garments().unwrap_or_default()[self.garment].pieces.len() - 1;
                    }
                }
            }
            self.moved(now);
        } else if let Some(n) = self.wearing().map(|all| all.len()) {
            if dir < 2 && n > 0 {
                self.line = next(self.line, n);
            }
            self.note.clear();
        } else if dir < 2 && !self.lines().is_empty() {
            self.line = next(self.line, self.lines().len());
            self.note.clear();
        }
    }

    fn turn_page(&mut self, onward: bool) {
        let n = self.garments().map_or(1, <[Garment]>::len);
        (self.garment, self.colour) = ((self.garment + if onward { 1 } else { n - 1 }) % n, 0);
        // The next one is to be seen first.
        self.flip = false;
    }

    /// The buttons beside the tabs: another tab, or between garments the next one.
    fn switch(&mut self, onward: bool, now: u64) {
        if self.shown().is_some() {
            self.turn_page(onward);
            self.moved(now);
        } else if self.path.is_empty() {
            self.group = (self.group + if onward { 1 } else { GROUPS.len() - 1 }) % GROUPS.len();
            (self.line, self.tries) = (0, 0);
            self.note.clear();
        }
    }

    /// Up one page: what was only tried on comes off again.
    fn go_back(&mut self) {
        self.want = self.picked.clone();
        self.newest = None;
        (self.trying, self.flip, self.style) = (false, false, None);
        self.line = self.path.pop().unwrap_or(0);
        self.note.clear();
    }

    fn pick(&mut self, now: u64) {
        if let Some(piece) = self.shown() {
            if self.settled() {
                // On what she wears already the button takes it off.
                self.fit.removed(PIECES[piece].3);
                self.prune();
                self.picked.retain(|w| w.item != PIECES[piece].3);
                self.newest = None;
            } else {
                self.choose();
                let (over, on) = self.over();
                if on && !self.flip {
                    self.hidden = over;
                } else if let Some((p, true)) = self.layer().filter(|_| self.flip) {
                    self.hidden = vec![p];
                }
                self.picked = self.with_choice();
                self.prune();
            }
            self.settle();
        } else if self.wearing().is_some() {
            self.take_off();
        } else if self.line < self.lines().len() {
            self.path.push(self.line);
            self.line = 0;
            self.note.clear();
            if self.garments().is_some() {
                self.find_worn();
                self.moved(now);
            }
        }
    }

    fn flip_layer(&mut self, now: u64) {
        if self.layer().is_some() || !self.over().0.is_empty() {
            self.flip = !self.flip;
            self.moved(now);
        }
    }

    /// The style she has a piece on in.
    fn has_on(&self, piece: usize) -> Option<u32> {
        let p = &PIECES[piece];
        self.picked.iter().find(|w| w.item == p.3).map(|w| undress::wear_variant(w.variant))
    }

    /// What is on show is exactly what she wears.
    fn settled(&self) -> bool {
        self.flip == self.over().1 && self.shown().is_some_and(|i| self.has_on(i) == Some(self.style_of(i)))
    }

    fn view(&self) -> View {
        let pad = !crate::is_kbm_input_active();
        if let Some(at) = self.posing {
            let mut v = pose::menu_view(at, self.man, self.name, pose::choice());
            v.prompts.insert(0, studio::light_prompt());
            return View { pad, note: self.note.clone(), ..v };
        }
        let mut v = self.page();
        v.pad = pad;
        if self.path.is_empty() {
            v.prompts.insert(0, studio::light_prompt());
        }
        v.prompts.insert(0, Prompt { text: "POSE".into(), pad: "LT", key: "T" });
        v
    }

    fn page(&self) -> View {
        let mut v = View { note: self.note.clone(), ..View::default() };
        let prompt = |text: &str, pad, key| Prompt { text: text.into(), pad, key };
        let up = self.path.len().checked_sub(1).map(|n| &self.path[..n]);
        v.title = self.open().map_or("WARDROBE".into(), |s| s.name.to_uppercase());
        v.above = match up {
            Some([.., last]) => self.list_at(&self.path[..self.path.len() - 2])[*last].name.to_uppercase(),
            Some([]) => GROUPS[self.group].into(),
            None => String::new(),
        };
        v.row = self.line;
        if let Some(sliders) = self.sliders() {
            v.rows = sliders
                .iter()
                .map(|&(b, i)| {
                    let t = (self.body[i].1 - BODY_RANGE.0) / (BODY_RANGE.1 - BODY_RANGE.0);
                    Row { name: BODY[b].2.into(), on: false, slider: Some(t) }
                })
                .collect();
            v.prompts = vec![prompt("LESS / MORE", "< >", "< >")];
            v.prompts.extend(self.clothes_prompt());
            v.prompts.push(prompt("BACK", "B", "BKSP"));
            return v;
        }
        if let Some(all) = self.wearing() {
            let row = |name: String, on| Row { name, on, slider: None };
            v.rows = all.iter().map(|p| row(self.label(p), true)).collect();
            if let Some(p) = all.get(self.line) {
                v.prompts.push(prompt(&format!("REMOVE {}", self.word(p)), "X", "F"));
            } else {
                v.rows.push(row("Nothing to take off".into(), false));
            }
            v.prompts.push(prompt("BACK", "B", "BKSP"));
            return v;
        }
        if let (Some(all), Some(piece)) = (self.garments(), self.shown()) {
            let g = &all[self.garment];
            v.item = g.name.to_uppercase();
            v.count = (self.garment + 1, all.len());
            v.colour = self.colour;
            v.colour_name = PIECES[piece].2.to_uppercase();
            v.swatches =
                g.pieces.iter().map(|&i| Swatch { name: PIECES[i].2, on: self.has_on(i).is_some() }).collect();
            v.wearing = Some(self.settled());
            if all.len() > 1 {
                v.prompts.push(prompt("NEXT", "LB RB", "Q E"));
            }
            if let Some(styles) = self.styles.get(&PIECES[piece].3).filter(|s| s.len() > 1) {
                let at = styles.iter().position(|&s| s == self.style_of(piece)).unwrap_or(0);
                v.prompts.push(prompt(&format!("WEAR STYLE ({}/{})", at + 1, styles.len()), DPAD, DPAD));
            }
            if let Some((p, shows)) = self.layer() {
                let does = if shows { "HIDE" } else { "SHOW" };
                v.prompts.push(prompt(&format!("{does} {} ({}/2)", self.word(&p), 1 + self.flip as u8), "Y", "R"));
            }
            let (over, on) = self.over();
            let outer = match over.as_slice() {
                [one] => self.word(one),
                _ => "CLOTHES",
            };
            if !over.is_empty() {
                let (does, n) = if self.flip { ("WITHOUT", 2) } else { ("UNDER", 1) };
                v.prompts.push(prompt(&format!("{does} {outer} ({n}/2)"), "Y", "R"));
            }
            if let Some(p) = self.removable() {
                v.prompts.push(prompt(&format!("REMOVE {}", self.word(&p)), "X", "F"));
            }
            if !self.settled() {
                let how = match (over.is_empty(), self.flip) {
                    (true, _) => "WEAR".to_owned(),
                    (_, true) => format!("WEAR UNDER {outer}"),
                    (_, false) if on => format!("WEAR WITHOUT {outer}"),
                    _ => "WEAR".to_owned(),
                };
                v.prompts.push(prompt(&how, "A", "ENTER"));
            }
            v.prompts.push(prompt("BACK", "B", "BKSP"));
            return v;
        }
        v.rows = self
            .lines()
            .iter()
            .map(|s| Row {
                name: s.name.clone(),
                on: matches!(s.inside, Inside::Worn) || s.pieces().into_iter().any(|i| self.has_on(i).is_some()),
                slider: None,
            })
            .collect();
        if self.path.is_empty() {
            v.prompts.push(prompt("CAMERA HEIGHT", "LS", "Z X"));
            v.beside = self.name.to_uppercase();
            v.tabs = GROUPS.to_vec();
            v.tab = self.group;
            v.prompts.push(prompt("UNDO ALL", "Y", "R"));
        }
        if self.on_body_page() {
            v.prompts.extend(self.clothes_prompt());
        } else if let Some(p) = self.removable() {
            v.prompts.push(prompt(&format!("REMOVE {}", self.word(&p)), "X", "F"));
        }
        v.prompts.push(prompt("SELECT", "A", "ENTER"));
        v.prompts.push(prompt(if self.path.is_empty() { "EXIT" } else { "BACK" }, "B", "BKSP"));
        v
    }

    fn clothes_prompt(&self) -> Option<Prompt> {
        let text = if self.clothed { "HIDE CLOTHES" } else { "SHOW CLOTHES" };
        self.bare.map(|_| Prompt { text: text.into(), pad: "X", key: "F" })
    }
}

/// The part of the game's section that is in the catalog; `None` when nothing is.
fn known(s: &wardrobe_live::Section, at: &HashMap<u32, usize>) -> Option<Section> {
    let own: Vec<usize> = s.items.iter().filter_map(|i| at.get(i).copied()).collect();
    let mut parts: Vec<Section> = s.parts.iter().filter_map(|p| known(p, at)).collect();
    let first = own.first().copied().or_else(|| parts.first()?.pieces().first().copied())?;
    let name = if s.name.is_empty() { kind_name(PIECES[first].0).into() } else { s.name.clone() };
    let own = (!own.is_empty()).then(|| Inside::Garments(garments(own)));
    let inside = match own {
        Some(g) if parts.is_empty() => g,
        Some(g) => {
            parts.push(Section { name: name.clone(), inside: g });
            Inside::Sections(parts)
        }
        None => Inside::Sections(parts),
    };
    Some(Section { name, inside })
}

fn close(text: &str) {
    PHASE.store(RELEASE, Ordering::Release);
    fitting_panel::hide();
    if !text.is_empty() {
        toast(text);
    }
}

/// Every frame, before the other button handling.
pub fn tick(now: u64, scene_active: bool, input: &Input) {
    match phase() {
        OPEN => {}
        WAITING => {
            let Ok(room) = ROOM.lock() else { return };
            let Some((name, key, since)) = room.as_ref().map(|r| (r.name, r.model_key, r.since)) else { return };
            drop(room);
            // Matched here: the script pump holds the natives lock and must not wait for the companion's.
            let ped = studio::with_player(name, key).and_then(|p| Some((p, entity_handle(p)?))).unwrap_or((0, 0));
            let Ok(mut room) = ROOM.lock() else { return };
            if !strangers::enabled() || now.saturating_sub(since) > WAIT_LIMIT_MS {
                *room = None;
                PHASE.store(IDLE, Ordering::Release);
            } else if let Some(r) = room.as_mut() {
                r.ped = ped;
            }
            return;
        }
        _ => return,
    }
    let companion = crate::bootycall::active_companion_ped();
    let Ok(mut guard) = ROOM.lock() else { return };
    let Some(r) = guard.as_mut() else { return };
    let gone = !studio::same(r.ped)
        || !studio::same(r.player)
        || rva::is_ped_dead_or_dying(r.ped.0)
        || rva::is_ped_dead_or_dying(r.player.0)
        || companion != Some(r.ped.0);
    if gone || !studio::calm(scene_active) {
        r.save = false;
        close("The changing room closed. Nothing was saved.");
        return;
    }
    let dt = (now.saturating_sub(r.last_tick) as f32 / 1000.0).min(0.1);
    r.last_tick = now;
    r.framing = studio::turned(r.framing, input, dt);
    let steps = r.repeat.steps(input.dir, now);
    for d in (0..4).filter(|&d| steps[d]) {
        if r.posing.is_some() { pose::menu_step(&mut r.posing, r.man, d) } else { r.step(d, now) }
    }
    if input.light {
        studio::next_light();
    }
    r.anchor = studio::follow(r.anchor, studio::head(r.ped.0), dt);
    if input.pose {
        r.posing = if r.posing.is_some() { None } else { Some(pose::choice().base) };
    }
    if r.posing.is_some() {
        pose::menu_input(&mut r.posing, input);
        fitting_panel::show(r.view());
        return;
    }
    if input.prev_tab || input.next_tab {
        r.switch(input.next_tab, now);
    }
    if input.pick {
        r.pick(now);
    }
    if input.off && r.on_body_page() {
        (r.clothed, r.tries) = (!r.clothed, 0);
        r.bare_fit = Fit::default();
    } else if input.off {
        r.take_off();
    }
    if input.layer && r.path.is_empty() {
        r.save = false;
        r.tries = 0;
        close("She keeps the look she came in with.");
        return;
    } else if input.layer {
        r.flip_layer(now);
    }
    if input.back && !r.path.is_empty() {
        r.go_back();
    } else if input.back && !r.save {
        // The pump saves once she really has on what was picked.
        r.want = r.picked.clone();
        r.newest = None;
        (r.trying, r.tries) = (false, 0);
        r.save = true;
        r.note = "Saving...".into();
    }
    if r.trying && now.saturating_sub(r.changed_ms) >= TRY_DELAY_MS {
        r.choose();
        r.want = r.with_choice();
        r.trying = false;
    }
    fitting_panel::show(r.view());
}

/// Native camera hook: she stands in the free part of the screen, right of the panel.
pub fn camera() -> Option<(Vec3, Vec3, f32)> {
    if phase() != OPEN {
        return None;
    }
    let (ped, player, viewer, framing, anchor) = {
        let g = ROOM.try_lock().ok()?;
        let r = g.as_ref()?;
        (r.ped, r.player, r.viewer, r.framing, r.anchor)
    };
    if !studio::same(ped) || !studio::same(player) {
        return None;
    }
    let (pos, at) = studio::frame(anchor.or_else(|| studio::head(ped.0))?, viewer, framing)?;
    let to = at.sub(pos);
    let flat = to.x.hypot(to.y);
    let left = Vec3::new(-to.y / flat, to.x / flat, 0.0).scale(0.16 * framing.dist());
    Some((pos.add(left), at.add(left), studio::FOV))
}

/// Script thread, under the natives lock.
pub fn pump_script_thread_locked(now: u64) {
    match phase() {
        WAITING => begin(now),
        OPEN => dress(now),
        RELEASE => {
            let Ok(mut guard) = ROOM.lock() else { return };
            if let Some(r) = guard.as_mut() {
                if !r.save && studio::same(r.ped) {
                    if now < r.next_put_ms {
                        return;
                    }
                    body_back(r);
                    // The last thing tried on may still be going on: her own look goes on after it.
                    let (off, on) = strangers::look_steps(&undress::worn_pieces(r.ped.0), &r.before);
                    if !(off.is_empty() && on.is_empty()) && r.tries < 12 {
                        r.next_put_ms = now + if put(r.ped.0, &off, &on).is_ok() { 700 } else { 150 };
                        r.tries += 1;
                        return;
                    }
                }
                pose::release_locked();
                undress::free_outfit(r.ped.0);
            }
            *guard = None;
            PHASE.store(IDLE, Ordering::Release);
        }
        _ => {}
    }
}

fn body_back(r: &Room) {
    crate::body::set(r.ped.0, &r.body_before);
}

fn put(ped: usize, off: &[Piece], on: &[Piece]) -> Result<(), u8> {
    for p in on {
        unsafe { undress::allow_piece_locked(p.item, undress::wear_variant(p.variant)) };
    }
    unsafe { undress::apply_contact_outfit_locked(ped, off, on) }
}

fn begin(now: u64) {
    if studio::owns_input() || crate::person_menu::owns_input() || !studio::calm(crate::SCENE_ACTIVE.load(Ordering::Acquire)) {
        return;
    }
    let Ok(mut guard) = ROOM.lock() else { return };
    let Some(r) = guard.as_mut() else { return };
    // Look twice a second, not on every pump.
    if now < r.next_put_ms {
        return;
    }
    r.next_put_ms = now + 500;
    let ped = r.ped.0;
    let Some(player) = rva::local_player_ped().filter(|&p| is_ped_live(p) && rva::is_protagonist_ped(p)) else { return };
    if !studio::same(r.ped)
        || rva::is_ped_dead_or_dying(ped)
        || rva::is_ped_dead_or_dying(player)
        || rva::ped_current_vehicle(ped).is_some()
        || rva::ped_current_vehicle(player).is_some()
        || undress::is_outfit_in_use(ped)
        || strangers::is_dressing()
    {
        return;
    }
    let (Some(ph), Some((head, viewer))) = (entity_handle(player), studio::heads(ped, player)) else { return };
    if !r.far && head.dist(viewer) > studio::MAX_START_DIST {
        return;
    }
    let worn = undress::worn_pieces(ped);
    // The place read from the item list has to agree with the place of what she has on.
    let known: Vec<bool> = worn.iter().filter_map(|p| Some(rva::item_slot(p.item)? == p.slot)).collect();
    if !crate::adults::is_confirmed(ped) || known.is_empty() || known.contains(&false) {
        tracing::warn!("intimacy/fitting: refused: {} pieces worn, places agree: {known:?}", worn.len());
        *guard = None;
        PHASE.store(IDLE, Ordering::Release);
        drop(guard);
        toast("The changing room can't open for her on this game version.");
        return;
    }
    let own = wardrobe_live::sections();
    r.stock(rva::item_slot, &own);
    if r.slots.is_empty() {
        *guard = None;
        PHASE.store(IDLE, Ordering::Release);
        return;
    }
    r.player = (player, ph);
    r.man = rva::is_ped_male_human(ped);
    pose::meet(r.man);
    r.viewer = viewer;
    r.framing = studio::clear_framing(head, viewer).unwrap_or_default();
    (r.before, r.good, r.picked, r.want, r.worn) = (worn.clone(), worn.clone(), worn.clone(), worn.clone(), worn);
    // Only the player changes her clothes in here.
    undress::hold_outfit(ped);
    r.body = crate::body::read(ped);
    r.body_before = r.body.clone();
    r.stock_body();
    r.bare = undress::bare_of(ped, r.man);
    (r.since, r.last_tick, r.next_put_ms) = (now, now, 0);
    tracing::info!(
        "intimacy/fitting: open for {}: {} pieces, {} body controls, the game's own list: {:?}",
        r.name,
        r.slots.len(),
        r.body.len(),
        own.iter().map(|s| (s.name.as_str(), s.parts.len(), s.items.len())).collect::<Vec<_>>()
    );
    PHASE.store(OPEN, Ordering::Release);
    unsafe { rva::task_turn_ped_to_face_entity_locked(ped, player, studio::TURN_TASK_MS) };
}

fn dress(now: u64) {
    let Ok(mut guard) = ROOM.lock() else { return };
    let Some(r) = guard.as_mut() else { return };
    if !studio::same(r.ped) {
        return;
    }
    let ped = r.ped.0;
    studio::light_locked(ped, r.viewer, r.framing, r.anchor);
    if !r.held && now.saturating_sub(r.since) > studio::TURN_MS {
        pose::hold_locked(ped);
        r.held = true;
    }
    if let Some(note) = pose::pump_locked(now) {
        r.note = note;
    }
    if now < r.next_put_ms {
        return;
    }
    if let Some(piece) = r.shown() {
        r.styles.entry(PIECES[piece].3).or_insert_with(|| wardrobe_live::styles(PIECES[piece].3));
    }
    crate::body::set(ped, &r.body);
    r.next_put_ms = now + 60;
    let worn = undress::worn_pieces(ped);
    // Only to look at while the sliders are open: what she wears stays as it was picked.
    let bare = r.bare.filter(|_| r.on_body_page() && !r.clothed && !r.save);
    let ((off, on), newest) = if let Some(b) = bare {
        r.fit.drop_question();
        r.bare_fit.learn(&worn);
        (r.bare_fit.steps(&worn, &undress::bare_look(b, &r.fit.goes(&r.picked))), None)
    } else {
        r.bare_fit.drop_question();
        if r.fit.learn(&worn) {
            r.prune();
        }
        (r.fit.steps(&worn, &r.want), r.newest)
    };
    r.worn.clone_from(&worn);
    if off.is_empty() && on.is_empty() {
        r.tries = 0;
        if bare.is_none() && !r.trying && r.newest.is_none_or(|n| r.picked.contains(&n)) {
            r.good = r.picked.clone();
        }
        if r.save {
            let changed: Body = r
                .body
                .iter()
                .filter(|c| r.body_before.iter().any(|b| b.0 == c.0 && (b.1 - c.1).abs() > 0.002))
                .copied()
                .collect();
            let (name, key, handle) = (r.name, r.model_key, r.ped.1);
            drop(guard);
            finish(name, key, ped, handle, worn, changed);
        }
        return;
    }
    if r.tries >= 5 && bare.is_some() {
        return; // as far as the game lets it
    }
    if r.tries >= 5 {
        r.give_up(&off, &on);
        return;
    }
    match put(ped, &off, &on) {
        Ok(()) => {
            let fit = if bare.is_some() { &mut r.bare_fit } else { &mut r.fit };
            fit.asked(worn, off, on, newest);
            r.tries += 1;
            r.next_put_ms = now + 700;
        }
        Err(3) => r.next_put_ms = now + 120, // still busy with the last change
        Err(e) => {
            tracing::warn!("intimacy/fitting: outfit request error={e}");
            r.tries += 1;
            r.next_put_ms = now + 300;
        }
    }
}

fn finish(name: &'static str, key: u64, ped: usize, handle: u32, worn: Vec<Piece>, changed: Body) {
    // Controls changed on an earlier visit stay, unless they were changed again now.
    let mut body = strangers::saved_look(name, key).map(|l| l.1).unwrap_or_default();
    body.retain(|b| !changed.iter().any(|c| c.0 == b.0));
    body.extend(changed);
    let look = worn.clone();
    let ok = strangers::save_look(name, key, worn, body.clone());
    if ok {
        crate::body::keep(ped, handle, body, look);
        close(&format!("{name}'s look is saved. She wears it every time from now on."));
    } else if let Ok(mut g) = ROOM.lock()
        && let Some(r) = g.as_mut()
    {
        r.save = false;
        r.note = "That didn't save. Check the Strangers folder.".into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(item: u32) -> Option<u32> {
        // One place per kind is enough here.
        PIECES_BY_ITEM.get(&item).map(|&i| 100 + PIECES[i].0 as u32)
    }

    /// Everything she has a slider for, at `v`.
    fn controls(v: f32) -> Body {
        BODY.iter().map(|b| (b.0, v)).collect()
    }

    fn room() -> Room {
        let mut r = Room::new("Rosie", 1, 0);
        r.body = controls(0.0);
        r.stock(slot, &[]);
        r.stock_body();
        r
    }

    fn open(r: &mut Room, kind: u8) {
        while !r.path.is_empty() {
            r.go_back();
        }
        r.group = group(kind);
        r.line = r.lines().iter().position(|s| s.name == kind_name(kind)).unwrap();
        r.pick(0);
        assert!(r.shown().is_some());
    }

    fn wear(r: &mut Room, kind: u8, garment: usize) {
        open(r, kind);
        (r.garment, r.colour, r.style) = (garment, 0, None);
        r.pick(0);
    }

    fn kinds(r: &Room) -> Vec<u32> {
        let mut v: Vec<u32> = r.picked.iter().map(|p| p.slot).collect();
        v.sort();
        v
    }

    fn items(kind: u8, n: usize) -> Vec<u32> {
        PIECES.iter().filter(|p| p.0 == kind).take(n).map(|p| p.3).collect()
    }

    #[test]
    fn a_dress_replaces_top_and_trousers_and_back() {
        let mut r = room();
        r.picked = vec![Piece { item: 5, variant: 0, slot: 7 }]; // her head: never touched
        wear(&mut r, 0, 1);
        wear(&mut r, 10, 1);
        wear(&mut r, 15, 2);
        assert_eq!(kinds(&r), [7, 100, 110, 115]);
        wear(&mut r, 8, 1);
        assert_eq!(kinds(&r), [7, 108, 115]);
        wear(&mut r, 0, 3);
        assert_eq!(kinds(&r), [7, 100, 115]);
        r.pick(0);
        assert_eq!(kinds(&r), [7, 115], "the same button takes it off");
    }

    #[test]
    fn nothing_from_the_catalog_is_lost_or_listed_twice() {
        let own = wardrobe_live::Section {
            name: "Tops".into(),
            parts: vec![wardrobe_live::Section {
                name: "Hoodies".into(),
                items: items(3, 20).into_iter().rev().collect(),
                parts: vec![],
            }],
            ..Default::default()
        };
        for own in [vec![], vec![own]] {
            let mut r = Room::new("Rosie", 1, 0);
            r.stock(slot, &own);
            let mut all: Vec<usize> = r.tabs.iter().flatten().flat_map(Section::pieces).collect();
            all.sort();
            assert_eq!(all, (0..PIECES.len()).collect::<Vec<_>>());
        }
    }

    #[test]
    fn the_games_own_sections_come_first_in_its_order() {
        let part = |name: &str, items, parts| wardrobe_live::Section { name: name.into(), items, parts };
        let mut hoodies = items(3, 30);
        hoodies.reverse();
        let shirts = part("Shirts", vec![], vec![part("Dress", items(1, 4), vec![]), part("Unknown", vec![1], vec![])]);
        let own = [
            part("Outfits", vec![1, 2, 3], vec![]),
            part("Tops", vec![], vec![part("Pullovers", hoodies.clone(), vec![]), shirts]),
        ];
        let mut r = Room::new("Rosie", 1, 0);
        r.stock(slot, &own);
        r.group = 2;
        let names: Vec<&str> = r.lines().iter().map(|s| s.name.as_str()).take(3).collect();
        assert_eq!(names, ["Pullovers", "Shirts", "More Hoodies"]);
        r.pick(0);
        assert_eq!(PIECES[r.shown().unwrap()].3, hoodies[0]);
        assert_eq!((r.view().above, r.view().title), ("TOPS".into(), "PULLOVERS".into()));
        r.go_back();
        r.line = 1;
        r.pick(0);
        assert_eq!(r.lines().len(), 1, "sections with nothing in them are left out");
        r.pick(0);
        assert_eq!((r.view().above, r.view().title), ("SHIRTS".into(), "DRESS".into()));
        r.go_back();
        r.go_back();
        assert_eq!((r.path.len(), r.line), (0, 1));
    }

    #[test]
    fn the_catalog_has_nothing_from_a_childs_wardrobe() {
        assert!(PIECES.iter().all(|p| crate::adults_table::CHILD_ITEMS.binary_search(&p.3).is_err()));
    }

    #[test]
    fn trying_on_is_undone_by_going_back() {
        let mut r = room();
        wear(&mut r, 0, 1);
        let picked = r.picked.clone();
        r.step(3, 10);
        r.want = r.with_choice();
        assert_ne!(r.want, picked);
        r.go_back();
        assert_eq!(r.want, picked);
        r.pick(0);
        assert_eq!((r.garment, r.colour), (1, 0), "back on what she has on");
    }

    #[test]
    fn wear_styles_go_round_and_are_kept() {
        let mut r = room();
        open(&mut r, 3);
        let (piece, base) = (r.shown().unwrap(), r.style_of(r.shown().unwrap()));
        r.styles.insert(PIECES[piece].3, vec![base, 71, 72]);
        r.pick(0);
        assert!(r.settled());
        r.step(0, 0);
        assert!(!r.settled());
        assert!(r.view().prompts.iter().any(|p| p.text == "WEAR STYLE (2/3)"));
        r.pick(0);
        assert_eq!(r.picked.len(), 1);
        assert_eq!(r.picked[0].variant, 71);
        r.go_back();
        r.pick(0);
        assert_eq!(r.style_of(piece), 71, "opens in the style she wears");
        r.step(1, 0);
        r.step(1, 0);
        assert_eq!(r.style_of(piece), 72);
    }

    #[test]
    fn the_shirt_under_a_hoodie_hides_and_shows() {
        let mut r = room();
        wear(&mut r, 0, 1);
        wear(&mut r, 3, 1);
        assert_eq!(kinds(&r), [100, 103]);
        r.flip_layer(0);
        assert!(r.view().prompts.iter().any(|p| p.text.starts_with("HIDE T") && p.text.ends_with("(2/2)")));
        r.pick(0);
        assert_eq!(kinds(&r), [103]);
        r.flip_layer(0);
        assert!(r.view().prompts.iter().any(|p| p.text.starts_with("SHOW T")));
        r.pick(0);
        assert_eq!(kinds(&r), [100, 103]);
        // From the T-shirt it is the hoodie that hides.
        open(&mut r, 0);
        assert!(r.view().prompts.iter().any(|p| p.text == "HIDE HOODIE (1/2)"));
        r.flip_layer(0);
        r.go_back();
        assert_eq!(kinds(&r), [100, 103], "only tried");
    }

    #[test]
    fn left_and_right_walk_through_every_colour_of_every_garment() {
        let mut r = room();
        open(&mut r, 3);
        let n = items(3, usize::MAX).len();
        let mut seen: Vec<usize> = (0..n).map(|_| { r.step(3, 0); r.shown().unwrap() }).collect();
        let last = *seen.last().unwrap();
        r.step(2, 0);
        assert_eq!(r.shown().unwrap(), seen[n - 2]);
        r.step(3, 0);
        assert_eq!(r.shown().unwrap(), last);
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), n);
    }

    #[test]
    fn every_kind_and_every_slider_is_on_exactly_one_tab() {
        for &(kind, name) in KINDS {
            assert_eq!(KINDS_ON.iter().flat_map(|k| k.iter()).filter(|&&k| k == kind).count(), 1, "{name}");
        }
        let r = room();
        assert!(r.tabs.iter().all(|t| !t.is_empty()));
        assert_eq!((0..BODY_PARTS.len()).map(|p| r.sliders_of(p).len()).sum::<usize>(), BODY.len());
        let names: HashSet<&str> = BODY.iter().map(|b| b.2).collect();
        assert_eq!(names.len(), BODY.len(), "every slider has a name of its own");
        assert!(!names.iter().any(|n| n.contains(|c: char| c.is_ascii_digit())));
        assert_eq!(BODY.iter().map(|b| b.0).collect::<HashSet<_>>().len(), BODY.len());
    }

    #[test]
    fn every_body_control_has_a_slider_of_its_own() {
        let mut r = room();
        r.group = BODY_GROUP;
        r.pick(0);
        let names: Vec<String> = r.view().rows.iter().map(|row| row.name.clone()).collect();
        assert_eq!(names[..2], ["Breasts bigger", "Breasts smaller"]);
        // Both at once: they are two shapes, not the two ends of one.
        for line in 0..2 {
            r.line = line;
            for _ in 0..4 + 10 * line {
                r.step(3, 0);
            }
        }
        let at = |r: &Room, i: usize| r.body.iter().find(|b| b.0 == BODY[i].0).unwrap().1;
        assert!((at(&r, 0) - 0.2).abs() < 1e-4 && (at(&r, 1) - 0.7).abs() < 1e-4);
        for _ in 0..80 {
            r.step(2, 0);
        }
        assert!((at(&r, 0) - 0.2).abs() < 1e-4 && (at(&r, 1) - BODY_RANGE.0).abs() < 1e-4);
        // The controls the first version of the page had are all there.
        for id in [0x5EBE_BBE7, 0x9B89_A2B0, 0x4716_4EB7, 0x9FFE_C641, 0x1D70_BFC2, 0x596B_89F1, 0x74A5_940E, 0xB392_5C52] {
            assert!(BODY.iter().any(|b| b.0 == id), "{id:08X}");
        }
    }

    #[test]
    fn underwear_shows_without_the_skirt_and_goes_under_it_when_asked() {
        let mut r = room();
        wear(&mut r, 0, 1);
        wear(&mut r, 12, 1);
        assert_eq!(kinds(&r), [100, 112]);
        open(&mut r, 13);
        let tried = |r: &Room| {
            let mut v: Vec<u32> = r.with_choice().iter().map(|p| p.slot).collect();
            v.sort();
            v
        };
        let has = |r: &Room, text: &str| r.view().prompts.iter().any(|p| p.text == text);
        assert_eq!(tried(&r), [100, 113], "to see it");
        assert!(has(&r, "WEAR WITHOUT SKIRT") && has(&r, "UNDER SKIRT (1/2)"));
        r.go_back();
        assert_eq!(r.want, r.picked, "only looked");
        r.pick(0);
        r.flip_layer(0);
        assert!(has(&r, "WEAR UNDER SKIRT") && has(&r, "WITHOUT SKIRT (2/2)"));
        r.pick(0);
        assert_eq!(kinds(&r), [100, 112, 113]);
        assert!(r.settled() && r.view().wearing == Some(true));
        r.switch(true, 0);
        assert_eq!(tried(&r), [100, 113], "the next one is seen first too");
        r.pick(0);
        assert_eq!(kinds(&r), [100, 113]);
        assert!(r.settled());
        r.flip_layer(0);
        r.pick(0);
        assert_eq!(kinds(&r), [100, 112, 113], "the skirt is back");
        // A bra is under the shirt, not under the skirt, and stays on under a dress.
        open(&mut r, 6);
        assert_eq!(tried(&r), [106, 112, 113]);
        r.flip_layer(0);
        r.pick(0);
        wear(&mut r, 8, 1);
        assert_eq!(kinds(&r), [106, 108, 113]);
    }

    #[test]
    fn pants_shorts_and_skirts_take_turns() {
        let mut r = room();
        wear(&mut r, 12, 1);
        wear(&mut r, 10, 1);
        assert_eq!(kinds(&r), [110]);
        wear(&mut r, 14, 0);
        wear(&mut r, 12, 1);
        assert_eq!(kinds(&r), [112, 114]);
    }

    #[test]
    fn everything_she_wears_can_be_taken_off() {
        let mut r = room();
        // Her own things, not in the catalog: a skirt, hair and skin.
        let own = |slot| Piece { item: slot + 5_000, variant: 0, slot };
        r.picked = vec![own(7), own(112), own(131), own(100)];
        r.want = r.picked.clone();
        let button = |r: &Room| r.view().prompts.iter().find(|p| p.pad == "X").map(|p| p.text.clone());
        open(&mut r, 12);
        assert_eq!(button(&r).as_deref(), Some("REMOVE SKIRT"));
        r.go_back();
        assert_eq!(button(&r).as_deref(), Some("REMOVE SKIRT"), "from the list too");
        open(&mut r, 10);
        assert_eq!(button(&r).as_deref(), Some("REMOVE SKIRT"), "what is in the way");
        r.take_off();
        assert_eq!(kinds(&r), [7, 100, 131]);
        assert_eq!((r.want == r.picked, button(&r)), (true, None));
        open(&mut r, 31);
        assert_eq!(button(&r), None, "she keeps her hair");
        wear(&mut r, 15, 1);
        assert_eq!(button(&r).as_deref(), Some("REMOVE SHOES"));
        assert!(!r.view().prompts.iter().any(|p| p.pad == "A"), "one button for it");
        open(&mut r, 0);
        r.take_off();
        assert_eq!(kinds(&r), [7, 115, 131]);
    }

    #[test]
    fn what_she_has_on_is_listed_and_comes_off() {
        let mut r = room();
        let own = |slot| Piece { item: slot + 5_000, variant: 0, slot };
        // Head, hair and skin nobody knows, headphones and an anklet of her own, a top.
        r.picked = vec![own(7), own(131), own(100), own(121), own(0xC612_EE21)];
        (r.want, r.good) = (r.picked.clone(), r.picked.clone());
        r.group = ACCESSORIES;
        assert_eq!((r.view().rows[0].name.as_str(), r.view().rows[0].on), (WORN, true));
        r.pick(0);
        let names = |r: &Room| r.view().rows.iter().map(|x| x.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&r), ["Headphones", "Anklet", "T-shirt"]);
        assert!(r.view().prompts.iter().any(|p| p.text == "REMOVE HEADPHONES" && p.pad == "X"));
        r.step(0, 0);
        r.take_off();
        assert_eq!((names(&r), r.line), (vec!["Headphones".to_owned(), "Anklet".into()], 1));
        r.pick(0);
        r.pick(0);
        assert_eq!(names(&r), ["Nothing to take off"]);
        r.pick(0);
        r.step(1, 0);
        assert_eq!((r.picked == [own(7), own(131)], r.want == r.picked, r.line), (true, true, 0));
        // Something the game keeps on her is there too.
        r.worn = vec![own(7), own(122)];
        r.fit.accept(&[own(122)], &[]);
        assert_eq!(names(&r), ["Necklace"]);
        r.take_off();
        assert!(!r.fit.insists(own(122).item), "tried again");
    }

    #[test]
    fn a_hat_keeps_the_headphones_off_for_good() {
        let mut r = room();
        let own = |slot| Piece { item: slot + 5_000, variant: 0, slot };
        r.picked = vec![own(7), own(121)];
        (r.want, r.good) = (r.picked.clone(), r.picked.clone());
        open(&mut r, 17);
        r.choose();
        r.want = r.with_choice();
        let hat = r.newest.unwrap();
        // The game takes the headphones off for it.
        r.fit.asked(vec![own(7), own(121)], vec![], vec![hat], Some(hat));
        assert!(r.fit.learn(&[own(7), hat]));
        r.prune();
        assert_eq!(kinds(&r), [7, 121], "only tried on");
        assert_eq!(r.fit.steps(&[own(7), hat], &r.want), (vec![], vec![]));
        r.pick(0);
        assert_eq!(kinds(&r), [7, 117]);
        r.take_off();
        assert_eq!(kinds(&r), [7]);
    }

    #[test]
    fn a_piece_that_doesnt_fit_brings_nothing_older_back() {
        let mut r = room();
        let phones = Piece { item: 9_999, variant: 0, slot: 121 };
        r.before = vec![Piece { item: 1, variant: 0, slot: 7 }, phones];
        r.picked = r.before.clone();
        open(&mut r, 21);
        r.take_off();
        r.good = r.picked.clone();
        wear(&mut r, 17, 1);
        let on = [r.newest.unwrap()];
        r.give_up(&[], &on);
        assert_eq!((kinds(&r), r.want == r.picked, r.note.is_empty()), (vec![7], true, false));
    }

    #[test]
    fn the_body_page_can_show_her_clothes() {
        let mut r = room();
        r.group = BODY_GROUP;
        assert!(!r.view().prompts.iter().any(|p| p.text.contains("CLOTHES")), "nothing to hide");
        r.bare = Some(undress::Bare::Woman(0, undress::FemaleNudeProfile::lucia_default()));
        assert!(r.view().prompts.iter().any(|p| p.text == "SHOW CLOTHES" && p.pad == "X"));
        r.clothed = true;
        r.pick(0);
        assert!(r.view().prompts.iter().any(|p| p.text == "HIDE CLOTHES"));
    }

    #[test]
    fn the_pose_menu_opens_over_any_page_and_leaves_it_alone() {
        let mut r = room();
        open(&mut r, 3);
        r.step(3, 0);
        let (path, shown) = (r.path.clone(), r.shown());
        assert!(r.view().prompts.iter().any(|p| (p.pad, p.key) == ("LT", "T")));
        r.posing = Some((0, 0));
        assert_eq!(r.view().title, "POSE & EMOTE");
        pose::menu_input(&mut r.posing, &Input { back: true, ..Input::default() });
        assert_eq!((r.posing, &r.path, r.shown()), (None, &path, shown));
    }

    #[test]
    fn sliders_stay_in_range() {
        let mut r = room();
        r.group = BODY_GROUP;
        r.pick(0);
        for _ in 0..80 {
            r.step(3, 0);
        }
        let v = r.view().rows[0].slider.unwrap();
        assert!((v - 1.0).abs() < 1e-4, "{v}");
        r.step(0, 0);
        assert_eq!(r.line, r.view().rows.len() - 1);
    }

    #[test]
    #[ignore = "writes a picture of the panel to VISF_PANEL_OUT"]
    fn draw_panel() {
        let mut r = room();
        let out = std::env::var("VISF_PANEL_OUT").unwrap();
        r.body = controls(0.3);
        r.bare = Some(undress::Bare::Woman(0, undress::FemaleNudeProfile::lucia_default()));
        wear(&mut r, 0, 1);
        open(&mut r, 3);
        let many = r.garments().unwrap().iter().position(|g| g.pieces.len() > 4).unwrap();
        (r.garment, r.colour) = (many, 1);
        let item = PIECES[r.shown().unwrap()].3;
        r.styles.insert(item, vec![r.style_of(r.shown().unwrap()), 71]);
        fitting_panel::save_bmp(&r.view(), 2560, 1440, &format!("{out}/p2.bmp"));
        r.go_back();
        fitting_panel::save_bmp(&r.view(), 2560, 1440, &format!("{out}/p1.bmp"));
        (r.group, r.line) = (BODY_GROUP, 0);
        r.pick(0);
        r.line = 2;
        fitting_panel::save_bmp(&r.view(), 2560, 1440, &format!("{out}/p3.bmp"));
        let v = pose::menu_view((0, 5), false, r.name, pose::Choice { base: (0, 3), emote: None, still: true });
        fitting_panel::save_bmp(&View { pad: true, ..v }, 2560, 1440, &format!("{out}/p4.bmp"));
        wear(&mut r, 12, 1);
        open(&mut r, 13);
        fitting_panel::save_bmp(&View { pad: true, ..r.view() }, 2560, 1440, &format!("{out}/p5.bmp"));
        wear(&mut r, 21, 1);
        r.go_back();
        fitting_panel::save_bmp(&View { pad: true, ..r.view() }, 2560, 1440, &format!("{out}/p6.bmp"));
        r.line = 0;
        r.pick(0);
        fitting_panel::save_bmp(&View { pad: true, ..r.view() }, 2560, 1440, &format!("{out}/p7.bmp"));
    }
}

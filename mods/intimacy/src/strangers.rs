//! Adapted from kob-apps' Strangers contribution in fxceless/VISF #33.
//! **Strangers**: remembers every woman Jason or Lucia picks up (her model, everything she wears, her
//! body, her photo) and shows them in their own phone app, where they can be called over again. Each of
//! the two has a list of their own, and can send or copy someone to the other. `pester.rs` draws the app.
//!
//! Kept in `strangers\` beside the runner's exe, outside the mod's own files, so updates don't lose it:
//! - `people.txt`: one line per person, the one called or met last at the end. Whose list she is on and her changed body follow at the end of the
//!   line, and only when they differ from the first version (Jason's list, her own body),
//! - a small local BC1 portrait file for each saved contact.

use std::collections::{HashMap, HashSet};
use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::bootycall::CompanionSpec;
use crate::math::Vec3;
use crate::pester::{self, PESTER_PROFILES, PesterProfile};
use crate::rva::{ActiveProtagonist, entity_handle, is_ped_live, item_def_exists, ped_model_number};
use crate::strangers_photo as photo;
use crate::strangers_textures as art;
use crate::undress::{self, FemaleNudeProfile, Piece};

/// Phone pictures used as photo slots: card backs no screen shows. The last one is the "nobody yet" card.
pub(super) const SLOT_TEX: [u64; CAPACITY + 1] = [
    0xACF6_200D_D84B_08CB,
    0x1197_7B20_A2ED_734D,
    0x5BB2_4284_6E6F_E854,
    0x2D7F_CE4F_E667_27B7,
    0x3311_07B3_E309_3DF0,
    0xF0DA_58E1_5405_CA32,
    0xF518_305D_1AC3_8C75,
    0xF387_5F81_1112_F940,
    0x5484_D1DC_68FA_B160,
    0xF9CC_5187_8D1F_8051,
    0xB35E_D78B_2153_395D,
    0x48AD_A443_7F04_1A66,
    0x67A0_2AB0_4573_C74A,
    0x469C_69E0_AE7C_882F,
    0xB7B1_EEDA_923D_4F38,
    0xD9C3_5D4E_D573_85BA,
    0xB980_07C6_D225_A863,
    0x1F91_9A7D_C59C_EC0B,
    0xFCE4_38A8_1C58_0E2E,
    0x8E76_54D8_6CB8_093B,
    0x7AA5_ECDF_2F3F_3D3C,
    0xA6AA_FBA1_A489_3901,
    0x9AF1_D3C8_3D28_D8E2,
    0xE9D3_9B3E_BE70_FE42,
    0xD538_7101_C6E8_995C,
    0x3CFC_92CE_84C7_6623,
    0x9BF8_50E7_7E9F_5B0A,
    0xEB41_51FA_0954_7563,
    0x8382_3401_60FE_D3CC,
    0xD7EA_697A_D468_7C39,
    0xD398_0305_B011_62B9,
    0x69AD_4F99_9894_46EA,
    0x4371_5165_DC49_C9AA,
    0x69C7_172E_E39E_D81F,
    0x2F51_0CEA_A3C5_5238,
    0x6B17_7834_0855_500F,
    0xF077_787C_967E_C1F1,
    0x195C_D65C_E5F1_B06D,
    0xEE84_5ABC_25AE_D4DA,
    0x5E5F_3798_6BE5_C487,
    0x30E7_3454_D7C9_EEA9,
    0xB9E7_B8F3_B02F_27C4,
    0x7834_0BBF_A1C4_EA22,
    0xBAB0_5758_97BA_F899,
    0x63B5_ABE0_3072_F46A,
    0x4AEE_0E8F_472D_4377,
    0x1E40_FB91_29A3_520E,
    0xCFA8_E669_F324_9F3D,
    0xE95B_7877_183C_5C9B,
    0x6AD8_3C29_99D8_D218,
    0x42EC_5FFC_1F0B_66C4,
    0xCB41_34E7_09F9_E7BE,
    0xB92A_067A_477E_A2A9,
];
pub const CAPACITY: usize = 52;

const NAMES: [&str; 64] = [
    "Rosie",
    "Dani",
    "Marina",
    "Tiana",
    "Jess",
    "Noelle",
    "Alana",
    "Brooke",
    "Carla",
    "Dahlia",
    "Erika",
    "Faith",
    "Gemma",
    "Holly",
    "Inez",
    "Jolene",
    "Kayla",
    "Leah",
    "Maya",
    "Nadia",
    "Olivia",
    "Paige",
    "Quinn",
    "Renee",
    "Sasha",
    "Tori",
    "Uma",
    "Vera",
    "Wendy",
    "Ximena",
    "Yara",
    "Zara",
    "Abby",
    "Bella",
    "Corinne",
    "Delia",
    "Esme",
    "Fiona",
    "Grace",
    "Heidi",
    "Ivy",
    "Joanna",
    "Keira",
    "Lena",
    "Molly",
    "Nina",
    "Opal",
    "Penny",
    "Rhea",
    "Stella",
    "Trina",
    "Valentina",
    "Willow",
    "Yvonne",
    "Aaliyah",
    "Blair",
    "Carmela",
    "Destiny",
    "Eva",
    "Frankie",
    "Gwen",
    "Iris",
    "Josie",
    "Kelsey",
];

/// Public pickup spots: nobody is asked to wait inside a club.
const SPOTS: [(Vec3, &str); 8] = [
    (pester::GYM_AJAX_POS, "North Vice Beach"),
    (pester::GYM_VENUS_POS, "South Beach"),
    (pester::GYM_ZENITH_POS, "Downtown South"),
    (pester::GYM_DYNAMIX_POS, "Crosstown"),
    (pester::SPOT_OCEAN_BEACH_POS, "Ocean Beach"),
    (pester::SPOT_RICO_HUXLEY_POS, "the Rico Huxley Hotel"),
    (pester::CLUB_THE_VAULT_POS, "The Vault"),
    (pester::CLUB_DOIGT_DOR_POS, "Doigt d'Or"),
];

/// Whose lists she is on: one bit each.
const JASON: u8 = 1;
const LUCIA: u8 = 2;

fn bit(who: ActiveProtagonist) -> u8 {
    match who {
        ActiveProtagonist::Jason => JASON,
        ActiveProtagonist::Lucia => LUCIA,
    }
}

/// The one whose phone is in use.
fn holder() -> ActiveProtagonist {
    if pester::is_lucia_mode() { ActiveProtagonist::Lucia } else { ActiveProtagonist::Jason }
}

fn other(who: ActiveProtagonist) -> (ActiveProtagonist, &'static str) {
    match who {
        ActiveProtagonist::Jason => (ActiveProtagonist::Lucia, "Lucia"),
        ActiveProtagonist::Lucia => (ActiveProtagonist::Jason, "Jason"),
    }
}

/// Body controls that differ from her own body: `(control, value)`.
pub type Body = Vec<(u32, f32)>;
pub const BODY_RANGE: (f32, f32) = (-0.5, 1.5);

#[derive(Clone, Debug, PartialEq)]
struct Person {
    slot: usize,
    name: String,
    age: u32,
    model_key: u64,
    is_club: bool,
    met_day: u64,
    pos: [f32; 3],
    pieces: Vec<Piece>,
    owners: u8,
    body: Body,
}

impl Person {
    /// Saved people go through the same adults-only check as everybody else.
    fn is_adult(&self) -> bool {
        crate::adults::check_lists(self.model_key, self.pieces.iter().map(|p| p.item)).is_ok()
    }

    fn is_listed(&self, who: u8) -> bool {
        self.owners & who != 0 && self.is_adult()
    }
}

struct LookJob {
    ped: usize,
    handle: u32,
    pieces: Vec<Piece>,
    next_ms: u64,
    /// How many of the model's stock looks were asked to load so far.
    look_idx: u32,
    first_look: u32,
    tries: u32,
}

struct Book {
    loaded: bool,
    people: Vec<Person>,
    /// Jason's cards, Lucia's cards.
    roster: Option<[Arc<[PesterProfile]>; 2]>,
    generation: [u64; CAPACITY],
    read_only: bool,
}

impl Book {
    // The game may retain a loaded texture by ID. A deleted slot becomes eligible on next launch.
    fn free_slot(&self) -> Option<usize> {
        (0..CAPACITY).find(|&s| self.generation[s] == 0 && !self.people.iter().any(|p| p.slot == s))
    }

    const fn new() -> Self {
        Self {
            loaded: false,
            people: Vec::new(),
            roster: None,
            generation: [0; CAPACITY],
            read_only: false,
        }
    }
}
static BOOK: Mutex<Book> = Mutex::new(Book::new());
static JOB: Mutex<Option<LookJob>> = Mutex::new(None);
static HAS_JOB: AtomicBool = AtomicBool::new(false);

static ENABLED: AtomicBool = AtomicBool::new(false);
pub fn enabled() -> bool {
    ENABLED.load(Ordering::Acquire)
}
pub fn set_enabled(on: bool) {
    if on && !art::ready() {
        tracing::warn!("intimacy/strangers: unavailable on this game or runner build");
        return;
    }
    if on {
        // Publish saved photos before the first UI streaming request can cache
        // a blank card. Keep all filesystem access out of the storage callback.
        with_book(|_| ());
    }
    ENABLED.store(on, Ordering::Release);
    if !on {
        photo::cancel();
    }
}

pub(super) fn dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(|p| p.join("strangers"))
}

/// Recheck the generation under the book lock so a late worker can't overwrite a new contact.
pub fn store_portrait(slot: usize, generation: u64, data: &[u8]) -> bool {
    if !enabled() || slot >= CAPACITY {
        return false;
    }
    with_book(|b| b.generation[slot] == generation && b.people.iter().any(|p| p.slot == slot) && art::store(slot, data))
}

/// Photo slot shown by `tex`, if it is one of ours.
pub fn slot_of_tex(tex: u64) -> Option<usize> {
    SLOT_TEX.iter().position(|&t| t == tex)
}

// ---------------------------------------------------------------------------------------------------
// people.txt
// ---------------------------------------------------------------------------------------------------

fn to_line(p: &Person) -> String {
    let pieces: Vec<String> = p
        .pieces
        .iter()
        .map(|c| format!("{:08x}:{:08x}:{:08x}", c.item, c.variant, c.slot))
        .collect();
    let mut line = format!(
        "{}|{}|{}|{:016x}|{}|{}|{:.2},{:.2},{:.2}|{}",
        p.slot,
        p.name,
        p.age,
        p.model_key,
        p.is_club as u8,
        p.met_day,
        p.pos[0],
        p.pos[1],
        p.pos[2],
        pieces.join(",")
    );
    if p.owners != JASON || !p.body.is_empty() {
        line.push_str(&format!("|{}", p.owners));
    }
    if !p.body.is_empty() {
        let body: Vec<String> = p.body.iter().map(|(id, v)| format!("{id:08x}:{v:.4}")).collect();
        line.push_str(&format!("|{}", body.join(",")));
    }
    line
}

fn control_from(text: &str) -> Option<(u32, f32)> {
    let (id, v) = text.split_once(':')?;
    let v: f32 = v.parse().ok()?;
    (BODY_RANGE.0..=BODY_RANGE.1).contains(&v).then_some((u32::from_str_radix(id, 16).ok()?, v))
}

fn piece_from(text: &str) -> Option<Piece> {
    let v: Vec<u32> = text
        .split(':')
        .map(|s| u32::from_str_radix(s, 16).ok())
        .collect::<Option<_>>()?;
    let [item, variant, slot] = v.try_into().ok()?;
    Some(Piece { item, variant, slot })
}

fn from_line(line: &str) -> Option<Person> {
    let f: Vec<&str> = line.trim().split('|').collect();
    if !(8..=10).contains(&f.len()) {
        return None;
    }
    let pos: Vec<f32> = f[6].split(',').map(|v| v.parse().ok()).collect::<Option<_>>()?;
    let p = Person {
        slot: f[0].parse().ok()?,
        name: f[1].replace('\0', ""),
        age: f[2].parse().ok()?,
        model_key: u64::from_str_radix(f[3], 16).ok()?,
        is_club: f[4] == "1",
        met_day: f[5].parse().ok()?,
        pos: pos.try_into().ok()?,
        pieces: f[7].split(',').map(piece_from).collect::<Option<_>>()?,
        owners: f.get(8).map_or(Some(JASON), |o| o.parse().ok())?,
        body: f.get(9).map_or(Some(Vec::new()), |b| b.split(',').map(control_from).collect())?,
    };
    (p.slot < CAPACITY
        && (18..=99).contains(&p.age)
        && is_name(&p.name)
        && p.model_key != 0
        && p.met_day < 1_000_000
        && matches!(f[4], "0" | "1")
        && (1..=JASON | LUCIA).contains(&p.owners)
        && p.body.len() <= 400
        && p.pos.iter().all(|v| v.is_finite() && v.abs() < 100_000.0)
        && (1..=400).contains(&p.pieces.len()))
    .then_some(p)
}

fn load_people(path: &Path) -> Result<Vec<Person>, String> {
    let meta = match path.metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
        Ok(m) => m,
    };
    if meta.len() > 512 * 1024 {
        return Err("contact file too large".into());
    }
    let mut out: Vec<Person> = Vec::new();
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let p = from_line(line).ok_or("invalid contact record")?;
        if out.iter().any(|q| q.slot == p.slot || q.name == p.name) {
            return Err("duplicate contact record".into());
        }
        out.push(p);
    }
    Ok(out)
}

fn save_to(d: &Path, people: &[Person]) -> std::io::Result<()> {
    use std::io::Write;
    std::fs::create_dir_all(d)?;
    let tmp = d.join(format!("people-{}-{}.tmp", std::process::id(), crate::now_ms()));
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    let result = (|| {
        for p in people {
            writeln!(f, "{}", to_line(p))?;
        }
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, d.join("people.txt"))
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

fn save_people(b: &Book) -> bool {
    if b.read_only {
        return false;
    }
    let Some(d) = dir() else { return false };
    if let Err(e) = save_to(&d, &b.people) {
        tracing::warn!("intimacy/strangers: contacts unchanged on disk: {e}");
        return false;
    }
    true
}

pub const NAME_MAX: usize = 14;
/// What a name can be made of besides letters and digits.
pub const NAME_MARKS: &str = " -'.";

/// Something the phone and the prompts can show, and that keeps the contact file readable.
fn is_name(s: &str) -> bool {
    (1..=NAME_MAX).contains(&s.len())
        && s.starts_with(|c: char| c.is_ascii_alphabetic())
        && !s.ends_with(' ')
        && !s.contains("  ")
        && s.chars().all(|c| c.is_ascii_alphanumeric() || NAME_MARKS.contains(c))
}

/// Names that already belong to somebody the mod or the game knows.
fn is_reserved(s: &str) -> bool {
    ["Jason", "Lucia", "Mandy", "Partner"]
        .into_iter()
        .chain(PESTER_PROFILES.iter().map(|p| p.display_name))
        .any(|n| n.eq_ignore_ascii_case(s))
}

// Native UI can keep label pointers beyond the card's lifetime. Allocate the texts of every
// name once and use VISF's dynamic label ring for the visible date.
struct Labels {
    text: String,
    name: CString,
    matched: CString,
    invite: CString,
}
fn labels(name: &str) -> &'static Labels {
    static LABELS: OnceLock<Mutex<HashMap<String, &'static Labels>>> = OnceLock::new();
    let mut all = LABELS.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    if let Some(l) = all.get(name) {
        return l;
    }
    let text = |s: String| CString::new(s).unwrap_or_default();
    let l: &'static Labels = Box::leak(Box::new(Labels {
        text: name.to_owned(),
        name: text(name.to_owned()),
        matched: text(format!("Message {name} on WhatUp!")),
        invite: text(format!("Meet up with {name}?")),
    }));
    all.insert(name.to_owned(), l);
    l
}

pub fn details(slot: usize) -> Option<String> {
    with_book(|b| {
        b.people.iter().find(|p| p.slot == slot).map(|p| {
            let (_, area) = nearest_spot(Vec3::new(p.pos[0], p.pos[1], p.pos[2]));
            format!(
                "Met near {area} on {}.",
                day_text(p.met_day),
            )
        })
    })
}

/// Somebody saved on the phone in use.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    pub name: &'static str,
    pub model_key: u64,
    pub tex: u64,
    pub age: u32,
    /// The other phone has her too.
    pub both: bool,
}

pub fn contact(name: &str, model_key: u64) -> Option<Contact> {
    let me = bit(holder());
    with_book(|b| {
        b.people.iter().find(|p| p.model_key == model_key && p.name == name && p.is_listed(me)).map(|p| Contact {
            name: static_name(&p.name),
            model_key,
            tex: SLOT_TEX[p.slot],
            age: p.age,
            both: p.owners == JASON | LUCIA,
        })
    })
}

/// Whose phone it is, and whose the other one is.
pub fn phones() -> (&'static str, &'static str) {
    let to = other(holder());
    (other(to.0).1, to.1)
}

/// The line over her card, where there is room for all of it.
pub fn card_line(slot: usize) -> Option<String> {
    let met = details(slot)?;
    with_book(|b| {
        let p = b.people.iter().find(|p| p.slot == slot)?;
        let both = if p.owners == JASON | LUCIA { "  \u{b7}  On both phones" } else { "" };
        let own = if p.body.is_empty() { "" } else { "  \u{b7}  Own body saved" };
        Some(format!("{}, {}  \u{b7}  {}{both}{own}", p.name, p.age, met.trim_end_matches('.')))
    })
}

/// Calendar date from days since 1970 (Howard Hinnant's algorithm).
fn day_text(day: u64) -> String {
    const M: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let z = day as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    format!("{} {} {y}", doy - (153 * mp + 2) / 5 + 1, M[(m - 1) as usize])
}

fn nearest_spot(p: Vec3) -> (Vec3, &'static str) {
    SPOTS
        .into_iter()
        .min_by(|a, b| a.0.dist(p).total_cmp(&b.0.dist(p)))
        .unwrap_or(SPOTS[0])
}

fn card(p: &Person) -> PesterProfile {
    let met = Vec3::new(p.pos[0], p.pos[1], p.pos[2]);
    let (spot, area) = nearest_spot(met);
    let l = labels(&p.name);
    PesterProfile {
        display_name: &l.text,
        display_name_cstr: &l.name,
        card_name_cstr: &l.name,
        occupation_cstr: if p.is_club {
            c"Met at a club"
        } else {
            c"Met on the street"
        },
        bio_cstr: c"The buttons are at the top of the screen.",
        matched_cstr: &l.matched,
        model_key: p.model_key,
        outfit_id: None,
        portrait_tex_id: SLOT_TEX[p.slot],
        pickup_pos: if p.is_club { spot } else { met },
        pickup_area_name: if p.is_club { area } else { "the spot where you met" },
        nude_profile: undress::detect_ambient_female_profile_from_worn(&p.pieces)
            .unwrap_or_else(FemaleNudeProfile::lucia_default),
        chat_opening_cstr: c"Hey you! Wasn't sure you'd ever text me. What are you up to?",
        chat_resp_cstr: &l.invite,
        chat_reply_crib_cstr: c"Yeah, I'm free. Send me the address, I'm on my way!",
        chat_reply_spot_cstr: if p.is_club {
            c"Sure! Pick me up at the spot I sent you."
        } else {
            c"Sure! I'm right where we met, come pick me up."
        },
    }
}

fn nobody() -> PesterProfile {
    PesterProfile {
        display_name: "Nobody yet",
        display_name_cstr: c"Nobody yet",
        card_name_cstr: c"Nobody yet",
        occupation_cstr: c"Strangers you pick up show up here",
        bio_cstr: c"Flirt with someone on the street or in a club. If she says yes, she gets saved here.",
        matched_cstr: c"Nobody yet",
        model_key: 0,
        portrait_tex_id: SLOT_TEX[CAPACITY],
        outfit_id: None,
        ..PESTER_PROFILES[0]
    }
}

fn refresh(b: &mut Book) {
    b.roster = Some([JASON, LUCIA].map(|who| {
        let mut cards: Vec<PesterProfile> = b.people.iter().filter(|p| p.is_listed(who)).map(card).collect();
        if cards.is_empty() {
            cards.push(nobody());
        }
        pester::register_profile_labels(&cards);
        Arc::from(cards)
    }));
}

fn with_book<R>(f: impl FnOnce(&mut Book) -> R) -> R {
    let mut b = BOOK.lock().unwrap_or_else(|e| e.into_inner());
    if !b.loaded {
        b.loaded = true;
        match dir()
            .ok_or_else(|| "missing runner path".to_owned())
            .and_then(|d| load_people(&d.join("people.txt")))
        {
            Ok(people) => {
                for p in &people {
                    art::load(p.slot);
                }
                art::prepare();
                b.people = people;
            }
            Err(e) => {
                b.read_only = true;
                tracing::warn!("intimacy/strangers: contacts read-only: {e}");
            }
        }
        tracing::info!(
            "intimacy/strangers: {} saved, {} hidden (not confirmed as adults)",
            b.people.len(),
            b.people.iter().filter(|p| !p.is_adult()).count()
        );
        refresh(&mut b);
    }
    f(&mut b)
}

/// Cards for the Strangers app on the phone in use, called or met last at the end; never empty ("nobody yet" has
/// `model_key == 0`).
pub fn roster() -> Arc<[PesterProfile]> {
    let who = holder() as usize;
    with_book(|b| b.roster.as_ref().expect("initialized roster")[who].clone())
}

/// A WhatUp! reply can arrive after the deck has been closed, reordered or shortened.
pub fn chat_profile(cards: &[PesterProfile], slot: usize) -> Option<PesterProfile> {
    if slot >= CAPACITY {
        return None;
    }
    cards
        .iter()
        .find(|p| p.model_key != 0 && p.portrait_tex_id == SLOT_TEX[slot])
        .copied()
}

/// Puts her at the end of the list, which the phone shows first.
fn move_last(b: &mut Book, i: usize) {
    let p = b.people.remove(i);
    b.people.push(p);
}

/// She was just called or met: first in the Strangers app from now on.
pub fn contacted(slot: usize) {
    let shown = pester::shown_card();
    let moved = with_book(|b| {
        let Some(i) = b.people.iter().position(|p| p.slot == slot).filter(|&i| i + 1 < b.people.len()) else {
            return false;
        };
        move_last(b, i);
        if !save_people(b) {
            let p = b.people.pop().expect("just added");
            b.people.insert(i, p);
            return false;
        }
        refresh(b);
        true
    });
    if moved {
        pester::show_card_again(shown);
    }
}

/// Gives her another name. `Ok` is the name she has now, `Err` says what is wrong with it.
pub fn rename(tex: u64, wanted: &str) -> Result<&'static str, &'static str> {
    let new = wanted.split_whitespace().collect::<Vec<_>>().join(" ");
    if !is_name(&new) {
        return Err("A name starts with a letter and has up to 14 of them.");
    }
    if is_reserved(&new) {
        return Err("Somebody else goes by that name.");
    }
    let shown = pester::shown_card();
    let (old, key) = with_book(|b| rename_in(b, tex, &new, save_people))?;
    let new = static_name(&new);
    if old != new {
        // The book is free again: these take their own locks.
        crate::bootycall::renamed(old, new, key);
        crate::phone::renamed(old, new, key);
        crate::strangers_studio::renamed(old, new, key);
        crate::fitting::renamed(old, new, key);
        pester::show_card_again(shown);
        tracing::info!("intimacy/strangers: {old} is called {new} now");
    }
    Ok(new)
}

fn rename_in(
    b: &mut Book,
    tex: u64,
    new: &str,
    save: impl Fn(&Book) -> bool,
) -> Result<(&'static str, u64), &'static str> {
    let i = slot_of_tex(tex)
        .and_then(|s| b.people.iter().position(|p| p.slot == s))
        .ok_or("This contact isn't there any more.")?;
    if b.people.iter().enumerate().any(|(j, p)| j != i && p.name.eq_ignore_ascii_case(new)) {
        return Err("Somebody on the phones already has that name.");
    }
    let old = std::mem::replace(&mut b.people[i].name, new.to_owned());
    if old != new && !save(b) {
        b.people[i].name = old;
        return Err("That didn't save. Check the Strangers folder.");
    }
    refresh(b);
    Ok((static_name(&old), b.people[i].model_key))
}

fn pick_name(taken: &HashSet<&str>, seed: u64) -> &'static str {
    let start = (seed % NAMES.len() as u64) as usize;
    (0..NAMES.len())
        .map(|i| NAMES[(start + i) % NAMES.len()])
        .find(|n| !taken.contains(n))
        .unwrap_or(NAMES[start])
}

fn same_person(p: &Person, model_key: u64, pieces: &[Piece]) -> bool {
    p.model_key == model_key && p.pieces.len() == pieces.len() && p.pieces.iter().all(|x| pieces.contains(x))
}

fn static_name(name: &str) -> &'static str {
    &labels(name).text
}

/// Saves the woman the player just picked up and returns the name she goes by from now on.
pub fn remember(ped: usize, model_key: u64, pos: Vec3, is_club: bool, who: ActiveProtagonist) -> Option<&'static str> {
    if !enabled()
        || !pester::is_enabled()
        || !is_ped_live(ped)
        || !crate::adults::is_confirmed(ped)
        || model_key == 0
        || ![pos.x, pos.y, pos.z].iter().all(|x| x.is_finite())
    {
        return None;
    }
    let pieces = undress::worn_pieces(ped);
    if pieces.is_empty() {
        return None;
    }
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let seed = since.as_nanos() as u64 ^ model_key.rotate_left(17);
    let result = with_book(|b| {
        if b.read_only {
            return Err("Could not read contacts. Your original file was left alone.");
        }
        let (slot, name, fresh) = if let Some(i) = b.people.iter().position(|p| same_person(p, model_key, &pieces)) {
            let known = b.people[i].owners;
            let (slot, name, fresh) = (b.people[i].slot, static_name(&b.people[i].name), known & bit(who) == 0);
            if fresh || i + 1 < b.people.len() {
                b.people[i].owners |= bit(who);
                move_last(b, i);
                if !save_people(b) {
                    let mut p = b.people.pop().expect("just added");
                    p.owners = known;
                    b.people.insert(i, p);
                    if fresh {
                        return Err("Could not save this contact. Check the Strangers folder.");
                    }
                }
                refresh(b);
            }
            (slot, name, fresh)
        } else {
            let Some(slot) = b.free_slot() else {
                return Err(if b.people.len() == CAPACITY {
                    "Your list is full. Remove a contact and restart to free space."
                } else {
                    "Restart the game to reuse removed contacts' photo slots."
                });
            };
            // Never let an orphaned portrait pass to a newly assigned contact.
            if !art::clear(slot) {
                return Err("Could not clear an old photo. Check the Strangers folder.");
            }
            let taken = b.people.iter().map(|p| p.name.as_str()).collect();
            let name = pick_name(&taken, seed);
            let p = Person {
                slot,
                name: name.into(),
                age: 21 + ((seed >> 8) % 14) as u32,
                model_key,
                is_club,
                met_day: since.as_secs() / 86_400,
                pos: [pos.x, pos.y, pos.z],
                pieces,
                owners: bit(who),
                body: Vec::new(),
            };
            if from_line(&to_line(&p)).is_none() {
                return Err("Could not read this outfit.");
            }
            b.people.push(p);
            if !save_people(b) {
                b.people.pop();
                return Err("Could not save this contact. Check the Strangers folder.");
            }
            refresh(b);
            (slot, name, true)
        };
        b.generation[slot] = b.generation[slot].wrapping_add(1);
        Ok((slot, name, fresh, b.generation[slot]))
    });
    match result {
        Err(msg) => {
            undress::request_toast("STRANGERS", msg, 4.5);
            None
        }
        Ok((slot, name, fresh, generation)) => {
            if fresh {
                undress::request_toast("STRANGERS", &format!("{name} was added to your phone."), 4.0);
            }
            tracing::info!("intimacy/strangers: contact {name}, slot={slot}, new={fresh}");
            if !art::has_photo(slot) {
                photo::start(ped, slot, generation);
            }
            Some(name)
        }
    }
}

/// Swaps her photo. The game can keep a picture it already loaded, so the new one goes to a slot it
/// hasn't shown yet: `Some(true)`. With none left it replaces the file for next time: `Some(false)`.
pub fn replace_portrait(name: &str, model_key: u64, data: &[u8]) -> Option<bool> {
    if !enabled() {
        return None;
    }
    with_book(|b| {
        if b.read_only {
            return None;
        }
        let i = b.people.iter().position(|p| p.name == name && p.model_key == model_key)?;
        let old = b.people[i].slot;
        let Some(new) = b.free_slot() else {
            return art::store_for_next_launch(old, data).then_some(false);
        };
        b.generation[new] = b.generation[new].wrapping_add(1);
        if !art::clear(new) || !art::store(new, data) {
            return None;
        }
        b.people[i].slot = new;
        if !save_people(b) {
            b.people[i].slot = old;
            art::clear(new);
            return None;
        }
        b.generation[old] = b.generation[old].wrapping_add(1);
        art::clear(old);
        refresh(b);
        Some(true)
    })
}

/// Puts her on the other phone too, or moves her there.
pub fn hand_over(tex: u64, copy: bool) {
    let Some(slot) = slot_of_tex(tex).filter(|&s| s < CAPACITY) else {
        return;
    };
    let me = holder();
    let (to, to_name) = other(me);
    let result = with_book(|b| {
        let i = b.people.iter().position(|p| p.slot == slot && p.owners & bit(me) != 0)?;
        let (old, name) = (b.people[i].owners, static_name(&b.people[i].name));
        let new = if copy { old | bit(to) } else { bit(to) };
        if new == old {
            return Some(format!("{to_name} already has {name}."));
        }
        b.people[i].owners = new;
        if !copy {
            // New on that phone: first in its list.
            move_last(b, i);
        }
        if !save_people(b) {
            let at = if copy { i } else { b.people.len() - 1 };
            let mut p = b.people.remove(at);
            p.owners = old;
            b.people.insert(i, p);
            return Some("That didn't save. Check the Strangers folder.".to_owned());
        }
        refresh(b);
        tracing::info!("intimacy/strangers: {name} owners {old} -> {new}");
        Some(if copy {
            format!("{name} is on {to_name}'s phone too.")
        } else {
            format!("{name} was sent to {to_name}.")
        })
    });
    if let Some(s) = result {
        undress::request_toast("STRANGERS", &s, 3.5);
    }
}

/// What she wears and her body from now on: every visit puts them back on.
pub fn save_look(name: &str, model_key: u64, pieces: Vec<Piece>, body: Body) -> bool {
    enabled()
        && with_book(|b| {
            let Some(i) = b.people.iter().position(|p| p.name == name && p.model_key == model_key) else {
                return false;
            };
            let old = b.people[i].clone();
            (b.people[i].pieces, b.people[i].body) = (pieces, body);
            // Must read back as it is, and still be an adult with everything she has on now.
            let ok = from_line(&to_line(&b.people[i])).is_some() && b.people[i].is_adult() && save_people(b);
            if !ok {
                b.people[i] = old;
                return false;
            }
            refresh(b);
            true
        })
}

/// Her saved clothes and body.
pub fn saved_look(name: &str, model_key: u64) -> Option<(Vec<Piece>, Body)> {
    with_book(|b| {
        b.people
            .iter()
            .find(|p| p.model_key == model_key && p.name == name && p.is_adult())
            .map(|p| (p.pieces.clone(), p.body.clone()))
    })
}

pub fn forget(tex: u64) {
    let Some(slot) = slot_of_tex(tex).filter(|&s| s < CAPACITY) else {
        return;
    };
    let me = holder();
    let result = with_book(|b| {
        let Some(i) = b.people.iter().position(|p| p.slot == slot) else {
            return None;
        };
        let left = b.people[i].owners & !bit(me);
        if left != 0 {
            // The other phone still has her: only this one forgets her.
            let old = std::mem::replace(&mut b.people[i].owners, left);
            if !save_people(b) {
                b.people[i].owners = old;
                return Some("The contact could not be removed.".to_owned());
            }
            refresh(b);
            return Some(format!("{} was removed. {} still has her.", b.people[i].name, other(me).1));
        }
        if b.read_only || !art::clear(slot) {
            return Some("Could not clear the portrait. Contact kept.".to_owned());
        }
        b.generation[slot] = b.generation[slot].wrapping_add(1);
        let p = b.people.remove(i);
        if !save_people(b) {
            b.people.insert(i, p);
            return Some("Picture cleared but the contact could not be removed.".to_owned());
        }
        refresh(b);
        Some(format!("{} was removed.", p.name))
    });
    if let Some(s) = result {
        undress::request_toast("STRANGERS", &s, 3.0);
    }
}

// ---------------------------------------------------------------------------------------------------
// Giving a called-over stranger her saved look back
// ---------------------------------------------------------------------------------------------------

/// Called right after a companion is spawned: the model appears in a stock look, so queue the saved one.
pub fn on_companion_spawned(ped: usize, spec: &CompanionSpec) {
    if !enabled() || spec.outfit_id.is_some() || spec.is_male() {
        return;
    }
    let look = saved_look(spec.display_name, spec.model_key);
    let (Some((pieces, body)), Some(handle)) = (look, entity_handle(ped)) else {
        return;
    };
    crate::body::keep(ped, handle, body, pieces.clone());
    let next_ms = crate::now_ms() + 250;
    if let Ok(mut j) = JOB.lock() {
        *j = Some(LookJob {
            ped,
            handle,
            pieces,
            next_ms,
            look_idx: 0,
            first_look: 0,
            tries: 0,
        });
        HAS_JOB.store(true, Ordering::Release);
    }
}

/// Her saved look is still going on.
pub fn is_dressing() -> bool {
    HAS_JOB.load(Ordering::Acquire)
}

pub fn has_script_work() -> bool {
    HAS_JOB.load(Ordering::Acquire)
        || crate::body::has_script_work()
        || crate::fitting::has_script_work()
        || crate::person_menu::has_script_work()
        || crate::strangers_studio::has_script_work() || crate::strangers_photo::has_script_work()
}

/// `(pieces to take off, pieces to put on)` to turn `worn` into `saved`.
pub fn look_steps(worn: &[Piece], saved: &[Piece]) -> (Vec<Piece>, Vec<Piece>) {
    let same =
        |a: &Piece, b: &Piece| a.item == b.item && undress::wear_variant(a.variant) == undress::wear_variant(b.variant);
    (
        worn.iter()
            .filter(|w| !saved.iter().any(|s| same(s, w)))
            .copied()
            .collect(),
        saved
            .iter()
            .filter(|s| !worn.iter().any(|w| same(s, w)))
            .copied()
            .collect(),
    )
}

/// Script thread, under the natives lock.
pub fn pump_script_thread_locked(now_ms: u64) {
    crate::strangers_photo::pump_script_thread_locked(now_ms);
    crate::strangers_studio::pump_script_thread_locked(now_ms);
    crate::fitting::pump_script_thread_locked(now_ms);
    crate::body::pump_script_thread_locked(now_ms);
    crate::person_menu::pump_script_thread_locked(now_ms);
    let Ok(mut guard) = JOB.try_lock() else { return };
    let finished = match guard.as_mut() {
        Some(job) if now_ms < job.next_ms => return,
        Some(job) => step_look_job(job, now_ms),
        None => true,
    };
    if finished {
        *guard = None;
        HAS_JOB.store(false, Ordering::Release);
    }
}

/// Returns true when finished.
fn step_look_job(job: &mut LookJob, now_ms: u64) -> bool {
    if !enabled()
        || crate::bootycall::active_companion_ped() != Some(job.ped)
        || !is_ped_live(job.ped)
        || entity_handle(job.ped) != Some(job.handle)
        || undress::is_outfit_in_use(job.ped)
    {
        return true;
    }
    let worn = undress::worn_pieces(job.ped);
    let (off, on) = look_steps(&worn, &job.pieces);
    if off.is_empty() && on.is_empty() {
        tracing::info!(
            "intimacy/strangers: saved look is on (ped={:#x}, {} tries)",
            job.ped,
            job.tries
        );
        return true;
    }
    // Her pieces may belong to another stock look of the same model: load those one after another.
    let missing = on.iter().filter(|p| !item_def_exists(p.item)).count();
    if missing > 0 && job.look_idx < 40 {
        if let Some(model) = ped_model_number(job.ped)
            && let Some(look) = crate::rva::default_model_look(model, job.look_idx)
        {
            let id = u32::from_le_bytes([look[0], look[1], look[2], look[3]]);
            if job.look_idx == 0 {
                job.first_look = id;
            }
            if job.look_idx == 0 || id != job.first_look {
                undress::request_preload_look(model, look);
                job.look_idx += 1;
                job.next_ms = now_ms + 150;
                return false;
            }
        }
        job.look_idx = 40;
        job.next_ms = now_ms + 1_500;
        return false;
    }
    if job.tries >= 4 {
        tracing::warn!(
            "intimacy/strangers: saved look incomplete on ped={:#x}: {} extra, {} missing, {missing} not loaded",
            job.ped,
            off.len(),
            on.len()
        );
        return true;
    }
    // Keep a stock piece in place when its saved replacement isn't available, so nothing goes missing.
    let ready: Vec<Piece> = on.into_iter().filter(|p| item_def_exists(p.item)).collect();
    let off: Vec<Piece> = off
        .into_iter()
        .filter(|w| missing == 0 || ready.iter().any(|r| r.slot == w.slot))
        .collect();
    for p in &ready {
        unsafe { undress::allow_piece_locked(p.item, undress::wear_variant(p.variant)) };
    }
    if let Err(e) = unsafe { undress::apply_contact_outfit_locked(job.ped, &off, &ready) } {
        tracing::warn!("intimacy/strangers: outfit request error={e}");
    }
    job.tries += 1;
    job.next_ms = now_ms + 2_000;
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(item: u32, variant: u32, slot: u32) -> Piece {
        Piece { item, variant, slot }
    }

    fn person() -> Person {
        Person {
            slot: 3,
            name: "Rosie".into(),
            age: 26,
            model_key: 0x34AC_974D_6DDD_663E,
            is_club: true,
            met_day: 20_804,
            pos: [1407.91, -12.5, 7.4],
            pieces: vec![piece(1, 0, 9), piece(crate::adults_table::ADULT_HEADS[0], 2, 8)],
            owners: JASON,
            body: Vec::new(),
        }
    }

    #[test]
    #[ignore = "reads the list named in VISF_TEST_PEOPLE"]
    fn a_real_list_loads_whole() {
        let path = std::env::var("VISF_TEST_PEOPLE").unwrap();
        let lines = std::fs::read_to_string(&path).unwrap().lines().filter(|l| !l.trim().is_empty()).count();
        let people = load_people(Path::new(&path)).unwrap();
        assert_eq!(people.len(), lines);
        for p in &people {
            let items = p.pieces.iter().map(|x| x.item);
            println!("{} owners={} {:?}", p.name, p.owners, crate::adults::check_lists(p.model_key, items));
        }
    }

    #[test]
    fn first_version_lists_are_jasons_and_stay_readable() {
        assert_eq!(to_line(&person()).split('|').count(), 8);
        for (owners, body, fields) in [(LUCIA, vec![], 9), (JASON | LUCIA, vec![], 9), (JASON, vec![(0x07608FB2, 0.25), (3, -0.5)], 10)] {
            let p = Person { owners, body, ..person() };
            assert_eq!(to_line(&p).split('|').count(), fields);
            assert_eq!(from_line(&to_line(&p)), Some(p));
        }
        for bad in ["|0", "|4", "|x", "|1|1:9.0", "|1|1", "|1||"] {
            assert_eq!(from_line(&format!("{}{bad}", to_line(&person()))), None, "{bad}");
        }
    }

    #[test]
    fn each_phone_shows_only_its_own_people() {
        let mut b = Book::new();
        for (slot, name, owners) in [(1, "Maya", JASON), (2, "Lena", LUCIA), (3, "Rosie", JASON | LUCIA)] {
            b.people.push(Person { slot, name: name.into(), owners, ..person() });
        }
        refresh(&mut b);
        let names = |who: usize| b.roster.as_ref().unwrap()[who].iter().map(|c| c.display_name).collect::<Vec<_>>();
        assert_eq!((names(0), names(1)), (vec!["Maya", "Rosie"], vec!["Lena", "Rosie"]));
    }

    #[test]
    fn someone_who_is_not_a_confirmed_adult_gets_no_card() {
        let mut b = Book::new();
        b.people.push(Person { pieces: vec![piece(1, 0, 9)], ..person() });
        refresh(&mut b);
        assert_eq!(b.roster.as_ref().unwrap()[0][0].model_key, 0);
        assert_eq!(b.people.len(), 1);
    }

    #[test]
    fn list_lines_survive_a_round_trip() {
        assert_eq!(from_line(&to_line(&person())), Some(person()));
        for bad in [
            "",
            "1|x",
            "40|Rosie|26|0|0|0|0,0,0|1:2:3",
            "1|Rosie|26|0|0|0|0,0|1:2:3",
            "1|Rosie|26|0|0|0|0,0,0|1:2",
        ] {
            assert_eq!(from_line(bad), None, "{bad}");
        }
    }

    #[test]
    fn dates_read_right() {
        assert_eq!(day_text(0), "1 Jan 1970");
        assert_eq!(day_text(19_782), "29 Feb 2024");
        assert_eq!(day_text(20_804), "17 Dec 2026");
    }

    #[test]
    fn names_are_unique_and_not_in_pester() {
        let all: HashSet<&str> = NAMES.into_iter().collect();
        assert_eq!(all.len(), NAMES.len());
        assert!(PESTER_PROFILES.iter().all(|p| !all.contains(p.display_name)));
        let taken: HashSet<&str> = NAMES[..10].iter().copied().collect();
        assert_eq!(pick_name(&taken, 4), NAMES[10]);
    }

    #[test]
    fn names_people_type_are_checked() {
        for good in ["Al", "Mary-Jane", "D'Arcy", "Dr. Rosie 2", "abcdefghijklmn", "Rosie"] {
            assert!(is_name(good), "{good}");
            let p = Person { name: good.into(), ..person() };
            assert_eq!(from_line(&to_line(&p)), Some(p));
        }
        for bad in ["", " Rosie", "Rosie ", "A  b", "2Pac", "abcdefghijklmno", "a|b", "a\nb", "Zo\u{eb}"] {
            assert!(!is_name(bad), "{bad:?}");
        }
        assert!(NAMES.iter().all(|n| is_name(n) && !is_reserved(n)));
        assert!(is_reserved("mandy") && is_reserved(PESTER_PROFILES[0].display_name));
    }

    #[test]
    fn a_new_name_shows_on_the_card_and_nobody_shares_one() {
        let mut b = Book::new();
        b.people.push(person());
        b.people.push(Person { slot: 4, name: "Maya".into(), ..person() });
        let (tex, saved) = (SLOT_TEX[3], |_: &Book| true);
        assert!(rename_in(&mut b, tex, "maya", saved).is_err());
        assert!(rename_in(&mut b, tex, "Roxy", |_| false).is_err());
        assert_eq!(b.people[0].name, "Rosie");
        assert_eq!(rename_in(&mut b, tex, "Roxy", saved), Ok(("Rosie", person().model_key)));
        let c = b.roster.as_ref().unwrap()[0][0];
        assert_eq!((c.display_name, c.matched_cstr.to_str()), ("Roxy", Ok("Message Roxy on WhatUp!")));
        assert_eq!(rename_in(&mut b, tex, "ROXY", saved), Ok(("Roxy", person().model_key)));
        assert!(rename_in(&mut b, SLOT_TEX[9], "Ann", saved).is_err());
    }

    #[test]
    fn whoever_was_called_last_comes_first_on_the_phone() {
        let mut b = Book::new();
        for (slot, name) in [(1, "Maya"), (2, "Lena"), (3, "Rosie")] {
            b.people.push(Person { slot, name: name.into(), ..person() });
        }
        move_last(&mut b, 0);
        refresh(&mut b);
        let names: Vec<_> = b.roster.as_ref().unwrap()[0].iter().map(|c| c.display_name).collect();
        assert_eq!(names, ["Lena", "Rosie", "Maya"], "the phone opens on the last one");
    }

    #[test]
    fn photo_slots_are_unique_and_unused_by_pester() {
        let all: HashSet<u64> = SLOT_TEX.into_iter().collect();
        assert_eq!(all.len(), CAPACITY + 1);
        assert!(PESTER_PROFILES.iter().all(|p| !all.contains(&p.portrait_tex_id)));
    }

    #[test]
    fn look_steps_only_touch_what_differs() {
        let worn = [piece(1, undress::wear_variant(0), 9), piece(2, 5, 8)];
        let saved = [piece(1, 0, 9), piece(3, 1, 8)];
        assert_eq!(look_steps(&worn, &saved), (vec![worn[1]], vec![saved[1]]));
        assert_eq!(look_steps(&saved, &saved), (vec![], vec![]));
    }

    #[test]
    fn deleted_photos_are_never_reassigned_in_session() {
        let mut b = Book::new();
        b.generation[0] = 2;
        b.people.push(Person { slot: 1, ..person() });
        assert_eq!(b.free_slot(), Some(2));
        b.generation.fill(1);
        assert_eq!(b.free_slot(), None);
        assert_eq!(Book::new().free_slot(), Some(0));
    }

    #[test]
    fn contact_file_survives_reopen_and_delete() {
        let dir = std::env::temp_dir().join(format!("strangers-book-{}-{}", std::process::id(), crate::now_ms()));
        let file = dir.join("people.txt");
        assert!(load_people(&file).unwrap().is_empty());
        save_to(&dir, &[person()]).unwrap();
        let original = load_people(&file).unwrap();
        assert_eq!(original, [person()]);
        assert!(same_person(&original[0], person().model_key, &person().pieces));
        save_to(&dir, &[]).unwrap();
        assert!(load_people(&file).unwrap().is_empty());
        std::fs::write(&file, "bad\n").unwrap();
        assert!(load_people(&file).is_err());
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn refresh_releases_old_card_snapshots() {
        let mut b = Book::new();
        b.people.push(person());
        refresh(&mut b);
        let old = Arc::downgrade(&b.roster.as_ref().unwrap()[0]);
        b.people.clear();
        refresh(&mut b);
        assert!(old.upgrade().is_none());
        assert_eq!(b.roster.unwrap()[0][0].model_key, 0);
    }

    #[test]
    fn pending_chat_follows_the_slot_after_removing_an_earlier_card() {
        let rosie = card(&person());
        let maya = card(&Person {
            slot: 8,
            name: "Maya".into(),
            model_key: 0x1234,
            ..person()
        });
        let original = chat_profile(&[rosie, maya], 8).unwrap().to_companion_spec(1);
        let remaining = chat_profile(&[maya], 8).unwrap().to_companion_spec(0);
        assert_eq!(remaining.display_name, "Maya");
        assert_eq!(remaining.model_key, 0x1234);
        assert_eq!(remaining.prompt_name_hash, original.prompt_name_hash);
        assert_eq!(remaining.rate_usd, 0);
        assert!(chat_profile(&[maya], 3).is_none());
        assert!(chat_profile(&[nobody()], CAPACITY).is_none());
        assert!(chat_profile(&PESTER_PROFILES, 8).is_none());
    }

    #[test]
    fn empty_card_cannot_be_called() {
        assert_eq!(nobody().model_key, 0);
        let c = card(&person());
        assert_eq!((c.display_name, slot_of_tex(c.portrait_tex_id)), ("Rosie", Some(3)));
    }
}

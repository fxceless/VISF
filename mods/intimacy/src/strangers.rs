//! **Strangers**: remembers every woman Jason picks up (her model, everything she wears, her photo) and
//! shows them in their own phone app, where they can be called over again. `pester.rs` draws the app.
//!
//! Kept in `strangers\` beside the runner's exe, outside the mod's own files, so updates don't lose it:
//! - `people.txt`: one line per person,
//! - `ttdb_ui.ttpf` + `slots.txt`: the phone picture file with one fixed-size photo slot per person.

use std::collections::HashSet;
use std::ffi::{CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::bootycall::CompanionSpec;
use crate::math::Vec3;
use crate::pester::{self, PESTER_PROFILES, PesterProfile};
use crate::rva::{entity_handle, is_ped_live, item_def_exists, ped_model_number};
use crate::strangers_photo as photo;
use crate::undress::{self, FemaleNudeProfile, Piece};

/// Phone pictures used as photo slots: card backs no screen shows. The last one is the "nobody yet" card.
const SLOT_TEX: [u64; 32] = [
    0xACF6_200D_D84B_08CB, 0x1197_7B20_A2ED_734D, 0x5BB2_4284_6E6F_E854, 0x2D7F_CE4F_E667_27B7,
    0x3311_07B3_E309_3DF0, 0xF0DA_58E1_5405_CA32, 0xF518_305D_1AC3_8C75, 0xF387_5F81_1112_F940,
    0x5484_D1DC_68FA_B160, 0xF9CC_5187_8D1F_8051, 0xB35E_D78B_2153_395D, 0x48AD_A443_7F04_1A66,
    0x67A0_2AB0_4573_C74A, 0x469C_69E0_AE7C_882F, 0xB7B1_EEDA_923D_4F38, 0xD9C3_5D4E_D573_85BA,
    0xB980_07C6_D225_A863, 0x1F91_9A7D_C59C_EC0B, 0xFCE4_38A8_1C58_0E2E, 0x8E76_54D8_6CB8_093B,
    0x7AA5_ECDF_2F3F_3D3C, 0xA6AA_FBA1_A489_3901, 0x9AF1_D3C8_3D28_D8E2, 0xE9D3_9B3E_BE70_FE42,
    0xD538_7101_C6E8_995C, 0x3CFC_92CE_84C7_6623, 0x9BF8_50E7_7E9F_5B0A, 0xEB41_51FA_0954_7563,
    0x8382_3401_60FE_D3CC, 0xD7EA_697A_D468_7C39, 0xD398_0305_B011_62B9, 0xB92A_067A_477E_A2A9,
];
pub const CAPACITY: usize = 31;

const NAMES: [&str; 64] = [
    "Rosie", "Dani", "Marina", "Tiana", "Jess", "Noelle", "Alana", "Brooke", "Carla", "Dahlia", "Erika", "Faith",
    "Gemma", "Holly", "Inez", "Jolene", "Kayla", "Leah", "Maya", "Nadia", "Olivia", "Paige", "Quinn", "Renee",
    "Sasha", "Tori", "Uma", "Vera", "Wendy", "Ximena", "Yara", "Zara", "Abby", "Bella", "Corinne", "Delia", "Esme",
    "Fiona", "Grace", "Heidi", "Ivy", "Joanna", "Keira", "Lena", "Molly", "Nina", "Opal", "Penny", "Rhea", "Stella",
    "Trina", "Valentina", "Willow", "Yvonne", "Aaliyah", "Blair", "Carmela", "Destiny", "Eva", "Frankie", "Gwen",
    "Iris", "Josie", "Kelsey",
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
    roster: &'static [PesterProfile],
}

static BOOK: Mutex<Book> = Mutex::new(Book { loaded: false, people: Vec::new(), roster: &[] });
static JOB: Mutex<Option<LookJob>> = Mutex::new(None);
static HAS_JOB: AtomicBool = AtomicBool::new(false);

fn dir() -> Option<PathBuf> {
    crate::keybinds::ini_path()?.parent().map(|p| p.join("strangers"))
}

/// True when the picture file with the photo slots is in place; without it the app stays off.
pub fn pictures_ready() -> bool {
    static READY: OnceLock<bool> = OnceLock::new();
    *READY.get_or_init(|| {
        let ok = dir().is_some_and(|d| d.join("ttdb_ui.ttpf").is_file() && d.join("slots.txt").is_file());
        tracing::info!("intimacy/strangers: photo file present = {ok}");
        ok
    })
}

/// File offset of `slot` from `slots.txt` (`slot picture-hash offset length` per line).
fn slot_offset(slots: &str, slot: usize) -> Option<u64> {
    let tex = *SLOT_TEX.get(slot)?;
    slots.lines().find_map(|l| {
        let f: Vec<&str> = l.split_whitespace().collect();
        let hit = f.len() == 4
            && f[0].parse() == Ok(slot)
            && u64::from_str_radix(f[1], 16) == Ok(tex)
            && f[3].parse() == Ok(photo::SLOT_LEN);
        if hit { f[2].parse().ok() } else { None }
    })
}

pub fn write_slot(slot: usize, data: &[u8]) -> Result<(), String> {
    let d = dir().ok_or("no folder")?;
    let list = std::fs::read_to_string(d.join("slots.txt")).map_err(|e| e.to_string())?;
    let offset = slot_offset(&list, slot).ok_or("slot not listed")?;
    photo::write_slot_file(&d.join("ttdb_ui.ttpf"), offset, data).map_err(|e| e.to_string())
}

/// Photo slot shown by `tex`, if it is one of ours.
pub fn slot_of_tex(tex: u64) -> Option<usize> {
    SLOT_TEX.iter().position(|&t| t == tex)
}

// ---------------------------------------------------------------------------------------------------
// people.txt
// ---------------------------------------------------------------------------------------------------

fn to_line(p: &Person) -> String {
    let pieces: Vec<String> =
        p.pieces.iter().map(|c| format!("{:08x}:{:08x}:{:08x}", c.item, c.variant, c.slot)).collect();
    format!(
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
    )
}

fn piece_from(text: &str) -> Option<Piece> {
    let v: Vec<u32> = text.split(':').map(|s| u32::from_str_radix(s, 16).ok()).collect::<Option<_>>()?;
    let [item, variant, slot] = v.try_into().ok()?;
    Some(Piece { item, variant, slot })
}

fn from_line(line: &str) -> Option<Person> {
    let f: Vec<&str> = line.trim().split('|').collect();
    if f.len() != 8 {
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
    };
    (p.slot < CAPACITY && p.age >= 18 && !p.name.is_empty()).then_some(p)
}

fn load_people(path: &Path) -> Vec<Person> {
    let mut out: Vec<Person> = Vec::new();
    for p in std::fs::read_to_string(path).unwrap_or_default().lines().filter_map(from_line) {
        if !out.iter().any(|q| q.slot == p.slot || q.name == p.name) {
            out.push(p);
        }
    }
    out
}

fn save_people(people: &[Person]) {
    let Some(d) = dir() else { return };
    let text: String = people.iter().map(|p| to_line(p) + "\r\n").collect();
    let tmp = d.join("people.tmp");
    if let Err(e) = std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, d.join("people.txt"))) {
        tracing::warn!("intimacy/strangers: list not saved: {e}");
    }
}

// ---------------------------------------------------------------------------------------------------
// Phone cards
// ---------------------------------------------------------------------------------------------------

fn leak_c(s: String) -> &'static CStr {
    Box::leak(CString::new(s.replace('\0', "")).unwrap_or_default().into_boxed_c_str())
}

/// Calendar date from days since 1970 (Howard Hinnant's algorithm).
fn day_text(day: u64) -> String {
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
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
    SPOTS.into_iter().min_by(|a, b| a.0.dist(p).total_cmp(&b.0.dist(p))).unwrap_or(SPOTS[0])
}

fn card(p: &Person) -> PesterProfile {
    let met = Vec3::new(p.pos[0], p.pos[1], p.pos[2]);
    let (spot, area) = nearest_spot(met);
    let name: &'static str = Box::leak(p.name.clone().into_boxed_str());
    let place = if p.is_club { "at a club" } else { "on the street" };
    PesterProfile {
        display_name: name,
        display_name_cstr: leak_c(p.name.clone()),
        card_name_cstr: leak_c(format!("{name}, {}", p.age)),
        occupation_cstr: leak_c(format!("Met {place} near {area}")),
        bio_cstr: leak_c(format!("You met {name} on {}. Press Y / Delete twice to remove her.", day_text(p.met_day))),
        matched_cstr: leak_c(format!("{name} still has your number! Press A / Enter to message her on WhatUp!")),
        model_key: p.model_key,
        outfit_id: None,
        portrait_tex_id: SLOT_TEX[p.slot],
        pickup_pos: if p.is_club { spot } else { met },
        pickup_area_name: if p.is_club { area } else { "the spot where you met" },
        nude_profile: undress::detect_ambient_female_profile_from_worn(&p.pieces)
            .unwrap_or_else(FemaleNudeProfile::lucia_default),
        chat_opening_cstr: c"Hey you! Wasn't sure you'd ever text me. What are you up to?",
        chat_resp_cstr: leak_c(format!("Meet up with {name}!")),
        chat_reply_crib_cstr: c"Yeah, I'm free. Send me the address, I'm on my way!",
        chat_reply_spot_cstr: if p.is_club {
            leak_c(format!("Sure! I'm by {area}, come pick me up."))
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
        bio_cstr: c"Flirt with someone on the street or in a club. If she says yes, she gets her photo taken and stays in here.",
        matched_cstr: c"Nobody yet",
        model_key: 0,
        portrait_tex_id: SLOT_TEX[CAPACITY],
        outfit_id: None,
        ..PESTER_PROFILES[0]
    }
}

fn refresh(b: &mut Book) {
    let mut cards: Vec<PesterProfile> = b.people.iter().map(card).collect();
    if cards.is_empty() {
        cards.push(nobody());
    }
    b.roster = Box::leak(cards.into_boxed_slice());
    pester::register_profile_labels(b.roster);
}

fn with_book<R>(f: impl FnOnce(&mut Book) -> R) -> R {
    let mut b = BOOK.lock().unwrap_or_else(|e| e.into_inner());
    if !b.loaded {
        b.loaded = true;
        b.people = dir().map(|d| load_people(&d.join("people.txt"))).unwrap_or_default();
        tracing::info!("intimacy/strangers: {} saved", b.people.len());
        refresh(&mut b);
    }
    f(&mut b)
}

/// Cards for the Strangers app, oldest first; never empty ("nobody yet" has `model_key == 0`).
pub fn roster() -> &'static [PesterProfile] {
    with_book(|b| b.roster)
}

fn pick_name(taken: &HashSet<&str>, seed: u64) -> &'static str {
    let start = (seed % NAMES.len() as u64) as usize;
    (0..NAMES.len()).map(|i| NAMES[(start + i) % NAMES.len()]).find(|n| !taken.contains(n)).unwrap_or(NAMES[start])
}

fn same_person(p: &Person, model_key: u64, pieces: &[Piece]) -> bool {
    p.model_key == model_key && p.pieces.len() == pieces.len() && p.pieces.iter().all(|x| pieces.contains(x))
}

/// Saves the woman Jason just picked up and returns the name she goes by from now on.
pub fn remember(ped: usize, model_key: u64, pos: Vec3, is_club: bool) -> Option<&'static str> {
    if !pictures_ready() {
        return None;
    }
    let pieces = undress::worn_pieces(ped);
    if pieces.is_empty() {
        photo::assign_slot(None);
        tracing::warn!("intimacy/strangers: nothing worn found on ped={ped:#x}, not saved");
        return None;
    }
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let seed = since.as_nanos() as u64 ^ model_key.rotate_left(17);
    with_book(|b| {
        if let Some(i) = b.people.iter().position(|p| same_person(p, model_key, &pieces)) {
            photo::assign_slot(Some(b.people[i].slot));
            return b.roster.get(i).map(|c| c.display_name);
        }
        let Some(slot) = (0..CAPACITY).find(|s| !b.people.iter().any(|p| p.slot == *s)) else {
            photo::assign_slot(None);
            undress::request_toast("STRANGERS", "Your list is full. Remove someone in the app to add new people.", 5.0);
            return None;
        };
        let name = {
            let taken: HashSet<&str> = b.people.iter().map(|p| p.name.as_str()).collect();
            pick_name(&taken, seed)
        };
        photo::assign_slot(Some(slot));
        b.people.push(Person {
            slot,
            name: name.into(),
            age: 21 + ((seed >> 8) % 14) as u32,
            model_key,
            is_club,
            met_day: since.as_secs() / 86_400,
            pos: [pos.x, pos.y, pos.z],
            pieces,
        });
        save_people(&b.people);
        refresh(b);
        tracing::info!("intimacy/strangers: saved '{name}' in slot {slot} (model={model_key:#018x})");
        undress::request_toast("STRANGERS", &format!("{name} was added to your phone."), 4.5);
        b.roster.last().map(|c| c.display_name)
    })
}

/// Removes the person on card `idx`.
pub fn forget(idx: usize) {
    with_book(|b| {
        if idx < b.people.len() {
            let p = b.people.remove(idx);
            save_people(&b.people);
            refresh(b);
            tracing::info!("intimacy/strangers: removed '{}'", p.name);
            undress::request_toast("STRANGERS", &format!("{} was removed.", p.name), 3.5);
        }
    });
}

// ---------------------------------------------------------------------------------------------------
// Giving a called-over stranger her saved look back
// ---------------------------------------------------------------------------------------------------

/// Called right after a companion is spawned: the model appears in a stock look, so queue the saved one.
pub fn on_companion_spawned(ped: usize, spec: &CompanionSpec) {
    if spec.outfit_id.is_some() || spec.is_male() {
        return;
    }
    let pieces = with_book(|b| {
        b.people.iter().find(|p| p.model_key == spec.model_key && p.name == spec.display_name).map(|p| p.pieces.clone())
    });
    let (Some(pieces), Some(handle)) = (pieces, entity_handle(ped)) else { return };
    let next_ms = crate::now_ms() + 250;
    if let Ok(mut j) = JOB.lock() {
        *j = Some(LookJob { ped, handle, pieces, next_ms, look_idx: 0, first_look: 0, tries: 0 });
        HAS_JOB.store(true, Ordering::Release);
    }
}

pub fn has_script_work() -> bool {
    HAS_JOB.load(Ordering::Acquire)
}

/// `(pieces to take off, pieces to put on)` to turn `worn` into `saved`.
fn look_steps(worn: &[Piece], saved: &[Piece]) -> (Vec<Piece>, Vec<Piece>) {
    let same = |a: &Piece, b: &Piece| {
        a.item == b.item && undress::wear_variant(a.variant) == undress::wear_variant(b.variant)
    };
    (
        worn.iter().filter(|w| !saved.iter().any(|s| same(s, w))).copied().collect(),
        saved.iter().filter(|s| !worn.iter().any(|w| same(s, w))).copied().collect(),
    )
}

/// Script thread, under the natives lock.
pub fn pump_script_thread_locked(now_ms: u64) {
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
    if !is_ped_live(job.ped) || entity_handle(job.ped) != Some(job.handle) || undress::is_outfit_in_use(job.ped) {
        return true;
    }
    let worn = undress::worn_pieces(job.ped);
    let (off, on) = look_steps(&worn, &job.pieces);
    if off.is_empty() && on.is_empty() {
        tracing::info!("intimacy/strangers: saved look is on (ped={:#x}, {} tries)", job.ped, job.tries);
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
    let off: Vec<Piece> =
        off.into_iter().filter(|w| missing == 0 || ready.iter().any(|r| r.slot == w.slot)).collect();
    undress::request_outfit(job.ped, &off, &ready);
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
            pieces: vec![piece(1, 0, 9), piece(0xFFFF_FFFF, 2, 8)],
        }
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
    fn slot_list_must_match_our_pictures() {
        let l = format!(
            "0 {:016x} 100 262175\n1 {:016x} 200 99\n2 {:016x} 300 262175\n",
            SLOT_TEX[0], SLOT_TEX[1], SLOT_TEX[5]
        );
        let got: Vec<_> = (0..4).map(|s| slot_offset(&l, s)).collect();
        assert_eq!(got, [Some(100), None, None, None]);
    }

    #[test]
    fn empty_card_cannot_be_called() {
        assert_eq!(nobody().model_key, 0);
        let c = card(&person());
        assert_eq!((c.display_name, slot_of_tex(c.portrait_tex_id)), ("Rosie", Some(3)));
    }
}

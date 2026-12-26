//! Body shape of one person: reads and sets the game's own body controls on her, and keeps the saved
//! ones on while she is around, and headphones off that she doesn't wear any more. Method by KLVS and Z-ROX, through the Modmee character editor (GPL-3.0).

use crate::rva::{base, entity_handle, is_ped_live, is_valid_ptr, rd};
use crate::strangers::{BODY_RANGE, Body};
use crate::undress::{self, Piece};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

const RVA_ENTITY_FROM_ID: usize = 0x04D9_FA40;
const ENTRY_ENTITY_FROM_ID: [u8; 16] =
    [0x48, 0x83, 0xec, 0x28, 0xe8, 0x17, 0, 0, 0, 0x48, 0x85, 0xc0, 0x74, 0x09, 0x48, 0x8b];
const RVA_SET_PARAM: usize = 0x04F9_5310;
const ENTRY_SET_PARAM: [u8; 16] =
    [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x58];
/// Component type numbers on the way from the entity to its controls.
const RVA_TYPES: [usize; 3] = [0x0ABC_3B18, 0x099A_9FE8, 0x0A95_DF30];
const BODY_CONTROL: u32 = 0x2DEE_FADD;

unsafe fn component(obj: usize, kind: usize) -> Option<usize> {
    for k in 0..6 {
        let s = unsafe { rd::<u8>(obj + 0x18 + kind * 6 + k)? };
        if s != 0x1E {
            return unsafe { rd::<usize>(obj + 0xA0 + s as usize * 8) }.filter(|&p| is_valid_ptr(p));
        }
    }
    None
}

unsafe fn controls_of(ped: usize) -> Option<usize> {
    let b = base();
    if b == 0 || !is_ped_live(ped) {
        return None;
    }
    unsafe {
        if rd::<[u8; 16]>(b + RVA_ENTITY_FROM_ID)? != ENTRY_ENTITY_FROM_ID
            || rd::<[u8; 16]>(b + RVA_SET_PARAM)? != ENTRY_SET_PARAM
        {
            return None;
        }
        let from_id: extern "win64" fn(u32) -> usize = std::mem::transmute(b + RVA_ENTITY_FROM_ID);
        let entity = from_id(rd::<u32>(ped + 0x9C)?);
        if !is_valid_ptr(entity) {
            return None;
        }
        let kind = |i: usize| rd::<u8>(b + RVA_TYPES[i]).map(usize::from);
        let obj = rd::<usize>(component(entity, kind(0)?)? + 8).filter(|&p| is_valid_ptr(p))?;
        let set = rd::<usize>(component(obj, kind(1)?)? + 0x18).filter(|&p| is_valid_ptr(p))?;
        let i = rd::<u8>(set + 0xC0 + kind(2)?).filter(|&i| i != 0xFF)?;
        rd::<usize>(set + 0x10 + i as usize * 8).filter(|&p| is_valid_ptr(p))
    }
}

/// Every body control she has with its value now. Script thread.
pub fn read(ped: usize) -> Body {
    unsafe {
        let Some(s) = controls_of(ped) else { return Vec::new() };
        let (Some(list), Some(n), Some(values)) = (rd::<usize>(s + 0x20), rd::<u32>(s + 0x50), rd::<usize>(s + 0x68))
        else {
            return Vec::new();
        };
        if !is_valid_ptr(list) || !is_valid_ptr(values) || n > 50_000 {
            return Vec::new();
        }
        (0..n as usize)
            .filter_map(|k| {
                let e = list + k * 12;
                if rd::<u32>(e + 4)? != BODY_CONTROL {
                    return None;
                }
                let v = rd::<f32>(values + rd::<u16>(e + 0xA)? as usize * 4).filter(|v| v.is_finite())?;
                Some((rd::<u32>(e)?, v))
            })
            .collect()
    }
}

/// Sets the controls she has. Script thread.
pub fn set(ped: usize, body: &[(u32, f32)]) {
    if body.is_empty() || !crate::adults::is_confirmed(ped) {
        return;
    }
    let has = read(ped);
    let Some(s) = (unsafe { controls_of(ped) }) else { return };
    let f: extern "win64" fn(usize, u32, f32) = unsafe { std::mem::transmute(base() + RVA_SET_PARAM) };
    for &(id, v) in body {
        if has.iter().any(|&(i, now)| i == id && (now - v).abs() > 0.002) {
            f(s, id, v.clamp(BODY_RANGE.0, BODY_RANGE.1));
        }
    }
}

struct Kept {
    ped: usize,
    handle: u32,
    body: Body,
    look: Vec<Piece>,
    next_ms: u64,
    /// Headphones: when to look again, and how often they had to go lately.
    ears_ms: u64,
    ears: u32,
}
static KEPT: Mutex<Option<Kept>> = Mutex::new(None);
static KEEPING: AtomicBool = AtomicBool::new(false);

/// Holds this body on her until she is gone: changing clothes can put the model's own back. The game also
/// puts a model's own headphones back on after a talk: only the ones in `look` stay.
pub fn keep(ped: usize, handle: u32, body: Body, look: Vec<Piece>) {
    if let Ok(mut k) = KEPT.lock() {
        let any = !body.is_empty() || !look.is_empty();
        KEEPING.store(any, Ordering::Release);
        *k = any.then_some(Kept { ped, handle, body, look, next_ms: 0, ears_ms: 0, ears: 0 });
    }
}

/// How long to leave her alone after headphones had to go for the `n`th time in a row, so that it never
/// goes back and forth all the time.
fn ears_pause(n: u32) -> u64 {
    (1_000u64 << n.min(6)).min(60_000)
}

fn mind_the_ears(x: &mut Kept, now: u64) {
    if now < x.ears_ms || x.look.is_empty() {
        return;
    }
    x.ears_ms = now + 500;
    if crate::strangers::is_dressing() || undress::is_outfit_in_use(x.ped) {
        return;
    }
    let (off, on) = crate::dressing::back_on(&undress::worn_pieces(x.ped), &x.look);
    if off.is_empty() {
        x.ears = 0;
        return;
    }
    let done = unsafe { undress::apply_contact_outfit_locked(x.ped, &off, &on) };
    tracing::info!("intimacy/body: the game put headphones {:08x} back on her: off again ({done:?})", off[0].item);
    x.ears += 1;
    x.ears_ms = now + ears_pause(x.ears);
}

pub fn has_script_work() -> bool {
    KEEPING.load(Ordering::Acquire)
}

/// Script thread, under the natives lock.
pub fn pump_script_thread_locked(now: u64) {
    if !has_script_work() || crate::fitting::owns_input() {
        return;
    }
    let Ok(mut k) = KEPT.lock() else { return };
    let Some(x) = k.as_mut() else { return };
    if !is_ped_live(x.ped) || entity_handle(x.ped) != Some(x.handle) {
        *k = None;
        KEEPING.store(false, Ordering::Release);
        return;
    }
    if now >= x.next_ms {
        x.next_ms = now + 500;
        set(x.ped, &x.body);
    }
    mind_the_ears(x, now);
}

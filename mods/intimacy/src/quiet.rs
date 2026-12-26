//! Two people say nothing while a photo is taken: what they say is written over the picture.

use crate::rva::{base, entity_handle, is_valid_ptr, rd, starts_with, wr};
use std::sync::{Mutex, OnceLock};

/// A part of a person by its number; 8 has what they may say.
const RVA_PED_COMPONENT: usize = 0x00A6_0AF0;
const ENTRY_PED_COMPONENT: &[u8] =
    &[0x48, 0x83, 0xEC, 0x28, 0xE8, 0xE7, 0x00, 0x00, 0x00, 0x48, 0x8D, 0x48, 0x68, 0x48, 0x85, 0xC0];
const SPEECH: u32 = 8;
/// In there: no lines from scripts, and none of their own.
const SPEECH_FLAGS: usize = 0x4A;
const SILENT: u8 = 0x02 | 0x08;
/// The voice of whoever has the number at `ped + 0x9C`, and what stops it (`STOP_CURRENT_PLAYING_SPEECH`).
const RVA_PED_AUDIO: usize = 0x00FB_E600;
const ENTRY_PED_AUDIO: &[u8] =
    &[0x48, 0x83, 0xEC, 0x28, 0xE8, 0xA7, 0x4A, 0xE1, 0x03, 0x48, 0x85, 0xC0, 0x74, 0x0C, 0x48, 0x89, 0xC1, 0x48];
const RVA_STOP_SPEECH: usize = 0x05B1_72D0;
const ENTRY_STOP_SPEECH: &[u8] =
    &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x89, 0xCF, 0x48, 0x8D, 0x0D, 0x6F, 0x12, 0x0B];

/// Each of the two, and what they were allowed to say before.
static HELD: Mutex<Vec<((usize, u32), u8)>> = Mutex::new(Vec::new());

/// All three are what they should be: otherwise only this stays off.
fn known() -> bool {
    static KNOWN: OnceLock<bool> = OnceLock::new();
    *KNOWN.get_or_init(|| {
        starts_with(RVA_PED_COMPONENT, ENTRY_PED_COMPONENT, "who may talk")
            && starts_with(RVA_PED_AUDIO, ENTRY_PED_AUDIO, "a person's voice")
            && starts_with(RVA_STOP_SPEECH, ENTRY_STOP_SPEECH, "stopping a line")
    })
}

unsafe fn flags(ped: usize) -> Option<usize> {
    let part: unsafe extern "win64" fn(usize, u32) -> usize = unsafe { std::mem::transmute(base() + RVA_PED_COMPONENT) };
    Some(unsafe { part(ped, SPEECH) }).filter(|&p| is_valid_ptr(p)).map(|p| p + SPEECH_FLAGS)
}

/// Script thread, under the natives lock.
pub fn hold_locked(peds: [(usize, u32); 2]) {
    let Ok(mut held) = HELD.lock() else { return };
    if !known() {
        return;
    }
    for ped in peds {
        if held.iter().any(|h| h.0 == ped) || entity_handle(ped.0) != Some(ped.1) {
            continue;
        }
        let Some(at) = (unsafe { flags(ped.0) }) else { continue };
        let Some(was) = (unsafe { rd::<u8>(at) }) else { continue };
        unsafe { wr::<u8>(at, was | SILENT) };
        held.push((ped, was & SILENT));
        let Some(id) = (unsafe { rd::<u32>(ped.0 + 0x9C) }) else { continue };
        unsafe {
            let voice: unsafe extern "win64" fn(u32) -> usize = std::mem::transmute(base() + RVA_PED_AUDIO);
            let stop: unsafe extern "win64" fn(usize, u32) = std::mem::transmute(base() + RVA_STOP_SPEECH);
            let voice = voice(id);
            if is_valid_ptr(voice) {
                stop(voice, 0);
            }
        }
    }
}

/// Script thread, under the natives lock: they may say again what they could before.
pub fn release_locked() {
    let Ok(mut held) = HELD.lock() else { return };
    for (ped, was) in held.drain(..) {
        if entity_handle(ped.0) != Some(ped.1) {
            continue;
        }
        unsafe {
            if let Some(at) = flags(ped.0)
                && let Some(now) = rd::<u8>(at)
            {
                wr::<u8>(at, now & !SILENT | was);
            }
        }
    }
}

#[cfg(test)]
pub const ENTRIES: [(usize, &[u8]); 3] = [
    (RVA_PED_COMPONENT, ENTRY_PED_COMPONENT),
    (RVA_PED_AUDIO, ENTRY_PED_AUDIO),
    (RVA_STOP_SPEECH, ENTRY_STOP_SPEECH),
];

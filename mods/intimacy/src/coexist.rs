//! Hooks that leave the game's functions looking stock, so other mods can live next to this one.
//!
//! Body and wardrobe editors (ModMee) compare the first bytes of the skeleton, outfit and
//! lock-release routines and refuse to work when they differ; some then hook those routines
//! themselves. The three routines below are only ever called from the listed places in 1.0.2.1
//! (no pointer to them exists in the image), so those calls are redirected instead of the entry.
//! The lock release has about 15,000 callers: it is hooked behind the compared bytes.
//!
//! Each hook is checked as a whole before the first write. When a check fails, `install` uses the
//! usual entry detour for that function: this mod keeps working, the other one may not.

use std::sync::atomic::{AtomicUsize, Ordering};

use crate::rva::{
    ENTRY_APPLY_OUTFIT, ENTRY_CR_SKELETON_POSE_UPDATE, ENTRY_CR_SKELETON_UPDATE, RVA_APPLY_OUTFIT,
    RVA_CR_SKELETON_POSE_UPDATE, RVA_CR_SKELETON_UPDATE, RVA_NATIVES_LOCK, RVA_UNLOCK,
};

/// `APPLY_OUTFIT` without any other mod's hook on its entry (0: not available). Our own undressing
/// uses it: ModMee's hook there puts the look saved in it back on the played character.
pub static APPLY_OUTFIT_DIRECT: AtomicUsize = AtomicUsize::new(0);

const CALLS_APPLY_OUTFIT: &[usize] = &[
    0x006E_8535, 0x019E_4EC8, 0x0279_7E32, 0x0399_90B1, 0x0399_91E8, 0x0399_93C3,
];
const CALLS_SKELETON_UPDATE: &[usize] = &[
    0x0032_94DF, 0x006F_6B06, 0x012F_6AF8, 0x014D_2C5F, 0x014D_2CB9, 0x018E_C5A6,
    0x01A2_7D2C, 0x01FD_934F, 0x0201_B20E, 0x0310_9832, 0x0310_9D7F, 0x0310_9F36,
    0x035B_6A21, 0x040A_91E9, 0x040A_9230, 0x0482_A906, 0x0483_0801, 0x04DA_4D9A,
    0x053D_D638,
];
const CALLS_SKELETON_POSE: &[usize] = &[
    0x0032_9761, 0x02BB_4564, 0x048A_B436, 0x04DA_56C3,
];

/// Places the hook for `rva` without changing the function's entry, if it is one of the four.
/// `None`: not one of them, or it could not be done and nothing was changed.
pub fn place(base: usize, rva: usize, hook: usize, original: &AtomicUsize) -> Option<()> {
    let (entry, calls, direct) = match rva {
        RVA_UNLOCK => {
            let tail = crate::undress::hook_unlock_tail as *const () as usize;
            return note(rva, bbc_mods::host::unlock_tail(base + rva, base + RVA_NATIVES_LOCK, tail, original));
        }
        RVA_APPLY_OUTFIT => (ENTRY_APPLY_OUTFIT, CALLS_APPLY_OUTFIT, Some(&APPLY_OUTFIT_DIRECT)),
        RVA_CR_SKELETON_UPDATE => (ENTRY_CR_SKELETON_UPDATE, CALLS_SKELETON_UPDATE, None),
        RVA_CR_SKELETON_POSE_UPDATE => (ENTRY_CR_SKELETON_POSE_UPDATE, CALLS_SKELETON_POSE, None),
        _ => return None,
    };
    let sites: Vec<usize> = calls.iter().map(|c| base + c).collect();
    // Before the calls are redirected: the hook needs its original from the first call on.
    original.store(base + rva, Ordering::Release);
    note(rva, bbc_mods::host::call_sites(base + rva, entry, &sites, hook, direct))
}

fn note(rva: usize, done: Result<(), String>) -> Option<()> {
    match done {
        Ok(()) => {
            tracing::info!("intimacy: +{rva:#x} hooked with its entry left stock (other mods can use it)");
            Some(())
        }
        Err(e) => {
            tracing::warn!("intimacy: +{rva:#x} gets an entry hook instead ({e}); ModMee may refuse to run");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn call_lists_are_sorted_and_without_repeats() {
        for (list, n) in [(CALLS_APPLY_OUTFIT, 6), (CALLS_SKELETON_UPDATE, 19), (CALLS_SKELETON_POSE, 4)] {
            assert_eq!(list.len(), n);
            assert!(list.windows(2).all(|w| w[0] + 5 <= w[1]));
        }
    }
}

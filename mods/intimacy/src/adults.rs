//! **Adults only.** The one check every feature that picks, meets, undresses or poses someone goes through.
//!
//! The game's own data has children in it, and species plus gender (`is_ped_female_human`) says nothing
//! about age. So nobody counts as an adult by default: a person is confirmed when their model or the head
//! they wear is on the game's adult lists, and nothing they wear comes from a child's wardrobe. Anybody
//! who can't be read, or isn't on a list, is refused.

use crate::adults_table::{ADULT_HEADS, ADULT_MODELS, CHILD_ITEMS, CHILD_MODELS};
use crate::rva::{self, JASON_MODEL_KEY, LUCIA_MODEL_KEY, MANDY_MODEL_KEY};
use std::sync::Mutex;

/// Size factor in the model info. Scaled to body length, an adult is at least `MIN_LENGTH_M` long.
const MODEL_FRAME_OFF: usize = 0x1CC;
const BODY_LENGTH_M: f32 = 1.435;
const MIN_LENGTH_M: f32 = 1.29;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    Unreadable,
    ChildModel,
    ChildItem,
    NotListed,
    TooSmall,
}

/// The lists alone, without a live ped: for saved contacts.
pub fn check_lists(model_key: u64, items: impl IntoIterator<Item = u32>) -> Result<(), Refused> {
    if model_key == 0 {
        return Err(Refused::Unreadable);
    }
    if CHILD_MODELS.binary_search(&model_key).is_ok() {
        return Err(Refused::ChildModel);
    }
    let mut adult = matches!(model_key, JASON_MODEL_KEY | LUCIA_MODEL_KEY | MANDY_MODEL_KEY)
        || ADULT_MODELS.binary_search(&model_key).is_ok();
    let mut any = false;
    for item in items {
        any = true;
        if CHILD_ITEMS.binary_search(&item).is_ok() {
            return Err(Refused::ChildItem);
        }
        adult |= ADULT_HEADS.binary_search(&item).is_ok();
    }
    match (any, adult) {
        (false, _) => Err(Refused::Unreadable),
        (true, false) => Err(Refused::NotListed),
        (true, true) => Ok(()),
    }
}

fn check_live(ped: usize) -> Result<(), Refused> {
    let key = rva::ped_model_key64(ped).ok_or(Refused::Unreadable)?;
    check_lists(key, crate::undress::worn_pieces(ped).iter().map(|p| p.item))?;
    let frame = rva::ped_model_float(ped, MODEL_FRAME_OFF).filter(|f| (0.8..=1.25).contains(f)).ok_or(Refused::Unreadable)?;
    if frame * BODY_LENGTH_M < MIN_LENGTH_M { Err(Refused::TooSmall) } else { Ok(()) }
}

/// The last people refused, so a scan several times a second logs each of them once.
static SAID: Mutex<[u32; 16]> = Mutex::new([0; 16]);

/// `true` only for a live ped that is positively confirmed as an adult right now.
pub fn is_confirmed(ped: usize) -> bool {
    match check_live(ped) {
        Ok(()) => true,
        Err(why) => {
            let handle = rva::entity_handle(ped).unwrap_or(0);
            if let Ok(mut said) = SAID.lock()
                && !said.contains(&handle)
            {
                said.rotate_right(1);
                said[0] = handle;
                tracing::info!(
                    "intimacy/adults: left out ped={ped:#x} model={:#018x}: {why:?}",
                    rva::ped_model_key64(ped).unwrap_or(0)
                );
            }
            false
        }
    }
}

/// Told once when a scene is refused, so it doesn't look like a bug.
pub fn refuse_scene() {
    crate::undress::request_toast("VISF", "Adults only: this person couldn't be confirmed as an adult.", 4.5);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_are_sorted_and_never_overlap() {
        assert!(ADULT_MODELS.windows(2).all(|w| w[0] < w[1]) && CHILD_MODELS.windows(2).all(|w| w[0] < w[1]));
        assert!(ADULT_HEADS.windows(2).all(|w| w[0] < w[1]) && CHILD_ITEMS.windows(2).all(|w| w[0] < w[1]));
        assert!(CHILD_MODELS.iter().all(|m| ADULT_MODELS.binary_search(m).is_err()));
        assert!(CHILD_ITEMS.iter().all(|i| ADULT_HEADS.binary_search(i).is_err()));
    }

    #[test]
    fn nobody_is_an_adult_by_default() {
        let head = ADULT_HEADS[0];
        assert_eq!(check_lists(0x1234, [head, 7]), Ok(()));
        assert_eq!(check_lists(0x1234, [7, 8]), Err(Refused::NotListed));
        assert_eq!(check_lists(0x1234, []), Err(Refused::Unreadable));
        assert_eq!(check_lists(0, [head]), Err(Refused::Unreadable));
        assert_eq!(check_lists(ADULT_MODELS[0], []), Err(Refused::Unreadable));
        assert_eq!(check_lists(ADULT_MODELS[0], [7]), Ok(()));
        assert_eq!(check_lists(LUCIA_MODEL_KEY, [7]), Ok(()));
    }

    #[test]
    fn a_child_mark_beats_everything_else() {
        for model in CHILD_MODELS {
            assert_eq!(check_lists(model, [ADULT_HEADS[0]]), Err(Refused::ChildModel));
        }
        for item in CHILD_ITEMS {
            assert_eq!(check_lists(ADULT_MODELS[0], [ADULT_HEADS[0], item]), Err(Refused::ChildItem));
            assert_eq!(check_lists(LUCIA_MODEL_KEY, [item]), Err(Refused::ChildItem));
        }
    }

    #[test]
    fn an_unreadable_ped_is_refused() {
        assert!(!is_confirmed(0));
    }
}

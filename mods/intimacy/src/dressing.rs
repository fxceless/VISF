//! What the game makes of a change of clothes. It has the last word on what goes together: some hats take
//! headphones off and the other way round, and next to another piece one may be worn another way. Asking for
//! the older piece again takes the new one off, and so on without end. So the newest one stays on, and what
//! the game did with the rest is accepted.

use crate::strangers::look_steps;
use crate::undress::{Piece, wear_variant};

/// So often the game may put a piece on or leave it off against what was asked, then it has its way.
const REFUSALS: u8 = 2;

struct Asked {
    had: Vec<Piece>,
    off: Vec<Piece>,
    on: Vec<Piece>,
    newest: Option<Piece>,
}

#[derive(Default)]
pub struct Fit {
    /// The last change, until it shows on her.
    asked: Option<Asked>,
    /// Places on the body that don't go together: the newer one, and the one the game emptied for it.
    apart: Vec<(u32, u32)>,
    /// Worn another way than asked: the item, the way asked for, and the way it is.
    ways: Vec<(u32, u32, u32)>,
    /// The item, whether it was to go on or off, and how often it didn't.
    refused: Vec<(u32, bool, u8)>,
}

fn has(list: &[Piece], item: u32) -> bool {
    list.iter().any(|p| p.item == item)
}

impl Fit {
    /// The player chose something for this place: it wins over what it doesn't go with.
    pub fn chosen(&mut self, p: Piece) {
        for pair in self.apart.iter_mut().filter(|a| a.1 == p.slot) {
            *pair = (pair.1, pair.0);
        }
        self.ways.clear();
        self.refused.retain(|r| r.0 != p.item);
    }

    /// The player took it off, or something else changed: ask for everything the usual way again.
    pub fn removed(&mut self, item: u32) {
        self.ways.clear();
        self.refused.retain(|r| r.0 != item);
    }

    /// `look` without what the game takes off for something newer in it.
    pub fn goes(&self, look: &[Piece]) -> Vec<Piece> {
        let lost = |p: &Piece| self.apart.iter().any(|&(new, old)| old == p.slot && look.iter().any(|w| w.slot == new));
        look.iter().filter(|p| !lost(p)).copied().collect()
    }

    /// The game wants this one on although it was to come off.
    pub fn insists(&self, item: u32) -> bool {
        self.gave_up(item, false)
    }

    fn gave_up(&self, item: u32, on: bool) -> bool {
        self.refused.iter().any(|r| (r.0, r.1) == (item, on) && r.2 >= REFUSALS)
    }

    fn refuse(&mut self, item: u32, on: bool, times: u8) {
        match self.refused.iter_mut().find(|r| (r.0, r.1) == (item, on)) {
            Some(r) => r.2 = r.2.saturating_add(times),
            None => self.refused.push((item, on, times)),
        }
    }

    /// Leaves these as they are from now on.
    pub fn accept(&mut self, off: &[Piece], on: &[Piece]) {
        off.iter().for_each(|p| self.refuse(p.item, false, REFUSALS));
        on.iter().for_each(|p| self.refuse(p.item, true, REFUSALS));
    }

    /// `(off, on)` was asked for while she had `had` on. `newest` is what the player is choosing right now.
    pub fn asked(&mut self, had: Vec<Piece>, off: Vec<Piece>, on: Vec<Piece>, newest: Option<Piece>) {
        self.asked = Some(Asked { had, off, on, newest });
    }

    /// Something else is on show: the last answer doesn't matter any more.
    pub fn drop_question(&mut self) {
        self.asked = None;
    }

    /// Looks at what came of the last change once it is on her. True when there was something to learn.
    pub fn learn(&mut self, worn: &[Piece]) -> bool {
        let still = |a: &Asked| a.had.len() == worn.len() && a.had.iter().all(|p| worn.contains(p));
        let Some(a) = self.asked.take_if(|a| !still(a)) else { return false };
        let newest = a.newest.filter(|n| has(worn, n.item));
        let mut told = Vec::new();
        // What went without being asked to, and what never came.
        let went = a.had.iter().filter(|p| !has(&a.off, p.item));
        for p in went.chain(&a.on).filter(|p| !has(worn, p.item)) {
            match newest {
                Some(n) if n.slot != p.slot => {
                    if !self.apart.contains(&(n.slot, p.slot)) {
                        self.apart.retain(|&x| x != (p.slot, n.slot));
                        self.apart.push((n.slot, p.slot));
                    }
                    told.push(format!("{:08x} in {:08x} went for {:08x} in {:08x}", p.item, p.slot, n.item, n.slot));
                }
                // The one the player is choosing is asked for until the room gives up on it.
                _ if a.newest.is_some_and(|n| n.item == p.item) => {}
                _ => {
                    self.refuse(p.item, true, 1);
                    told.push(format!("{:08x} in {:08x} stays off", p.item, p.slot));
                }
            }
        }
        for w in worn {
            let before = a.on.iter().find(|p| p.item == w.item).or_else(|| a.had.iter().find(|p| p.item == w.item));
            let (is, was) = (wear_variant(w.variant), before.map(|p| wear_variant(p.variant)));
            if has(&a.off, w.item) && !has(&a.on, w.item) || was.is_none() {
                self.refuse(w.item, false, 1);
                told.push(format!("{:08x} in {:08x} stays on", w.item, w.slot));
            } else if let Some(was) = was.filter(|&was| was != is) {
                self.ways.retain(|x| x.0 != w.item || x.1 != was);
                self.ways.push((w.item, was, is));
                told.push(format!("{:08x} in {:08x} is worn as {is:08x}, not {was:08x}", w.item, w.slot));
            }
        }
        if !told.is_empty() {
            tracing::info!("intimacy/dressing: the game's own doing: {}", told.join("; "));
        }
        true
    }

    /// `(pieces to take off, pieces to put on)` to turn `worn` into `want`, as far as the game goes along.
    pub fn steps(&self, worn: &[Piece], want: &[Piece]) -> (Vec<Piece>, Vec<Piece>) {
        let (mut off, mut on) = look_steps(worn, &self.goes(want));
        for &(item, asked, is) in &self.ways {
            let at = |list: &[Piece], v: u32| list.iter().position(|p| p.item == item && wear_variant(p.variant) == v);
            if let (Some(i), Some(k)) = (at(&off, is), at(&on, asked)) {
                off.remove(i);
                on.remove(k);
            }
        }
        off.retain(|p| has(&on, p.item) || !self.gave_up(p.item, false));
        on.retain(|p| !self.gave_up(p.item, true));
        (off, on)
    }
}

/// Headphones the game put back on by itself, as it does with a model's own ones after a talk:
/// `(what has to go, what belongs there)`.
pub fn back_on(worn: &[Piece], look: &[Piece]) -> (Vec<Piece>, Vec<Piece>) {
    const HEADPHONES: u32 = 0xBCC9_A791;
    let ears = |list: &[Piece], not: &[Piece]| -> Vec<Piece> {
        list.iter().filter(|p| p.slot == HEADPHONES && !has(not, p.item)).copied().collect()
    };
    let off = ears(worn, look);
    let on = if off.is_empty() { Vec::new() } else { ears(look, worn) };
    (off, on)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: Piece = Piece { item: 1, variant: 0, slot: 90 };
    const HAIR: Piece = Piece { item: 2, variant: 0, slot: 91 };
    const TOP: Piece = Piece { item: 3, variant: 0, slot: 92 };
    const PHONES: Piece = Piece { item: 4, variant: 0, slot: 0xBCC9_A791 };
    const HAT: Piece = Piece { item: 5, variant: 0, slot: 93 };
    const CAP: Piece = Piece { item: 6, variant: 0, slot: 93 };

    /// A game in which hats and headphones don't go together: the one asked for last stays.
    fn play(worn: &mut Vec<Piece>, off: &[Piece], on: &[Piece]) {
        worn.retain(|w| !off.contains(w));
        for p in on {
            worn.retain(|w| w.slot != p.slot);
            let hat = p.slot == HAT.slot;
            if hat || p.slot == PHONES.slot {
                worn.retain(|w| w.slot != if hat { PHONES.slot } else { HAT.slot });
            }
            worn.push(*p);
        }
    }

    /// Plays until nothing is asked for any more; how many changes that took.
    fn settle(fit: &mut Fit, worn: &mut Vec<Piece>, want: &[Piece], newest: Option<Piece>) -> usize {
        for n in 0..20 {
            fit.learn(worn);
            let (off, on) = fit.steps(worn, want);
            if off.is_empty() && on.is_empty() {
                return n;
            }
            fit.asked(worn.clone(), off.clone(), on.clone(), newest);
            play(worn, &off, &on);
        }
        panic!("no end to it: {worn:?}");
    }

    #[test]
    fn a_hat_and_headphones_take_turns_without_flipping() {
        let mut fit = Fit::default();
        let mut worn = vec![HEAD, HAIR, TOP, PHONES];
        fit.chosen(HAT);
        assert_eq!(settle(&mut fit, &mut worn, &[HEAD, HAIR, TOP, PHONES, HAT], Some(HAT)), 1);
        assert_eq!(worn, [HEAD, HAIR, TOP, HAT]);
        // The next hat too, now that it is known.
        fit.chosen(CAP);
        assert_eq!(settle(&mut fit, &mut worn, &[HEAD, HAIR, TOP, PHONES, CAP], Some(CAP)), 1);
        assert_eq!(worn, [HEAD, HAIR, TOP, CAP]);
        // Only looked at: her headphones are back when it is gone.
        assert_eq!(settle(&mut fit, &mut worn, &[HEAD, HAIR, TOP, PHONES], None), 1);
        assert_eq!(worn, [HEAD, HAIR, TOP, PHONES]);
        // Headphones over a hat: now they are the newer ones.
        let mut worn = vec![HEAD, HAIR, HAT];
        fit.chosen(PHONES);
        assert_eq!(settle(&mut fit, &mut worn, &[HEAD, HAIR, HAT, PHONES], Some(PHONES)), 1);
        assert_eq!(worn, [HEAD, HAIR, PHONES]);
    }

    #[test]
    fn without_that_it_would_never_end() {
        let want = [HEAD, PHONES, HAT];
        let mut worn = vec![HEAD, PHONES];
        for _ in 0..10 {
            let (off, on) = look_steps(&worn, &want);
            assert!(!on.is_empty());
            play(&mut worn, &off, &on);
        }
    }

    #[test]
    fn another_way_to_wear_it_is_accepted_until_the_player_changes_something() {
        let mut fit = Fit::default();
        let under = Piece { variant: 77, ..PHONES };
        let want = [HEAD, PHONES, HAT];
        fit.asked(vec![HEAD, PHONES], vec![], vec![HAT], Some(HAT));
        let worn = [HEAD, under, HAT];
        assert!(fit.learn(&worn));
        assert_eq!(fit.steps(&worn, &want), (vec![], vec![]));
        fit.chosen(CAP);
        assert_eq!(fit.steps(&worn, &[HEAD, PHONES]), (vec![under, HAT], vec![PHONES]));
    }

    #[test]
    fn what_the_game_adds_is_taken_off_once_and_then_left() {
        let mut fit = Fit::default();
        let slip = Piece { item: 9, variant: 0, slot: 95 };
        let mut worn = vec![HEAD, TOP];
        let mut asked = 0;
        loop {
            fit.learn(&worn);
            let (off, on) = fit.steps(&worn, &[HEAD]);
            if off.is_empty() && on.is_empty() {
                break;
            }
            asked += 1;
            assert!(asked < 5);
            fit.asked(worn.clone(), off, on, None);
            // It comes with nothing on, and another one of it each time.
            worn = vec![HEAD, Piece { variant: asked, ..slip }];
        }
        assert_eq!(asked, 2);
        assert!(fit.insists(slip.item) && !fit.insists(HEAD.item));
        fit.removed(slip.item);
        assert_eq!(fit.steps(&worn, &[HEAD]).0.len(), 1, "asked for by the player it is tried again");
    }

    #[test]
    fn nothing_is_learned_while_it_still_loads() {
        let mut fit = Fit::default();
        fit.asked(vec![HEAD, PHONES], vec![], vec![HAT], Some(HAT));
        assert!(!fit.learn(&[PHONES, HEAD]));
        assert!(fit.learn(&[HEAD, HAT]));
        assert!(!fit.learn(&[HEAD, HAT]));
        assert_eq!(fit.goes(&[HEAD, PHONES, HAT]), [HEAD, HAT]);
        assert_eq!(fit.goes(&[HEAD, PHONES]), [HEAD, PHONES]);
    }

    #[test]
    fn the_piece_being_chosen_is_not_given_up_here() {
        let mut fit = Fit::default();
        for _ in 0..4 {
            fit.asked(vec![HEAD, PHONES], vec![], vec![TOP, HAT], Some(HAT));
            assert!(fit.learn(&[HEAD, PHONES, TOP]));
        }
        assert_eq!(fit.steps(&[HEAD, PHONES, TOP], &[HEAD, PHONES, TOP, HAT]).1, [HAT]);
        // Something else that never comes is.
        for _ in 0..2 {
            fit.asked(vec![HEAD], vec![], vec![TOP, HAIR], None);
            fit.learn(&[HEAD, TOP]);
        }
        assert_eq!(fit.steps(&[HEAD, TOP], &[HEAD, TOP, HAIR]).1, []);
    }

    #[test]
    fn only_headphones_that_are_not_hers_go() {
        let other = Piece { item: 40, ..PHONES };
        assert_eq!(back_on(&[HEAD, PHONES], &[HEAD, HAT]), (vec![PHONES], vec![]));
        assert_eq!(back_on(&[HEAD, PHONES], &[HEAD, other]), (vec![PHONES], vec![other]));
        // Hers are on, or the game took them off for a talk: both fine.
        assert_eq!(back_on(&[HEAD, other], &[HEAD, other]), (vec![], vec![]));
        assert_eq!(back_on(&[HEAD, HAT], &[HEAD, other]), (vec![], vec![]));
    }
}

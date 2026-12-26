//! Everything that can be done with a saved stranger, from her card or by looking at her: a new photo, her
//! outfit and body, another name, sending or copying her to the other phone, removing her.
//!
//! Look at her from close by, or focus on her with LT from anywhere, and a prompt offers the menu. It,
//! the name being typed and the questions are boxes from `fitting_panel`; while one is open the game gets
//! no buttons at all.

use crate::fitting_panel::{self, Popup, Prompt, View};
use crate::math::Vec3;
use crate::rva::{self, entity_world_pos, is_ped_live, local_player_ped};
use crate::strangers::{self, Contact, NAME_MARKS, NAME_MAX};
use crate::strangers_studio::{self as studio, Repeat, again};
use crate::{fitting, focus, pester, undress};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Photo,
    Outfit,
    Rename,
    Send,
    Copy,
    Remove,
}
const ACTIONS: [Action; 6] =
    [Action::Photo, Action::Outfit, Action::Rename, Action::Send, Action::Copy, Action::Remove];

/// So long "Remove" can't be pressed yet.
const WAIT_MS: u64 = 3_000;
/// Nothing pressed for this long: closed again.
const IDLE_MS: u64 = 60_000;
/// After it closed the buttons stay away from the game until they are up, but not longer than this.
const RELEASE_MS: u64 = 1_500;

/// Letters for the controller; the last line is the space bar.
const LETTERS: [&str; 5] = ["ABCDEFG", "HIJKLMN", "OPQRSTU", "VWXYZ-'", " "];

#[derive(Clone, Debug, PartialEq)]
enum Screen {
    /// The chosen line of `ACTIONS`.
    Options(usize),
    Rename { text: String, at: (usize, usize), wrong: Option<&'static str> },
    Remove { since: u64 },
    HandOver { copy: bool },
}

struct Menu {
    who: Contact,
    screen: Screen,
    /// Opened by looking at her: over when she leaves.
    here: bool,
    last_input: u64,
    dirs: Repeat,
    delete: u64,
}

static MENU: Mutex<Option<Menu>> = Mutex::new(None);
const CLOSED: u8 = 0;
const OPEN: u8 = 1;
const RELEASE: u8 = 2;
static PHASE: AtomicU8 = AtomicU8::new(CLOSED);
/// How often the script thread looks whether she is being looked at.
const LOOK_MS: u64 = 60;
static NEXT_LOOK: AtomicU64 = AtomicU64::new(0);
/// The prompt is on the screen.
static OFFERED: AtomicBool = AtomicBool::new(false);

/// The buttons. Pressed this frame unless it says held.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Buttons {
    /// Held: up, down, left, right.
    pub dir: [bool; 4],
    pub a: bool,
    pub b: bool,
    pub y: bool,
    pub enter: bool,
    pub escape: bool,
    pub delete: bool,
    pub backspace: bool,
    /// Held: X or Backspace.
    pub erase: bool,
    /// Letters typed on the keyboard, as they are on the keys, and Shift.
    pub typed: String,
    pub shift: bool,
}

pub fn owns_input() -> bool {
    PHASE.load(Ordering::Acquire) != CLOSED
}

/// Opened from a card in the app: the phone is out and the left stick walks.
pub fn is_on_phone() -> bool {
    owns_input() && MENU.lock().is_ok_and(|m| m.as_ref().is_some_and(|m| !m.here))
}

/// The prompt has R3 / O now.
pub fn is_offered() -> bool {
    OFFERED.load(Ordering::Acquire)
}

fn open(who: Contact, screen: Screen, here: bool, now: u64) {
    if let Ok(mut m) = MENU.lock()
        && !owns_input()
    {
        *m = Some(Menu { who, screen, here, last_input: now, dirs: Repeat::default(), delete: 0 });
        PHASE.store(OPEN, Ordering::Release);
    }
}

/// A button on her card.
pub fn choose(who: Contact, action: Action, now: u64) {
    if let Some(screen) = start(&who, action, false, now) {
        open(who, screen, false, now);
    }
}

/// R3 / O while the prompt is there.
pub fn on_prompt_pressed(now: u64) {
    if is_offered()
        && let Some(who) = present()
    {
        open(who, Screen::Options(0), true, now);
    }
}

/// Does it, or says what to ask first. `here`: the player looks at her.
fn start(who: &Contact, action: Action, here: bool, now: u64) -> Option<Screen> {
    match action {
        Action::Photo => studio::request(who.name, who.model_key, here, now),
        Action::Outfit => fitting::request(who.name, who.model_key, here, now),
        Action::Rename => return Some(Screen::Rename { text: String::new(), at: (0, 0), wrong: None }),
        Action::Send => return Some(Screen::HandOver { copy: false }),
        Action::Copy => return Some(Screen::HandOver { copy: true }),
        Action::Remove => return Some(Screen::Remove { since: now }),
    }
    None
}

/// The saved stranger who is with the player.
fn present() -> Option<Contact> {
    let ped = crate::bootycall::active_companion_ped()?;
    strangers::contact(crate::bootycall::active_companion_name(), rva::ped_model_key64(ped)?)
}

enum Step {
    Stay,
    Do(Action),
    Close,
}

impl Menu {
    fn step(&mut self, b: &Buttons, now: u64) -> Step {
        let dir = self.dirs.steps(b.dir, now);
        let back = b.b || b.escape || b.backspace;
        match &mut self.screen {
            Screen::Options(row) => {
                let n = ACTIONS.len();
                if dir[0] != dir[1] {
                    *row = (*row + if dir[1] { 1 } else { n - 1 }) % n;
                }
                if b.a || b.enter {
                    return Step::Do(ACTIONS[*row]);
                }
            }
            Screen::Rename { text, at, wrong } => {
                move_letter(at, dir);
                let before = text.len();
                b.typed.chars().for_each(|c| type_letter(text, c, b.shift));
                if b.a {
                    type_letter(text, letter(*at), false);
                }
                if again(&mut self.delete, b.erase, now) {
                    text.pop();
                }
                if text.len() != before {
                    *wrong = None;
                }
                if b.b || b.escape {
                    return Step::Close;
                }
                if (b.y || b.enter) && !text.trim().is_empty() {
                    match strangers::rename(self.who.tex, text) {
                        Ok(name) => {
                            let old = std::mem::replace(&mut self.who.name, name);
                            toast(&format!("{old} is {name} now."));
                            return Step::Close;
                        }
                        Err(why) => *wrong = Some(why),
                    }
                }
                return Step::Stay;
            }
            Screen::Remove { since } => {
                if (b.y || b.delete) && now.saturating_sub(*since) >= WAIT_MS {
                    return Step::Do(Action::Remove);
                }
            }
            Screen::HandOver { copy } => {
                if b.a || b.enter {
                    return Step::Do(if *copy { Action::Copy } else { Action::Send });
                }
            }
        }
        if back { Step::Close } else { Step::Stay }
    }
}

fn letter((row, i): (usize, usize)) -> char {
    LETTERS[row].as_bytes()[i] as char
}

fn move_letter((row, i): &mut (usize, usize), dir: [bool; 4]) {
    let n = LETTERS[*row].len();
    if dir[2] != dir[3] {
        *i = (*i + if dir[3] { 1 } else { n - 1 }) % n;
    }
    if dir[0] != dir[1] {
        *row = (*row + if dir[1] { 1 } else { LETTERS.len() - 1 }) % LETTERS.len();
        let m = LETTERS[*row].len();
        // Through the space bar and out again in the middle.
        *i = if m == 1 { 0 } else if n == 1 { m / 2 } else { (*i).min(m - 1) };
    }
}

/// The first letter of every word is a capital by itself, and so is every letter typed with Shift.
fn type_letter(text: &mut String, c: char, shift: bool) {
    let start = text.chars().last().is_none_or(|l| !l.is_ascii_alphanumeric());
    let ok = if text.is_empty() {
        c.is_ascii_alphabetic()
    } else {
        c.is_ascii_alphanumeric() || (NAME_MARKS.contains(c) && !(c == ' ' && text.ends_with(' ')))
    };
    if ok && text.len() < NAME_MAX {
        text.push(if start || shift { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() });
    }
}

/// Every frame. `idle`: no button and no key is down.
pub fn tick(now: u64, scene_active: bool, b: &Buttons, idle: bool, pad: bool) {
    static SINCE: AtomicU64 = AtomicU64::new(0);
    match PHASE.load(Ordering::Acquire) {
        CLOSED => return,
        RELEASE => {
            if idle || now.saturating_sub(SINCE.load(Ordering::Acquire)) > RELEASE_MS {
                PHASE.store(CLOSED, Ordering::Release);
            }
            return;
        }
        _ => {}
    }
    let Ok(mut guard) = MENU.lock() else { return };
    let close = |mut guard: std::sync::MutexGuard<Option<Menu>>| {
        *guard = None;
        SINCE.store(now, Ordering::Release);
        PHASE.store(RELEASE, Ordering::Release);
        fitting_panel::hide();
    };
    let Some(m) = guard.as_mut() else { return close(guard) };
    let gone = m.here && studio::with_player(m.who.name, m.who.model_key).is_none();
    if *b != Buttons::default() {
        m.last_input = now;
    }
    if gone
        || scene_active
        || !strangers::enabled()
        || rva::is_game_paused()
        || rva::is_on_mission()
        || now.saturating_sub(m.last_input) > IDLE_MS
    {
        return close(guard);
    }
    let asked = !matches!(m.screen, Screen::Options(_));
    match m.step(b, now) {
        Step::Stay => {}
        Step::Close => return close(guard),
        Step::Do(action) => {
            let who = m.who;
            if !asked {
                // Out of the list: a question first, or straight to the photo or the changing room.
                match start(&who, action, m.here, now) {
                    Some(screen) => m.screen = screen,
                    None => return close(guard),
                }
            } else {
                close(guard);
                let shown = pester::shown_card();
                match action {
                    Action::Remove => strangers::forget(who.tex),
                    _ => strangers::hand_over(who.tex, action == Action::Copy),
                }
                pester::show_card_again(shown);
                return;
            }
        }
    }
    fitting_panel::show(View { popup: Some(popup(m, now, pad)), pad, ..View::default() });
}

fn popup(m: &Menu, now: u64, pad: bool) -> Popup {
    let button = |text: &str, pad, key| Prompt { text: text.into(), pad, key };
    let (name, loud) = (m.who.name, m.who.name.to_uppercase());
    let (mine, to) = strangers::phones();
    match &m.screen {
        Screen::Options(row) => Popup {
            side: true,
            title: loud,
            lines: vec![format!("{}, {}", m.who.age, if m.who.both { "on both phones" } else { "saved in Strangers" })],
            rows: vec![
                "Take a new photo",
                "Change outfit & body",
                "Rename",
                if to == "Lucia" { "Send to Lucia" } else { "Send to Jason" },
                if to == "Lucia" { "Copy to Lucia" } else { "Copy to Jason" },
                "Remove",
            ],
            row: *row,
            buttons: vec![button("SELECT", "A", "ENTER"), button("CLOSE", "B", "BKSP")],
            ..Popup::default()
        },
        Screen::Rename { text, at, wrong } => {
            let mut buttons = vec![button("SAVE", "Y", "ENTER"), button("CANCEL", "B", "ESC")];
            if pad {
                buttons.insert(0, button("TYPE", "A", ""));
                buttons.insert(1, button("DELETE", "X", ""));
            }
            Popup {
                title: format!("RENAME {loud}"),
                lines: vec![match wrong {
                    Some(why) => (*why).into(),
                    None if pad => "Pick the letters of the new name.".into(),
                    None => "Type the new name.".into(),
                }],
                field: Some((text.clone(), name.into())),
                letters: if pad { &LETTERS } else { &[] },
                at: *at,
                buttons,
                ..Popup::default()
            }
        }
        Screen::Remove { since } => {
            let gone = now.saturating_sub(*since);
            Popup {
                red: true,
                title: format!("REMOVE {loud}?"),
                lines: if m.who.both {
                    vec![format!("{name} will be gone from {mine}'s phone."), format!("{to}'s phone keeps {name}.")]
                } else {
                    vec![
                        "This can't be undone.".into(),
                        "The photo, the saved outfit and the body go too.".into(),
                    ]
                },
                wait: (gone < WAIT_MS).then(|| ((WAIT_MS - gone).div_ceil(1_000), gone as f32 / WAIT_MS as f32)),
                buttons: vec![button("REMOVE", "Y", "DEL"), button("KEEP", "B", "BKSP")],
                ..Popup::default()
            }
        }
        Screen::HandOver { copy } => Popup {
            title: format!("{} {loud} TO {}?", if *copy { "COPY" } else { "SEND" }, to.to_uppercase()),
            lines: vec![if *copy {
                format!("{name} will be on both phones.")
            } else {
                format!("{mine}'s phone won't have {name} any more.")
            }],
            buttons: vec![
                button(if *copy { "COPY" } else { "SEND" }, "A", "ENTER"),
                button("CANCEL", "B", "BKSP"),
            ],
            ..Popup::default()
        },
    }
}

fn toast(text: &str) {
    undress::request_toast("STRANGERS", text, 3.5);
}

// ---------------------------------------------------------------------------------------------------
// The prompt
// ---------------------------------------------------------------------------------------------------

/// She is close by, in front of the player.
fn looks_at(player: Vec3, yaw: f32, her: Vec3) -> bool {
    let (dx, dy) = (her.x - player.x, her.y - player.y);
    let dist = dx.hypot(dy);
    let (sin, cos) = yaw.sin_cos();
    let facing = (dy * cos - dx * sin) / dist.max(0.01);
    (0.3..3.0).contains(&dist) && (her.z - player.z).abs() < 1.8 && facing > 0.6
}

pub fn has_script_work() -> bool {
    crate::now_ms() >= NEXT_LOOK.load(Ordering::Acquire)
        && (is_offered() || (strangers::enabled() && crate::bootycall::active_companion_ped().is_some()))
}

fn wanted() -> Option<Contact> {
    if owns_input() || studio::owns_input() || fitting::owns_input() || !studio::calm(crate::is_scene_active()) {
        return None;
    }
    let ped = crate::bootycall::active_companion_ped()?;
    let player = local_player_ped().filter(|&p| is_ped_live(p))?;
    if rva::ped_current_vehicle(player).is_some() || rva::ped_current_vehicle(ped).is_some() {
        return None;
    }
    let at = (entity_world_pos(player)?, entity_world_pos(ped)?);
    focus::picks(ped, looks_at(at.0, rva::entity_yaw(player), at.1)).then(present)?
}

/// Script thread, under the natives lock.
pub fn pump_script_thread_locked(now: u64) {
    if !has_script_work() {
        return;
    }
    NEXT_LOOK.store(now + LOOK_MS, Ordering::Release);
    let who = wanted();
    // The game shows its own key for this prompt, ours is another one.
    let label = who.map(|w| {
        let key = if crate::is_kbm_input_active() { " [O]" } else { "" };
        format!("{} Options{key}", w.name)
    });
    crate::prompt::set_stranger_prompt(label.as_deref());
    OFFERED.store(who.is_some(), Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROSIE: Contact = Contact { name: "Rosie", model_key: 1, tex: 2, age: 26, both: false };

    fn menu(screen: Screen) -> Menu {
        Menu { who: ROSIE, screen, here: true, last_input: 0, dirs: Repeat::default(), delete: 0 }
    }

    #[test]
    fn removing_waits_and_needs_its_own_button() {
        let mut m = menu(Screen::Remove { since: 1_000 });
        let press = |f: fn(&mut Buttons)| {
            let mut b = Buttons::default();
            f(&mut b);
            b
        };
        let y = press(|b| b.y = true);
        assert!(matches!(m.step(&y, 1_050), Step::Stay));
        assert!(matches!(m.step(&y, 3_999), Step::Stay));
        assert!(matches!(m.step(&press(|b| b.a = true), 9_000), Step::Stay));
        assert!(matches!(m.step(&press(|b| b.enter = true), 9_000), Step::Stay));
        assert!(matches!(m.step(&y, 4_000), Step::Do(Action::Remove)));
        assert!(matches!(m.step(&press(|b| b.b = true), 1_050), Step::Close));
        assert_eq!(popup(&m, 1_000, true).wait, Some((3, 0.0)));
        assert_eq!(popup(&m, 3_500, true).wait.unwrap().0, 1);
        assert!(popup(&m, 1_000, true).red && popup(&m, 4_000, true).wait.is_none());
    }

    #[test]
    fn the_list_goes_round_and_names_every_action() {
        let mut m = menu(Screen::Options(0));
        assert_eq!(popup(&m, 0, true).rows.len(), ACTIONS.len());
        let up = Buttons { dir: [true, false, false, false], ..Buttons::default() };
        m.step(&up, 10);
        assert_eq!(m.screen, Screen::Options(5));
        assert!(matches!(m.step(&Buttons { a: true, ..Buttons::default() }, 20), Step::Do(Action::Remove)));
        assert!(matches!(start(&ROSIE, Action::Remove, true, 20), Some(Screen::Remove { since: 20 })));
        assert_eq!(start(&ROSIE, Action::Copy, true, 20), Some(Screen::HandOver { copy: true }));
    }

    #[test]
    fn names_are_typed_with_capitals() {
        let mut t = String::new();
        for c in " 2marY- ann  o'neil".chars() {
            type_letter(&mut t, c, false);
        }
        assert_eq!(t, "Mary- Ann O'Ne");
        assert_eq!(t.len(), NAME_MAX);
        let mut t = "Mc".to_owned();
        type_letter(&mut t, 'K', true);
        assert_eq!(t, "McK");
        let mut t = String::new();
        for (c, shift) in [('R', true), ('O', false), ('X', true), (' ', true), ('A', true), ('N', false)] {
            type_letter(&mut t, c, shift);
        }
        assert_eq!(t, "RoX An", "Shift at the start of a word, too");
    }

    #[test]
    fn the_letter_pad_reaches_every_letter() {
        let mut at = (0, 0);
        let mut seen = std::collections::HashSet::new();
        for row in 0..LETTERS.len() {
            assert_eq!(at.0, row);
            for _ in 0..LETTERS[row].len() {
                seen.insert(letter(at));
                move_letter(&mut at, [false, false, false, true]);
            }
            move_letter(&mut at, [false, true, false, false]);
        }
        assert_eq!((seen.len(), at.0), (29, 0));
        assert!(('A'..='Z').all(|c| seen.contains(&c)));
    }

    #[test]
    fn holding_delete_goes_on_and_escape_leaves() {
        let mut m = menu(Screen::Rename { text: "Rosie".into(), at: (0, 0), wrong: None });
        let erase = Buttons { erase: true, backspace: true, ..Buttons::default() };
        for now in 1..=481 {
            assert!(matches!(m.step(&erase, now), Step::Stay));
        }
        assert!(matches!(&m.screen, Screen::Rename { text, .. } if text == "Ro"));
        assert!(matches!(m.step(&Buttons { escape: true, ..Buttons::default() }, 500), Step::Close));
    }

    #[test]
    fn she_is_looked_at_from_the_front_and_close() {
        let (me, north) = (Vec3::new(0.0, 0.0, 0.0), 0.0);
        assert!(looks_at(me, north, Vec3::new(0.3, 2.0, 0.0)));
        assert!(!looks_at(me, north, Vec3::new(0.0, -2.0, 0.0)));
        assert!(!looks_at(me, north, Vec3::new(0.0, 5.0, 0.0)));
        assert!(looks_at(me, std::f32::consts::FRAC_PI_2, Vec3::new(-2.0, 0.0, 0.0)));
        assert!(!looks_at(me, north, Vec3::new(0.0, 2.0, 3.0)));
    }

    #[test]
    #[ignore = "writes pictures to VISF_PANEL_OUT"]
    fn draw_popups() {
        let out = std::env::var("VISF_PANEL_OUT").unwrap();
        let typed = Screen::Rename { text: "Roxy".into(), at: (3, 2), wrong: None };
        let empty = Screen::Rename { text: String::new(), at: (0, 0), wrong: None };
        for (n, screen, now, pad) in [
            (1, Screen::Options(2), 0, true),
            (2, typed, 0, true),
            (3, empty, 0, false),
            (4, Screen::Remove { since: 0 }, 1_400, true),
            (5, Screen::Remove { since: 0 }, 9_000, false),
            (6, Screen::HandOver { copy: false }, 0, true),
        ] {
            let v = View { popup: Some(popup(&menu(screen), now, pad)), pad, ..View::default() };
            fitting_panel::save_bmp(&v, 2560, 1440, &format!("{out}/m{n}.bmp"));
        }
    }
}

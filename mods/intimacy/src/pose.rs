//! Holds a companion in place for the changing room and for a new photo: she plays one of the game's
//! standing clips the whole time, so nothing sends her after the player, and by default that clip stands
//! still. The changing room's pose menu picks another pose, an emote or a dance.
//!
//! The frame tick only chooses here; the script pump talks to the game.

use crate::fitting_panel::{Prompt, Row, View};
use crate::math::{Vec3, joaat32};
use crate::rva::{self, ANIM_FLAG_LOOPING, TASK_ID_SCRIPTED_ANIM, entity_handle, is_ped_live};
use crate::strangers_studio::Input;
use std::sync::Mutex;

pub struct Clip {
    pub name: &'static str,
    dict: &'static str,
    clip: &'static str,
}

const fn clip(name: &'static str, dict: &'static str, clip: &'static str) -> Clip {
    Clip { name, dict, clip }
}

pub const POSES: usize = 0;
pub const EMOTES: usize = 1;
pub const TITLES: [&str; 3] = ["POSES", "EMOTES", "DANCES"];

const G: &str = "gameplay@gestures@amb@female@common@standing";
const M: &str = "gameplay@gestures@amb@male@common@standing";
const S: &str = "gameplay@gestures@common@gender@silent";

type Lists = [&'static [Clip]; 3];

/// Every dictionary and clip is in the game's `anim.rpf` (1.0.2.1). All of them go on until another
/// one is picked, an emote also until it is picked again. None of them needs anything in her hands.
const SHE: Lists = [
    &[
        clip("Stand", "ambient@scenarios@stand@generic@female_a@average@base", "base"),
        clip("Relaxed", "ambient@scenarios@stand@generic@female_b@average@base", "base"),
        clip("Casual", "ambient@scenarios@stand@generic@female_c@average@base", "base"),
        clip("Arms crossed", "ambient@scenarios@stand@armscrossed@female_a@average@base", "base"),
        clip("Arms crossed 2", "ambient@scenarios@stand@armscrossed@female_b@average@base", "base"),
        clip("Flirty", "ambient@scenarios@stand@flirty@female_a@average@base", "base"),
        clip("Flirty 2", "ambient@scenarios@stand@flirty@female_b@average@base", "base"),
        clip("Flirty 3", "ambient@scenarios@stand@flirty@female_c@average@base", "base"),
        clip("Waiting", "ambient@scenarios@stand@wait@female_a@average@base", "base"),
        clip("Waiting 2", "ambient@scenarios@stand@wait@female_b@average@base", "base"),
        clip("Waiting 3", "ambient@scenarios@stand@wait@female_c@average@base", "base"),
        clip("Looking in the mirror", "ambient@scenarios@stand@mirror@tall@female_a@average@base", "base"),
        clip("Confident", "ambient@scenarios@stand@generic@gangvibe@female_a@average@base", "base"),
        clip("Confident 2", "ambient@scenarios@stand@generic@gangvibe@female_b@average@base", "base"),
        clip("On guard", "ambient@scenarios@stand@police@guard@female_a@average@base", "base"),
    ],
    &[
        clip("Greet", G, "f_pos_greet_frontmid_r_001"),
        clip("Laugh", G, "f_pos_laugh_004"),
        clip("Clap", "gameplay@gestures@amb@female@street@shover@standing", "shov_happy_laughclap_frontmid_lr_001"),
        clip("Cheer", G, "f_cheer_punct_fronthigh_lr_001"),
        clip("Thumbs up", S, "pos_thumbup_frontmid_r_001"),
        clip("Nod", "gameplay@gestures@common", "agg_nod_001"),
        clip("Shake head", G, "f_headshake_001"),
        clip("Shrug", G, "f_neg_shrug_frontmid_lr_001"),
        clip("Bow", S, "polite_bow_sidelow_r_001"),
        clip("Me?", G, "f_rel_pointself_frontmid_r_001"),
        clip("Surprised", G, "f_surp_handsup_frontmid_lr_001"),
        clip("Mocking wave", G, "f_mock_wave_fronthigh_lr_001"),
        clip("Kiss-off", S, "insult_kissbird_r_001"),
        clip("Middle finger", G, "f_frust_midfing_fronthigh_r_001"),
        clip("Check herself out", "ambient@scenarios@stand@mirror@tall@female_a@average@idles@idle_lo", "idle_a"),
        clip("Flirt", "ambient@scenarios@stand@flirty@female_a@average@idles@idle_lo", "idle_b"),
        clip("Stretch", "ambient@scenarios@stand@stretch@female_a@average@idles@idle_lo", "idle_a"),
    ],
    &[
        clip("Hip-hop", "ambient@scenarios@stand@dance@hiphop@med@female_a@average@base", "base"),
        clip("Hip-hop, wild", "ambient@scenarios@stand@dance@hiphop@high@female_a@average@base", "base"),
        clip("Latin", "ambient@scenarios@stand@dance@latin@med@female_a@average@base", "base"),
        clip("Latin, wild", "ambient@scenarios@stand@dance@latin@high@female_a@average@base", "base"),
        clip("Techno", "ambient@scenarios@stand@dance@techno@med@female_a@average@base", "base"),
        clip("Techno, wild", "ambient@scenarios@stand@dance@techno@high@female_a@average@base", "base"),
        clip("Rock", "ambient@scenarios@stand@dance@rock@med@female_a@average@base", "base"),
        clip("Rock, wild", "ambient@scenarios@stand@dance@rock@high@female_a@average@base", "base"),
    ],
];

const HE: Lists = [
    &[
        clip("Stand", "ambient@scenarios@stand@generic@male_a@average@base", "base"),
        clip("Relaxed", "ambient@scenarios@stand@generic@male_b@average@base", "base"),
        clip("Casual", "ambient@scenarios@stand@generic@male_c@average@base", "base"),
        clip("Arms crossed", "ambient@scenarios@stand@armscrossed@male_a@average@base", "base"),
        clip("Arms crossed 2", "ambient@scenarios@stand@armscrossed@male_b@average@base", "base"),
        clip("Waiting", "ambient@scenarios@stand@wait@male_a@average@base", "base"),
        clip("Waiting 2", "ambient@scenarios@stand@wait@male_b@average@base", "base"),
        clip("Waiting 3", "ambient@scenarios@stand@wait@male_c@average@base", "base"),
        clip("Looking in the mirror", "ambient@scenarios@stand@mirror@tall@male_a@average@base", "base"),
        clip("Confident", "ambient@scenarios@stand@generic@gangvibe@male_a@average@base", "base"),
        clip("Confident 2", "ambient@scenarios@stand@generic@gangvibe@male_b@average@base", "base"),
        clip("On guard", "ambient@scenarios@stand@police@guard@male_a@average@base", "base"),
    ],
    &[
        clip("Greet", M, "m_pos_greet_frontmid_r_001"),
        clip("Laugh", M, "m_pos_laugh_frontmid_lr_001"),
        clip("Mocking clap", "gameplay@gestures@amb@male@street@shover@standing", "shov_neutr_mock_claphands_frontmid_lr_001"),
        clip("Cheer", M, "m_pos_cheer_frontmid_lr_001"),
        clip("Thumbs up", S, "pos_thumbup_frontmid_r_001"),
        clip("Nod", "gameplay@gestures@amb@male@street@shover@standing", "shov_pos_nod_001"),
        clip("Shake head", M, "m_neg_headshake_001"),
        clip("Bow", S, "polite_bow_sidelow_r_001"),
        clip("Me?", M, "m_rel_pointself_frontmid_r_002"),
        clip("Mocking wave", M, "m_mock_wave_fronthigh_lr_001"),
        clip("Kiss-off", S, "insult_kissbird_r_001"),
        clip("Middle finger", M, "aggro_agg_midfinger_fronthigh_r_001"),
        clip("Check himself out", "ambient@scenarios@stand@mirror@tall@male_a@average@idles@idle_lo", "idle_a"),
    ],
    &[
        clip("Hip-hop", "ambient@scenarios@stand@dance@hiphop@med@male_a@average@base", "base"),
        clip("Hip-hop, wild", "ambient@scenarios@stand@dance@hiphop@high@male_a@average@base", "base"),
        clip("Latin", "ambient@scenarios@stand@dance@latin@med@male_a@average@base", "base"),
        clip("Techno", "ambient@scenarios@stand@dance@techno@med@male_a@average@base", "base"),
        clip("Techno, wild", "ambient@scenarios@stand@dance@techno@high@male_a@average@base", "base"),
        clip("Rock", "ambient@scenarios@stand@dance@rock@med@male_a@average@base", "base"),
        clip("Rock, wild", "ambient@scenarios@stand@dance@rock@high@male_a@average@base", "base"),
    ],
];

pub fn lists(man: bool) -> &'static Lists {
    static LISTS: [Lists; 2] = [SHE, HE];
    &LISTS[man as usize]
}

/// List and line in `lists`.
pub type At = (usize, usize);

const STAND: At = (POSES, 0);
/// The game needs a moment before it says that a clip runs.
const SETTLE_MS: u64 = 600;
const CHECK_MS: u64 = 250;
const LOAD_LIMIT_MS: u64 = 4_000;

/// What she does now, chosen on the frame tick.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Choice {
    /// A pose or a dance: goes on until another one is chosen.
    pub base: At,
    /// Again and again instead of `base`, until it is picked a second time.
    pub emote: Option<At>,
    /// Poses stand completely still instead of breathing and swaying.
    pub still: bool,
}

impl Choice {
    fn now(&self) -> At {
        self.emote.unwrap_or(self.base)
    }

    fn pick(&mut self, at: At) {
        if at.0 == EMOTES {
            // The same one again: enough of it.
            self.emote = if self.emote == Some(at) { None } else { Some(at) };
        } else {
            (self.base, self.emote) = (at, None);
        }
    }

    fn rate(&self) -> f32 {
        if self.still && self.now().0 == POSES { 0.0 } else { 1.0 }
    }
}

struct Hold {
    ped: (usize, u32),
    /// Clip she was given last: dictionary and name.
    given: Option<(u32, u32)>,
    fresh: bool,
    since: u64,
    check: u64,
    /// Even standing didn't work here: she is only kept in place.
    off: bool,
    dicts: Vec<u32>,
    /// Head at the start of a still pose and how far it has moved since, for the log.
    head: Option<(Vec3, f32)>,
}

impl Hold {
    fn log_still(&mut self) {
        if let Some((_, far)) = self.head.take() {
            tracing::info!("intimacy/pose: head moved {far:.3} m at most while standing still");
        }
    }
}

struct State {
    man: bool,
    /// Kept while the game runs, so a photo shows the pose picked in the changing room.
    choice: Choice,
    hold: Option<Hold>,
}

static STATE: Mutex<State> =
    Mutex::new(State { man: false, choice: Choice { base: STAND, emote: None, still: true }, hold: None });

pub fn choice() -> Choice {
    STATE.lock().map(|s| s.choice).unwrap_or(Choice { base: STAND, emote: None, still: true })
}

/// Whose lists count from now on. A man after a woman, or the other way round, starts with standing.
pub fn meet(man: bool) {
    if let Ok(mut s) = STATE.lock()
        && s.man != man
    {
        s.man = man;
        (s.choice.base, s.choice.emote) = (STAND, None);
    }
}

pub fn choose(at: At) {
    if let Ok(mut s) = STATE.lock() {
        s.choice.pick(at);
        if let Some(h) = s.hold.as_mut() {
            (h.fresh, h.since) = (true, 0);
        }
    }
}

pub fn toggle_still() {
    if let Ok(mut s) = STATE.lock() {
        s.choice.still = !s.choice.still;
        if let Some(h) = s.hold.as_mut() {
            (h.fresh, h.since) = (true, 0);
        }
    }
}

// The menu over the changing room and the photo screen. While it is open it has the buttons; each of the
// two keeps its place in it, `None` when it is closed.

pub fn menu_step(menu: &mut Option<At>, man: bool, dir: usize) {
    if let Some((tab, line)) = menu
        && dir < 2
    {
        let n = lists(man)[*tab].len();
        *line = if dir == 1 { (*line + 1) % n } else { (*line + n - 1) % n };
    }
}

pub fn menu_input(menu: &mut Option<At>, input: &Input) {
    let Some((tab, line)) = menu else { return };
    if input.prev_tab || input.next_tab {
        let n = TITLES.len();
        (*tab, *line) = ((*tab + if input.next_tab { 1 } else { n - 1 }) % n, 0);
    }
    if input.pick {
        choose((*tab, *line));
    }
    if input.layer {
        toggle_still();
    }
    if input.back {
        *menu = None;
    }
}

pub fn menu_view((tab, line): At, man: bool, name: &str, now: Choice) -> View {
    let prompt = |text: &str, pad, key| Prompt { text: text.into(), pad, key };
    View {
        title: "POSE & EMOTE".into(),
        beside: name.to_uppercase(),
        tabs: TITLES.to_vec(),
        tab,
        row: line,
        rows: lists(man)[tab]
            .iter()
            .enumerate()
            .map(|(i, c)| Row {
                name: c.name.into(),
                on: now.base == (tab, i) || now.emote == Some((tab, i)),
                slider: None,
            })
            .collect(),
        prompts: vec![
            prompt(if now.still { "UNFREEZE" } else { "FREEZE" }, "Y", "R"),
            prompt("SELECT", "A", "ENTER"),
            prompt("BACK", "B", "BKSP"),
        ],
        ..View::default()
    }
}

/// Script thread, under the natives lock: keeps `ped` where it is from now on.
pub fn hold_locked(ped: usize) {
    let Some(handle) = entity_handle(ped) else { return };
    meet(rva::is_ped_male_human(ped));
    unsafe { rva::freeze_entity_locked(ped, true) };
    if let Ok(mut s) = STATE.lock() {
        s.choice.emote = None;
        s.hold =
            Some(Hold { ped: (ped, handle), given: None, fresh: true, since: 0, check: 0, off: false, dicts: Vec::new(), head: None });
    }
}

/// Script thread, under the natives lock, as often as it comes: gives her what was chosen, and gives it
/// again when something else in the game took over. Returns a line for the player when a clip is missing.
pub fn pump_locked(now: u64) -> Option<String> {
    let mut guard = STATE.lock().ok()?;
    let State { man, choice, hold } = &mut *guard;
    let h = hold.as_mut()?;
    let ped = h.ped.0;
    if h.off || !is_ped_live(ped) || entity_handle(ped) != Some(h.ped.1) {
        return None;
    }
    if !h.fresh {
        if now < h.check || now.saturating_sub(h.since) < SETTLE_MS {
            return None;
        }
        h.check = now + CHECK_MS;
        unsafe { rva::freeze_entity_locked(ped, true) };
        if unsafe { rva::is_script_task_active_locked(ped, TASK_ID_SCRIPTED_ANIM) } {
            if choice.rate() == 0.0
                && let Some(at) = crate::strangers_studio::head(ped)
            {
                let (from, far) = h.head.get_or_insert((at, 0.0));
                *far = far.max(from.dist(at));
            }
            return None;
        }
        // Something else took her, or a clip ended by itself: the same again.
        (h.fresh, h.since) = (true, 0);
    }
    if h.since == 0 {
        h.since = now;
    }
    let at = choice.now();
    let c = &lists(*man)[at.0][at.1];
    let (dict, name) = (joaat32(c.dict), joaat32(c.clip));
    let there = unsafe { rva::does_anim_dict_exist_locked(dict) };
    if there {
        if !h.dicts.contains(&dict) {
            h.dicts.push(dict);
        }
        unsafe { rva::request_anim_dict_locked(dict) };
        if unsafe { rva::has_anim_dict_loaded_locked(dict) } {
            if unsafe { rva::task_scripted_anim_rate_locked(ped, dict, name, choice.rate(), ANIM_FLAG_LOOPING, 0.3) }.is_some() {
                h.log_still();
                tracing::info!("intimacy/pose: '{}' at speed {}", c.name, choice.rate());
                (h.given, h.fresh, h.since) = (Some((dict, name)), false, now);
                // Past the blend into the pose.
                h.check = now + 1_000;
                return None;
            }
        } else if now.saturating_sub(h.since) < LOAD_LIMIT_MS {
            return None;
        }
    }
    tracing::warn!("intimacy/pose: '{}' ({}:{}) didn't play, in the game: {there}", c.name, c.dict, c.clip);
    h.since = 0;
    if at == STAND {
        h.off = true;
    } else if choice.emote.take().is_none() {
        choice.base = STAND;
    }
    Some(format!("\"{}\" doesn't work here.", c.name))
}

/// She was moved on purpose: that is not her swaying.
pub fn moved() {
    if let Ok(mut s) = STATE.lock()
        && let Some(h) = s.hold.as_mut()
    {
        h.head = None;
    }
}

/// Script thread, under the natives lock: she may move again.
pub fn release_locked() {
    let Some(mut h) = STATE.lock().ok().and_then(|mut s| s.hold.take()) else { return };
    h.log_still();
    let ped = h.ped.0;
    if is_ped_live(ped) && entity_handle(ped) == Some(h.ped.1) {
        unsafe {
            if let Some((dict, name)) = h.given {
                rva::stop_anim_task_locked(ped, dict, name, -4.0);
            }
            rva::freeze_entity_locked(ped, false);
        }
    }
    for d in h.dicts {
        unsafe { rva::remove_anim_dict_locked(d) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_emote_goes_back_to_the_pose_and_only_poses_stand_still() {
        let mut c = Choice { base: STAND, emote: None, still: true };
        c.pick((POSES, 3));
        assert_eq!((c.now(), c.rate()), ((POSES, 3), 0.0));
        c.pick((EMOTES, 1));
        assert_eq!((c.now(), c.rate()), ((EMOTES, 1), 1.0));
        c.pick((EMOTES, 2));
        assert_eq!(c.now(), (EMOTES, 2));
        c.pick((EMOTES, 2));
        assert_eq!((c.now(), c.rate()), ((POSES, 3), 0.0));
        c.pick((EMOTES, 1));
        c.pick((2, 0));
        assert_eq!((c.now(), c.rate(), c.emote), ((2, 0), 1.0, None));
        c.pick(STAND);
        c.still = false;
        assert_eq!(c.rate(), 1.0);
    }

    #[test]
    fn names_are_there_once_and_everyone_gets_their_own() {
        for (man, list) in [false, true].into_iter().flat_map(|m| lists(m).iter().map(move |l| (m, *l))) {
            for (i, c) in list.iter().enumerate() {
                assert!(list[..i].iter().all(|o| o.name != c.name && (o.dict, o.clip) != (c.dict, c.clip)), "{}", c.name);
                assert!(!c.dict.contains(if man { "@female" } else { "@male" }) && !c.dict.contains("@sit"), "{}", c.dict);
            }
        }
        assert_eq!(lists(true).len(), TITLES.len());
    }

    #[test]
    fn the_menu_goes_round_and_marks_what_is_on() {
        let mut m = Some((0, 0));
        menu_step(&mut m, false, 0);
        assert_eq!(m, Some((0, lists(false)[0].len() - 1)));
        menu_step(&mut m, false, 2);
        menu_input(&mut m, &Input { next_tab: true, ..Input::default() });
        menu_step(&mut m, false, 1);
        assert_eq!(m, Some((EMOTES, 1)));
        let now = Choice { base: (0, 2), emote: Some((EMOTES, 1)), still: true };
        let v = menu_view((EMOTES, 1), false, "Rosie", now);
        assert_eq!(v.rows.iter().filter(|x| x.on).count(), 1);
        assert!(v.rows[1].on);
        menu_input(&mut m, &Input { back: true, ..Input::default() });
        assert_eq!(m, None);
    }

    /// `VISF_TEST_CLIPS`: a list of the game's clips, `{"dictionary", "clip|clip"}` a line.
    #[test]
    #[ignore = "requires a list of the game's clips"]
    fn every_clip_is_in_the_game() {
        let text = std::fs::read_to_string(std::env::var_os("VISF_TEST_CLIPS").unwrap()).unwrap();
        for c in lists(false).iter().chain(lists(true)).flat_map(|l| l.iter()) {
            let start = format!("{{\"{}\", \"", c.dict);
            let line = text.lines().find_map(|l| l.trim().strip_prefix(&start)).unwrap_or_else(|| panic!("{}", c.dict));
            assert!(line.split('"').next().unwrap().split('|').any(|x| x == c.clip), "{}: {}", c.dict, c.clip);
        }
    }
}

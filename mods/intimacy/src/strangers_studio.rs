//! **New photo** for a saved stranger: asked for on her card in the Strangers app, taken when she is
//! with the player, or from her menu wherever she is. She faces the player and stands still, the player frames
//! the picture and presses the button.
//! She can be given a pose, an emote or a dance first, and a lamp that stands in front of her.
//!
//! What the changing room shares with it is here too: the buttons, the framing and the lamp.
//!
//! The per-frame tick reads input, the script pump holds and releases the two peds, the camera hook
//! only reads the framing, and a worker thread grabs and saves the picture.

use crate::fitting_panel::{self, Prompt, View};
use crate::math::Vec3;
use crate::pose;
use crate::rva::{self, entity_bone_world_pos, entity_handle, is_ped_live, local_player_ped};
use crate::strangers_frame;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering};

const IDLE: u8 = 0;
/// Asked for: waits until she is beside the player and the phone is away.
const WAITING: u8 = 1;
const FRAMING: u8 = 2;
/// The worker is reading the frame: the camera must not move.
const SAVING: u8 = 3;
/// Over: the script pump still has to let both of them go.
const RELEASE: u8 = 4;

const WAIT_LIMIT_MS: u64 = 20 * 60_000;
/// Nothing pressed for this long: the photo is off.
const FRAME_LIMIT_MS: u64 = 90_000;
const SAVE_LIMIT_MS: u64 = 6_000;
/// No photo before that: a message that was still up slides away first. A press before is remembered.
const START_MS: u64 = 700;
/// The picture is sharp when the camera has stood still for this long. Mostly it has when the button is pressed.
const STEADY_MS: u64 = 200;
/// She gets this long to turn to the player before she is held in place.
pub const TURN_MS: u64 = 1_200;
/// The turn is over by itself after that, should she never be held.
pub const TURN_TASK_MS: i32 = 3_000;
/// Asked for on her card it starts when she has come this close. From her menu it starts where she is.
pub const MAX_START_DIST: f32 = 6.0;
pub const FOV: f32 = 45.0;
const DIST: (f32, f32) = (0.9, 4.0);
const FULL_BODY_DIST: f32 = 3.2;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Framing {
    angle: f32,
    dist: f32,
}

impl Default for Framing {
    fn default() -> Self {
        Framing { angle: 0.45, dist: 1.2 }
    }
}

impl Framing {
    /// How every photo starts: from the hair to the thighs, half from the side.
    const PHOTO: Framing = Framing { angle: 0.75, dist: 1.6 };

    pub fn dist(&self) -> f32 {
        self.dist
    }
}

#[derive(Clone, Copy)]
struct Session {
    id: u64,
    name: &'static str,
    model_key: u64,
    since: u64,
    /// Asked for in her menu: from here, however far away she is.
    far: bool,
    ped: (usize, u32),
    player: (usize, u32),
    /// The side the player was on when it began: that is where she looks and where the camera starts.
    viewer: Vec3,
    held: bool,
    framing: Framing,
    last_tick: u64,
    last_input: u64,
    /// The take button has been up since framing began.
    armed: bool,
    /// It was pressed: the photo is taken as soon as one can be.
    wanted: bool,
    /// When the camera or the light last changed.
    moved: u64,
    /// The pose menu is open: its tab and line.
    posing: Option<pose::At>,
    repeat: Repeat,
    /// Her head for the camera and the lamp, following slowly: a dance must not shake the picture.
    anchor: Option<Vec3>,
}

static PHASE: AtomicU8 = AtomicU8::new(IDLE);
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static LAST_PUMP_MS: AtomicU64 = AtomicU64::new(0);
static SESSION: Mutex<Option<Session>> = Mutex::new(None);

/// The buttons here and in the changing room.
#[derive(Default, Clone, Copy, PartialEq)]
pub struct Input {
    pub turn: f32,
    pub zoom: f32,
    /// Held: up, down, left, right.
    pub dir: [bool; 4],
    /// Held.
    pub take: bool,
    /// Pressed this frame.
    pub prev_tab: bool,
    pub next_tab: bool,
    pub pick: bool,
    /// Show or hide the shirt under it; from the first page: leave with what she came in with. In the pose
    /// menu: freeze or move.
    pub layer: bool,
    /// Open or close the pose menu.
    pub pose: bool,
    /// The lamp in front of her: off, then brighter and brighter.
    pub light: bool,
    /// Out of the list; from the first page: leave with what she has on.
    pub back: bool,
    /// Take it off. In the pose menu of a photo: take it.
    pub off: bool,
}

/// A held button counts once, then again and again.
pub fn again(next: &mut u64, held: bool, now: u64) -> bool {
    if !held {
        *next = 0;
        return false;
    }
    let due = *next == 0 || now >= *next;
    if due {
        *next = now + if *next == 0 { 380 } else { 90 };
    }
    due
}

#[derive(Clone, Copy, Default)]
pub struct Repeat([u64; 4]);

impl Repeat {
    pub fn steps(&mut self, held: [bool; 4], now: u64) -> [bool; 4] {
        std::array::from_fn(|d| again(&mut self.0[d], held[d], now))
    }
}

/// How bright the lamp is; the first one is off. Kept while the game runs. Up to HIGH is for the night and
/// for rooms: next to the sun even that is hardly seen, so the last three are for the day.
const LIGHTS: [(&str, f32); 7] = [
    ("OFF", 0.0),
    ("LOW", 10.0),
    ("MEDIUM", 40.0),
    ("HIGH", 150.0),
    ("DAY", 750.0),
    ("DAY +", 3750.0),
    ("DAY MAX", 15000.0),
];
static LIGHT: AtomicUsize = AtomicUsize::new(0);
static LIT_FRAME: AtomicU32 = AtomicU32::new(0);

pub fn next_light() {
    LIGHT.store((LIGHT.load(Ordering::Acquire) + 1) % LIGHTS.len(), Ordering::Release);
}

pub fn light_prompt() -> Prompt {
    Prompt { text: format!("LIGHT: {}", LIGHTS[LIGHT.load(Ordering::Acquire)].0), pad: "RT", key: "L" }
}

/// Where the lamp stands: between the camera and her, a little over the middle of the picture.
fn lamp(head: Vec3, viewer: Vec3, f: Framing) -> Option<Vec3> {
    let (pos, at) = frame(head, viewer, f)?;
    let flat = Vec3::new(pos.x - head.x, pos.y - head.y, 0.0);
    let dir = flat.scale(1.0 / flat.len_sq().sqrt().max(0.01));
    let far = (f.dist * 0.7).clamp(0.8, 2.2);
    Some(Vec3::new(head.x + dir.x * far, head.y + dir.y * far, at.z + 0.45))
}

/// Script thread, under the natives lock, as often as it comes: a light burns for one frame only.
pub fn light_locked(ped: usize, viewer: Vec3, f: Framing, anchor: Option<Vec3>) {
    let (name, power) = LIGHTS[LIGHT.load(Ordering::Acquire)];
    let frame = rva::game_frame();
    if power == 0.0 || LIT_FRAME.swap(frame, Ordering::AcqRel) == frame {
        return;
    }
    let Some(at) = anchor.or_else(|| head(ped)).and_then(|head| lamp(head, viewer, f)) else { return };
    unsafe { rva::draw_light_locked(at, [255, 244, 229], 7.0, power) };
    static LOGGED: AtomicUsize = AtomicUsize::new(0);
    if LOGGED.swap(power as usize, Ordering::Relaxed) != power as usize {
        tracing::info!("intimacy/strangers: light {name} ({power}) at {:.1}, {:.1}, {:.1}", at.x, at.y, at.z);
    }
}

fn phase() -> u8 {
    PHASE.load(Ordering::Acquire)
}

/// The two are being held for a picture: nothing else may use the buttons.
pub fn owns_input() -> bool {
    matches!(phase(), FRAMING | SAVING | RELEASE)
}

pub fn has_script_work() -> bool {
    phase() != IDLE
}

fn toast(text: &str, secs: f32) {
    crate::undress::request_toast("STRANGERS", text, secs);
}

/// X / R on her card, or `far` away in her menu. A second press calls it off.
pub fn request(name: &'static str, model_key: u64, far: bool, now: u64) {
    let Ok(mut s) = SESSION.lock() else { return };
    match phase() {
        IDLE => {}
        WAITING if s.is_some_and(|x| x.name == name && x.model_key == model_key) => {
            *s = None;
            PHASE.store(IDLE, Ordering::Release);
            toast("New photo cancelled.", 2.5);
            return;
        }
        WAITING => {}
        _ => return,
    }
    *s = Some(Session {
        id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
        name,
        model_key,
        since: now,
        far,
        ped: (0, 0),
        player: (0, 0),
        viewer: Vec3::default(),
        held: false,
        framing: Framing::PHOTO,
        last_tick: now,
        last_input: now,
        armed: false,
        wanted: false,
        moved: 0,
        posing: None,
        repeat: Repeat::default(),
        anchor: None,
    });
    PHASE.store(WAITING, Ordering::Release);
    drop(s);
    if with_player(name, model_key).is_some() {
        if !rva::is_cellphone_active() {
            return; // it starts right away
        }
        toast(&format!("Put your phone away to take {name}'s photo."), 4.5);
    } else {
        toast(&format!("Message {name} to meet up. You can take her photo when she's with you."), 5.0);
    }
}

/// She goes by another name from now on.
pub fn renamed(old: &str, new: &'static str, model_key: u64) {
    if let Ok(mut s) = SESSION.lock()
        && let Some(s) = s.as_mut().filter(|s| s.name == old && s.model_key == model_key)
    {
        s.name = new;
    }
}

pub fn with_player(name: &str, model_key: u64) -> Option<usize> {
    let ped = crate::bootycall::active_companion_ped()?;
    (crate::bootycall::active_companion_name() == name && rva::ped_model_key64(ped) == Some(model_key)).then_some(ped)
}

pub fn same(p: (usize, u32)) -> bool {
    p.0 != 0 && is_ped_live(p.0) && entity_handle(p.0) == Some(p.1)
}

/// The world allows a photo right now.
pub fn calm(scene_active: bool) -> bool {
    !scene_active
        && crate::is_enabled()
        && crate::strangers::enabled()
        && strangers_frame::foreground().is_some()
        && !rva::is_game_paused()
        && !rva::is_on_mission()
        && !rva::is_cellphone_active()
        && !crate::native_ui::is_modal_open()
}

fn end(id: u64, text: Option<&str>) {
    let Ok(s) = SESSION.lock() else { return };
    if s.is_some_and(|x| x.id == id) && matches!(phase(), FRAMING | SAVING) {
        PHASE.store(RELEASE, Ordering::Release);
        drop(s);
        fitting_panel::hide();
        if let Some(t) = text {
            toast(t, 3.5);
        }
    }
}

pub fn turned(mut f: Framing, turn: f32, zoom: f32, dt: f32) -> Framing {
    use std::f32::consts::{PI, TAU};
    f.angle = (f.angle + turn.clamp(-1.0, 1.0) * 1.5 * dt + PI).rem_euclid(TAU) - PI;
    f.dist = (f.dist - zoom.clamp(-1.0, 1.0) * 1.6 * dt).clamp(DIST.0, DIST.1);
    f
}

/// Every frame, before the other button handling.
pub fn tick(now: u64, scene_active: bool, input: &Input) {
    match phase() {
        FRAMING => {}
        WAITING => {
            let Ok(mut s) = SESSION.lock() else { return };
            if !crate::strangers::enabled() || s.is_none_or(|x| now.saturating_sub(x.since) > WAIT_LIMIT_MS) {
                *s = None;
                PHASE.store(IDLE, Ordering::Release);
                return;
            }
            let Some(x) = *s else { return };
            drop(s);
            // Matched here: the script pump holds the natives lock and must not wait for the companion's.
            let ped = with_player(x.name, x.model_key).and_then(|p| Some((p, entity_handle(p)?))).unwrap_or((0, 0));
            if let Ok(mut g) = SESSION.lock()
                && phase() == WAITING
                && let Some(g) = g.as_mut().filter(|g| g.id == x.id)
            {
                g.ped = ped;
            }
            return;
        }
        SAVING => {
            let Some(s) = SESSION.lock().ok().and_then(|s| *s) else { return };
            if now.saturating_sub(s.since) > SAVE_LIMIT_MS || !same(s.ped) {
                end(s.id, Some("That photo didn't work. Try again."));
            }
            return;
        }
        _ => return,
    }
    let Some(s) = SESSION.lock().ok().and_then(|s| *s) else { return };
    let gone = !same(s.ped)
        || !same(s.player)
        || rva::is_ped_dead_or_dying(s.ped.0)
        || rva::is_ped_dead_or_dying(s.player.0)
        || crate::bootycall::active_companion_ped() != Some(s.ped.0);
    let cancel = input.back && s.posing.is_none();
    if gone || cancel || !calm(scene_active) || now.saturating_sub(s.last_input) > FRAME_LIMIT_MS {
        end(s.id, Some("Photo cancelled."));
        return;
    }
    let dt = (now.saturating_sub(s.last_tick) as f32 / 1000.0).min(0.1);
    let man = rva::is_ped_male_human(s.ped.0);
    let to = head(s.ped.0);
    let shoot;
    let posing;
    {
        let Ok(mut g) = SESSION.lock() else { return };
        let Some(g) = g.as_mut().filter(|g| g.id == s.id) else { return };
        let framing = turned(g.framing, input.turn, input.zoom, dt);
        if framing != g.framing || input.light {
            g.moved = now;
        }
        g.framing = framing;
        g.last_tick = now;
        g.anchor = follow(g.anchor, to, dt);
        if *input != Input::default() {
            g.last_input = now;
        }
        let steps = g.repeat.steps(input.dir, now);
        if input.light {
            next_light();
        }
        if input.pose {
            g.posing = if g.posing.is_some() { None } else { Some(pose::choice().base) };
        }
        if g.posing.is_some() {
            (0..4).filter(|&d| steps[d]).for_each(|d| pose::menu_step(&mut g.posing, man, d));
            pose::menu_input(&mut g.posing, input);
            // A picks a pose here: it takes the photo only after it was up again.
            g.armed = false;
            g.wanted |= input.off;
        } else {
            g.wanted |= input.take && g.armed;
            g.armed |= !input.take;
        }
        posing = g.posing;
        shoot = g.wanted && now.saturating_sub(s.since) >= START_MS;
        if shoot {
            g.since = now;
            PHASE.store(SAVING, Ordering::Release);
        }
    }
    // The buttons stay: they are not in the picture.
    fitting_panel::show(view(s.name, man, posing, pose::choice(), !crate::is_kbm_input_active()));
    if shoot {
        crate::strangers_photo::cancel();
        let moved = if input.turn != 0.0 || input.zoom != 0.0 || input.light { now } else { s.moved };
        let wait = steady_in(moved, now);
        let ok = std::thread::Builder::new().name("visf-new-photo".into()).spawn(move || save(s, wait)).is_ok();
        if !ok {
            end(s.id, Some("That photo didn't work. Try again."));
        }
    }
}

fn view(name: &str, man: bool, posing: Option<pose::At>, now: pose::Choice, pad: bool) -> View {
    let prompt = |text: &str, pad, key| Prompt { text: text.into(), pad, key };
    if let Some(at) = posing {
        let mut v = pose::menu_view(at, man, name, now);
        v.prompts.insert(0, prompt("TAKE PHOTO", "X", "F"));
        v.prompts.insert(0, light_prompt());
        return View { pad, ..v };
    }
    let prompts = vec![
        light_prompt(),
        prompt("POSE", "LT", "T"),
        prompt("TAKE PHOTO", "A", "ENTER"),
        prompt("CANCEL", "B", "BKSP"),
    ];
    View { prompts, pad, ..View::default() }
}

/// How long the camera still has to stand still.
fn steady_in(moved: u64, now: u64) -> u64 {
    STEADY_MS.saturating_sub(now.saturating_sub(moved))
}

fn save(s: Session, wait: u64) {
    let began = std::time::Instant::now();
    std::thread::sleep(std::time::Duration::from_millis(wait));
    let picture = strangers_frame::foreground().and_then(strangers_frame::capture);
    if phase() != SAVING || !SESSION.lock().is_ok_and(|x| x.is_some_and(|x| x.id == s.id)) {
        return;
    }
    // The picture is taken, the player can go on. What is left takes a moment and needs nobody to stand still.
    end(s.id, None);
    let taken = began.elapsed().as_millis();
    let picture = picture.map(crate::strangers_photo::print);
    let text = match picture.map(|p| crate::strangers::replace_portrait(s.name, s.model_key, &p)) {
        Some(Some(true)) => format!("New photo of {} saved.", s.name),
        Some(Some(false)) => format!("New photo of {} saved. It shows after you restart the game.", s.name),
        _ => "That photo didn't work. Try again.".to_owned(),
    };
    tracing::info!("intimacy/strangers: retake for {} after {taken} ms: {text}", s.name);
    toast(&text, 3.5);
}

pub fn heads(ped: usize, player: usize) -> Option<(Vec3, Vec3)> {
    Some((head(ped)?, head(player)?))
}

pub fn head(ped: usize) -> Option<Vec3> {
    entity_bone_world_pos(ped, crate::math::joaat32("SKEL_Head"))
}

/// `anchor` a little closer to where her head is now.
pub fn follow(anchor: Option<Vec3>, head: Option<Vec3>, dt: f32) -> Option<Vec3> {
    match (anchor, head) {
        (Some(a), Some(h)) if a.dist(h) < 1.5 => Some(a.add(h.sub(a).scale((dt * 2.0).min(1.0)))),
        (_, h) => h,
    }
}

/// Close: head and shoulders. Far: all of her, head to feet. How far away the player is doesn't matter.
pub fn frame(head: Vec3, viewer: Vec3, f: Framing) -> Option<(Vec3, Vec3)> {
    let flat = Vec3::new(viewer.x - head.x, viewer.y - head.y, 0.0);
    let d = flat.len_sq().sqrt();
    if !d.is_finite() || d < 0.05 || !head.z.is_finite() {
        return None;
    }
    let dir = flat.scale(1.0 / d).rotate_z(f.angle);
    let t = ((f.dist - 1.0) / (FULL_BODY_DIST - 1.0)).clamp(0.0, 1.0);
    let at = head.add(Vec3::new(0.0, 0.0, -0.10 - 0.70 * t));
    let pos = head.add(dir.scale(f.dist)).add(Vec3::new(0.0, 0.0, 0.04 - 0.50 * t));
    Some((pos, at))
}

/// Native camera hook.
pub fn camera() -> Option<(Vec3, Vec3, f32)> {
    if !matches!(phase(), FRAMING | SAVING) {
        return None;
    }
    let s = (*SESSION.lock().ok()?)?;
    if !same(s.ped) || !same(s.player) {
        return None;
    }
    let (pos, at) = frame(s.anchor.or_else(|| head(s.ped.0))?, s.viewer, s.framing)?;
    Some((pos, at, FOV))
}

/// How a photo starts, or the next best with nothing in the way.
pub fn clear_framing(head: Vec3, viewer: Vec3) -> Option<Framing> {
    clear(head, viewer, &[Framing::PHOTO.dist, 1.2])
}

/// All of her, or as much as there is room for.
pub fn clear_full_body(head: Vec3, viewer: Vec3) -> Option<Framing> {
    clear(head, viewer, &[FULL_BODY_DIST, 2.4, 1.6])
}

fn clear(head: Vec3, viewer: Vec3, dists: &[f32]) -> Option<Framing> {
    for &dist in dists {
        for angle in [Framing::PHOTO.angle, -0.75, 1.2, -1.2, 0.45, -0.45] {
            let f = Framing { angle, dist };
            if frame(head, viewer, f).is_some_and(|(pos, at)| {
                rva::probe_world_ray(at, pos, rva::WORLD_PROBE_FLAGS_MAP_AND_PROPS).is_none()
            }) {
                return Some(f);
            }
        }
    }
    None
}

/// Script thread, under the natives lock.
pub fn pump_script_thread_locked(now: u64) {
    match phase() {
        WAITING => {
            if now.saturating_sub(LAST_PUMP_MS.load(Ordering::Acquire)) >= 100 {
                LAST_PUMP_MS.store(now, Ordering::Release);
                begin(now);
            }
        }
        FRAMING => {
            let Some(s) = SESSION.lock().ok().and_then(|s| *s) else { return };
            if same(s.ped) && same(s.player) {
                light_locked(s.ped.0, s.viewer, s.framing, s.anchor);
            }
            if s.held {
                if let Some(note) = pose::pump_locked(now) {
                    toast(&note, 3.0);
                }
                return;
            }
            if now.saturating_sub(s.since) < TURN_MS || !same(s.ped) {
                return;
            }
            pose::hold_locked(s.ped.0);
            if let Ok(mut g) = SESSION.lock()
                && let Some(g) = g.as_mut()
            {
                g.held = true;
            }
        }
        SAVING => {
            if let Some(s) = SESSION.lock().ok().and_then(|s| *s).filter(|s| same(s.ped) && same(s.player)) {
                light_locked(s.ped.0, s.viewer, s.framing, s.anchor);
            }
            let _ = pose::pump_locked(now);
        }
        RELEASE => {
            pose::release_locked();
            if let Ok(mut s) = SESSION.lock() {
                *s = None;
            }
            PHASE.store(IDLE, Ordering::Release);
        }
        _ => {}
    }
}

fn begin(now: u64) {
    let Some(s) = SESSION.lock().ok().and_then(|s| *s) else { return };
    if crate::fitting::owns_input() || crate::person_menu::owns_input() || !calm(crate::SCENE_ACTIVE.load(Ordering::Acquire)) {
        return;
    }
    let ped = s.ped.0;
    if !same(s.ped) || crate::bootycall::active_companion_ped() != Some(ped) {
        return;
    }
    let Some(player) = local_player_ped().filter(|&p| is_ped_live(p) && rva::is_protagonist_ped(p)) else { return };
    if rva::is_ped_dead_or_dying(ped)
        || rva::is_ped_dead_or_dying(player)
        || rva::ped_current_vehicle(ped).is_some()
        || rva::ped_current_vehicle(player).is_some()
    {
        return;
    }
    let (Some(ph), Some(jh), Some((head, viewer))) = (entity_handle(ped), entity_handle(player), heads(ped, player))
    else {
        return;
    };
    if !s.far && head.dist(viewer) > MAX_START_DIST {
        return;
    }
    let framing = clear_framing(head, viewer).unwrap_or_default();
    {
        let Ok(mut g) = SESSION.lock() else { return };
        let Some(g) = g.as_mut().filter(|g| g.id == s.id) else { return };
        (g.ped, g.player) = ((ped, ph), (player, jh));
        (g.viewer, g.framing) = (viewer, framing);
        (g.since, g.last_tick, g.last_input, g.moved) = (now, now, now, now);
        pose::meet(rva::is_ped_male_human(ped));
        PHASE.store(FRAMING, Ordering::Release);
    }
    crate::undress::hold_toasts();
    crate::strangers_photo::cancel();
    // The player only has no buttons: they stand still by themselves.
    unsafe { rva::task_turn_ped_to_face_entity_locked(ped, player, TURN_TASK_MS) };
    tracing::info!("intimacy/strangers: framing a new photo of {} from {:.1} m", s.name, head.dist(viewer));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_light_is_brighter_than_the_one_before() {
        assert_eq!(LIGHTS[0].1, 0.0);
        assert!(LIGHTS.windows(2).all(|w| w[0].1 < w[1].1 && w[0].0 != w[1].0));
        assert!(LIGHTS.iter().all(|l| l.1.is_finite()));
        // The brightest is far over the brightest one for the night.
        assert!(LIGHTS[LIGHTS.len() - 1].1 >= 50.0 * 150.0);
    }

    #[test]
    fn photos_start_from_the_hair_to_the_thighs() {
        let head = Vec3::new(0.0, 0.0, 1.62);
        let (pos, at) = frame(head, Vec3::new(0.0, 1.5, 1.8), Framing::PHOTO).unwrap();
        let half = pos.dist(at) * (0.5 * FOV.to_radians()).tan() * 0.8;
        assert!(at.z + half > 1.62 + 0.15, "hair in frame");
        assert!((0.6..0.95).contains(&(at.z - half)), "ends at the thighs: {}", at.z - half);
        assert!((DIST.0..DIST.1).contains(&Framing::PHOTO.dist));
    }

    #[test]
    fn far_framing_shows_her_from_head_to_feet() {
        let head = Vec3::new(0.0, 0.0, 1.62);
        let (pos, at) = frame(head, Vec3::new(0.0, 1.5, 1.8), Framing { angle: 0.75, dist: FULL_BODY_DIST }).unwrap();
        // The picture is the middle 80% of the screen's height.
        let half = pos.dist(at) * (0.5 * FOV.to_radians()).tan() * 0.8;
        assert!(at.z + half > 1.62 + 0.15, "hair in frame");
        assert!(at.z - half < 0.0, "feet in frame");
        assert!(frame(head, head, Framing { angle: 0.0, dist: 1.0 }).is_none());
    }

    #[test]
    fn closest_framing_keeps_the_face() {
        let head = Vec3::new(0.0, 0.0, 1.62);
        let (pos, at) = frame(head, Vec3::new(0.0, 1.5, 1.8), Framing { angle: 0.0, dist: DIST.0 }).unwrap();
        let half = pos.dist(at) * (0.5 * FOV.to_radians()).tan() * 0.8;
        assert!(at.z + half > 1.62 + 0.15 && at.z - half < 1.62 - 0.2);
    }

    #[test]
    fn the_lamp_stands_between_the_camera_and_her() {
        let (head, viewer) = (Vec3::new(5.0, 2.0, 1.62), Vec3::new(5.0, 3.5, 1.8));
        for dist in [DIST.0, 1.2, FULL_BODY_DIST, DIST.1] {
            let f = Framing { angle: 0.6, dist };
            let (at, camera) = (lamp(head, viewer, f).unwrap(), frame(head, viewer, f).unwrap().0);
            assert!(at.dist(head) > 0.6 && at.dist(head) < 2.4 && at.dist(camera) < camera.dist(head), "{dist}");
            assert!((0.8..2.2).contains(&at.z), "{dist}: {}", at.z);
        }
    }

    #[test]
    fn held_buttons_repeat_after_a_moment() {
        let mut r = Repeat::default();
        let held = [false, true, false, false];
        let times: Vec<u64> = (1..1000).filter(|&t| r.steps(held, t)[1]).collect();
        assert_eq!(times[..3], [1, 381, 471]);
        assert_eq!(r.steps([false; 4], 1000), [false; 4]);
        assert!(r.steps(held, 1001)[1]);
    }

    #[test]
    fn the_photo_screen_names_its_buttons() {
        let now = pose::Choice { base: (0, 2), emote: None, still: true };
        let v = view("Rosie", false, None, now, true);
        assert_eq!(v.prompts.iter().map(|p| p.pad).collect::<Vec<_>>(), ["RT", "LT", "A", "B"]);
        assert!(v.title.is_empty(), "nothing over her");
        let v = view("Rosie", false, Some((0, 0)), now, true);
        assert_eq!(v.prompts.iter().map(|p| p.pad).collect::<Vec<_>>(), ["RT", "X", "Y", "A", "B"]);
    }

    #[test]
    #[ignore = "writes pictures to VISF_PANEL_OUT"]
    fn draw_photo_screen() {
        let out = std::env::var("VISF_PANEL_OUT").unwrap();
        let now = pose::Choice { base: (0, 2), emote: None, still: true };
        for (n, at) in [(1, None), (2, Some((0, 5)))] {
            fitting_panel::save_bmp(&view("Paige", false, at, now, true), 2560, 1440, &format!("{out}/f{n}.bmp"));
        }
    }

    #[test]
    fn a_photo_waits_only_for_a_camera_that_just_moved() {
        assert_eq!(steady_in(1_000, 5_000), 0);
        assert_eq!(steady_in(5_000, 5_000), STEADY_MS);
        assert_eq!(steady_in(4_950, 5_000), STEADY_MS - 50);
        assert_eq!(steady_in(5_010, 5_000), STEADY_MS);
    }

    #[test]
    fn framing_stays_in_range() {
        let mut f = Framing { angle: 3.0, dist: 1.0 };
        for _ in 0..400 {
            f = turned(f, 1.0, 1.0, 0.05);
            assert!(f.angle.abs() <= std::f32::consts::PI + 1e-3);
        }
        assert_eq!(f.dist, DIST.0);
        for _ in 0..400 {
            f = turned(f, 0.0, -1.0, 0.05);
        }
        assert_eq!(f.dist, DIST.1);
    }
}

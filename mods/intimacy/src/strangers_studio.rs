//! **New photo** for a saved stranger: asked for on her card in the Strangers app, taken when she is
//! with the player, or from her menu wherever she is. She faces the player and stands still, the player frames
//! the picture and presses the button.
//! She can be moved and turned first, away from a wall or from the player, given a pose, an emote or a dance,
//! and a lamp that stands in front of her.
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
/// How fast she is moved and turned, in m/s and rad/s.
const WALK: f32 = 1.2;
const SPIN: f32 = 1.8;
/// So much room stays between her and a wall, and between her and the player.
const ROOM: f32 = 0.32;
const PLAYER_ROOM: f32 = 0.6;
/// Over a kerb or a stair, never off a ledge.
const STEP_UP: f32 = 0.3;
const STEP_DOWN: f32 = 0.45;
const DIST: (f32, f32) = (0.9, 4.0);
/// How fast the camera goes up and down, in m/s, and what it looks at then at the most, from her head: her
/// feet and just over her.
const LIFT: f32 = 0.9;
const LOOK_AT: (f32, f32) = (-1.5, 0.15);
const FULL_BODY_DIST: f32 = 3.2;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Framing {
    angle: f32,
    dist: f32,
    /// How much higher the camera is than usual.
    height: f32,
}

impl Default for Framing {
    fn default() -> Self {
        Framing { angle: 0.45, dist: 1.2, height: 0.0 }
    }
}

impl Framing {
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
    /// Held: move her sideways and away from the camera, and turn her.
    walk: (f32, f32),
    spin: f32,
    /// Where she was moved to.
    stand: Option<Stand>,
}

#[derive(Clone, Copy)]
struct Stand {
    pos: Vec3,
    yaw: f32,
    /// How high that is over the floor.
    lift: f32,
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
    /// The camera up and down.
    pub lift: f32,
    /// The person in a photo: right and away from the camera, and round.
    pub walk: (f32, f32),
    pub spin: f32,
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

/// The light for a photo: warm and golden to begin with, then the same ones as in the changing room. 0 is the
/// golden one.
static PHOTO_LIGHT: AtomicUsize = AtomicUsize::new(0);

fn next_photo_light() {
    PHOTO_LIGHT.store((PHOTO_LIGHT.load(Ordering::Acquire) + 1) % (LIGHTS.len() + 1), Ordering::Release);
}

fn photo_light_prompt() -> Prompt {
    let name = PHOTO_LIGHT.load(Ordering::Acquire).checked_sub(1).map_or("GOLDEN", |i| LIGHTS[i].0);
    Prompt { text: format!("LIGHT: {name}"), pad: "RT", key: "L" }
}

/// Three lamps like in a studio, as evening light: a warm one beside the camera, a golden one behind her on
/// the other side, and a weak one at the camera for the shadows. Where, in which colour, how strong.
fn golden(head: Vec3, viewer: Vec3, f: Framing) -> Option<[(Vec3, [i32; 3], f32); 3]> {
    let at = |turn: f32, far: f32, up: f32| {
        Some(head.add(side(head, viewer, f.angle + turn)?.scale(far)).add(Vec3::new(0.0, 0.0, up)))
    };
    Some([
        (at(0.8, 1.6, 0.25)?, [255, 214, 160], 1.0),
        (at(0.8 - std::f32::consts::PI, 1.4, 0.45)?, [255, 176, 84], 1.6),
        (at(-0.25, f.dist.clamp(1.2, 2.4), -0.35)?, [255, 236, 214], 0.35),
    ])
}

/// In the sun a lamp for the night can't be seen.
fn golden_power(hour: Option<u32>, outdoors: bool) -> f32 {
    match hour {
        Some(9..=16) if outdoors => 1000.0,
        Some(7 | 8 | 17 | 18) if outdoors => 200.0,
        _ => 25.0,
    }
}

fn photo_light_locked(ped: usize, viewer: Vec3, f: Framing, anchor: Option<Vec3>) {
    if let Some(i) = PHOTO_LIGHT.load(Ordering::Acquire).checked_sub(1) {
        return shine_locked(LIGHTS[i], ped, viewer, f, anchor);
    }
    let Some(head) = anchor.or_else(|| head(ped)) else { return };
    let frame = rva::game_frame();
    if LIT_FRAME.swap(frame, Ordering::AcqRel) == frame {
        return;
    }
    let power = golden_power(rva::clock_hour(), rva::get_interior_at_coords(head) == 0);
    for (at, colour, part) in golden(head, viewer, f).into_iter().flatten() {
        unsafe { rva::draw_light_locked(at, colour, 7.0, power * part) };
    }
    static LOGGED: AtomicUsize = AtomicUsize::new(0);
    if LOGGED.swap(power as usize, Ordering::Relaxed) != power as usize {
        tracing::info!("intimacy/strangers: golden light, {power}, at {:?}", rva::clock_hour());
    }
}

/// Script thread, under the natives lock, as often as it comes: a light burns for one frame only.
pub fn light_locked(ped: usize, viewer: Vec3, f: Framing, anchor: Option<Vec3>) {
    shine_locked(LIGHTS[LIGHT.load(Ordering::Acquire)], ped, viewer, f, anchor);
}

fn shine_locked((name, power): (&str, f32), ped: usize, viewer: Vec3, f: Framing, anchor: Option<Vec3>) {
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
        framing: Framing { angle: 0.75, dist: FULL_BODY_DIST, height: 0.0 },
        last_tick: now,
        last_input: now,
        armed: false,
        wanted: false,
        moved: 0,
        posing: None,
        repeat: Repeat::default(),
        anchor: None,
        walk: (0.0, 0.0),
        spin: 0.0,
        stand: None,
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

pub fn turned(mut f: Framing, input: &Input, dt: f32) -> Framing {
    use std::f32::consts::{PI, TAU};
    f.angle = (f.angle + input.turn.clamp(-1.0, 1.0) * 1.5 * dt + PI).rem_euclid(TAU) - PI;
    f.dist = (f.dist - input.zoom.clamp(-1.0, 1.0) * 1.6 * dt).clamp(DIST.0, DIST.1);
    let usual = look_down(f.dist);
    f.height = (f.height + input.lift.clamp(-1.0, 1.0) * LIFT * dt).clamp(LOOK_AT.0 - usual, LOOK_AT.1 - usual);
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
    let moved;
    {
        let Ok(mut g) = SESSION.lock() else { return };
        let Some(g) = g.as_mut().filter(|g| g.id == s.id) else { return };
        let framing = turned(g.framing, input, dt);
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
            next_photo_light();
        }
        if input.layer && g.posing.is_none() {
            crate::face::next_photo_face(now);
            g.moved = now;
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
        (g.walk, g.spin) = if g.posing.is_none() { (input.walk, input.spin) } else { ((0.0, 0.0), 0.0) };
        posing = g.posing;
        moved = if g.walk != (0.0, 0.0) || g.spin != 0.0 { now } else { g.moved };
        shoot = g.wanted && now.saturating_sub(s.since) >= START_MS && !crate::face::photo_blinks(now);
        if shoot {
            g.since = now;
            PHASE.store(SAVING, Ordering::Release);
        }
    }
    // The buttons stay: they are not in the picture.
    fitting_panel::show(view(s.name, man, posing, pose::choice(), !crate::is_kbm_input_active()));
    if shoot {
        crate::strangers_photo::cancel();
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
        v.prompts.insert(0, photo_light_prompt());
        return View { pad, ..v };
    }
    let prompts = vec![
        prompt("CAMERA HEIGHT", "LS", "Z X"),
        prompt("MOVE", fitting_panel::DPAD, "ARROWS"),
        prompt("TURN", "LB RB", "Q E"),
        photo_light_prompt(),
        prompt(&format!("FACE: {}", crate::face::photo_face()), "Y", "R"),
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

/// Which way the camera is from her.
fn side(head: Vec3, viewer: Vec3, angle: f32) -> Option<Vec3> {
    let flat = Vec3::new(viewer.x - head.x, viewer.y - head.y, 0.0);
    let d = flat.len_sq().sqrt();
    (d.is_finite() && d >= 0.05 && head.z.is_finite()).then(|| flat.scale(1.0 / d).rotate_z(angle))
}

/// From close by to all of her in the picture.
fn wide(dist: f32) -> f32 {
    ((dist - 1.0) / (FULL_BODY_DIST - 1.0)).clamp(0.0, 1.0)
}

/// How far from her head the camera looks, without `height`.
fn look_down(dist: f32) -> f32 {
    -0.10 - 0.70 * wide(dist)
}

/// Close: head and shoulders. Far: all of her, head to feet. How far away the player is doesn't matter.
pub fn frame(head: Vec3, viewer: Vec3, f: Framing) -> Option<(Vec3, Vec3)> {
    let dir = side(head, viewer, f.angle)?;
    let at = head.add(Vec3::new(0.0, 0.0, look_down(f.dist) + f.height));
    let pos = head.add(dir.scale(f.dist)).add(Vec3::new(0.0, 0.0, 0.04 - 0.50 * wide(f.dist) + f.height));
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

/// First framing with nothing in the way, whole body if there is room for it.
pub fn clear_framing(head: Vec3, viewer: Vec3) -> Option<Framing> {
    for dist in [FULL_BODY_DIST, 2.4, 1.6] {
        for angle in [0.75, -0.75, 1.2, -1.2, 0.45, -0.45] {
            let f = Framing { angle, dist, height: 0.0 };
            if frame(head, viewer, f).is_some_and(|(pos, at)| {
                rva::probe_world_ray(at, pos, rva::WORLD_PROBE_FLAGS_MAP_AND_PROPS).is_none()
            }) {
                return Some(f);
            }
        }
    }
    None
}

/// The way for one frame: right and up on the stick are right and away as the camera sees it.
fn stroll(camera: Vec3, (right, away): (f32, f32), dt: f32) -> Vec3 {
    let far = WALK * dt / right.hypot(away).max(1.0);
    Vec3::new(-camera.y * right - camera.x * away, camera.x * right - camera.y * away, 0.0).scale(far)
}

/// Where `step` takes her: along a wall when one is in the way, `None` when there is no room or no floor.
/// `wall` says if something stands between two points, `floor` how high the ground is at x, y near a height.
fn walked(
    from: Stand,
    step: Vec3,
    player: Option<Vec3>,
    wall: impl Fn(Vec3, Vec3) -> bool,
    floor: impl Fn(f32, f32, f32) -> Option<f32>,
) -> Option<Vec3> {
    let here = from.pos;
    [0.0f32, 45.0, -45.0, 75.0, -75.0].into_iter().map(f32::to_radians).find_map(|off| {
        let part = step.rotate_z(off).scale(off.cos());
        let len = part.len_sq().sqrt();
        if len < 1e-5 {
            return None;
        }
        let to = here.add(part);
        let near = |p: Vec3, q: Vec3| (p.x - q.x).hypot(p.y - q.y);
        if player.is_some_and(|p| near(to, p) < PLAYER_ROOM && near(to, p) < near(here, p)) {
            return None;
        }
        let blocked = [0.0f32, 30.0, -30.0, 60.0, -60.0].into_iter().any(|a| {
            let reach = part.scale(1.0 / len).rotate_z(a.to_radians()).scale(ROOM + len);
            // Over the knees and at the chest.
            [-0.5, 0.35].into_iter().any(|z| {
                let start = here.add(Vec3::new(0.0, 0.0, z));
                wall(start, start.add(reach))
            })
        });
        if blocked {
            return None;
        }
        let (was, ground) = (here.z - from.lift, floor(to.x, to.y, here.z)?);
        (was - STEP_DOWN..=was + STEP_UP).contains(&ground).then(|| Vec3::new(to.x, to.y, ground + from.lift))
    })
}

/// Script thread, under the natives lock, while she is held: moves and turns her, and the camera with her.
fn walk_locked(s: &Session, now: u64) {
    static FRAME: AtomicU32 = AtomicU32::new(0);
    let frame = rva::game_frame();
    if FRAME.swap(frame, Ordering::AcqRel) == frame {
        return;
    }
    let dt = (now.saturating_sub(LAST_PUMP_MS.swap(now, Ordering::AcqRel)) as f32 / 1000.0).min(0.1);
    let walks = s.walk != (0.0, 0.0);
    if (!walks && s.spin == 0.0) || !same(s.ped) {
        return;
    }
    let ped = s.ped.0;
    let first = || {
        let pos = rva::entity_world_pos(ped)?;
        let lift = rva::probe_surface_z(pos.x, pos.y, pos.z).map_or(0.95, |z| pos.z - z);
        tracing::info!("intimacy/strangers: moving {} for the photo, {lift:.2} m over the floor", s.name);
        Some(Stand { pos, yaw: rva::entity_yaw(ped), lift })
    };
    let Some(from) = s.stand.or_else(first) else { return };
    let to = s
        .anchor
        .or_else(|| head(ped))
        .filter(|_| walks)
        .and_then(|head| side(head, s.viewer, s.framing.angle))
        .and_then(|camera| {
            walked(
                from,
                stroll(camera, s.walk, dt),
                rva::entity_world_pos(s.player.0),
                |a, b| rva::probe_world_ray(a, b, rva::WORLD_PROBE_FLAGS_MAP_AND_PROPS).is_some(),
                rva::probe_surface_z,
            )
        });
    if to.is_none() && s.spin == 0.0 {
        return;
    }
    use std::f32::consts::{PI, TAU};
    let pos = to.unwrap_or(from.pos);
    let yaw = (from.yaw + s.spin.clamp(-1.0, 1.0) * SPIN * dt + PI).rem_euclid(TAU) - PI;
    unsafe {
        rva::set_entity_coords_locked(ped, pos, yaw);
        rva::freeze_entity_locked(ped, true);
    }
    pose::moved();
    if let Ok(mut g) = SESSION.lock()
        && let Some(g) = g.as_mut().filter(|g| g.id == s.id)
    {
        let by = pos.sub(from.pos);
        g.stand = Some(Stand { pos, yaw, ..from });
        g.viewer = g.viewer.add(by);
        g.anchor = g.anchor.map(|a| a.add(by));
        g.moved = now;
    }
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
                photo_light_locked(s.ped.0, s.viewer, s.framing, s.anchor);
                crate::face::photo_person(rva::entity_skeleton(s.ped.0).unwrap_or(0), false, now);
                crate::quiet::hold_locked([s.ped, s.player]);
            }
            if s.held {
                walk_locked(&s, now);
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
                photo_light_locked(s.ped.0, s.viewer, s.framing, s.anchor);
                crate::face::photo_person(rva::entity_skeleton(s.ped.0).unwrap_or(0), true, now);
                crate::quiet::hold_locked([s.ped, s.player]);
            }
            let _ = pose::pump_locked(now);
        }
        RELEASE => {
            pose::release_locked();
            crate::face::photo_over(now);
            crate::quiet::release_locked();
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
    fn a_photo_starts_with_golden_light_from_three_sides() {
        assert_eq!(photo_light_prompt().text, "LIGHT: GOLDEN");
        assert_eq!(light_prompt().text, "LIGHT: OFF", "the changing room starts without");
        let names: Vec<String> = (0..=LIGHTS.len()).map(|_| (photo_light_prompt().text, next_photo_light()).0).collect();
        assert_eq!(names.len(), 8);
        assert!(names[1..].iter().zip(LIGHTS).all(|(n, l)| *n == format!("LIGHT: {}", l.0)));
        assert_eq!(photo_light_prompt().text, "LIGHT: GOLDEN");
        let (head, viewer) = (Vec3::new(3.0, 4.0, 1.62), Vec3::new(4.0, 6.0, 1.8));
        for f in [Framing::default(), Framing { angle: 2.5, dist: 3.2, height: 0.2 }] {
            let camera = frame(head, viewer, f).unwrap().0.sub(head);
            let to = golden(head, viewer, f).unwrap().map(|l| l.0.sub(head));
            let front = to.map(|l| l.x * camera.x + l.y * camera.y);
            assert!(front[0] > 0.0 && front[1] < 0.0 && front[2] > 0.0, "{front:?}");
            assert!(to.iter().all(|l| (1.0..3.0).contains(&l.len_sq().sqrt())));
        }
        assert!(golden_power(Some(13), true) > golden_power(Some(18), true));
        assert!(golden_power(Some(18), true) > golden_power(Some(23), true));
        assert_eq!(golden_power(Some(13), false), golden_power(Some(2), true));
        assert_eq!(golden_power(None, true), golden_power(Some(2), true));
    }

    #[test]
    fn the_left_stick_moves_the_camera_straight_up_and_down() {
        let (head, viewer) = (Vec3::new(3.0, 4.0, 1.62), Vec3::new(4.0, 6.0, 1.8));
        for dist in [DIST.0, 1.6, FULL_BODY_DIST, DIST.1] {
            let start = Framing { angle: 0.6, dist, height: 0.0 };
            let (pos, at) = frame(head, viewer, start).unwrap();
            for (lift, look) in [(1.0, LOOK_AT.1), (-1.0, LOOK_AT.0)] {
                let input = Input { lift, ..Input::default() };
                let f = turned(start, &input, 0.1);
                let (p, a) = frame(head, viewer, f).unwrap();
                assert!((p.z - pos.z - LIFT * 0.1 * lift).abs() < 1e-4 && (a.z - at.z - (p.z - pos.z)).abs() < 1e-4);
                assert!((p.x - pos.x).abs() + (p.y - pos.y).abs() < 1e-5);
                // It ends at her feet and just over her head, never in the floor, also after going closer.
                let f = (0..60).fold(f, |f, _| turned(f, &input, 0.1));
                let (p, a) = frame(head, viewer, f).unwrap();
                assert!((a.z - head.z - look).abs() < 1e-3 && p.z > 0.1, "{dist} {lift}: {p:?} {a:?}");
                let near = (0..60).fold(f, |f, _| turned(f, &Input { zoom: 1.0, ..Input::default() }, 0.1));
                let (p, a) = frame(head, viewer, near).unwrap();
                assert!(p.z > 0.1 && a.z <= head.z + LOOK_AT.1 + 1e-3 && a.z >= head.z + LOOK_AT.0 - 1e-3);
            }
        }
    }

    #[test]
    fn the_arrows_move_her_as_the_camera_sees_it() {
        let (head, viewer) = (Vec3::new(3.0, 4.0, 1.62), Vec3::new(4.0, 6.0, 1.8));
        for angle in [0.0, 0.75, -2.0] {
            let f = Framing { angle, dist: 1.6, height: 0.0 };
            let camera = side(head, viewer, angle).unwrap();
            let pos = frame(head, viewer, f).unwrap().0;
            let away = stroll(camera, (0.0, 1.0), 0.1);
            assert!((away.len_sq().sqrt() - WALK * 0.1).abs() < 1e-4);
            assert!(head.add(away).dist(pos) > head.dist(pos) + 0.1);
            // Right of the way the camera looks: that way, a quarter turn clockwise.
            let right = stroll(camera, (1.0, 0.0), 0.1);
            let look = camera.scale(-1.0);
            assert!((right.x * look.y - right.y * look.x - WALK * 0.1).abs() < 1e-4);
            // Both at once are no faster.
            assert!(stroll(camera, (1.0, 1.0), 0.1).len_sq().sqrt() < WALK * 0.1 + 1e-4);
        }
    }

    #[test]
    fn she_stays_out_of_walls_and_off_ledges() {
        let at = |x: f32, y: f32| Stand { pos: Vec3::new(x, y, 1.0), yaw: 0.0, lift: 1.0 };
        let flat = |_: f32, _: f32, _: f32| Some(0.0);
        let free = |_: Vec3, _: Vec3| false;
        // A wall along x = 1.
        let wall = |a: Vec3, b: Vec3| (a.x < 1.0) != (b.x < 1.0);
        let mut s = at(0.0, 0.0);
        for _ in 0..200 {
            // Straight into it, then along it.
            if let Some(p) = walked(s, Vec3::new(0.02, 0.0, 0.0), None, wall, flat) {
                s.pos = p;
            }
        }
        assert!((0.55..0.72).contains(&s.pos.x), "{}", s.pos.x);
        let y = s.pos.y;
        for _ in 0..50 {
            if let Some(p) = walked(s, Vec3::new(0.014, 0.014, 0.0), None, wall, flat) {
                s.pos = p;
            }
        }
        assert!(s.pos.x < 0.72 && s.pos.y > y + 0.2, "{:?}", (s.pos.x, s.pos.y));
        // She was too close to it from the beginning: away is always free.
        assert!(walked(at(0.95, 0.0), Vec3::new(-0.05, 0.0, 0.0), None, wall, flat).unwrap().x < 0.91);

        // The player: not into him, but away from him.
        let player = Some(Vec3::new(0.4, 0.0, 1.0));
        assert!(walked(at(0.0, 0.0), Vec3::new(0.05, 0.0, 0.0), player, free, flat).is_none_or(|p| p.x <= 0.0));
        assert!(walked(at(0.0, 0.0), Vec3::new(-0.05, 0.0, 0.0), player, free, flat).unwrap().x < -0.04);

        // Up a stair, not off a roof and not where there is nothing.
        let step = Vec3::new(0.05, 0.0, 0.0);
        let stair = |x: f32, _: f32, _: f32| Some(if x > 0.0 { 0.2 } else { 0.0 });
        assert!((walked(at(0.0, 0.0), step, None, free, stair).unwrap().z - 1.2).abs() < 1e-5);
        let edge = |x: f32, _: f32, _: f32| (x <= 0.0).then_some(0.0);
        let deep = |x: f32, _: f32, _: f32| Some(if x > 0.0 { -1.0 } else { 0.0 });
        assert!(walked(at(0.0, 0.0), step, None, free, edge).is_none());
        assert!(walked(at(0.0, 0.0), step, None, free, deep).is_none());
    }

    #[test]
    fn default_framing_shows_her_from_head_to_feet() {
        let head = Vec3::new(0.0, 0.0, 1.62);
        let (pos, at) = frame(head, Vec3::new(0.0, 1.5, 1.8), Framing { angle: 0.75, dist: FULL_BODY_DIST, height: 0.0 }).unwrap();
        // The picture is the middle 80% of the screen's height.
        let half = pos.dist(at) * (0.5 * FOV.to_radians()).tan() * 0.8;
        assert!(at.z + half > 1.62 + 0.15, "hair in frame");
        assert!(at.z - half < 0.0, "feet in frame");
        assert!(frame(head, head, Framing { angle: 0.0, dist: 1.0, height: 0.0 }).is_none());
    }

    #[test]
    fn closest_framing_keeps_the_face() {
        let head = Vec3::new(0.0, 0.0, 1.62);
        let (pos, at) = frame(head, Vec3::new(0.0, 1.5, 1.8), Framing { angle: 0.0, dist: DIST.0, height: 0.0 }).unwrap();
        let half = pos.dist(at) * (0.5 * FOV.to_radians()).tan() * 0.8;
        assert!(at.z + half > 1.62 + 0.15 && at.z - half < 1.62 - 0.2);
    }

    #[test]
    fn the_lamp_stands_between_the_camera_and_her() {
        let (head, viewer) = (Vec3::new(5.0, 2.0, 1.62), Vec3::new(5.0, 3.5, 1.8));
        for dist in [DIST.0, 1.2, FULL_BODY_DIST, DIST.1] {
            let f = Framing { angle: 0.6, dist, height: 0.0 };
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
        assert_eq!(v.prompts.iter().map(|p| p.pad).collect::<Vec<_>>(), ["LS", fitting_panel::DPAD, "LB RB", "RT", "Y", "LT", "A", "B"]);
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
        let mut f = Framing { angle: 3.0, dist: 1.0, height: 0.0 };
        for _ in 0..400 {
            f = turned(f, &Input { turn: 1.0, zoom: 1.0, ..Input::default() }, 0.05);
            assert!(f.angle.abs() <= std::f32::consts::PI + 1e-3);
        }
        assert_eq!(f.dist, DIST.0);
        for _ in 0..400 {
            f = turned(f, &Input { zoom: -1.0, ..Input::default() }, 0.05);
        }
        assert_eq!(f.dist, DIST.1);
    }
}

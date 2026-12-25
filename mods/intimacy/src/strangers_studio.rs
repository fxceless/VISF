//! **New photo** for a saved stranger: asked for on her card in the Strangers app, taken when she is
//! with the player. Both stand still, she faces them, the player frames the picture and presses the button.
//!
//! The per-frame tick reads input, the script pump holds and releases the two peds, the camera hook
//! only reads the framing, and a worker thread grabs and saves the picture.

use crate::math::Vec3;
use crate::rva::{self, entity_bone_world_pos, entity_handle, is_ped_live, local_player_ped};
use crate::strangers_frame;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};

const IDLE: u8 = 0;
/// Asked for: waits until she is beside the player and the phone is away.
const WAITING: u8 = 1;
const FRAMING: u8 = 2;
/// The worker is reading the frame: the camera must not move.
const SAVING: u8 = 3;
/// Over: the script pump still has to let both of them go.
const RELEASE: u8 = 4;

const WAIT_LIMIT_MS: u64 = 20 * 60_000;
const FRAME_LIMIT_MS: u64 = 90_000;
const SAVE_LIMIT_MS: u64 = 6_000;
/// She gets this long to turn to the player before she is held in place.
pub const TURN_MS: u64 = 1_200;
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
    ped: (usize, u32),
    player: (usize, u32),
    held: bool,
    framing: Framing,
    last_tick: u64,
    /// The take button has been up since framing began.
    armed: bool,
}

static PHASE: AtomicU8 = AtomicU8::new(IDLE);
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static LAST_PUMP_MS: AtomicU64 = AtomicU64::new(0);
static SESSION: Mutex<Option<Session>> = Mutex::new(None);

pub struct Input {
    pub turn: f32,
    pub zoom: f32,
    pub take: bool,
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

/// X / R on her card. A second press calls it off.
pub fn request(name: &'static str, model_key: u64, now: u64) {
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
        ped: (0, 0),
        player: (0, 0),
        held: false,
        framing: Framing { angle: 0.75, dist: FULL_BODY_DIST },
        last_tick: now,
        armed: false,
    });
    PHASE.store(WAITING, Ordering::Release);
    drop(s);
    if with_player(name, model_key).is_some() {
        toast(&format!("Put your phone away to take {name}'s photo."), 4.5);
    } else {
        toast(&format!("Message {name} to meet up. You can take her photo when she's with you."), 5.0);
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
pub fn tick(now: u64, scene_active: bool, input: Input) {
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
    if gone || !calm(scene_active) || now.saturating_sub(s.since) > FRAME_LIMIT_MS {
        end(s.id, Some("Photo cancelled."));
        return;
    }
    let dt = (now.saturating_sub(s.last_tick) as f32 / 1000.0).min(0.1);
    let ready = s.held && now.saturating_sub(s.since) > TURN_MS + 300;
    let shoot = input.take && s.armed && ready;
    {
        let Ok(mut g) = SESSION.lock() else { return };
        let Some(g) = g.as_mut().filter(|g| g.id == s.id) else { return };
        g.framing = turned(g.framing, input.turn, input.zoom, dt);
        g.last_tick = now;
        g.armed |= !input.take;
        if shoot {
            g.since = now;
            PHASE.store(SAVING, Ordering::Release);
        }
    }
    if shoot {
        crate::strangers_photo::cancel();
        let ok = std::thread::Builder::new().name("visf-new-photo".into()).spawn(move || save(s)).is_ok();
        if !ok {
            end(s.id, Some("That photo didn't work. Try again."));
        }
    }
}

fn save(s: Session) {
    // The camera stands still from here on: give the picture time to settle and sharpen.
    std::thread::sleep(std::time::Duration::from_millis(450));
    let picture = strangers_frame::foreground().and_then(crate::strangers_photo::grab);
    if phase() != SAVING || !SESSION.lock().is_ok_and(|x| x.is_some_and(|x| x.id == s.id)) {
        return;
    }
    let text = match picture.map(|p| crate::strangers::replace_portrait(s.name, s.model_key, &p)) {
        Some(Some(true)) => format!("New photo of {} saved.", s.name),
        Some(Some(false)) => format!("New photo of {} saved. It shows after you restart the game.", s.name),
        _ => "That photo didn't work. Try again.".to_owned(),
    };
    tracing::info!("intimacy/strangers: retake for {}: {text}", s.name);
    end(s.id, Some(&text));
}

pub fn heads(ped: usize, player: usize) -> Option<(Vec3, Vec3)> {
    Some((head(ped)?, head(player)?))
}

pub fn head(ped: usize) -> Option<Vec3> {
    entity_bone_world_pos(ped, crate::math::joaat32("SKEL_Head"))
}

/// Close: head and shoulders. Far: all of her, head to feet.
pub fn frame(head: Vec3, viewer: Vec3, f: Framing) -> Option<(Vec3, Vec3)> {
    let flat = Vec3::new(viewer.x - head.x, viewer.y - head.y, 0.0);
    let d = flat.len_sq().sqrt();
    if !(0.05..=12.0).contains(&d) || !head.z.is_finite() || !viewer.z.is_finite() {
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
    let (head, viewer) = heads(s.ped.0, s.player.0)?;
    let (pos, at) = frame(head, viewer, s.framing)?;
    Some((pos, at, FOV))
}

/// First framing with nothing in the way, whole body if there is room for it.
pub fn clear_framing(head: Vec3, viewer: Vec3) -> Option<Framing> {
    for dist in [FULL_BODY_DIST, 2.4, 1.6] {
        for angle in [0.75, -0.75, 1.2, -1.2, 0.45, -0.45] {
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
            if s.held {
                let _ = crate::pose::pump_locked(now);
                return;
            }
            if now.saturating_sub(s.since) < TURN_MS || !same(s.ped) {
                return;
            }
            crate::pose::hold_locked(s.ped.0);
            if let Ok(mut g) = SESSION.lock()
                && let Some(g) = g.as_mut()
            {
                g.held = true;
            }
        }
        SAVING => {
            let _ = crate::pose::pump_locked(now);
        }
        RELEASE => {
            crate::pose::release_locked();
            let s = SESSION.lock().ok().and_then(|mut s| s.take());
            if let Some(s) = s {
                for p in [s.ped, s.player] {
                    if same(p) {
                        unsafe { rva::freeze_entity_locked(p.0, false) };
                    }
                }
            }
            PHASE.store(IDLE, Ordering::Release);
        }
        _ => {}
    }
}

fn begin(now: u64) {
    let Some(s) = SESSION.lock().ok().and_then(|s| *s) else { return };
    if crate::fitting::owns_input() || !calm(crate::SCENE_ACTIVE.load(Ordering::Acquire)) {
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
    if head.dist(viewer) > MAX_START_DIST {
        return;
    }
    let framing = clear_framing(head, viewer).unwrap_or_default();
    {
        let Ok(mut g) = SESSION.lock() else { return };
        let Some(g) = g.as_mut().filter(|g| g.id == s.id) else { return };
        (g.ped, g.player) = ((ped, ph), (player, jh));
        g.framing = framing;
        (g.since, g.last_tick) = (now, now);
        PHASE.store(FRAMING, Ordering::Release);
    }
    crate::strangers_photo::cancel();
    unsafe {
        rva::freeze_entity_locked(player, true);
        rva::task_turn_ped_to_face_entity_locked(ped, player, 120_000);
    }
    toast("Right stick or A/D and W/S to frame her. A or Enter takes the photo. Open your phone to cancel.", 7.0);
    tracing::info!("intimacy/strangers: framing a new photo of {}", s.name);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_framing_shows_her_from_head_to_feet() {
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

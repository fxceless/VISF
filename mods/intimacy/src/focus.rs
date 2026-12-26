//! Who the player focuses on, with LT or the right mouse button held, as for "Greet" and "Antagonize".
//!
//! The game is asked first. It only knows people close enough to talk to; for everybody else it is whoever
//! stands in the middle of the screen with nothing in between. Prompts about a person go by this: focusing
//! on somebody else hides them, and focusing on the person shows them from far away too.

use crate::math::Vec3;
use crate::rva::{self, entity_handle, entity_world_pos, is_ped_live, local_player_ped};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

const CHECK_MS: u64 = 60;
/// Further away nobody can be made out any more.
const REACH: f32 = 60.0;

static HELD: AtomicBool = AtomicBool::new(false);
static PED: AtomicUsize = AtomicUsize::new(0);
static HANDLE: AtomicU32 = AtomicU32::new(0);
static NEXT_CHECK: AtomicU64 = AtomicU64::new(0);

/// Every frame: the focus button is down.
pub fn set_held(on: bool) {
    HELD.store(on, Ordering::Release);
}

pub fn ped() -> Option<usize> {
    if !HELD.load(Ordering::Acquire) {
        return None;
    }
    let ped = PED.load(Ordering::Acquire);
    (ped != 0 && is_ped_live(ped) && entity_handle(ped) == Some(HANDLE.load(Ordering::Acquire))).then_some(ped)
}

/// A prompt about `ped` may show: the player focuses on them, or on nobody and they are `near`.
pub fn picks(ped: usize, near: bool) -> bool {
    self::ped().map_or(near, |p| p == ped)
}

pub fn has_script_work() -> bool {
    (HELD.load(Ordering::Acquire) || PED.load(Ordering::Acquire) != 0)
        && crate::now_ms() >= NEXT_CHECK.load(Ordering::Acquire)
}

/// Script thread, under the natives lock.
pub fn pump_script_thread_locked(now: u64) {
    if !has_script_work() {
        return;
    }
    NEXT_CHECK.store(now + CHECK_MS, Ordering::Release);
    let found = if HELD.load(Ordering::Acquire) { find() } else { None };
    let (ped, handle) = found.and_then(|(p, _)| Some((p, entity_handle(p)?))).unwrap_or((0, 0));
    HANDLE.store(handle, Ordering::Release);
    crate::prompt::follow_focus(ped != 0);
    if PED.swap(ped, Ordering::AcqRel) != ped
        && let Some((p, by)) = found
    {
        let far = local_player_ped().and_then(entity_world_pos).zip(entity_world_pos(p)).map_or(0.0, |(a, b)| a.dist(b));
        tracing::info!("intimacy/focus: ped={p:#x} at {far:.1} m, found by the {by}");
    }
}

fn find() -> Option<(usize, &'static str)> {
    if !crate::is_enabled() || crate::is_scene_active() || rva::is_game_paused() || rva::is_cellphone_active() {
        return None;
    }
    let player = local_player_ped().filter(|&p| is_ped_live(p) && rva::ped_current_vehicle(p).is_none())?;
    if let Some(p) = unsafe { rva::interaction_target_locked() }.filter(|&p| p != player) {
        return Some((p, "game"));
    }
    let (cam, forward, _) = rva::gameplay_cam_frame()?;
    let me = entity_world_pos(player)?;
    let mut seen: Vec<(f32, usize, Vec3)> = Vec::new();
    rva::for_each_live_ped(player, |ped, at, _| {
        if at.dist(me) <= REACH && at.sub(me).dot(forward) > 0.0 && let Some(off) = off_centre(cam, forward, at) {
            seen.push((off, ped, at));
        }
    });
    seen.sort_by(|a, b| a.0.total_cmp(&b.0));
    seen.into_iter()
        .take(4)
        .find(|&(_, ped, at)| {
            let head = crate::strangers_studio::head(ped).unwrap_or(at);
            [head, at].iter().any(|&to| rva::probe_world_ray(cam, to, rva::WORLD_PROBE_FLAGS_MAP_AND_PROPS).is_none())
        })
        .map(|(_, ped, _)| (ped, "camera"))
}

/// Somebody standing at `at` is in the middle of the screen: how far off, less is better.
pub fn off_centre(cam: Vec3, forward: Vec3, at: Vec3) -> Option<f32> {
    let along = at.sub(cam).dot(forward);
    if !along.is_finite() || along < 0.5 {
        return None;
    }
    let middle = cam.add(forward.scale(along));
    // `at` is the hip: the body reaches this far up and down from it.
    let above = ((middle.z - at.z).abs() - 0.9).max(0.0);
    let off = (middle.x - at.x).hypot(middle.y - at.y).hypot(above);
    (off <= 0.6 + 0.06 * along).then_some(off / along)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whoever_is_in_the_middle_wins_not_the_closest() {
        // Over the right shoulder, looking north.
        let (cam, north) = (Vec3::new(0.4, -2.5, 1.6), Vec3::new(0.0, 1.0, 0.0));
        let at = |x, y| off_centre(cam, north, Vec3::new(x, y, 1.0));
        assert!(at(0.3, 2.6).unwrap() < at(-0.4, 1.0).unwrap(), "the one further away is in the middle");
        assert!(at(-1.6, 1.2).is_none(), "beside the player");
        assert!(at(0.4, -4.0).is_none(), "behind the camera");
        assert!(at(0.4, 45.0).is_some() && at(2.8, 45.0).is_some() && at(8.0, 45.0).is_none(), "far away");
        assert!(off_centre(cam, north, Vec3::new(0.4, 6.0, 5.0)).is_none(), "on the floor above");
    }

    #[test]
    fn without_a_focus_only_the_near_ones_count() {
        assert!(picks(10, true) && !picks(10, false));
    }
}

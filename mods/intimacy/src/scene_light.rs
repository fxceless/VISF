//! Lights around the people in a scene, so that it can be seen in the dark too: low, at the middle and high
//! on all sides, and one from above. They go where the people go.

use crate::gamepad::{BTN_LB, BTN_RB, BTN_RT, PadState};
use crate::math::{Vec3, joaat32};
use crate::rva::{self, entity_bone_world_pos, is_ped_live};
use crate::strangers_studio::follow;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

/// How bright each of them is.
const LEVELS: [(&str, f32); 5] = [("Off", 0.0), ("Low", 15.0), ("Medium", 50.0), ("High", 150.0), ("Very High", 600.0)];
/// Around the middle: how many, how far away, where between the lowest (0) and the highest point (1) of the
/// people and how much over that, and the direction of the first one in degrees.
const RINGS: [(usize, f32, f32, f32, f32); 3] =
    [(4, 1.9, 0.0, 0.2, 0.0), (4, 2.1, 0.6, 0.2, 45.0), (4, 1.6, 1.0, 0.9, 22.5)];
const ABOVE: f32 = 1.5;
const RANGE: f32 = 6.0;
const COUNT: usize = 13;
const BONES: [&str; 6] = ["SKEL_Head", "SKEL_Pelvis", "SKEL_L_Hand", "SKEL_R_Hand", "SKEL_L_Foot", "SKEL_R_Foot"];

/// Off until the player wants them.
static LEVEL: AtomicUsize = AtomicUsize::new(0);
/// The lowest and the highest point of the people, both at their middle, and when that was.
static LAST: Mutex<Option<(Vec3, Vec3, u64)>> = Mutex::new(None);

pub fn labels() -> Vec<String> {
    LEVELS.iter().map(|l| l.0.to_owned()).collect()
}

pub fn level() -> usize {
    LEVEL.load(Ordering::Relaxed)
}

pub fn set_level(i: usize) {
    LEVEL.store(i.min(LEVELS.len() - 1), Ordering::Relaxed);
}

/// RT goes down while LB is held. `PadState::pressed` never says so: it leaves out everything with LB or RB.
/// RT held for the zoom before LB comes doesn't count.
pub fn asked(pad: &PadState) -> bool {
    pad.held(BTN_LB) && pad.bind_pressed_ex(0, BTN_RT, BTN_RB)
}

/// The next level, and its name.
pub fn next() -> &'static str {
    set_level((level() + 1) % LEVELS.len());
    LEVELS[level()].0
}

pub fn has_script_work() -> bool {
    level() != 0 && crate::is_scene_active()
}

fn places(low: Vec3, high: Vec3) -> [Vec3; COUNT] {
    let mut out = [high.add(Vec3::new(0.0, 0.0, ABOVE)); COUNT];
    let ring = RINGS.iter().flat_map(|&(n, far, at, over, first)| {
        (0..n).map(move |i| {
            let way = Vec3::new(far, 0.0, 0.0).rotate_z((first + 360.0 * i as f32 / n as f32).to_radians());
            Vec3::new(low.x + way.x, low.y + way.y, low.z + (high.z - low.z) * at + over)
        })
    });
    out.iter_mut().zip(ring).for_each(|(o, p)| *o = p);
    out
}

/// Lowest and highest point over the middle of all these points.
fn space(points: &[Vec3]) -> Option<(Vec3, Vec3)> {
    let first = points.first()?;
    let n = points.len() as f32;
    let (x, y) = points.iter().fold((0.0, 0.0), |s, p| (s.0 + p.x / n, s.1 + p.y / n));
    let (lo, hi) = points.iter().fold((first.z, first.z), |s, p| (s.0.min(p.z), s.1.max(p.z)));
    Some((Vec3::new(x, y, lo), Vec3::new(x, y, hi)))
}

/// Script thread, under the natives lock, as often as it comes: a light burns for one frame only.
pub fn pump_script_thread_locked(now: u64) {
    static FRAME: AtomicU32 = AtomicU32::new(0);
    let frame = rva::game_frame();
    if FRAME.swap(frame, Ordering::AcqRel) == frame {
        return;
    }
    let points: Vec<Vec3> = crate::scene_peds()
        .into_iter()
        .flatten()
        .filter(|&p| p != 0 && is_ped_live(p))
        .flat_map(|p| BONES.into_iter().filter_map(move |b| entity_bone_world_pos(p, joaat32(b))))
        .filter(|p| [p.x, p.y, p.z].iter().all(|v| v.is_finite()))
        .collect();
    let Ok(mut last) = LAST.lock() else { return };
    let old = last.filter(|l| now.saturating_sub(l.2) < 1_000);
    let (low, high) = match (space(&points), old) {
        (Some((low, high)), Some((l, h, at))) => {
            // Moving hips must not make the light flicker.
            let dt = (now.saturating_sub(at) as f32 / 1000.0).min(0.1) * 1.5;
            (follow(Some(l), Some(low), dt).unwrap_or(low), follow(Some(h), Some(high), dt).unwrap_or(high))
        }
        (Some(new), None) => {
            tracing::info!("intimacy: {COUNT} scene lights ({}) around {:.1}, {:.1}, {:.1}", LEVELS[level()].0, new.0.x, new.0.y, new.0.z);
            new
        }
        // The people can't be asked right now: where they were.
        (None, Some((l, h, _))) => (l, h),
        (None, None) => return,
    };
    if !points.is_empty() {
        *last = Some((low, high, now));
    }
    drop(last);
    for at in places(low, high) {
        unsafe { rva::draw_light_locked(at, [255, 244, 229], RANGE, LEVELS[level()].1) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_is_light_from_every_side_low_and_high() {
        let body = [Vec3::new(10.0, 5.0, 3.0), Vec3::new(10.4, 5.2, 4.6), Vec3::new(9.8, 4.6, 3.9)];
        let (low, high) = space(&body).unwrap();
        assert_eq!((low.z, high.z), (3.0, 4.6));
        let all = places(low, high);
        let mut ways: Vec<f32> =
            all[..12].iter().map(|p| (p.y - low.y).atan2(p.x - low.x).to_degrees().rem_euclid(360.0)).collect();
        ways.sort_by(f32::total_cmp);
        ways.push(ways[0] + 360.0);
        assert!(ways.windows(2).all(|w| w[1] - w[0] < 46.0), "{ways:?}");
        for (from, to) in [(0.0, 0.5), (1.0, 1.5), (2.4, 2.6), (3.0, 3.2)] {
            assert!(all.iter().any(|p| (from..=to).contains(&(p.z - low.z))), "{from}");
        }
        // Nobody has one in the face.
        assert!(all.iter().all(|p| body.iter().all(|b| p.dist(*b) > 1.0)));
        assert!(space(&[]).is_none());
    }

    #[test]
    fn the_lights_go_where_the_people_go() {
        let by = Vec3::new(3.0, -2.0, 1.0);
        let (low, high) = (Vec3::new(1.0, 1.0, 0.0), Vec3::new(1.0, 1.0, 1.7));
        for (a, b) in places(low, high).iter().zip(places(low.add(by), high.add(by))) {
            assert!(a.add(by).dist(b) < 1e-4);
        }
    }

    #[test]
    fn lb_and_rt_change_the_lights_and_nothing_else_does() {
        let asked = |before, now| super::asked(&PadState::from_masks(before, now));
        assert!(asked(BTN_LB, BTN_LB | BTN_RT));
        assert!(asked(0, BTN_LB | BTN_RT), "both in the same frame");
        assert!(!asked(BTN_LB | BTN_RT, BTN_LB | BTN_RT), "once for each press");
        assert!(!asked(0, BTN_RT), "zoom");
        assert!(!asked(BTN_RT, BTN_LB | BTN_RT), "still zooming");
        assert!(!asked(0, BTN_LB));
        assert!(!asked(BTN_LB | BTN_RB, BTN_LB | BTN_RB | BTN_RT), "camera button");
    }

    #[test]
    fn the_button_goes_through_all_levels() {
        assert!(LEVELS.windows(2).all(|w| w[0].1 < w[1].1));
        assert_eq!(level(), 0, "off at first");
        let names: Vec<_> = (0..LEVELS.len()).map(|_| next()).collect();
        assert_eq!(names, ["Low", "Medium", "High", "Very High", "Off"]);
        assert_eq!(level(), 0);
        assert_eq!(labels().len(), LEVELS.len());
    }
}

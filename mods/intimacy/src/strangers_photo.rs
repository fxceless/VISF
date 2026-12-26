//! Local one-shot portrait. The worker can read only the checked game window.
//! The render hook frames the live companion. GPU wait and compression stay on a worker.
//! BC1 encoder and slot layout adapted from kob-apps' Strangers contribution to VISF.

use crate::math::Vec3;
use crate::rva::{self, entity_bone_world_pos, entity_handle, is_ped_live, local_player_ped};
use crate::strangers_frame::{self, GameWindow};
use crate::strangers_studio::{FOV, Framing, clear_framing, frame};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

pub const W: usize = 512;
pub const H: usize = 1024;
const RAW_LEN: usize = W * H / 2;
#[derive(Clone, Copy)]
struct Shot {
    window: GameWindow,
    id: u64,
    ped: usize,
    handle: u32,
    slot: usize,
    generation: u64,
    start: u64,
    first_frame: Option<u64>,
    frames: u32,
    framing: Framing,
    requested: bool,
}

static NEXT: AtomicU64 = AtomicU64::new(1);
static SHOT: Mutex<Option<Shot>> = Mutex::new(None);
static ACTIVE: AtomicBool = AtomicBool::new(false);
const HOLD_LIMIT_MS: u64 = 3_200;
/// From the first framed picture to the photo: a message that was still up has slid away by then.
const SETTLE_MS: u64 = 900;
static HELD: Mutex<Option<(usize, u32, u64)>> = Mutex::new(None);
static HOLDING: AtomicBool = AtomicBool::new(false);

/// A first photo is being taken.
pub fn is_active() -> bool {
    ACTIVE.load(Ordering::Acquire)
}

pub fn cancel() {
    if let Ok(mut guard) = SHOT.lock() {
        *guard = None;
        ACTIVE.store(false, Ordering::Release);
    }
}

pub fn start(ped: usize, slot: usize, generation: u64) {
    let Some(window) = strangers_frame::foreground() else {
        tracing::info!("intimacy/strangers: game window not in focus, contact retained");
        return;
    };
    let Some(handle) = entity_handle(ped) else { return };
    // The adoption pump runs under the script lock. Keep world probes out of the camera hook.
    let Some((head, viewer)) = heads(ped) else { return };
    let Some(framing) = clear_framing(head, viewer) else {
        tracing::info!("intimacy/strangers: no clear portrait angle, contact retained");
        return;
    };
    let Ok(mut guard) = SHOT.lock() else { return };
    *guard = Some(Shot {
        window,
        id: NEXT.fetch_add(1, Ordering::Relaxed),
        ped,
        handle,
        slot,
        generation,
        start: crate::now_ms(),
        first_frame: None,
        frames: 0,
        framing,
        requested: false,
    });
    ACTIVE.store(true, Ordering::Release);
    drop(guard);
    crate::undress::hold_toasts();
    // She would already be walking after Jason. The adoption pump holds the natives lock.
    if let Ok(mut held) = HELD.lock() {
        unsafe { rva::freeze_entity_locked(ped, true) };
        *held = Some((ped, handle, crate::now_ms()));
        HOLDING.store(true, Ordering::Release);
    }
}

/// She stands still for the first photo and has to be let go.
pub fn has_script_work() -> bool {
    HOLDING.load(Ordering::Acquire)
}

/// Script thread, under the natives lock.
pub fn pump_script_thread_locked(now: u64) {
    if !HOLDING.load(Ordering::Acquire) {
        return;
    }
    let Ok(mut held) = HELD.lock() else { return };
    if let Some((ped, handle, since)) = *held {
        if ACTIVE.load(Ordering::Acquire) && now.saturating_sub(since) < HOLD_LIMIT_MS {
            return;
        }
        if is_ped_live(ped) && entity_handle(ped) == Some(handle) {
            unsafe { rva::freeze_entity_locked(ped, false) };
        }
    }
    *held = None;
    HOLDING.store(false, Ordering::Release);
}

fn finish(id: u64) -> bool {
    let Ok(mut guard) = SHOT.lock() else { return false };
    if !guard.is_some_and(|s| s.id == id) {
        return false;
    }
    *guard = None;
    ACTIVE.store(false, Ordering::Release);
    true
}

/// The middle of the game window as a phone picture.
fn grab(window: GameWindow) -> Option<Vec<u8>> {
    strangers_frame::capture(window).map(print)
}

/// A captured picture, lit and sharpened, as the phone stores it.
pub fn print(mut rgb: Vec<[u8; 3]>) -> Vec<u8> {
    develop(&mut rgb);
    tile(&encode_bc1(&rgb))
}

/// Brightness the middle of the picture (where she stands) should have, and the most a dark one is lifted.
const TARGET_LUMA: f32 = 92.0;
const MAX_GAIN: f32 = 5.0;

fn luma(p: [u8; 3]) -> f32 {
    0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32
}

/// The flash and the finish: a dark picture is lit up, strongest on her and weaker towards the edges
/// like a real one, then everything gets a little sharper. A bright picture keeps its light.
fn develop(rgb: &mut [[u8; 3]]) {
    let (mut sum, mut n) = (0.0f32, 0.0f32);
    for y in H / 8..H * 7 / 8 {
        for x in W / 4..W * 3 / 4 {
            sum += luma(rgb[y * W + x]);
            n += 1.0;
        }
    }
    let gain = (TARGET_LUMA / (sum / n).max(1.0)).clamp(1.0, MAX_GAIN);
    if gain > 1.05 {
        for y in 0..H {
            for x in 0..W {
                let dx = (x as f32 / W as f32 - 0.5) * 2.0;
                let dy = (y as f32 / H as f32 - 0.5) * 2.0;
                let g = 1.0 + (gain - 1.0) * (1.0 - 0.45 * (dx * dx + dy * dy).min(1.0));
                let p = &mut rgb[y * W + x];
                // One factor for all three colours keeps the skin tone; it eases off near white.
                let top = p.iter().copied().max().unwrap_or(0) as f32 / 255.0;
                let k = if top > 0.0 { g / (1.0 + (g - 1.0) * top) } else { 1.0 };
                *p = p.map(|v| (v as f32 * k + 0.5).min(255.0) as u8);
            }
        }
    }
    // Less sharpening the more it was lifted: that would only bring out the noise.
    let amount = 0.55 / gain.sqrt();
    let src = rgb.to_vec();
    for y in 1..H - 1 {
        for x in 1..W - 1 {
            let i = y * W + x;
            let around = (luma(src[i - 1]) + luma(src[i + 1]) + luma(src[i - W]) + luma(src[i + W])) / 4.0;
            let d = ((luma(src[i]) - around) * amount).clamp(-18.0, 18.0);
            rgb[i] = src[i].map(|v| (v as f32 + d + 0.5).clamp(0.0, 255.0) as u8);
        }
    }
}

fn take(shot: Shot) {
    let bytes = grab(shot.window);
    if !finish(shot.id) {
        return;
    }
    if let Some(bytes) = bytes {
        if crate::strangers::store_portrait(shot.slot, shot.generation, &bytes) {
            tracing::info!("intimacy/strangers: saved game-frame portrait in slot {}", shot.slot);
            return;
        }
    }
    tracing::warn!(
        "intimacy/strangers: portrait failed for slot {}, contact retained",
        shot.slot
    );
}

fn heads(ped: usize) -> Option<(Vec3, Vec3)> {
    let tag = crate::math::joaat32("SKEL_Head");
    let viewer = local_player_ped().filter(|&p| is_ped_live(p) && rva::is_protagonist_ped(p))?;
    Some((entity_bone_world_pos(ped, tag)?, entity_bone_world_pos(viewer, tag)?))
}

/// Called by the native camera hook. Require a live subject and consecutive framed updates
/// before requesting a GPU readback. Cancel on a scene, UI, focus or entity change.
pub fn camera(scene_active: bool) -> Option<(Vec3, Vec3, f32)> {
    if !ACTIVE.load(Ordering::Acquire) {
        return None;
    }
    let mut shot = (*SHOT.try_lock().ok()?)?;
    let now = crate::now_ms();
    if scene_active
        || !crate::is_enabled()
        || !crate::strangers::enabled()
        || strangers_frame::foreground() != Some(shot.window)
        || rva::is_game_paused()
        || rva::is_on_mission()
        || rva::is_cellphone_active()
        || now.saturating_sub(shot.start) > 2400
        || !is_ped_live(shot.ped)
        || entity_handle(shot.ped) != Some(shot.handle)
        || rva::is_ped_dead_or_dying(shot.ped)
    {
        finish(shot.id);
        return None;
    }
    // The adoption pump publishes the handle immediately after saving the contact.
    if crate::bootycall::active_companion_ped() != Some(shot.ped) {
        if shot.frames > 0 {
            finish(shot.id);
        }
        return None;
    }
    let Some((head, viewer)) = heads(shot.ped) else {
        finish(shot.id);
        return None;
    };
    let Some((pos, at)) = frame(head, viewer, shot.framing) else {
        finish(shot.id);
        return None;
    };
    let initial = *shot.first_frame.get_or_insert(now);
    shot.frames += 1;
    let trigger = !shot.requested && shot.frames >= 20 && now.saturating_sub(initial) >= SETTLE_MS;
    shot.requested |= trigger;
    {
        let mut guard = SHOT.try_lock().ok()?;
        if !guard.is_some_and(|s| s.id == shot.id) {
            return None;
        }
        *guard = Some(shot);
    }
    if trigger {
        if let Err(e) = std::thread::Builder::new()
            .name("visf-portrait".into())
            .spawn(move || take(shot))
        {
            finish(shot.id);
            tracing::warn!("intimacy/strangers: could not start photo worker: {e}");
        }
    }
    Some((pos, at, FOV))
}

fn to565(c: [f32; 3]) -> u16 {
    let q = |v: f32, m: f32| (v.clamp(0.0, 255.0) * m / 255.0 + 0.5) as u16;
    (q(c[0], 31.0) << 11) | (q(c[1], 63.0) << 5) | q(c[2], 31.0)
}

fn from565(v: u16) -> [f32; 3] {
    [
        (v >> 11) as f32 * 255.0 / 31.0,
        ((v >> 5) & 63) as f32 * 255.0 / 63.0,
        (v & 31) as f32 * 255.0 / 31.0,
    ]
}

fn encode_block(px: &[[f32; 3]; 16]) -> [u8; 8] {
    let mut mean = [0.0f32; 3];
    for p in px {
        for c in 0..3 {
            mean[c] += p[c] / 16.0;
        }
    }
    // Main colour direction of the block (a few power iterations on its covariance).
    let mut cov = [[0.0f32; 3]; 3];
    for p in px {
        for a in 0..3 {
            for b in 0..3 {
                cov[a][b] += (p[a] - mean[a]) * (p[b] - mean[b]);
            }
        }
    }
    let mut axis = [0.6f32, 0.6, 0.5];
    // Start from the strongest row, so a direction at right angles to the first guess is still found.
    if let Some(row) = cov.iter().max_by(|a, b| dot(a, a).total_cmp(&dot(b, b)))
        && dot(row, row) > 1e-3
    {
        axis = *row;
    }
    for _ in 0..6 {
        let n = [dot(&cov[0], &axis), dot(&cov[1], &axis), dot(&cov[2], &axis)];
        let len = dot(&n, &n).sqrt();
        if len < 1e-3 {
            break;
        }
        axis = n.map(|v| v / len);
    }
    let len = dot(&axis, &axis).sqrt();
    axis = axis.map(|v| v / len);
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for p in px {
        let t = dot(&[p[0] - mean[0], p[1] - mean[1], p[2] - mean[2]], &axis);
        lo = lo.min(t);
        hi = hi.max(t);
    }
    let inset = (hi - lo) / 32.0;
    let at = |t: f32| [mean[0] + axis[0] * t, mean[1] + axis[1] * t, mean[2] + axis[2] * t];
    let (mut c0, mut c1) = (to565(at(hi - inset)), to565(at(lo + inset)));
    if c0 < c1 {
        std::mem::swap(&mut c0, &mut c1);
    }
    let mut bits = 0u32;
    if c0 != c1 {
        let (a, b) = (from565(c0), from565(c1));
        let mix = |t: f32| {
            [
                a[0] + (b[0] - a[0]) * t,
                a[1] + (b[1] - a[1]) * t,
                a[2] + (b[2] - a[2]) * t,
            ]
        };
        let pal = [a, b, mix(1.0 / 3.0), mix(2.0 / 3.0)];
        for (i, p) in px.iter().enumerate() {
            let err = |q: &[f32; 3]| (0..3).map(|c| (p[c] - q[c]) * (p[c] - q[c])).sum::<f32>();
            let best = (0..4)
                .min_by(|&x, &y| err(&pal[x]).total_cmp(&err(&pal[y])))
                .unwrap_or(0);
            bits |= (best as u32) << (2 * i);
        }
    }
    let mut out = [0u8; 8];
    out[..2].copy_from_slice(&c0.to_le_bytes());
    out[2..4].copy_from_slice(&c1.to_le_bytes());
    out[4..].copy_from_slice(&bits.to_le_bytes());
    out
}

fn dot(a: &[f32; 3], b: &[f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// `rgb`: `W * H` 8-bit pixels. Returns BC1 blocks row by row.
fn encode_bc1(rgb: &[[u8; 3]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(RAW_LEN);
    for by in 0..H / 4 {
        for bx in 0..W / 4 {
            let mut px = [[0.0f32; 3]; 16];
            for (i, p) in px.iter_mut().enumerate() {
                *p = rgb[(by * 4 + i / 4) * W + bx * 4 + i % 4].map(f32::from);
            }
            out.extend_from_slice(&encode_block(&px));
        }
    }
    out
}

/// Byte offset of block `(x, y)` in the phone's tiled layout (confirmed on the shipped portraits).
fn tiled_offset(x: usize, y: usize) -> usize {
    let bit = |v: usize, from: usize, to: usize| ((v >> from) & 1) << to;
    let micro = bit(x, 0, 3) | bit(y, 0, 4) | bit(x, 1, 5) | bit(x, 2, 6) | bit(y, 1, 7);
    let upper = bit(y, 2, 8)
        | bit(x, 3, 9)
        | bit(y, 3, 10)
        | bit(x, 4, 11)
        | bit(y, 4, 12)
        | bit(x, 5, 13)
        | bit(y, 5, 14)
        | bit(x, 6, 15);
    (y / 64) * 65536 + (micro | upper)
}

fn tile(blocks: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; RAW_LEN];
    for y in 0..H / 4 {
        for x in 0..W / 4 {
            let (s, d) = ((y * (W / 4) + x) * 8, tiled_offset(x, y));
            out[d..d + 8].copy_from_slice(&blocks[s..s + 8]);
        }
    }
    out
}

/// How the phone shows the pictures: measured in the middle of one with soft evening light, where nothing is
/// black and nothing burnt out. Shares of the dots that are darker, and how bright that is.
const LOOK_LIGHT: [(f32, f32); 3] = [(0.05, 24.7), (0.50, 59.6), (0.95, 106.1)];
/// How strong the colours are, from 0 to 1, and how much more red than blue there is.
const LOOK_COLOUR: f32 = 0.50;
const LOOK_WARMTH: f32 = 1.95;
/// The most a dark dot is lifted.
const LOOK_LIFT: f32 = 4.0;
/// How bright skin is at the most: half of it, and nine tenths of it. Next to black clothes it would come out
/// far too bright without this.
const LOOK_SKIN: [(f32, f32); 2] = [(0.50, 64.0), (0.90, 100.0)];
/// Less of the picture than this in the colour of skin says nothing.
const SKIN_SHARE: f32 = 0.08;

fn unpack(c: u16) -> [f32; 3] {
    [(c >> 11) as f32 * 255.0 / 31.0, (c >> 5 & 63) as f32 * 255.0 / 63.0, (c & 31) as f32 * 255.0 / 31.0]
}

fn pack(p: [f32; 3]) -> u16 {
    let q = |v: f32, top: f32| (v.clamp(0.0, 255.0) * top / 255.0 + 0.5) as u16;
    q(p[0], 31.0) << 11 | q(p[1], 63.0) << 5 | q(p[2], 31.0)
}

fn bright(p: [f32; 3]) -> f32 {
    0.299 * p[0] + 0.587 * p[1] + 0.114 * p[2]
}

fn is_skin([r, g, b]: [f32; 3]) -> bool {
    let (wide, hue) = (r - b, (g - b) / (r - b).max(0.001) * 60.0);
    r > 20.0 && r >= g && g >= b && (8.0..38.0).contains(&hue) && (0.22..0.72).contains(&(wide / r))
}

/// What gives one picture that look.
struct Look {
    /// New brightness for each old one.
    tone: [f32; 257],
    colour: f32,
    warmth: f32,
}

impl Look {
    /// `seen`: colours and how many dots have them. `None` when it looks like that already, or is all black.
    fn of(mut seen: Vec<([f32; 3], f32)>) -> Option<Look> {
        seen.sort_by(|a, b| bright(a.0).total_cmp(&bright(b.0)));
        let total: f32 = seen.iter().map(|s| s.1).sum();
        let at = |list: &[([f32; 3], f32)], total: f32, share: f32| {
            let mut left = total * share;
            let there = list.iter().find(|s| {
                left -= s.1;
                left <= 0.0
            });
            there.map_or(0.0, |s| bright(s.0))
        };
        let has: [f32; 3] = LOOK_LIGHT.map(|(share, _)| at(&seen, total, share));
        let skin: Vec<([f32; 3], f32)> = seen.iter().filter(|s| is_skin(s.0)).copied().collect();
        let area: f32 = skin.iter().map(|s| s.1).sum();
        let skin = (area >= total * SKIN_SHARE).then(|| LOOK_SKIN.map(|(share, most)| (at(&skin, area, share), most)));
        if has[2] < 2.0 {
            return None;
        }
        let (mut colour, mut lit) = (0.0, 0.0);
        let mut sum = [0.0f32; 3];
        for &(c, n) in &seen {
            let (top, low) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
            if top > 30.0 {
                (colour, lit) = (colour + (top - low) / top * n, lit + n);
            }
            (0..3).for_each(|i| sum[i] += c[i] * n);
        }
        let colour = (LOOK_COLOUR * lit / colour.max(0.001)).clamp(1.0, 1.3);
        let warmth = (LOOK_WARMTH * sum[2] / sum[0].max(1.0)).max(1.0).powf(0.25).min(1.15);
        let fair = skin.is_none_or(|s| s.iter().all(|&(is, most)| is <= most));
        if fair && has.iter().zip(LOOK_LIGHT).all(|(h, l)| (h - l.1).abs() < 3.0) && colour < 1.04 && warmth < 1.02 {
            return None;
        }
        // The points the new brightness goes through, each higher than the one before.
        let (mut x, mut y) = ([0.0f32; 5], [0.0f32; 5]);
        for i in 0..3 {
            let to = LOOK_LIGHT[i].1.min(has[i] * LOOK_LIFT + 2.0);
            (x[i + 1], y[i + 1]) = (has[i].max(x[i] + 2.0), to.max(y[i] + 1.0));
        }
        x[4] = 256.0;
        y[4] = (y[3] + (256.0 - x[3]) * 1.6).min(256.0);
        // A smooth line through them that never turns back.
        let wide: [f32; 4] = std::array::from_fn(|i| x[i + 1] - x[i]);
        let rise: [f32; 4] = std::array::from_fn(|i| (y[i + 1] - y[i]) / wide[i]);
        let slope: [f32; 5] = std::array::from_fn(|i| match i {
            0 => rise[0],
            4 => rise[3],
            _ => {
                let (a, b) = (2.0 * wide[i] + wide[i - 1], wide[i] + 2.0 * wide[i - 1]);
                (a + b) / (a / rise[i - 1] + b / rise[i])
            }
        });
        let mut tone: [f32; 257] = std::array::from_fn(|v| {
            let v = v as f32;
            let i = (0..3).find(|&i| v < x[i + 1]).unwrap_or(3);
            let t = (v - x[i]) / wide[i];
            y[i] * (1.0 + 2.0 * t) * (1.0 - t).powi(2)
                + slope[i] * wide[i] * t * (1.0 - t).powi(2)
                + y[i + 1] * t * t * (3.0 - 2.0 * t)
                + slope[i + 1] * wide[i] * t * t * (t - 1.0)
        });
        if let Some(skin) = skin {
            let less = skin.map(|(is, most)| most / tone[(is as usize).min(256)].max(1.0));
            let less = less[0].min(less[1]).min(1.0);
            tone.iter_mut().for_each(|t| *t *= less);
        }
        Some(Look { tone, colour, warmth: warmth.sqrt() })
    }

    fn give(&self, c: [f32; 3]) -> [f32; 3] {
        let old = bright(c).clamp(0.0, 255.0);
        let i = old as usize;
        let new = self.tone[i] + (self.tone[i + 1] - self.tone[i]) * old.fract();
        // The same factor for all three keeps the colour of the skin.
        let c = c.map(|v| v * (new / old.max(1.0)).min(LOOK_LIFT));
        let grey = bright(c);
        let [r, g, b] = c.map(|v| grey + (v - grey) * self.colour);
        [r * self.warmth, g, b / self.warmth].map(|v| v.clamp(0.0, 255.0))
    }
}

/// A stored picture as the phone shows it: all of them with the same soft light, contrast and warm colours.
/// Only the two colours of every block change.
pub fn styled(stored: &[u8]) -> Box<[u8]> {
    let mut out: Box<[u8]> = stored.into();
    if stored.len() != RAW_LEN {
        return out;
    }
    let block = |o: usize| {
        let c = |i: usize| u16::from_le_bytes([stored[o + i], stored[o + i + 1]]);
        (c(0), c(2), u32::from_le_bytes([stored[o + 4], stored[o + 5], stored[o + 6], stored[o + 7]]))
    };
    // Where she stands, a quarter of the blocks: the colours with the number of dots that have them.
    let mut seen: Vec<([f32; 3], f32)> = Vec::new();
    for y in (H / 32..H * 7 / 32).step_by(2) {
        for x in (W / 16..W * 3 / 16).step_by(2) {
            let (a, b, dots) = block(tiled_offset(x, y));
            let (ca, cb) = (unpack(a), unpack(b));
            let mix = |t: f32| std::array::from_fn(|i| ca[i] + (cb[i] - ca[i]) * t);
            let four = a > b;
            let colours = [ca, cb, mix(if four { 1.0 / 3.0 } else { 0.5 }), if four { mix(2.0 / 3.0) } else { [0.0; 3] }];
            for (i, c) in (0u32..).zip(colours) {
                let n = (0..16).filter(|d| dots >> (d * 2) & 3 == i).count();
                if n > 0 {
                    seen.push((c, n as f32));
                }
            }
        }
    }
    let Some(look) = Look::of(seen) else { return out };
    for o in (0..RAW_LEN).step_by(8) {
        let (a, b, mut dots) = block(o);
        let (mut na, mut nb) = (pack(look.give(unpack(a))), pack(look.give(unpack(b))));
        // Which of the two is larger is also the block's kind, so it has to stay that way.
        if a > b {
            if na < nb {
                std::mem::swap(&mut na, &mut nb);
                dots ^= 0x5555_5555;
            } else if na == nb {
                dots = 0;
            }
        } else if na > nb {
            std::mem::swap(&mut na, &mut nb);
            dots ^= !(dots >> 1) & 0x5555_5555;
        }
        out[o..o + 2].copy_from_slice(&na.to_le_bytes());
        out[o + 2..o + 4].copy_from_slice(&nb.to_le_bytes());
        out[o + 4..o + 8].copy_from_slice(&dots.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiled_layout_uses_every_block_once() {
        let mut seen = vec![false; RAW_LEN / 8];
        for y in 0..H / 4 {
            for x in 0..W / 4 {
                let o = tiled_offset(x, y);
                assert_eq!(o % 8, 0);
                assert!(!std::mem::replace(&mut seen[o / 8], true));
            }
        }
    }

    #[test]
    fn flash_lights_a_dark_picture_and_leaves_a_bright_one() {
        let mean = |v: &[[u8; 3]]| v.iter().map(|&p| luma(p)).sum::<f32>() / v.len() as f32;
        let mut dark = vec![[14, 10, 8]; W * H];
        develop(&mut dark);
        let mid = dark[H / 2 * W + W / 2];
        assert!(luma(mid) > 40.0 && mid[0] > mid[1] && mid[1] > mid[2], "{mid:?}");
        assert!(luma(dark[0]) < luma(mid));
        let mut day = vec![[150, 130, 110]; W * H];
        develop(&mut day);
        assert!((mean(&day) - luma([150, 130, 110])).abs() < 1.0);
        let mut black = vec![[0, 0, 0]; W * H];
        develop(&mut black);
        assert_eq!(mean(&black), 0.0);
    }

    /// The dots of a stored picture, in the order of its blocks.
    fn dots(stored: &[u8]) -> Vec<[f32; 3]> {
        let mut out = Vec::new();
        for b in stored.chunks_exact(8) {
            let c = [u16::from_le_bytes([b[0], b[1]]), u16::from_le_bytes([b[2], b[3]])];
            let (p, q) = (unpack(c[0]), unpack(c[1]));
            let mix = |t: f32| std::array::from_fn(|i| p[i] + (q[i] - p[i]) * t);
            let four = c[0] > c[1];
            let last = if four { mix(2.0 / 3.0) } else { [0.0; 3] };
            let all = [p, q, mix(if four { 1.0 / 3.0 } else { 0.5 }), last];
            let i = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
            out.extend((0..16).map(|d| all[(i >> (d * 2) & 3) as usize]));
        }
        out
    }

    #[test]
    fn phone_gives_every_picture_the_same_look_and_keeps_every_block_as_it_is() {
        // How bright the dots in the middle are: dark ones, half of them, light ones.
        let light = |v: &[[f32; 3]]| {
            let mut l: Vec<f32> = v.iter().map(|&p| bright(p)).collect();
            l.sort_by(f32::total_cmp);
            LOOK_LIGHT.map(|(share, _)| l[((l.len() - 1) as f32 * share) as usize])
        };
        // A night picture with a soft gradient, one in the evening, and one like a day at the beach.
        let picture = |top: usize| -> Vec<u8> {
            let rgb: Vec<[u8; 3]> = (0..W * H)
                .map(|i| {
                    let v = (top / 4 + (i / W) * top / (2 * H) + (i / W % 7) * top / 40) as u8;
                    [v, v / 5 * 3, v / 2]
                })
                .collect();
            tile(&encode_bc1(&rgb))
        };
        for top in [30, 60, 110, 230] {
            let before = picture(top);
            let after = styled(&before);
            assert_eq!(after.len(), before.len());
            let (b, a) = (light(&dots(&before)), light(&dots(&after)));
            for i in 0..3 {
                let wanted = LOOK_LIGHT[i].1;
                let to = wanted.min(b[i] * LOOK_LIFT);
                assert!((a[i] - to).abs() < 16.0, "{top}, {i}: {b:?} {a:?}");
            }
            assert!(a[0] < a[1] && a[1] < a[2], "{a:?}");
            // Shown like that already, a dark one stays as it is.
            if top == 60 {
                let again = light(&dots(&styled(&after)));
                assert!((0..3).all(|i| (again[i] - a[i]).abs() < 8.0), "{a:?} {again:?}");
            }
        }
        let black = vec![0u8; RAW_LEN];
        assert_eq!(*styled(&black), *black);
        // A see-through dot stays one, and two colours that become one stay what they were.
        let mut odd = picture(60);
        odd[..8].copy_from_slice(&[1, 0, 2, 0, 0b1110_0100, 0, 0, 0]);
        odd[8..16].copy_from_slice(&[0xFF, 0xFF, 0xFE, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]);
        let after = styled(&odd);
        let c = |o: usize| u16::from_le_bytes([after[o], after[o + 1]]);
        assert!(c(0) <= c(2) && after[4] >> 6 == 3);
        assert!(c(8) > c(10) || after[12..16] == [0; 4]);
        assert_eq!(*styled(&[1, 2, 3]), [1, 2, 3]);
    }

    #[test]
    fn light_skin_next_to_black_clothes_is_not_burnt_out() {
        let part = |c: [f32; 3], n: f32| (0..20).map(move |i| (c.map(|v| v * (0.8 + i as f32 * 0.02)), n));
        let (skin, cloth) = ([150.0, 105.0, 80.0], [14.0, 14.0, 16.0]);
        assert!(is_skin(skin) && !is_skin(cloth) && !is_skin([90.0, 90.0, 90.0]) && !is_skin([60.0, 90.0, 200.0]));
        let look = Look::of(part(skin, 6.0).chain(part(cloth, 6.0)).collect()).unwrap();
        let after = bright(look.give(skin));
        assert!((50.0..72.0).contains(&after), "{after}");
        // Dark skin is not made lighter by it, and light things that aren't skin don't count.
        let dark = [70.0, 45.0, 34.0];
        let look = Look::of(part(dark, 8.0).chain(part([200.0, 200.0, 200.0], 8.0)).collect()).unwrap();
        assert!(bright(look.give(dark)) < 72.0);
    }

    /// `VISF_TEST_PEOPLE`: the player's list; its pictures are only read. Writes them as the phone shows them.
    #[test]
    #[ignore = "requires saved photos, writes to VISF_PANEL_OUT"]
    fn draw_photo_look() {
        let dir = std::path::PathBuf::from(std::env::var("VISF_TEST_PEOPLE").unwrap());
        let out = std::env::var("VISF_PANEL_OUT").unwrap();
        for f in std::fs::read_dir(dir.parent().unwrap()).unwrap().flatten() {
            let name = f.file_name().into_string().unwrap();
            if name.starts_with("portrait-") && name.ends_with(".bc1") {
                std::fs::write(format!("{out}/{name}"), styled(&std::fs::read(f.path()).unwrap())).unwrap();
            }
        }
    }

    #[test]
    fn encoded_portrait_matches_native_slot() {
        let rgb = vec![[30, 80, 210]; W * H];
        assert_eq!(tile(&encode_bc1(&rgb)).len(), 262144);
    }

    #[test]
    fn blocks_keep_their_colours() {
        let mut px = [[200.0, 40.0, 30.0]; 16];
        px[8..].fill([20.0, 60.0, 180.0]);
        let b = encode_block(&px);
        let (c0, c1) = (u16::from_le_bytes([b[0], b[1]]), u16::from_le_bytes([b[2], b[3]]));
        assert!(c0 > c1, "four-colour mode");
        let idx = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
        for (i, want) in [(0usize, px[0]), (15, px[15])] {
            let got = from565(if (idx >> (2 * i)) & 3 == 0 { c0 } else { c1 });
            assert!((0..3).all(|c| (got[c] - want[c]).abs() < 14.0), "{got:?} vs {want:?}");
        }
    }
}

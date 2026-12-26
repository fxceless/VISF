//! native in-game `FaceEngine` expression driver for both intimacy actors (`ACTOR_SKEL[0]` Jason & `ACTOR_SKEL[1]` Mandy).
//!
//! Runs lock-free inside `skeleton::hook_expr_process_all` (`crExpressions::ProcessAll`, `RVA 0x0011_B580`),
//! writing verified `GenericControl` (`0x2DEE_FADD`) and `FacialTranslation` (`0x364D_3BDB`) DOFs directly
//! into each actor's live `crFrame` (`[frame_proxy + 0x20]`) so Rockstar's own `FaceEngine` evaluates all
//! facial bones, eyelids, brows, lips, cheeks, jaw, wrinkles, and GPU `MorphShape` blendshapes natively.
//!
//! Every DOF hash and value range below was decoded directly from `anim.rpf` human facial dictionaries
//! (`gen_female@moods@{base,layering}`, `gen_male@blinks`, `gen_male@moods@layering`, `jason@moods@layering`,
//! `lucia@moods@layering`), where 74/76 `FacialTranslation` DOF IDs are shared identically across male and female rigs.

use std::f32::consts::TAU;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use crate::audio::{CTX_KISS, CTX_LAUGH_INTIMATE, VocalMood};
use crate::pack::OralRole;
use crate::rva::{is_valid_ptr, rd};

/// Verified `crFrame` track type hashes (`0x144DA6750` & `anim.rpf` decoded clips).
const TRACK_FACIAL_TRANSLATION: u32 = 0x364D_3BDB; // joaat("facialtranslation")
const TRACK_GENERIC_CONTROL: u32 = 0x2DEE_FADD; // joaat("genericcontrol")

/// Verified `FaceEngine` facial-layer enable weights (`genericcontrol` = 1.0 in every `anim.rpf` facial clip).
const FACE_ENABLE_CONTROLS: &[u32] = &[0xFA01_9324, 0x37FA_9CFD];

/// Verified `FacialTranslation` Vec2 jaw control (`format == 3`: `[x, y]`, negative Y = jaw open, positive Y = clench).
const DOF_JAW_VEC2: u32 = 0xFFA7_2C3E;

/// Verified `crFrameData` 12-byte DOF table entry (`0x1401CFE60` `crFrame::FindDof`).
#[repr(C)]
#[derive(Clone, Copy)]
struct CrFrameDofEntry {
    id_hash: u32,
    track_type: u32,
    format: u8,
    pad: u8,
    dword_offset: u16,
}

/// Complete unified facial scalar channels written every frame (including `0.0` when inactive)
/// so switching stages or ending a vocal pulse never leaves stale DOFs frozen in `crFrame`.
#[derive(Clone, Copy, Default)]
struct FacePose {
    // Jaw Vec2 Y (`-1.0..=1.0`, negative opens jaw)
    jaw_y: f32,
    // Eyelids (`0.0` open, `-0.4` half-lidded, `-1.0` closed/blink)
    eye_lid: f32,
    // Lower-lid squint / closed-eye crease (`0.0..=0.55`)
    eye_squint: f32,
    // Inner brow raise (`+` up yearning/pleasure, `-` dip intense)
    brow_inner: f32,
    // Brow furrow / glabella pull (`0.0..=0.6`)
    brow_furrow: f32,
    // Cheek lift / nasolabial warmth (`0.0..=0.5`)
    cheek_lift: f32,
    // Nose wrinkle / pleasure effort (`0.0..=0.4`)
    nose_tension: f32,
    // 4-quadrant lip funnel (`0.0..=0.85`: kiss & oral & soft moan rounding)
    lip_funnel: f32,
    // 4-quadrant kiss lip protrusion (`0.0..=0.65`)
    lip_push: f32,
    // 4-quadrant lip pucker / tightener (`0.0..=0.45`)
    lip_pucker: f32,
    // Soft lip corner smile (`0.0..=0.45`)
    lip_smile: f32,
    // Mouth corner stretch / dimple (L/R)
    mouth_stretch_l: f32,
    mouth_stretch_r: f32,
    // Upper lip lift / parting (`0.0..=0.45`)
    upper_lip_part: f32,
    // Lower lip depress / parting (`0.0..=0.38`)
    lower_lip_part: f32,
    // Lower-mouth shaping (`0xD04D_851C`, `0xB4DA_2A8B` — preserved exact for Stage 2 Oral)
    mouth_shape_a: f32,
    mouth_shape_b: f32,
    // Lower lip tuck / bite (`0x993E_9DFD`, `0xA5B3_2220` positive, `0x960E_1EE5` negative)
    lip_bite: f32,
    // Lip contact / seal (`0x2B0A_AF63`, `0x5919_A1A2`, `0x7C41_602E`, `0x9443_172B`)
    lip_seal: f32,
}

impl FacePose {
    #[inline]
    fn lerp(a: Self, b: Self, t: f32) -> Self {
        let u = t.clamp(0.0, 1.0);
        let m = |x: f32, y: f32| x + (y - x) * u;
        Self {
            jaw_y: m(a.jaw_y, b.jaw_y),
            eye_lid: m(a.eye_lid, b.eye_lid),
            eye_squint: m(a.eye_squint, b.eye_squint),
            brow_inner: m(a.brow_inner, b.brow_inner),
            brow_furrow: m(a.brow_furrow, b.brow_furrow),
            cheek_lift: m(a.cheek_lift, b.cheek_lift),
            nose_tension: m(a.nose_tension, b.nose_tension),
            lip_funnel: m(a.lip_funnel, b.lip_funnel),
            lip_push: m(a.lip_push, b.lip_push),
            lip_pucker: m(a.lip_pucker, b.lip_pucker),
            lip_smile: m(a.lip_smile, b.lip_smile),
            mouth_stretch_l: m(a.mouth_stretch_l, b.mouth_stretch_l),
            mouth_stretch_r: m(a.mouth_stretch_r, b.mouth_stretch_r),
            upper_lip_part: m(a.upper_lip_part, b.upper_lip_part),
            lower_lip_part: m(a.lower_lip_part, b.lower_lip_part),
            mouth_shape_a: m(a.mouth_shape_a, b.mouth_shape_a),
            mouth_shape_b: m(a.mouth_shape_b, b.mouth_shape_b),
            lip_bite: m(a.lip_bite, b.lip_bite),
            lip_seal: m(a.lip_seal, b.lip_seal),
        }
    }

    /// Expands this compact pose into the exact verified `(FacialTranslation_id, value)` pairs.
    #[inline]
    fn to_scalars(&self) -> [(u32, f32); 33] {
        [
            // Upper eyelids (from `gm_closed_01`, `gm_close_to_halflidded_01`)
            (0x3CAA_0E93, self.eye_lid),
            (0xA2DB_6D0A, self.eye_lid),
            // Lower eyelid / cheek squint (from `gm_closed_01`, `gm_closedtight_01`)
            (0x91D2_9CB2, self.eye_squint),
            (0x9DEF_BF9B, self.eye_squint),
            // Inner brow raise / dip (from `gf_innerbrowsup_01`, `lu_innerbrowsup_01`)
            (0x0F6B_4EC1, self.brow_inner),
            (0x5992_383A, self.brow_inner),
            // Brow furrow (from `gf_browsfurrow_01_u`, `gm_closedeyes_01_u`)
            (0x1EE0_5830, self.brow_furrow),
            (0x1F12_B8C4, self.brow_furrow),
            // Cheek lift (from `lu_browsfurrowcheekraise_01`, `gf_lipbite_02`)
            (0xD280_E051, self.cheek_lift),
            (0xD94D_3CAD, self.cheek_lift),
            // Nose wrinkle / intensity (from `gm_closedeyes_01_u`, `gm_mouthopen_browsinup_01`)
            (0xD5FD_2521, self.nose_tension),
            (0xDDC9_4A1C, self.nose_tension),
            // 4-quadrant lip funnel (from `gf_kissyface_01`, `drinking_loop_bottle`)
            (0xEC20_33EF, self.lip_funnel),
            (0x8004_659D, self.lip_funnel),
            (0xC560_CD5A, self.lip_funnel),
            (0x3CCC_960B, self.lip_funnel),
            // 4-quadrant kiss lip protrusion (from `gf_kissyface_01`, `gm_closedeyespucker_01`)
            (0x2D4D_B96C, self.lip_push),
            (0x7B67_F060, self.lip_push),
            (0xFAD2_D740, self.lip_push),
            (0xFE27_E5DD, self.lip_push),
            // 4-quadrant lip pucker / tightener (from `drinking_loop_straw`, `gm_heavybreathing_01_long`)
            (0xEA1A_CBAF, self.lip_pucker),
            (0xC20A_6996, self.lip_pucker),
            (0xBC11_FCBE, self.lip_pucker),
            (0x19D6_49D2, self.lip_pucker),
            // Soft lip corner smile (from `gf_flirtyhigh_base_01`, `gf_puckersmile_01`)
            (0x922D_157A, self.lip_smile),
            (0xDAA5_FD3F, self.lip_smile),
            // Mouth corner stretch / dimple
            (0xD7BE_E4C8, self.mouth_stretch_l),
            (0xDC52_15F2, self.mouth_stretch_r),
            // Upper lip parting (from `gm_mouthopen_browsinup_01`, `gf_flirtyhigh_base_01`)
            (0x69C8_6D97, self.upper_lip_part),
            (0x9E7C_5DA4, self.upper_lip_part),
            // Lower lip depress / parting
            (0x3F1E_068A, self.lower_lip_part),
            (0x5683_3078, self.lower_lip_part),
            // Lower mouth shaping A
            (0xD04D_851C, self.mouth_shape_a),
        ]
    }

    /// Additional 8 verified DOFs (lower mouth shaping B, lip bite, and 4 lip-seal controls).
    #[inline]
    fn to_extra_scalars(&self) -> [(u32, f32); 8] {
        [
            (0xB4DA_2A8B, self.mouth_shape_b),
            // Lower lip bite (from `gf_ee_lipbite_01_long`, `gf_lipbite_02`, `ja_lipbite_01_m`, `lu_lipbite_02`)
            (0x993E_9DFD, self.lip_bite),
            (0xA5B3_2220, self.lip_bite),
            (0x960E_1EE5, -0.78 * self.lip_bite),
            // 4 lip-contact / seal controls (active during closed kiss/lip-bite, 0.0 during open breathing/oral)
            (0x2B0A_AF63, self.lip_seal),
            (0x5919_A1A2, self.lip_seal),
            (0x7C41_602E, self.lip_seal),
            (0x9443_172B, self.lip_seal),
        ]
    }
}

const MOOD_KISS: u8 = 0;
const MOOD_ORAL: u8 = 1;
const MOOD_SLOW: u8 = 2;
const MOOD_FAST: u8 = 3;

#[inline]
fn mood_to_u8(m: VocalMood) -> u8 {
    match m {
        VocalMood::ForeplayKiss => MOOD_KISS,
        VocalMood::Oral => MOOD_ORAL,
        VocalMood::SlowSex => MOOD_SLOW,
        VocalMood::FastSex => MOOD_FAST,
    }
}

static CUR_MOOD: AtomicU8 = AtomicU8::new(MOOD_KISS);
static PREV_MOOD: AtomicU8 = AtomicU8::new(MOOD_KISS);
static CUR_ORAL_BITS: AtomicU32 = AtomicU32::new(0);
static PREV_ORAL_BITS: AtomicU32 = AtomicU32::new(0);
static CUR_ORAL_ROLE: AtomicU8 = AtomicU8::new(OralRole::None as u8);
static PREV_ORAL_ROLE: AtomicU8 = AtomicU8::new(OralRole::None as u8);
static SPEED_BITS: AtomicU32 = AtomicU32::new(0x3F80_0000); // 1.0f32
static ANIM_TIME_BITS: AtomicU32 = AtomicU32::new(0);
static TRANSITION_MS: AtomicU64 = AtomicU64::new(0);

static EXPR_ACTOR_HITS: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
static EXPR_ACTOR_LOG_BUDGET: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];

const STAGE_BLEND_MS: f32 = 450.0;

/// Arms facial expression tracking for a newly started intimacy scene.
pub fn start_scene(stage_id: &str, stage_label: &str, oral_mouth_open: f32, oral_role: OralRole, speed: f32, now_ms: u64) {
    let m = mood_to_u8(VocalMood::classify(stage_id, stage_label, oral_mouth_open));
    let o = oral_mouth_open.clamp(0.0, 1.25).to_bits();
    let r = oral_role as u8;
    PREV_MOOD.store(m, Ordering::Relaxed);
    CUR_MOOD.store(m, Ordering::Relaxed);
    PREV_ORAL_BITS.store(o, Ordering::Relaxed);
    CUR_ORAL_BITS.store(o, Ordering::Relaxed);
    PREV_ORAL_ROLE.store(r, Ordering::Relaxed);
    CUR_ORAL_ROLE.store(r, Ordering::Relaxed);
    SPEED_BITS.store(speed.clamp(0.4, 2.5).to_bits(), Ordering::Relaxed);
    ANIM_TIME_BITS.store(0, Ordering::Relaxed);
    TRANSITION_MS.store(now_ms, Ordering::Release);
    EXPR_ACTOR_HITS[0].store(0, Ordering::Relaxed);
    EXPR_ACTOR_HITS[1].store(0, Ordering::Relaxed);
    EXPR_ACTOR_LOG_BUDGET[0].store(2, Ordering::Relaxed);
    EXPR_ACTOR_LOG_BUDGET[1].store(2, Ordering::Relaxed);
}

/// Smoothly transitions both actors' facial expressions when the user switches stages.
pub fn update_stage(stage_id: &str, stage_label: &str, oral_mouth_open: f32, oral_role: OralRole, speed: f32, now_ms: u64) {
    let new_m = mood_to_u8(VocalMood::classify(stage_id, stage_label, oral_mouth_open));
    let new_o = oral_mouth_open.clamp(0.0, 1.25).to_bits();
    let new_r = oral_role as u8;
    let old_m = CUR_MOOD.swap(new_m, Ordering::AcqRel);
    let old_o = CUR_ORAL_BITS.swap(new_o, Ordering::AcqRel);
    let old_r = CUR_ORAL_ROLE.swap(new_r, Ordering::AcqRel);
    PREV_MOOD.store(old_m, Ordering::Relaxed);
    PREV_ORAL_BITS.store(old_o, Ordering::Relaxed);
    PREV_ORAL_ROLE.store(old_r, Ordering::Relaxed);
    SPEED_BITS.store(speed.clamp(0.4, 2.5).to_bits(), Ordering::Relaxed);
    TRANSITION_MS.store(now_ms, Ordering::Release);
    EXPR_ACTOR_LOG_BUDGET[0].store(1, Ordering::Relaxed);
    EXPR_ACTOR_LOG_BUDGET[1].store(1, Ordering::Relaxed);
}

/// Updates speed scaling for expression intensity & breathing tempo.
pub fn update_speed(speed: f32) {
    SPEED_BITS.store(speed.clamp(0.4, 2.5).to_bits(), Ordering::Relaxed);
}

/// Updates continuous animation phase (seconds) from `skeleton::advance_clock`.
pub fn set_anim_time(t_secs: f32) {
    ANIM_TIME_BITS.store(t_secs.to_bits(), Ordering::Relaxed);
}

/// Resets expression state when a scene ends.
pub fn clear() {
    CUR_ORAL_BITS.store(0, Ordering::Relaxed);
    PREV_ORAL_BITS.store(0, Ordering::Relaxed);
    CUR_ORAL_ROLE.store(OralRole::None as u8, Ordering::Relaxed);
    PREV_ORAL_ROLE.store(OralRole::None as u8, Ordering::Relaxed);
    TRANSITION_MS.store(0, Ordering::Release);
}

/// Diagnostic hit counts `(actor0_hits, actor1_hits)`.
pub fn hit_counts() -> (u64, u64) {
    (EXPR_ACTOR_HITS[0].load(Ordering::Relaxed), EXPR_ACTOR_HITS[1].load(Ordering::Relaxed))
}

#[inline]
fn smoothstep01(x: f32) -> f32 {
    let u = x.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// Smooth periodic natural blink (`0.0` open -> `1.0` closed) with actor-staggered period.
#[inline]
fn natural_blink(t_s: f32, period_s: f32, phase_offset_s: f32) -> f32 {
    let u = ((t_s + phase_offset_s).rem_euclid(period_s)) / 0.19;
    if u >= 1.0 {
        0.0
    } else {
        (u * std::f32::consts::PI).sin().powi(2)
    }
}

/// Periodic natural lip-bite wave (`0.0..=1.0`, holds gently for ~2.2s every ~10.5s).
#[inline]
fn lip_bite_wave(t_s: f32, period_s: f32, phase_s: f32) -> f32 {
    let u = (t_s + phase_s).rem_euclid(period_s);
    if u > 2.4 {
        0.0
    } else if u < 0.45 {
        smoothstep01(u / 0.45)
    } else if u > 1.85 {
        smoothstep01((2.4 - u) / 0.55)
    } else {
        1.0
    }
}

/// Evaluates a natural, non-exaggerated `FacePose` for `actor_idx` (`0` = Jason, `1` = Mandy)
/// in a single `mood`, driven by continuous animation time, speed, natural blinks, and live audio pulses.
fn eval_mood_pose(
    actor_idx: usize,
    mood: u8,
    oral_open: f32,
    oral_role: OralRole,
    anim_t: f32,
    speed: f32,
    vocal_env: f32,
    vocal_ctx: u32,
) -> FacePose {
    let is_female = actor_idx == 1;
    let is_giving_oral = (is_female && oral_role.female_gives_oral()) || (!is_female && oral_role.male_gives_oral());
    let spd_norm = ((speed - 0.6) / 1.4).clamp(0.0, 1.0);

    // Rhythm waves: primary thrust/breath oscillation + slower organic variation wave
    let beat = 0.5 + 0.5 * (anim_t * TAU * (if mood == MOOD_FAST { 1.35 } else { 0.72 })).sin();
    let slow = 0.5 + 0.5 * (anim_t * TAU * 0.17 + if is_female { 0.4 } else { 2.1 }).sin();
    let blink = natural_blink(anim_t, if is_female { 3.7 } else { 4.3 }, if is_female { 0.8 } else { 2.3 });

    let is_kiss_vocal = vocal_ctx == CTX_KISS;
    let is_laugh_vocal = vocal_ctx == CTX_LAUGH_INTIMATE;
    let moan_env = if is_kiss_vocal { 0.0 } else { vocal_env };

    match mood {
        MOOD_KISS => {
            // Stage 1: Standing Kiss & Foreplay — closed/fluttering eyes, soft pucker/push, affectionate smile.
            let kiss_pulse = (0.65 + 0.35 * beat + 0.25 * if is_kiss_vocal { vocal_env } else { 0.0 }).clamp(0.0, 1.0);
            let mut eye = -(0.82 + 0.14 * slow);
            if blink > 0.01 {
                eye = eye.min(-blink);
            }
            FacePose {
                jaw_y: -0.02 * moan_env,
                eye_lid: eye.clamp(-1.0, 0.0),
                eye_squint: 0.22 + 0.10 * kiss_pulse,
                brow_inner: if is_female { 0.22 + 0.12 * slow } else { 0.08 + 0.08 * slow },
                brow_furrow: 0.14 + 0.10 * kiss_pulse,
                cheek_lift: 0.18 + 0.10 * kiss_pulse + 0.14 * if is_laugh_vocal { vocal_env } else { 0.0 },
                nose_tension: 0.04,
                lip_funnel: (if is_female { 0.56 } else { 0.46 }) * (0.85 + 0.15 * kiss_pulse),
                lip_push: (if is_female { 0.40 } else { 0.34 }) * (0.85 + 0.15 * kiss_pulse),
                lip_pucker: 0.18 + 0.08 * kiss_pulse,
                lip_smile: 0.20 + 0.10 * slow + 0.18 * if is_laugh_vocal { vocal_env } else { 0.0 },
                mouth_stretch_l: 0.10 + 0.08 * slow,
                mouth_stretch_r: 0.10 + 0.08 * slow,
                upper_lip_part: 0.0,
                lower_lip_part: 0.0,
                mouth_shape_a: 0.04,
                mouth_shape_b: 0.04,
                lip_bite: 0.0,
                lip_seal: 0.72,
            }
        }
        MOOD_ORAL if is_giving_oral && is_female && oral_open > 0.005 => {
            // Female giving oral (blowjob / 69): keep exact proven oral mouth/jaw seal untouched while animating eyes & brows!
            let w = oral_open.clamp(0.0, 1.25);
            let mut eye = -(0.34 + 0.30 * beat + 0.16 * slow);
            eye = eye.min(-blink);
            FacePose {
                jaw_y: (-0.58 * w).clamp(-1.0, 0.0),
                eye_lid: eye.clamp(-1.0, 0.0),
                eye_squint: 0.16 + 0.16 * beat,
                brow_inner: 0.24 + 0.16 * beat,
                brow_furrow: 0.18 + 0.14 * beat,
                cheek_lift: 0.12 + 0.08 * beat,
                nose_tension: 0.05 + 0.05 * beat,
                lip_funnel: (0.74 * w).clamp(-1.0, 1.0),
                lip_push: 0.0,
                lip_pucker: (0.30 * w).clamp(-1.0, 1.0),
                lip_smile: 0.0,
                mouth_stretch_l: (0.16 * w).clamp(-1.0, 1.0),
                mouth_stretch_r: (0.12 * w).clamp(-1.0, 1.0),
                upper_lip_part: (0.19 * w).clamp(-1.0, 1.0),
                lower_lip_part: (0.24 * w).clamp(-1.0, 1.0),
                mouth_shape_a: (0.22 * w).clamp(-1.0, 1.0),
                mouth_shape_b: (0.20 * w).clamp(-1.0, 1.0),
                lip_bite: 0.0,
                lip_seal: 0.0,
            }
        }
        MOOD_ORAL if is_giving_oral && !is_female && oral_open > 0.005 => {
            // Male giving oral (cunnilingus / facesitting / 69): active rhythmic mouth/jaw/lip motion.
            let w = oral_open.clamp(0.0, 1.25);
            let lick = 0.72 + 0.28 * beat;
            let mut eye = -(0.42 + 0.28 * beat + 0.14 * slow);
            eye = eye.min(-blink);
            FacePose {
                jaw_y: (-0.42 * w * lick).clamp(-1.0, 0.0),
                eye_lid: eye.clamp(-1.0, 0.0),
                eye_squint: 0.18 + 0.16 * beat,
                brow_inner: 0.14 + 0.12 * beat,
                brow_furrow: 0.22 + 0.14 * beat,
                cheek_lift: 0.14 + 0.10 * beat,
                nose_tension: 0.06 + 0.05 * beat,
                lip_funnel: (0.58 * w * lick).clamp(-1.0, 1.0),
                lip_push: (0.30 * w * lick).clamp(-1.0, 1.0),
                lip_pucker: (0.24 * w * lick).clamp(-1.0, 1.0),
                lip_smile: 0.0,
                mouth_stretch_l: (0.12 * w).clamp(-1.0, 1.0),
                mouth_stretch_r: (0.12 * w).clamp(-1.0, 1.0),
                upper_lip_part: (0.18 * w * lick).clamp(-1.0, 1.0),
                lower_lip_part: (0.28 * w * lick).clamp(-1.0, 1.0),
                mouth_shape_a: (0.20 * w * lick).clamp(-1.0, 1.0),
                mouth_shape_b: (0.18 * w * lick).clamp(-1.0, 1.0),
                lip_bite: 0.0,
                lip_seal: 0.0,
            }
        }
        MOOD_ORAL => {
            // Partner receiving oral (Jason during blowjob, or Lucia during cunnilingus / facesitting):
            // half-lidded eyes closing on pleasure waves, parted breathing synced to live vocal moans, lip bite.
            let peak = (0.45 * beat + 0.55 * moan_env).clamp(0.0, 1.0);
            let bite = lip_bite_wave(anim_t, 11.5, 4.0) * (1.0 - moan_env).clamp(0.0, 1.0);
            let mut eye = -(0.38 + 0.26 * slow + 0.34 * peak);
            eye = eye.min(-blink);
            FacePose {
                jaw_y: -(0.10 + 0.12 * peak) * (1.0 - 0.85 * bite),
                eye_lid: eye.clamp(-1.0, 0.0),
                eye_squint: 0.20 + 0.22 * peak,
                brow_inner: 0.16 * slow - 0.12 * peak,
                brow_furrow: 0.28 + 0.22 * peak,
                cheek_lift: 0.14 + 0.16 * peak,
                nose_tension: 0.08 + 0.12 * peak,
                lip_funnel: 0.08 + 0.12 * moan_env,
                lip_push: 0.0,
                lip_pucker: 0.06 + 0.12 * bite,
                lip_smile: 0.08 * (1.0 - peak),
                mouth_stretch_l: 0.12 + 0.10 * peak,
                mouth_stretch_r: 0.12 + 0.10 * peak,
                upper_lip_part: (0.12 + 0.16 * peak) * (1.0 - bite),
                lower_lip_part: (0.10 + 0.14 * peak) * (1.0 - bite),
                mouth_shape_a: 0.08 + 0.08 * peak,
                mouth_shape_b: 0.08 + 0.08 * peak,
                lip_bite: 0.36 * bite,
                lip_seal: 0.55 * bite,
            }
        }
        MOOD_SLOW => {
            // Stages 3, 7, 8, 10, 11: sensual half-lidded gaze, parted breathing, soft moan peaks, periodic lip bite.
            let peak = (0.42 * beat + 0.58 * moan_env).clamp(0.0, 1.0);
            let bite_raw = lip_bite_wave(anim_t, if is_female { 10.5 } else { 13.0 }, if is_female { 2.5 } else { 6.0 });
            let bite = bite_raw * (1.0 - moan_env * 1.2).clamp(0.0, 1.0) * if is_kiss_vocal { 0.0 } else { 1.0 };
            let kiss_k = if is_kiss_vocal { vocal_env } else { 0.0 };
            let laugh_k = if is_laugh_vocal { vocal_env } else { 0.0 };

            let base_eye = if is_female { 0.38 } else { 0.30 };
            let mut eye = -(base_eye + 0.22 * slow + 0.32 * peak + 0.28 * kiss_k);
            eye = eye.min(-blink);

            let open_mask = (1.0 - 0.85 * bite) * (1.0 - 0.85 * kiss_k);
            let jaw_open = if is_female { 0.12 + 0.15 * peak } else { 0.08 + 0.11 * peak };

            FacePose {
                jaw_y: -(jaw_open * open_mask),
                eye_lid: eye.clamp(-1.0, 0.0),
                eye_squint: (if is_female { 0.18 } else { 0.16 }) + 0.18 * peak + 0.14 * laugh_k,
                brow_inner: if is_female {
                    0.26 + 0.18 * peak + 0.08 * slow
                } else {
                    0.06 * slow - 0.10 * peak
                },
                brow_furrow: (if is_female { 0.18 } else { 0.24 }) + 0.18 * peak,
                cheek_lift: 0.14 + 0.14 * peak + 0.18 * laugh_k,
                nose_tension: 0.05 + 0.10 * peak,
                lip_funnel: (0.08 + 0.14 * moan_env) * (1.0 - bite) + 0.45 * kiss_k,
                lip_push: 0.34 * kiss_k,
                lip_pucker: 0.05 + 0.14 * bite + 0.16 * kiss_k,
                lip_smile: (if is_female { 0.20 } else { 0.10 }) * (1.0 - 0.45 * peak) + 0.22 * laugh_k,
                mouth_stretch_l: 0.14 + 0.10 * peak + 0.14 * laugh_k,
                mouth_stretch_r: 0.14 + 0.10 * peak + 0.14 * laugh_k,
                upper_lip_part: (0.14 + 0.18 * peak) * open_mask,
                lower_lip_part: (0.12 + 0.16 * peak) * open_mask,
                mouth_shape_a: (0.08 + 0.10 * peak) * open_mask,
                mouth_shape_b: (0.08 + 0.08 * peak) * open_mask,
                lip_bite: (if is_female { 0.42 } else { 0.34 }) * bite,
                lip_seal: (0.62 * bite + 0.68 * kiss_k).clamp(0.0, 0.78),
            }
        }
        _ => {
            // MOOD_FAST (Stages 4, 5, 6, 9): heightened intensity, deeper half-lidded/closed eyes,
            // fuller parted breathing & moan peaks, expressive brows & cheek tension scaled by speed.
            let intensity = 0.75 + 0.25 * spd_norm;
            let peak = (0.48 * beat + 0.52 * moan_env).clamp(0.0, 1.0);
            let bite = lip_bite_wave(anim_t, if is_female { 12.0 } else { 11.0 }, if is_female { 5.5 } else { 1.5 })
                * (1.0 - moan_env * 1.4).clamp(0.0, 1.0)
                * (1.0 - 0.5 * beat);

            let base_eye = if is_female { 0.50 } else { 0.40 };
            let mut eye = -(base_eye + 0.20 * slow + 0.34 * peak * intensity);
            eye = eye.min(-blink);

            let open_mask = 1.0 - 0.80 * bite;
            let jaw_open = (if is_female { 0.17 + 0.18 * peak } else { 0.12 + 0.14 * peak }) * intensity;

            FacePose {
                jaw_y: -(jaw_open * open_mask).clamp(0.0, 0.42),
                eye_lid: eye.clamp(-1.0, 0.0),
                eye_squint: (0.24 + 0.24 * peak) * intensity,
                brow_inner: if is_female {
                    (0.32 + 0.22 * peak) * intensity
                } else {
                    -(0.10 + 0.16 * peak) * intensity
                },
                brow_furrow: (if is_female { 0.28 } else { 0.36 } + 0.22 * peak) * intensity,
                cheek_lift: (0.18 + 0.18 * peak) * intensity,
                nose_tension: (0.10 + 0.14 * peak) * intensity,
                lip_funnel: (0.10 + 0.18 * peak) * open_mask,
                lip_push: 0.0,
                lip_pucker: 0.06 + 0.14 * bite,
                lip_smile: if is_female { 0.10 * (1.0 - peak) } else { 0.0 },
                mouth_stretch_l: (0.16 + 0.14 * peak) * intensity,
                mouth_stretch_r: (0.16 + 0.14 * peak) * intensity,
                upper_lip_part: (0.18 + 0.22 * peak) * open_mask * intensity,
                lower_lip_part: (0.16 + 0.18 * peak) * open_mask * intensity,
                mouth_shape_a: (0.10 + 0.12 * peak) * open_mask,
                mouth_shape_b: (0.10 + 0.10 * peak) * open_mask,
                lip_bite: (if is_female { 0.36 } else { 0.32 }) * bite,
                lip_seal: 0.58 * bite,
            }
        }
    }
}

/// Evaluates the current cross-faded `FacePose` for `actor_idx` (`0` = Jason, `1` = Mandy).
fn evaluate_actor_pose(actor_idx: usize, now_ms: u64) -> FacePose {
    let cur_m = CUR_MOOD.load(Ordering::Relaxed);
    let prev_m = PREV_MOOD.load(Ordering::Relaxed);
    let cur_o = f32::from_bits(CUR_ORAL_BITS.load(Ordering::Relaxed));
    let prev_o = f32::from_bits(PREV_ORAL_BITS.load(Ordering::Relaxed));
    let cur_r = OralRole::from_u8(CUR_ORAL_ROLE.load(Ordering::Relaxed));
    let prev_r = OralRole::from_u8(PREV_ORAL_ROLE.load(Ordering::Relaxed));
    let speed = f32::from_bits(SPEED_BITS.load(Ordering::Relaxed)).clamp(0.4, 2.5);
    let anim_t = f32::from_bits(ANIM_TIME_BITS.load(Ordering::Relaxed));
    let t_enter = TRANSITION_MS.load(Ordering::Acquire);
    let (vocal_env, vocal_ctx) = crate::audio::vocal_pulse(actor_idx, now_ms);

    let target = eval_mood_pose(actor_idx, cur_m, cur_o, cur_r, anim_t, speed, vocal_env, vocal_ctx);
    if prev_m == cur_m && prev_r == cur_r && (prev_o - cur_o).abs() < 0.005 {
        return target;
    }
    let elapsed_ms = now_ms.saturating_sub(t_enter) as f32;
    if elapsed_ms >= STAGE_BLEND_MS {
        return target;
    }
    let alpha = smoothstep01(elapsed_ms / STAGE_BLEND_MS);
    let prev = eval_mood_pose(actor_idx, prev_m, prev_o, prev_r, anim_t, speed, vocal_env, vocal_ctx);
    FacePose::lerp(prev, target, alpha)
}

/// Binary search matching `crFrame::FindDof` (`0x1401CFE60`), sorted by `(track_type, id_hash)`.
#[inline]
fn find_crframe_dof(entries: &[CrFrameDofEntry], track_type: u32, id_hash: u32) -> Option<CrFrameDofEntry> {
    let key = (u64::from(track_type) << 32) | u64::from(id_hash);
    let mut lo = 0usize;
    let mut hi = entries.len();
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let e = entries[mid];
        let ek = (u64::from(e.track_type) << 32) | u64::from(e.id_hash);
        if ek < key {
            lo = mid + 1;
        } else if ek > key {
            hi = mid;
        } else {
            return Some(e);
        }
    }
    None
}

/// Injects dynamic native `FaceEngine` DOFs into an actor's live `crFrame` (`[frame_proxy + 0x20]`)
/// right before `crExpressions::ProcessAll` (`0x14011B580`) runs.
/// Returns the number of matched `FacialTranslation` DOFs written.
pub unsafe fn inject_actor_facial_dofs(frame_proxy: usize, actor_idx: usize, now_ms: u64) -> usize {
    if actor_idx > 1 {
        return 0;
    }
    let (pose, lid, lip) = scene_face(actor_idx, now_ms);
    let hits = unsafe {
        write_face(frame_proxy, &pose, |id| match id {
            LEFT_LID => Some(lid),
            LEFT_SMILE => Some(lip),
            _ => None,
        })
    };
    let Some((ctrl_hits, scalar_hits, num_entries)) = hits else { return 0 };
    let hit_n = EXPR_ACTOR_HITS[actor_idx].fetch_add(1, Ordering::Relaxed) + 1;
    let should_log = EXPR_ACTOR_LOG_BUDGET[actor_idx]
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1))
        .is_ok();
    if should_log {
        let mood = CUR_MOOD.load(Ordering::Relaxed);
        tracing::info!(
            "intimacy[face] actor{actor_idx} hit={hit_n} mood={mood} entries={num_entries} ctrl={ctrl_hits}/2 dofs={scalar_hits}/{} jaw={:.2} lid={:.2} funnel={:.2}",
            1 + pose.to_scalars().len() + pose.to_extra_scalars().len(),
            pose.jaw_y,
            pose.eye_lid,
            pose.lip_funnel
        );
    }
    scalar_hits
}

/// Writes a face into a person's `crFrame`: how many of the controls it has, on and in all. `other` gives
/// a control another value than the pose has.
unsafe fn write_face(
    frame_proxy: usize,
    pose: &FacePose,
    other: impl Fn(u32) -> Option<f32>,
) -> Option<(usize, usize, u32)> {
    let Some(cr_frame) = (unsafe { rd::<usize>(frame_proxy + 0x20) }).filter(|&p| is_valid_ptr(p)) else {
        return None;
    };
    // Verified `crFrame` layout (proven live on Stage 2 Oral in `skeleton.rs`):
    // `[cr_frame + 0x00]` = `dof_values`, `[cr_frame + 0x08]` = `desc` (`crFrameData*`).
    let (Some(dof_values), Some(desc)) = (unsafe { rd::<usize>(cr_frame) }, unsafe { rd::<usize>(cr_frame + 0x08) })
    else {
        return None;
    };
    if !is_valid_ptr(desc) || !is_valid_ptr(dof_values) {
        return None;
    }
    let (Some(entries_ptr), Some(num_entries)) =
        (unsafe { rd::<usize>(desc) }, unsafe { rd::<u32>(desc + 0x30) })
    else {
        return None;
    };
    if !is_valid_ptr(entries_ptr) || num_entries == 0 || num_entries > 16_384 {
        return None;
    }

    let entries = unsafe { std::slice::from_raw_parts(entries_ptr as *const CrFrameDofEntry, num_entries as usize) };

    let mut ctrl_hits = 0usize;
    let mut scalar_hits = 0usize;

    // 1) Enable FaceEngine facial layer weights (`genericcontrol` = 1.0).
    for &id in FACE_ENABLE_CONTROLS {
        if let Some(e) = find_crframe_dof(entries, TRACK_GENERIC_CONTROL, id) {
            if e.format == 4 || e.format == 3 {
                let ptr = (dof_values + usize::from(e.dword_offset) * 4) as *mut f32;
                unsafe { ptr.write_unaligned(1.0) };
                ctrl_hits += 1;
            }
        }
    }

    // 2) Jaw Vec2 (`0xFFA7_2C3E`, `format == 3`: `[x, y]`, negative Y drops jaw open).
    if let Some(e) = find_crframe_dof(entries, TRACK_FACIAL_TRANSLATION, DOF_JAW_VEC2) {
        let ptr = (dof_values + usize::from(e.dword_offset) * 4) as *mut f32;
        let y_val = pose.jaw_y.clamp(-1.0, 1.0);
        if e.format == 3 {
            unsafe {
                ptr.write_unaligned(0.0);
                ptr.add(1).write_unaligned(y_val);
            }
            scalar_hits += 1;
        } else if e.format == 4 {
            unsafe { ptr.write_unaligned(y_val) };
            scalar_hits += 1;
        }
    }

    // 3) All unified verified `FacialTranslation` scalar controls (`format == 4`).
    let primary = pose.to_scalars();
    let extra = pose.to_extra_scalars();
    for &(id, val) in primary.iter().chain(extra.iter()) {
        let val = other(id).unwrap_or(val);
        if let Some(e) = find_crframe_dof(entries, TRACK_FACIAL_TRANSLATION, id) {
            if e.format == 4 || e.format == 3 {
                let ptr = (dof_values + usize::from(e.dword_offset) * 4) as *mut f32;
                unsafe { ptr.write_unaligned(val.clamp(-1.0, 1.0)) };
                scalar_hits += 1;
            }
        }
    }
    Some((ctrl_hits, scalar_hits, num_entries))
}

/// The faces to choose from in a scene. The first one is a smile with a laugh now and then, the next six are
/// the ones for photos, the last one is what the mod made up before.
const SCENE_FACES: [&str; 8] = ["Smile & Laugh", "Smile", "Big Smile", "Laugh", "Smirk", "Wink", "Kiss", "Old Faces"];
const OLD_FACES: usize = SCENE_FACES.len() - 1;
static SCENE_FACE: AtomicUsize = AtomicUsize::new(0);
/// A face gets to a new one over about three times this, whatever happens: no snapping.
const EASE_MS: f32 = 110.0;
/// What each of the two looked like last, without blinking: the face, left eyelid and left corner of the mouth
/// compared to the right ones, and when that was.
type Shown = (FacePose, f32, f32, u64);
static SHOWN: [Mutex<Option<Shown>>; 2] = [Mutex::new(None), Mutex::new(None)];

pub fn scene_faces() -> Vec<String> {
    SCENE_FACES.iter().map(|&s| s.to_owned()).collect()
}

pub fn scene_face_choice() -> usize {
    SCENE_FACE.load(Ordering::Relaxed)
}

pub fn set_scene_face(i: usize) {
    SCENE_FACE.store(i.min(OLD_FACES), Ordering::Relaxed);
}

/// The next one, and its name.
pub fn next_scene_face() -> &'static str {
    set_scene_face((scene_face_choice() + 1) % SCENE_FACES.len());
    SCENE_FACES[scene_face_choice()]
}

/// 0 to 1: a laugh of about three seconds, every thirteen. The second one joins in a little later.
fn laughing(actor_idx: usize, now: u64) -> f32 {
    let t = (now % 13_000) as f32 / 1000.0 - 5.0 - actor_idx as f32 * 0.6;
    smoothstep01(t / 0.6) * smoothstep01((3.4 - t) / 0.7)
}

/// The chosen face for one of the two, before it is eased and without blinking.
fn happy_face(choice: usize, actor_idx: usize, now: u64, kissing: bool, vocal: f32, laughs: bool) -> (FacePose, f32, f32) {
    let (mut p, lid, lip) = if choice == 0 {
        let laugh = laughing(actor_idx, now).max(if laughs { vocal } else { 0.0 });
        (FacePose::lerp(photo_pose(0, now, false).0, photo_pose(2, now, false).0, laugh), 0.0, 0.0)
    } else {
        photo_pose(choice - 1, now, false)
    };
    if kissing {
        (p.jaw_y, p.upper_lip_part, p.lower_lip_part) = (0.0, 0.0, 0.0);
    } else {
        // The mouth opens a little for what is heard.
        p.jaw_y = p.jaw_y.min(-0.16 * vocal);
        p.upper_lip_part = p.upper_lip_part.max(0.2 * vocal);
        p.lower_lip_part = p.lower_lip_part.max(0.16 * vocal);
    }
    (p, lid, lip)
}

fn eased(last: Option<Shown>, to: (FacePose, f32, f32), now: u64) -> Shown {
    // The first time it comes up from a normal face.
    let (p, lid, lip, at) = last.filter(|l| now.saturating_sub(l.3) < 500).unwrap_or((FacePose::default(), 0.0, 0.0, now));
    let t = 1.0 - (-(now.saturating_sub(at) as f32) / EASE_MS).exp();
    (FacePose::lerp(p, to.0, t), lid + (to.1 - lid) * t, lip + (to.2 - lip) * t, now.max(at))
}

/// One person's face in a scene, with the values of the left eyelid and the left corner of the mouth.
fn scene_face(actor_idx: usize, now: u64) -> (FacePose, f32, f32) {
    let choice = scene_face_choice();
    let old = evaluate_actor_pose(actor_idx, now);
    let mood = CUR_MOOD.load(Ordering::Relaxed);
    let role = OralRole::from_u8(CUR_ORAL_ROLE.load(Ordering::Relaxed));
    let busy = mood == MOOD_ORAL
        && f32::from_bits(CUR_ORAL_BITS.load(Ordering::Relaxed)) > 0.005
        && if actor_idx == 1 { role.female_gives_oral() } else { role.male_gives_oral() };
    let to = if choice == OLD_FACES {
        (old, 0.0, 0.0)
    } else if busy {
        // The mouth has to stay as it is, the eyes and cheeks are happy all the same.
        let p = photo_pose(0, now, false).0;
        let eyes = FacePose { eye_lid: 0.0, eye_squint: p.eye_squint, brow_inner: p.brow_inner, brow_furrow: 0.0, ..old };
        (FacePose { cheek_lift: p.cheek_lift, nose_tension: 0.0, ..eyes }, 0.0, 0.0)
    } else {
        let (vocal, ctx) = crate::audio::vocal_pulse(actor_idx, now);
        happy_face(choice, actor_idx, now, mood == MOOD_KISS, if ctx == CTX_KISS { 0.0 } else { vocal }, ctx == CTX_LAUGH_INTIMATE)
    };
    let (mut pose, lid, lip) = {
        let mut last = SHOWN[actor_idx].lock().unwrap_or_else(|e| e.into_inner());
        let shown = eased(*last, to, now);
        *last = Some(shown);
        (shown.0, shown.1, shown.2)
    };
    if choice != OLD_FACES {
        // By the clock, not by the animation: that one starts over with every position.
        let blink = natural_blink(now as f32 / 1000.0 % 3600.0, if actor_idx == 1 { 3.7 } else { 4.3 }, actor_idx as f32);
        pose.eye_lid = pose.eye_lid.min(-blink);
    }
    (pose, (pose.eye_lid + lid).max(-1.0), pose.lip_smile + lip)
}

/// The faces to choose from for a new photo. The last one is whatever the game has her do.
const PHOTO_FACES: [&str; 7] = ["SMILE", "BIG SMILE", "LAUGH", "SMIRK", "WINK", "KISS", "NORMAL"];
const NORMAL: usize = PHOTO_FACES.len() - 1;
const PHOTO_FADE_MS: u64 = 350;
/// Her skeleton while a photo of her is taken, 0 at all other times.
static PHOTO_SKEL: AtomicUsize = AtomicUsize::new(0);
/// The chosen face, kept while the game runs, and the one before it.
static PHOTO_FACE: AtomicUsize = AtomicUsize::new(0);
static PHOTO_LAST: AtomicUsize = AtomicUsize::new(NORMAL);
static PHOTO_SINCE: AtomicU64 = AtomicU64::new(0);
/// When she was let go, 0 before: her face goes back to normal first.
static PHOTO_OVER: AtomicU64 = AtomicU64::new(0);
/// The picture is being taken: eyes open, and no shaking.
static PHOTO_STILL: AtomicBool = AtomicBool::new(false);

const LEFT_LID: u32 = 0x3CAA_0E93;
const LEFT_SMILE: u32 = 0x922D_157A;

pub fn photo_face() -> &'static str {
    PHOTO_FACES[PHOTO_FACE.load(Ordering::Acquire)]
}

pub fn next_photo_face(now: u64) {
    let last = PHOTO_FACE.load(Ordering::Acquire);
    PHOTO_LAST.store(last, Ordering::Release);
    PHOTO_SINCE.store(now, Ordering::Release);
    PHOTO_FACE.store((last + 1) % PHOTO_FACES.len(), Ordering::Release);
}

/// A photo of the person with this skeleton is being set up, or taken (`still`).
pub fn photo_person(skeleton: usize, still: bool, now: u64) {
    PHOTO_STILL.store(still, Ordering::Release);
    if PHOTO_SKEL.swap(skeleton, Ordering::AcqRel) != skeleton || PHOTO_OVER.swap(0, Ordering::AcqRel) != 0 {
        PHOTO_LAST.store(NORMAL, Ordering::Release);
        PHOTO_SINCE.store(now, Ordering::Release);
        PHOTO_OVER.store(0, Ordering::Release);
    }
}

pub fn photo_over(now: u64) {
    PHOTO_STILL.store(false, Ordering::Release);
    PHOTO_OVER.store(now.max(1), Ordering::Release);
}

fn photo_blink(now: u64) -> f32 {
    natural_blink(now as f32 / 1000.0 % 3600.0, 4.3, 1.1)
}

/// She is blinking right now, no moment for a photo.
pub fn photo_blinks(now: u64) -> bool {
    PHOTO_FACE.load(Ordering::Acquire) != NORMAL && photo_blink(now) > 0.0
}

/// The face itself, and how far the left eyelid and corner of the mouth are from the right ones.
fn photo_pose(face: usize, now: u64, still: bool) -> (FacePose, f32, f32) {
    let smile = |much: f32, cheek: f32, squint: f32| FacePose {
        lip_smile: much,
        cheek_lift: cheek,
        eye_squint: squint,
        brow_inner: 0.06,
        mouth_stretch_l: much * 0.3,
        mouth_stretch_r: much * 0.3,
        ..FacePose::default()
    };
    match PHOTO_FACES[face] {
        "SMILE" => (smile(0.55, 0.35, 0.18), 0.0, 0.0),
        "BIG SMILE" => {
            (FacePose { upper_lip_part: 0.35, lower_lip_part: 0.12, jaw_y: -0.06, ..smile(0.8, 0.5, 0.25) }, 0.0, 0.0)
        }
        "LAUGH" => {
            let shake = if still { 0.0 } else { (now as f32 / 1000.0 % 3600.0 * std::f32::consts::TAU * 4.5).sin() };
            let laugh = FacePose {
                upper_lip_part: 0.42,
                lower_lip_part: 0.25,
                jaw_y: -0.3 - 0.1 * shake,
                nose_tension: 0.15,
                ..smile(0.9, 0.6, 0.42)
            };
            (FacePose { brow_inner: 0.15, ..laugh }, 0.0, 0.0)
        }
        "SMIRK" => (FacePose { mouth_stretch_r: 0.0, brow_inner: 0.1, ..smile(0.08, 0.15, 0.12) }, 0.0, 0.55),
        "WINK" => (FacePose { cheek_lift: 0.42, ..smile(0.6, 0.4, 0.2) }, -1.0, 0.0),
        "KISS" => (
            FacePose { lip_funnel: 0.55, lip_push: 0.55, lip_pucker: 0.3, eye_squint: 0.1, ..FacePose::default() },
            0.0,
            0.0,
        ),
        _ => (FacePose::default(), 0.0, 0.0),
    }
}

/// Every person's face comes by here on every frame: the one in the photo gets the chosen face.
pub unsafe fn inject_photo_face(frame_proxy: usize, now: u64) {
    let skel = PHOTO_SKEL.load(Ordering::Acquire);
    if skel == 0 || unsafe { rd::<usize>(frame_proxy + 0x08) } != Some(skel) {
        return;
    }
    let since = |t: u64| smoothstep01(now.saturating_sub(t) as f32 / PHOTO_FADE_MS as f32);
    let over = PHOTO_OVER.load(Ordering::Acquire);
    let left = if over == 0 { 1.0 } else { 1.0 - since(over) };
    let (face, last) = (PHOTO_FACE.load(Ordering::Acquire), PHOTO_LAST.load(Ordering::Acquire));
    let t = since(PHOTO_SINCE.load(Ordering::Acquire));
    // Once it is all gone the game has her face back.
    let gone = now.saturating_sub(over) > 2 * PHOTO_FADE_MS;
    if over != 0 && gone {
        let _ = PHOTO_SKEL.compare_exchange(skel, 0, Ordering::AcqRel, Ordering::Relaxed);
        return;
    }
    if face == NORMAL && (last == NORMAL || now.saturating_sub(PHOTO_SINCE.load(Ordering::Acquire)) > 2 * PHOTO_FADE_MS) {
        return;
    }
    let still = PHOTO_STILL.load(Ordering::Acquire);
    let ((a, lid_a, lip_a), (b, lid_b, lip_b)) = (photo_pose(last, now, still), photo_pose(face, now, still));
    let mix = |a: f32, b: f32| (a + (b - a) * t) * left;
    let mut pose = FacePose::lerp(FacePose::default(), FacePose::lerp(a, b, t), left);
    pose.eye_lid = if still { 0.0 } else { -photo_blink(now) * left };
    let (lid, lip) = ((pose.eye_lid + mix(lid_a, lid_b)).max(-1.0), pose.lip_smile + mix(lip_a, lip_b));
    let hits = unsafe {
        write_face(frame_proxy, &pose, |id| match id {
            LEFT_LID => Some(lid),
            LEFT_SMILE => Some(lip),
            _ => None,
        })
    };
    static LOGGED: AtomicUsize = AtomicUsize::new(usize::MAX);
    if LOGGED.swap(face, Ordering::Relaxed) != face {
        tracing::info!("intimacy/strangers: photo face {}, controls {hits:?}", PHOTO_FACES[face]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oral_mandy_preserves_exact_jaw_and_lip_seal_values() {
        let p = eval_mood_pose(1, MOOD_ORAL, 1.0, OralRole::FemaleToMale, 0.5, 1.0, 0.0, 0);
        assert!((p.jaw_y - (-0.58)).abs() < 1e-4);
        assert!((p.lip_funnel - 0.74).abs() < 1e-4);
        assert!((p.lip_pucker - 0.30).abs() < 1e-4);
        assert!((p.lower_lip_part - 0.24).abs() < 1e-4);
        assert!(p.eye_lid <= -0.34, "Mandy eyes should animate half-lidded during oral");
    }

    #[test]
    fn male_to_female_oral_drives_actor0_mouth_and_actor1_pleasure() {
        let male = eval_mood_pose(0, MOOD_ORAL, 1.0, OralRole::MaleToFemale, 0.5, 1.0, 0.0, 0);
        let lucia = eval_mood_pose(1, MOOD_ORAL, 1.0, OralRole::MaleToFemale, 0.5, 1.0, 0.9, crate::audio::CTX_MOAN_INTIMATE);
        assert!(male.jaw_y < -0.25, "male giving cunnilingus should animate jaw");
        assert!(male.lip_funnel > 0.35, "male giving cunnilingus should animate lip funnel");
        assert!(lucia.eye_lid <= -0.5, "Lucia receiving cunnilingus should close eyes on pleasure pulse");
    }

    #[test]
    fn kiss_and_sex_poses_stay_within_safe_normalized_bounds() {
        for actor in 0..=1 {
            for mood in [MOOD_KISS, MOOD_ORAL, MOOD_SLOW, MOOD_FAST] {
                for role in [OralRole::None, OralRole::FemaleToMale, OralRole::MaleToFemale, OralRole::Mutual69] {
                    for step in 0..10 {
                        let t = step as f32 * 0.65;
                        let p = eval_mood_pose(actor, mood, if mood == MOOD_ORAL { 1.0 } else { 0.0 }, role, t, 1.5, 0.7, 0);
                        assert!(p.jaw_y >= -1.0 && p.jaw_y <= 1.0);
                        for &(_, v) in p.to_scalars().iter().chain(p.to_extra_scalars().iter()) {
                            assert!(v.is_finite() && v >= -1.0 && v <= 1.0, "out of bounds DOF {v}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn vocal_pulse_deepens_mouth_and_eyelids_during_sex() {
        let quiet = eval_mood_pose(1, MOOD_SLOW, 0.0, OralRole::None, 1.2, 1.0, 0.0, 0);
        let moaning = eval_mood_pose(1, MOOD_SLOW, 0.0, OralRole::None, 1.2, 1.0, 1.0, crate::audio::CTX_MOAN_INTIMATE);
        assert!(moaning.jaw_y < quiet.jaw_y, "moan pulse should part jaw wider");
        assert!(moaning.eye_lid < quiet.eye_lid, "moan pulse should close eyelids further");
    }

    #[test]
    fn crframe_dof_entry_layout_and_binary_search_match_engine() {
        assert_eq!(std::mem::size_of::<CrFrameDofEntry>(), 12);
        let mut table = vec![
            CrFrameDofEntry { id_hash: 0xFA01_9324, track_type: TRACK_GENERIC_CONTROL, format: 4, pad: 0, dword_offset: 1 },
            CrFrameDofEntry { id_hash: 0x37FA_9CFD, track_type: TRACK_GENERIC_CONTROL, format: 4, pad: 0, dword_offset: 2 },
            CrFrameDofEntry { id_hash: DOF_JAW_VEC2, track_type: TRACK_FACIAL_TRANSLATION, format: 3, pad: 0, dword_offset: 20 },
            CrFrameDofEntry { id_hash: 0xEC20_33EF, track_type: TRACK_FACIAL_TRANSLATION, format: 4, pad: 0, dword_offset: 30 },
        ];
        table.sort_by_key(|e| (u64::from(e.track_type) << 32) | u64::from(e.id_hash));

        let jaw = find_crframe_dof(&table, TRACK_FACIAL_TRANSLATION, DOF_JAW_VEC2).expect("jaw");
        assert_eq!(jaw.format, 3);
        assert_eq!(jaw.dword_offset, 20);
        let funnel = find_crframe_dof(&table, TRACK_FACIAL_TRANSLATION, 0xEC20_33EF).expect("funnel");
        assert_eq!(funnel.dword_offset, 30);
        let ctrl = find_crframe_dof(&table, TRACK_GENERIC_CONTROL, 0xFA01_9324).expect("ctrl");
        assert_eq!(ctrl.dword_offset, 1);
        assert!(find_crframe_dof(&table, TRACK_FACIAL_TRANSLATION, 0x1234_5678).is_none());
    }

    #[test]
    fn no_duplicate_dof_ids_in_unified_table() {
        let p = FacePose::default();
        let mut ids: Vec<u32> = p
            .to_scalars()
            .iter()
            .chain(p.to_extra_scalars().iter())
            .map(|&(id, _)| id)
            .collect();
        ids.push(DOF_JAW_VEC2);
        let orig_len = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), orig_len, "duplicate DOF IDs in facial table");
    }

    #[test]
    fn photo_faces_differ_and_stay_in_range() {
        let all = |face: usize, now: u64, still: bool| -> Vec<f32> {
            let (p, lid, lip) = photo_pose(face, now, still);
            let list = p.to_scalars();
            list.iter().chain(&p.to_extra_scalars()).map(|v| v.1).chain([p.jaw_y, lid, p.lip_smile + lip]).collect()
        };
        for face in 0..PHOTO_FACES.len() {
            for now in (0..2000).step_by(37) {
                assert!(all(face, now, false).iter().all(|v| (-1.0..=1.0).contains(v)), "{}", PHOTO_FACES[face]);
                // Nothing moves while the picture is taken.
                assert_eq!(all(face, now, true), all(face, 0, true));
            }
            assert!((0..face).all(|other| all(other, 0, true) != all(face, 0, true)));
        }
        assert!(all(NORMAL, 5, false).iter().all(|&v| v == 0.0));
        // She smiles at first, and the button goes through all of them once.
        assert_eq!(photo_face(), "SMILE");
        let seen: Vec<&str> = PHOTO_FACES.iter().map(|_| (photo_face(), next_photo_face(1)).0).collect();
        assert_eq!(seen, PHOTO_FACES);
        assert_eq!(photo_face(), "SMILE");
        // Mostly the eyes are open.
        assert!((0..60_000).step_by(10).filter(|&t| photo_blink(t) > 0.0).count() < 6000 / 20);
    }

    #[test]
    fn scene_faces_smile_and_never_snap() {
        for choice in 0..OLD_FACES {
            let mut last: Option<Shown> = None;
            for now in (100_000u64..130_000).step_by(16) {
                // Positions and sounds change all the time, from one frame to the next.
                let (kissing, vocal) = (now / 700 % 2 == 0, (now / 300 % 2) as f32);
                let to = happy_face(choice, (now / 5000 % 2) as usize, now, kissing, vocal, now / 900 % 3 == 0);
                let is = eased(last, to, now);
                let all = |s: &Shown| -> Vec<f32> {
                    let (a, b) = (s.0.to_scalars(), s.0.to_extra_scalars());
                    a.iter().chain(&b).map(|v| v.1).chain([s.0.jaw_y, s.1, s.2, s.0.lip_smile + s.2]).collect()
                };
                assert!(all(&is).iter().all(|v| (-1.0..=1.0).contains(v)), "{}", SCENE_FACES[choice]);
                if let Some(l) = &last {
                    let jump = all(l).iter().zip(all(&is)).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
                    assert!(jump < 0.16, "{}: {jump}", SCENE_FACES[choice]);
                }
                if now > 101_000 && !matches!(SCENE_FACES[choice], "Kiss") {
                    assert!(is.0.lip_smile + is.2.max(0.0) > 0.4, "{}: no smile", SCENE_FACES[choice]);
                }
                last = Some(is);
            }
        }
        // Now and then a laugh, and most of the time not.
        let share = (0..13_000).filter(|&t| laughing(0, t) > 0.5).count() as f32 / 13_000.0;
        assert!((0.15..0.35).contains(&share), "{share}");
        assert_eq!(scene_faces().len(), PHOTO_FACES.len() + 1);
    }
}

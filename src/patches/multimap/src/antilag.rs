//! Quiet non-SCC Rolling Antilag (RAL) controller for Continental Simos 18 / 18.10.
//!
//! Mimics MHD's BMW S58 rolling-antilag architecture without Selective Cylinder Cut (SCC):
//! - **Slow loop (10 ms PI):** Caps `tqi_sp_slow` in `TQSP_Torque_coord` (clamped `<= stock`) and
//!   clears Simos 18's forced-WOT override gate (`lv_prs_thr_sp_1_ena = 0` in `thr_post`) so the
//!   native compressible throttle model (`ar_thr_calc -> THRO_tps_sp_mdl`) smoothly modulates the
//!   throttle blade across rising pre-throttle boost — working identically on torque-based tunes
//!   and mooned-torque / max-boost tunes.
//! - **Fast loop (crank-sync + 10 ms):** Retards `iga_av[0..3]` in `IGSP_final_iga` to an
//!   EGT-compensated ATDC base curve (`teg_tur_up`) plus a fast proportional RPM-error trim that
//!   damps airpath lag on the very next combustion event.
//! - **Boost pre-spool:** Overrides `ip_put_sp` in `scoom_mm_put_sp_lookup` with an RPM-indexed
//!   RAL boost target (capped `<= effective_map_put_sp` and still guarded by stock `put_sp_tol`),
//!   closing the wastegate tightly on both stock WG control and stacked `swg`.
//! - **Optional lambda enrichment:** Applies a rich-side lambda ceiling (`min(normal, ceiling)`)
//!   inside `scoom_mm_lambda_lookup` for exhaust-valve/turbine cooling and stable ATDC combustion.
//! - **Safety & driver feedback:** Misfire detection inhibit (`lv_inh_app_det_mis = 1`) during RAL
//!   and post-release tail, blinking MIL (`lv_mil`) while active, and comprehensive speed, RPM,
//!   pedal, brake, MT clutch, gear, oil/coolant temp, EGT, overspeed, and duration/cooldown guards.

use crate::cal::{MultiMapCal, MultiMapState, NUM_MAPS, ensure_state_initialized};
use core::ptr::{read_volatile, write_volatile};
use simos18::cal::{
    clamp_i16, lookup_1d_u16_to_u8_volatile, lookup_1d_u16_volatile, sat_i16, sat_u8,
};
use simos18::signals::{EngineSignals, RollingAntilagAsw, RollingAntilagSignals};

/// Number of breakpoints in the RAL boost-target-vs-RPM 1D curve.
pub const RAL_BOOST_AXIS_LEN: usize = 6;
/// Number of breakpoints in the RAL base-ignition-vs-EGT 1D curve.
pub const RAL_IGN_EGT_AXIS_LEN: usize = 4;

/// Trigger selection (`RalCal::trigger_mode`).
pub const RAL_TRIGGER_CRUISE_SET: u8 = 0;
pub const RAL_TRIGGER_CRUISE_RESUME: u8 = 1;

/// State machine phases (`RalState::phase`).
pub const RAL_PHASE_IDLE: u8 = 0;
pub const RAL_PHASE_ACTIVE: u8 = 1;
pub const RAL_PHASE_RAMP_OUT: u8 = 2;
pub const RAL_PHASE_COOLDOWN: u8 = 3;

/// Diagnostic exit/abort reason codes (`RalState::abort_reason`).
pub const RAL_EXIT_NONE_OR_BUTTON: u8 = 0;
pub const RAL_EXIT_PEDAL_LIFT: u8 = 1;
pub const RAL_EXIT_BRAKE: u8 = 2;
pub const RAL_EXIT_CLUTCH: u8 = 3;
pub const RAL_EXIT_SPEED: u8 = 4;
pub const RAL_EXIT_OVERSPEED: u8 = 5;
pub const RAL_EXIT_EGT: u8 = 6;
pub const RAL_EXIT_TIMEOUT: u8 = 7;
pub const RAL_EXIT_GEAR_OR_MENU: u8 = 8;

/// Half-period of MIL blink in 10 ms ticks (`20` = 200 ms on / 200 ms off = 2.5 Hz).
pub const RAL_MIL_BLINK_HALF_PERIOD_TICKS: u8 = 20;

/// Default 6-point RPM axis for RAL boost target (`2500..=5000 RPM`).
pub const DEFAULT_RAL_BOOST_RPM_AXIS: [u16; RAL_BOOST_AXIS_LEN] =
    [2500, 3000, 3500, 4000, 4500, 5000];
/// Default conservative RAL boost targets (`1800, 2000, 2150, 2150, 2150, 2100 hPa` * `12.060177`).
pub const DEFAULT_RAL_BOOST_TARGET_VS_RPM: [u16; RAL_BOOST_AXIS_LEN] =
    [21_708, 24_120, 25_929, 25_929, 25_929, 25_326];

/// Default 4-point turbine-inlet EGT axis (`700, 820, 900, 950 degC`, `raw = (degC + 273.15) * 32`).
pub const DEFAULT_RAL_IGN_EGT_AXIS: [u16; RAL_IGN_EGT_AXIS_LEN] = [31_141, 34_981, 37_541, 39_141];
/// Default ATDC base ignition curve (`-18.0, -15.0, -11.25, -6.0 degBTDC`, `raw = deg / 0.375 + 95`).
pub const DEFAULT_RAL_IGN_BASE_VS_EGT: [u8; RAL_IGN_EGT_AXIS_LEN] = [47, 55, 65, 79];

/// Flash-resident (`CAL_CAVE`) Rolling Antilag calibration block (`92` bytes, 4-byte multiple, zero hidden padding).
///
/// All `u16`/`i16` fields are grouped first for strict 2-byte alignment with zero hidden padding.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RalCal {
    /// 6-point engine speed (`N`) axis for RAL boost target (`1.0 RPM/LSB`).
    pub boost_rpm_axis: [u16; RAL_BOOST_AXIS_LEN],
    /// 6-point RAL pre-throttle boost target (`put_sp`, `12.060177 LSB/hPa`), clamped `<= active map`.
    pub boost_target_vs_rpm: [u16; RAL_BOOST_AXIS_LEN],
    /// 4-point turbine-inlet EGT (`teg_tur_up`) axis (`degC = raw / 32 - 273.15`).
    pub ign_egt_axis: [u16; RAL_IGN_EGT_AXIS_LEN],
    /// Min accelerator pedal (`pv_av_h`, `% = raw / 10.24`) required to enter RAL (default `768` = 75%).
    pub min_pedal_enter: u16,
    /// Min accelerator pedal (`pv_av_h`) to remain in RAL (hysteresis, default `512` = 50%).
    pub min_pedal_hold: u16,
    /// Min engine speed (`n`, RPM) to activate RAL (default `2800`).
    pub min_rpm: u16,
    /// Max engine speed (`n`, RPM) to activate RAL (default `5000`).
    pub max_rpm: u16,
    /// Overspeed abort margin above latched `target_rpm` (default `800` RPM).
    pub overspeed_abort_rpm: u16,
    /// Hard EGT thermal abort threshold (`teg_tur_up`, default `39461` = 960 degC).
    pub max_egt_abort: u16,
    /// Max continuous active RAL duration in 10 ms ticks (default `500` = 5.0 s).
    pub max_duration_ticks: u16,
    /// Mandatory cooldown in 10 ms ticks after timeout/EGT/overspeed abort (default `300` = 3.0 s).
    pub cooldown_ticks: u16,
    /// Entry feedforward floor for slow torque cap (`tqi_sp_slow`, `32 LSB/Nm`, default `7040` = 220 Nm).
    pub init_tqi_slow: i16,
    /// Lower bound of slow PI torque cap (`32 LSB/Nm`, default `3840` = 120 Nm).
    pub min_tqi_slow: i16,
    /// Upper bound of slow PI torque cap & release unlock threshold (`32 LSB/Nm`, default `14400` = 450 Nm).
    pub max_tqi_slow: i16,
    /// Slow loop proportional gain (`0.01 Nm/RPM/LSB`, default `50` = 0.50 Nm/RPM).
    pub tqi_kp: u16,
    /// Slow loop integral gain (`0.01 Nm/(RPM*s)/LSB`, default `80` = 0.80 Nm/(RPM*s)).
    pub tqi_ki: u16,
    /// RPM error deadband around `target_rpm` for integral accumulation (default `25` RPM).
    pub rpm_deadband: u16,
    /// Max downward torque slew rate while active (`Nm/s`, default `350`, `0` = unlimited).
    pub tqi_slew_down: u16,
    /// Max upward torque slew rate while active (`Nm/s`, default `600`, `0` = unlimited).
    pub tqi_slew_up: u16,
    /// Fast upward torque release slew rate on exit (`Nm/s`, default `8000` ≈ 30 ms, `0` = instant).
    pub tqi_release_slew: u16,
    /// Rich-side lambda ceiling during RAL (`Q10`: `1024 = 1.000`, default `819` = 0.800, `0` = disabled).
    pub lambda_ceiling: u16,
    /// Per-map RAL enable flags (`[map_slot]`; `0` = disabled, non-zero = enabled).
    pub map_enables: [u8; NUM_MAPS],
    /// Trigger switch selection (`0` = Cruise `SET`, `1` = Cruise `RESUME`).
    pub trigger_mode: u8,
    /// Blink CEL (`lv_mil`) while RAL is active (`0` = disabled, `1` = enabled).
    pub mil_blink_enable: u8,
    /// Min vehicle speed (`vs`, `1 km/h/LSB`, default `20`).
    pub min_speed_kph: u8,
    /// Max vehicle speed (`vs`, `1 km/h/LSB`, default `180`).
    pub max_speed_kph: u8,
    /// Min oil temperature (`toil`, `degC = raw - 40`, default `100` = 60 degC).
    pub min_oil_temp: u8,
    /// Min coolant temperature (`tco`, `degC = raw * 0.75 - 48`, default `164` = 75 degC).
    pub min_coolant_temp: u8,
    /// 4-point base ATDC ignition angle vs `ign_egt_axis` (`0.375 deg/LSB`, offset `95`).
    pub ign_base_vs_egt: [u8; RAL_IGN_EGT_AXIS_LEN],
    /// Hard retard floor (`0.375 deg/LSB`, offset `95`, default `28` = -25.125 degBTDC).
    pub ign_min_floor: u8,
    /// Fast crank-sync proportional RPM-error ignition trim gain (`0.01 deg/RPM/LSB`, default `8`).
    pub ign_kp: u8,
    /// Max symmetric ± fast ignition trim authority (`0.375 deg/LSB`, default `21` ≈ 7.875 deg).
    pub ign_max_trim: u8,
    /// Smooth engagement blend duration in 10 ms ticks (default `15` = 150 ms).
    pub ramp_in_ticks: u8,
    /// Crisp release timing/boost ramp-out duration in 10 ms ticks (default `10` = 100 ms).
    pub ramp_out_ticks: u8,
    /// Misfire inhibit hold tail in 10 ms ticks after ramp-out completes (default `40` = 400 ms).
    pub mis_tail_ticks: u8,
    /// Explicit trailing alignment bytes (`size_of::<RalCal>() == 92`, zero hidden padding, 4-byte multiple).
    pub _reserved: [u8; 3],
}

impl RalCal {
    #[inline(always)]
    pub const fn default_cal() -> Self {
        Self {
            boost_rpm_axis: DEFAULT_RAL_BOOST_RPM_AXIS,
            boost_target_vs_rpm: DEFAULT_RAL_BOOST_TARGET_VS_RPM,
            ign_egt_axis: DEFAULT_RAL_IGN_EGT_AXIS,
            min_pedal_enter: 768, // 75.0%
            min_pedal_hold: 512,  // 50.0%
            min_rpm: 2800,
            max_rpm: 5000,
            overspeed_abort_rpm: 800,
            max_egt_abort: 39_461,      // 960.0 degC
            max_duration_ticks: 500,    // 5.0 s
            cooldown_ticks: 300,        // 3.0 s
            init_tqi_slow: 7040,        // 220.0 Nm
            min_tqi_slow: 3840,         // 120.0 Nm
            max_tqi_slow: 14_400,       // 450.0 Nm
            tqi_kp: 50,                 // 0.50 Nm/RPM
            tqi_ki: 80,                 // 0.80 Nm/(RPM*s)
            rpm_deadband: 25,           // 25 RPM
            tqi_slew_down: 350,         // 350 Nm/s
            tqi_slew_up: 600,           // 600 Nm/s
            tqi_release_slew: 8000,     // 8000 Nm/s (~30 ms)
            lambda_ceiling: 819,        // 0.800 lambda (Q10)
            map_enables: [0; NUM_MAPS], // Disabled by default; per-map enableable in TunerPro
            trigger_mode: RAL_TRIGGER_CRUISE_SET,
            mil_blink_enable: 1, // Blink MIL while active
            min_speed_kph: 20,
            max_speed_kph: 180,
            min_oil_temp: 100,     // 60 degC
            min_coolant_temp: 164, // 75 degC
            ign_base_vs_egt: DEFAULT_RAL_IGN_BASE_VS_EGT,
            ign_min_floor: 28,  // -25.125 degBTDC
            ign_kp: 8,          // 0.08 deg/RPM
            ign_max_trim: 21,   // +/- 7.875 deg
            ramp_in_ticks: 15,  // 150 ms
            ramp_out_ticks: 10, // 100 ms
            mis_tail_ticks: 40, // 400 ms
            _reserved: [0; 3],
        }
    }
}

/// Runtime Rolling Antilag state inside `PATCH_RAM` (`28` bytes, 4-byte aligned, zero padding).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RalState {
    /// Slow PI integral accumulator (`tqi_raw * 100`, where `3200 = 1.0 Nm`).
    pub tqi_i_acc: i32,
    /// Low-pass filtered engine speed `n` (updated continuously while inactive).
    pub n_filt: u16,
    /// Latched target RPM on RAL engagement.
    pub target_rpm: u16,
    /// Active hold duration counter in 10 ms ticks.
    pub active_ticks: u16,
    /// Remaining cooldown duration in 10 ms ticks.
    pub cooldown_ticks: u16,
    /// Slew-limited slow torque ceiling (`tqi_sp_slow`, `32 LSB/Nm`).
    pub tqi_slow_cap: i16,
    /// Latest stock `tqi_sp_slow` observed inside `TQSP_Torque_coord` (`32 LSB/Nm`).
    pub last_stock_tqi_slow: i16,
    /// Current state-machine phase (`RAL_PHASE_*`).
    pub phase: u8,
    /// Smooth Q8 blend weight (`0..=255`) for ignition retard, boost override, and lambda.
    pub ramp_weight: u8,
    /// Non-zero while `tqi_sp_slow` clamping and `lv_prs_thr_sp_1_ena = 0` gating are active.
    pub thr_cap_active: u8,
    /// Remaining misfire-inhibit tail ticks (`10 ms/LSB`) after `ramp_weight == 0`.
    pub mis_tail_ticks: u8,
    /// Latest 10 ms EGT-compensated base ignition angle (`0.375 deg/LSB`, offset `95`).
    pub base_ign_raw: u8,
    /// Non-zero until trigger button is observed released (prevents re-triggering after confirm/abort).
    pub button_lockout: u8,
    /// Non-zero once `n_filt` has been seeded from live `n`.
    pub n_filt_init: u8,
    /// 10 ms tick divider for MIL blink timing.
    pub mil_blink_div: u8,
    /// Non-zero while MIL blink override is active.
    pub mil_blink_active: u8,
    /// Current MIL lamp half-cycle (`0` = off, `1` = on).
    pub mil_blink_phase: u8,
    /// Diagnostic: latest applied ignition angle written to `iga_av[0]`.
    pub last_ign_applied: u8,
    /// Diagnostic: most recent exit/abort reason (`RAL_EXIT_*`).
    pub abort_reason: u8,
}

impl RalState {
    pub const fn zeroed() -> Self {
        Self {
            tqi_i_acc: 0,
            n_filt: 0,
            target_rpm: 0,
            active_ticks: 0,
            cooldown_ticks: 0,
            tqi_slow_cap: 0,
            last_stock_tqi_slow: 0,
            phase: RAL_PHASE_IDLE,
            ramp_weight: 0,
            thr_cap_active: 0,
            mis_tail_ticks: 0,
            base_ign_raw: 95,
            button_lockout: 0,
            n_filt_init: 0,
            mil_blink_div: 0,
            mil_blink_active: 0,
            mil_blink_phase: 0,
            last_ign_applied: 95,
            abort_reason: RAL_EXIT_NONE_OR_BUTTON,
        }
    }
}

/// Snapshot of live ECU inputs sampled on each 10 ms tick for the RAL state machine.
#[derive(Clone, Copy, Debug, Default)]
pub struct RalInputs {
    pub cruise_set: bool,
    pub cruise_resu: bool,
    pub menu_active: bool,
    pub rpm_n: u16,
    pub speed_kph: u8,
    pub gear: u8,
    pub pedal_pv_av_h: u16,
    pub oil_temp: u8,
    pub coolant_temp: u8,
    pub egt_tur_up: u16,
    pub brake_pressed: bool,
    pub clutch_pressed: bool,
    pub is_manual_trans: bool,
    pub tqi_bas: i16,
}

/// Zero/neutral-initialize all rolling-antilag runtime state fields in `.patch_ram`.
#[inline]
pub(crate) unsafe fn reset_ral_state(state: *mut MultiMapState) {
    unsafe {
        write_volatile(&raw mut (*state).ral.tqi_i_acc, 0);
        write_volatile(&raw mut (*state).ral.n_filt, 0);
        write_volatile(&raw mut (*state).ral.target_rpm, 0);
        write_volatile(&raw mut (*state).ral.active_ticks, 0);
        write_volatile(&raw mut (*state).ral.cooldown_ticks, 0);
        write_volatile(&raw mut (*state).ral.tqi_slow_cap, 0);
        write_volatile(&raw mut (*state).ral.last_stock_tqi_slow, 0);
        write_volatile(&raw mut (*state).ral.phase, RAL_PHASE_IDLE);
        write_volatile(&raw mut (*state).ral.ramp_weight, 0);
        write_volatile(&raw mut (*state).ral.thr_cap_active, 0);
        write_volatile(&raw mut (*state).ral.mis_tail_ticks, 0);
        write_volatile(&raw mut (*state).ral.base_ign_raw, 95);
        write_volatile(&raw mut (*state).ral.button_lockout, 0);
        write_volatile(&raw mut (*state).ral.n_filt_init, 0);
        write_volatile(&raw mut (*state).ral.mil_blink_div, 0);
        write_volatile(&raw mut (*state).ral.mil_blink_active, 0);
        write_volatile(&raw mut (*state).ral.mil_blink_phase, 0);
        write_volatile(&raw mut (*state).ral.last_ign_applied, 95);
        write_volatile(&raw mut (*state).ral.abort_reason, RAL_EXIT_NONE_OR_BUTTON);
    }
}

#[inline(always)]
const fn ramp_step_for_ticks(ticks: u8) -> u8 {
    if ticks == 0 {
        255
    } else {
        let step = 255u16 / (ticks as u16);
        if step == 0 { 1 } else { step as u8 }
    }
}

#[inline(always)]
const fn slew_nm_per_sec_to_raw_per_10ms(nm_per_sec: u16) -> i32 {
    if nm_per_sec == 0 {
        i32::MAX
    } else {
        let step = ((nm_per_sec as i32) * 32) / 100;
        if step < 1 { 1 } else { step }
    }
}

/// Division-free Q8 (`0..=255`) blend from `stock` toward `target` (exact at `0` and `255`).
#[inline(always)]
pub const fn blend_u16_q8(stock: u16, target: u16, weight: u8) -> u16 {
    if weight == 0 {
        stock
    } else if weight == 255 {
        target
    } else if target >= stock {
        let diff = (target - stock) as u32;
        stock + (((diff * (weight as u32)) + 128) >> 8) as u16
    } else {
        let diff = (stock - target) as u32;
        stock - (((diff * (weight as u32)) + 128) >> 8) as u16
    }
}

/// Division-free Q8 (`0..=255`) retard-only blend for ignition angle (`target < stock`).
#[inline(always)]
pub const fn blend_ign_retard_q8(stock: u8, target: u8, weight: u8) -> u8 {
    if weight == 0 || target >= stock {
        stock
    } else if weight == 255 {
        target
    } else {
        let diff = (stock - target) as u32;
        let pull = (((diff * (weight as u32)) + 128) >> 8) as u8;
        stock.saturating_sub(pull)
    }
}

#[inline(always)]
fn ral_trigger_pressed(trigger_mode: u8, inp: RalInputs) -> bool {
    if trigger_mode == RAL_TRIGGER_CRUISE_RESUME {
        inp.cruise_resu
    } else {
        inp.cruise_set
    }
}

/// Read RAL-owned fields individually (avoids wide volatile struct loads in `llvm-cbe`).
#[inline]
unsafe fn read_ral_state(state: *const MultiMapState) -> RalState {
    unsafe {
        RalState {
            tqi_i_acc: read_volatile(&raw const (*state).ral.tqi_i_acc),
            n_filt: read_volatile(&raw const (*state).ral.n_filt),
            target_rpm: read_volatile(&raw const (*state).ral.target_rpm),
            active_ticks: read_volatile(&raw const (*state).ral.active_ticks),
            cooldown_ticks: read_volatile(&raw const (*state).ral.cooldown_ticks),
            tqi_slow_cap: read_volatile(&raw const (*state).ral.tqi_slow_cap),
            last_stock_tqi_slow: read_volatile(&raw const (*state).ral.last_stock_tqi_slow),
            phase: read_volatile(&raw const (*state).ral.phase),
            ramp_weight: read_volatile(&raw const (*state).ral.ramp_weight),
            thr_cap_active: read_volatile(&raw const (*state).ral.thr_cap_active),
            mis_tail_ticks: read_volatile(&raw const (*state).ral.mis_tail_ticks),
            base_ign_raw: read_volatile(&raw const (*state).ral.base_ign_raw),
            button_lockout: read_volatile(&raw const (*state).ral.button_lockout),
            n_filt_init: read_volatile(&raw const (*state).ral.n_filt_init),
            mil_blink_div: read_volatile(&raw const (*state).ral.mil_blink_div),
            mil_blink_active: read_volatile(&raw const (*state).ral.mil_blink_active),
            mil_blink_phase: read_volatile(&raw const (*state).ral.mil_blink_phase),
            last_ign_applied: read_volatile(&raw const (*state).ral.last_ign_applied),
            abort_reason: read_volatile(&raw const (*state).ral.abort_reason),
        }
    }
}

/// Write back RAL state fields owned by the 10 ms state machine (preserves `last_stock_tqi_slow`
/// and `last_ign_applied` written by the torque/ignition hooks).
#[inline]
unsafe fn write_ral_step_state(state: *mut MultiMapState, r: &RalState) {
    unsafe {
        write_volatile(&raw mut (*state).ral.tqi_i_acc, r.tqi_i_acc);
        write_volatile(&raw mut (*state).ral.n_filt, r.n_filt);
        write_volatile(&raw mut (*state).ral.target_rpm, r.target_rpm);
        write_volatile(&raw mut (*state).ral.active_ticks, r.active_ticks);
        write_volatile(&raw mut (*state).ral.cooldown_ticks, r.cooldown_ticks);
        write_volatile(&raw mut (*state).ral.tqi_slow_cap, r.tqi_slow_cap);
        write_volatile(&raw mut (*state).ral.phase, r.phase);
        write_volatile(&raw mut (*state).ral.ramp_weight, r.ramp_weight);
        write_volatile(&raw mut (*state).ral.thr_cap_active, r.thr_cap_active);
        write_volatile(&raw mut (*state).ral.mis_tail_ticks, r.mis_tail_ticks);
        write_volatile(&raw mut (*state).ral.base_ign_raw, r.base_ign_raw);
        write_volatile(&raw mut (*state).ral.button_lockout, r.button_lockout);
        write_volatile(&raw mut (*state).ral.n_filt_init, r.n_filt_init);
        write_volatile(&raw mut (*state).ral.mil_blink_div, r.mil_blink_div);
        write_volatile(&raw mut (*state).ral.mil_blink_active, r.mil_blink_active);
        write_volatile(&raw mut (*state).ral.mil_blink_phase, r.mil_blink_phase);
        write_volatile(&raw mut (*state).ral.abort_reason, r.abort_reason);
    }
}

#[inline]
fn begin_ramp_out(r: &mut RalState, reason: u8, start_cooldown_ticks: u16, require_release: bool) {
    r.phase = RAL_PHASE_RAMP_OUT;
    r.abort_reason = reason;
    r.mil_blink_active = 0;
    r.mil_blink_phase = 0;
    r.mil_blink_div = 0;
    if start_cooldown_ticks > 0 {
        r.cooldown_ticks = start_cooldown_ticks;
    }
    if require_release {
        r.button_lockout = 1;
    }
}

/// Advance the 10 ms Rolling Antilag state machine and slow PI torque controller by one tick.
///
/// Returns `(suppress_stock_cruise, clear_wot_gate_now)`:
/// - `suppress_stock_cruise`: `true` while RAL is active or ramping out so holding `SET`/`RES`
///   never engages stock cruise control.
/// - `clear_wot_gate_now`: `true` while `thr_cap_active != 0` so the cruise hook can also
///   immediately clear `lv_prs_thr_sp_1_ena = 0` on the very first activation tick.
pub unsafe fn step_ral_state(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
    inp: RalInputs,
) -> (bool, bool) {
    let (active_map, _) = unsafe { ensure_state_initialized(state, cal) };
    let map_idx = (active_map as usize).min(NUM_MAPS - 1);

    let ral_enabled =
        unsafe { read_volatile((&raw const (*cal).ral.map_enables[0]).add(map_idx)) } != 0;
    let trigger_mode = unsafe { read_volatile(&raw const (*cal).ral.trigger_mode) };
    let mil_blink_en = unsafe { read_volatile(&raw const (*cal).ral.mil_blink_enable) } != 0;

    let min_pedal_enter = unsafe { read_volatile(&raw const (*cal).ral.min_pedal_enter) };
    let min_pedal_hold = unsafe { read_volatile(&raw const (*cal).ral.min_pedal_hold) };
    let min_rpm = unsafe { read_volatile(&raw const (*cal).ral.min_rpm) };
    let max_rpm = unsafe { read_volatile(&raw const (*cal).ral.max_rpm) };
    let overspeed_abort = unsafe { read_volatile(&raw const (*cal).ral.overspeed_abort_rpm) };
    let max_egt_abort = unsafe { read_volatile(&raw const (*cal).ral.max_egt_abort) };
    let max_duration = unsafe { read_volatile(&raw const (*cal).ral.max_duration_ticks) };
    let cooldown_cfg = unsafe { read_volatile(&raw const (*cal).ral.cooldown_ticks) };
    let min_speed = unsafe { read_volatile(&raw const (*cal).ral.min_speed_kph) };
    let max_speed = unsafe { read_volatile(&raw const (*cal).ral.max_speed_kph) };
    let min_oil = unsafe { read_volatile(&raw const (*cal).ral.min_oil_temp) };
    let min_coolant = unsafe { read_volatile(&raw const (*cal).ral.min_coolant_temp) };

    let min_tqi = unsafe { read_volatile(&raw const (*cal).ral.min_tqi_slow) }.max(0);
    let max_tqi = unsafe { read_volatile(&raw const (*cal).ral.max_tqi_slow) }.max(min_tqi);
    let init_tqi_floor = clamp_i16(
        unsafe { read_volatile(&raw const (*cal).ral.init_tqi_slow) },
        min_tqi,
        max_tqi,
    );
    let tqi_kp = unsafe { read_volatile(&raw const (*cal).ral.tqi_kp) };
    let tqi_ki = unsafe { read_volatile(&raw const (*cal).ral.tqi_ki) };
    let rpm_deadband = unsafe { read_volatile(&raw const (*cal).ral.rpm_deadband) } as i32;
    let slew_down = slew_nm_per_sec_to_raw_per_10ms(unsafe {
        read_volatile(&raw const (*cal).ral.tqi_slew_down)
    });
    let slew_up = slew_nm_per_sec_to_raw_per_10ms(unsafe {
        read_volatile(&raw const (*cal).ral.tqi_slew_up)
    });
    let release_slew_cfg = unsafe { read_volatile(&raw const (*cal).ral.tqi_release_slew) };

    let ramp_in_ticks = unsafe { read_volatile(&raw const (*cal).ral.ramp_in_ticks) };
    let ramp_out_ticks = unsafe { read_volatile(&raw const (*cal).ral.ramp_out_ticks) };
    let mis_tail_cfg = unsafe { read_volatile(&raw const (*cal).ral.mis_tail_ticks) };

    let mut r = unsafe { read_ral_state(state) };
    let trigger = ral_trigger_pressed(trigger_mode, inp);

    // Clear lockout only once the trigger button has been released.
    if !trigger {
        r.button_lockout = 0;
    }
    // If map-select menu is open (or just confirmed with SET), lock out trigger until released.
    if inp.menu_active && trigger {
        r.button_lockout = 1;
    }

    // Continuously update filtered RPM whenever not holding a latched target.
    if r.phase != RAL_PHASE_ACTIVE {
        if r.n_filt_init == 0 {
            r.n_filt = inp.rpm_n;
            r.n_filt_init = 1;
        } else {
            let diff = (inp.rpm_n as i32) - (r.n_filt as i32);
            r.n_filt = ((r.n_filt as i32) + (diff / 4)) as u16;
        }
    }

    // Decrement post-RAL misfire inhibit tail once completely ramped out.
    if r.phase != RAL_PHASE_ACTIVE && r.phase != RAL_PHASE_RAMP_OUT && r.mis_tail_ticks > 0 {
        r.mis_tail_ticks = r.mis_tail_ticks.saturating_sub(1);
    }

    // Always refresh EGT-compensated base ignition angle for Active / RampOut.
    let egt_axis = unsafe { &raw const (*cal).ral.ign_egt_axis };
    let ign_curve = unsafe { &raw const (*cal).ral.ign_base_vs_egt };
    r.base_ign_raw = lookup_1d_u16_to_u8_volatile(egt_axis, ign_curve, inp.egt_tur_up);

    let clutch_abort = inp.is_manual_trans && inp.clutch_pressed;

    match r.phase {
        RAL_PHASE_IDLE => {
            r.ramp_weight = 0;
            r.thr_cap_active = 0;
            r.active_ticks = 0;
            r.mil_blink_active = 0;
            r.mil_blink_phase = 0;
            r.mil_blink_div = 0;

            let can_enter = ral_enabled
                && trigger
                && r.button_lockout == 0
                && !inp.menu_active
                && !inp.brake_pressed
                && !clutch_abort
                && inp.gear >= 1
                && inp.pedal_pv_av_h >= min_pedal_enter
                && inp.speed_kph >= min_speed
                && inp.speed_kph <= max_speed
                && inp.rpm_n >= min_rpm
                && inp.rpm_n <= max_rpm
                && inp.oil_temp >= min_oil
                && inp.coolant_temp >= min_coolant
                && inp.egt_tur_up < max_egt_abort;

            if can_enter {
                r.phase = RAL_PHASE_ACTIVE;
                r.target_rpm = r.n_filt.clamp(min_rpm, max_rpm);
                r.active_ticks = 0;
                r.abort_reason = RAL_EXIT_NONE_OR_BUTTON;

                // Bumpless entry using physical cylinder torque (`tqi_bas`), immune to
                // mooned 800-1023 Nm driver/clutch torque requests on max-boost tunes.
                let stock_slow = r.last_stock_tqi_slow.max(0);
                let base_start = clamp_i16(inp.tqi_bas, init_tqi_floor, max_tqi);
                let start_tqi = if stock_slow > 0 {
                    base_start.min(stock_slow)
                } else {
                    base_start
                };
                r.tqi_slow_cap = start_tqi;
                r.tqi_i_acc = (start_tqi as i32) * 100;
                r.thr_cap_active = 1;
                r.ramp_weight = ramp_step_for_ticks(ramp_in_ticks);
                r.mis_tail_ticks = mis_tail_cfg;

                if mil_blink_en {
                    r.mil_blink_active = 1;
                    r.mil_blink_phase = 1;
                    r.mil_blink_div = 0;
                }
            }
        }
        RAL_PHASE_ACTIVE => {
            // Check immediate exit / abort conditions in priority order.
            let overspeed_limit = r.target_rpm.saturating_add(overspeed_abort);
            let max_rpm_hard = max_rpm.saturating_add(300);

            if !ral_enabled || inp.menu_active || inp.gear == 0 {
                begin_ramp_out(&mut r, RAL_EXIT_GEAR_OR_MENU, 0, true);
            } else if inp.brake_pressed {
                begin_ramp_out(&mut r, RAL_EXIT_BRAKE, 0, true);
            } else if clutch_abort {
                begin_ramp_out(&mut r, RAL_EXIT_CLUTCH, 0, true);
            } else if inp.egt_tur_up >= max_egt_abort {
                begin_ramp_out(&mut r, RAL_EXIT_EGT, cooldown_cfg, true);
            } else if inp.rpm_n > overspeed_limit || inp.rpm_n > max_rpm_hard {
                begin_ramp_out(&mut r, RAL_EXIT_OVERSPEED, cooldown_cfg, true);
            } else if inp.speed_kph < min_speed || inp.speed_kph > max_speed {
                begin_ramp_out(&mut r, RAL_EXIT_SPEED, 0, true);
            } else if inp.pedal_pv_av_h < min_pedal_hold {
                begin_ramp_out(&mut r, RAL_EXIT_PEDAL_LIFT, 0, false);
            } else if !trigger {
                begin_ramp_out(&mut r, RAL_EXIT_NONE_OR_BUTTON, 0, false);
            } else if max_duration > 0 && r.active_ticks >= max_duration {
                begin_ramp_out(&mut r, RAL_EXIT_TIMEOUT, cooldown_cfg, true);
            } else {
                // Stay Active: advance ramp-in, timers, MIL blink, and slow PI torque controller.
                r.active_ticks = r.active_ticks.saturating_add(1);
                r.ramp_weight = r
                    .ramp_weight
                    .saturating_add(ramp_step_for_ticks(ramp_in_ticks));
                r.thr_cap_active = 1;
                r.mis_tail_ticks = mis_tail_cfg;

                if mil_blink_en {
                    r.mil_blink_active = 1;
                    r.mil_blink_div = r.mil_blink_div.saturating_add(1);
                    if r.mil_blink_div >= RAL_MIL_BLINK_HALF_PERIOD_TICKS {
                        r.mil_blink_div = 0;
                        r.mil_blink_phase = if r.mil_blink_phase == 0 { 1 } else { 0 };
                    }
                } else {
                    r.mil_blink_active = 0;
                    r.mil_blink_phase = 0;
                }

                // Slow Loop PI Controller (10 ms): positive error => need more torque/air.
                let rpm_err = (r.target_rpm as i32) - (inp.rpm_n as i32);
                let p_term = (rpm_err * (tqi_kp as i32) * 32) / 100;

                let i_err = if rpm_err > rpm_deadband {
                    rpm_err - rpm_deadband
                } else if rpm_err < -rpm_deadband {
                    rpm_err + rpm_deadband
                } else {
                    0
                };
                let i_delta = (i_err * (tqi_ki as i32) * 32) / 100;

                let stock_slow = r.last_stock_tqi_slow.max(0);
                let eff_max = if stock_slow > 0 {
                    max_tqi.min(stock_slow)
                } else {
                    max_tqi
                };

                // Conditional integration anti-windup at saturation boundaries.
                let allow_i = if i_delta > 0 {
                    r.tqi_slow_cap < eff_max
                } else if i_delta < 0 {
                    r.tqi_slow_cap > min_tqi
                } else {
                    false
                };
                if allow_i {
                    let i_min = (min_tqi as i32) * 100;
                    let i_max = (max_tqi as i32) * 100;
                    r.tqi_i_acc = r.tqi_i_acc.saturating_add(i_delta).clamp(i_min, i_max);
                }

                let pi_cmd = ((r.tqi_i_acc / 100) + p_term).clamp(min_tqi as i32, max_tqi as i32);
                let delta = (pi_cmd - (r.tqi_slow_cap as i32)).clamp(-slew_down, slew_up);
                r.tqi_slow_cap = sat_i16((r.tqi_slow_cap as i32) + delta);
            }
        }
        RAL_PHASE_RAMP_OUT => {
            r.mil_blink_active = 0;
            r.mil_blink_phase = 0;
            r.mil_blink_div = 0;

            // Fast throttle release: slew up to max_tqi_slow (or stock) then immediately unlock
            // both tqi_sp_slow and lv_prs_thr_sp_1_ena so WOT snaps cleanly even on mooned tunes.
            if r.thr_cap_active != 0 {
                if release_slew_cfg == 0 {
                    r.thr_cap_active = 0;
                } else {
                    let step = slew_nm_per_sec_to_raw_per_10ms(release_slew_cfg);
                    let stock_slow = r.last_stock_tqi_slow.max(0);
                    let unlock_target = if stock_slow > 0 {
                        max_tqi.min(stock_slow)
                    } else {
                        max_tqi
                    };
                    let next = (r.tqi_slow_cap as i32).saturating_add(step);
                    if next >= unlock_target as i32 {
                        r.tqi_slow_cap = unlock_target;
                        r.thr_cap_active = 0;
                    } else {
                        r.tqi_slow_cap = sat_i16(next);
                    }
                }
            }

            // Smooth ignition & boost blend back to normal map targets.
            let out_step = ramp_step_for_ticks(ramp_out_ticks);
            r.ramp_weight = r.ramp_weight.saturating_sub(out_step);

            if r.ramp_weight == 0 && r.thr_cap_active == 0 {
                r.mis_tail_ticks = mis_tail_cfg;
                r.phase = if r.cooldown_ticks > 0 {
                    RAL_PHASE_COOLDOWN
                } else {
                    RAL_PHASE_IDLE
                };
            }
        }
        _ => {
            // RAL_PHASE_COOLDOWN (or unexpected state -> fail safe to cooldown/idle).
            r.ramp_weight = 0;
            r.thr_cap_active = 0;
            r.mil_blink_active = 0;
            r.mil_blink_phase = 0;
            r.mil_blink_div = 0;
            r.cooldown_ticks = r.cooldown_ticks.saturating_sub(1);
            if r.cooldown_ticks == 0 {
                r.phase = RAL_PHASE_IDLE;
            }
        }
    }

    unsafe { write_ral_step_state(state, &r) };

    let suppress_cruise = r.phase == RAL_PHASE_ACTIVE || r.phase == RAL_PHASE_RAMP_OUT;
    let clear_wot_gate = r.thr_cap_active != 0;
    (suppress_cruise, clear_wot_gate)
}

/// Apply RAL boost target override inside `scoom_mm_put_sp_lookup`.
///
/// Strictly caps the RAL target to `effective_map_put_sp` so RAL never exceeds the active
/// map + flex ceiling, and blends smoothly with `normal_put_sp` using `ral.ramp_weight`.
#[inline]
pub unsafe fn apply_ral_put_sp(
    state: *const MultiMapState,
    cal: *const MultiMapCal,
    normal_put_sp: u16,
    effective_map_put_sp: u16,
    rpm_n: u16,
) -> u16 {
    let weight = unsafe { read_volatile(&raw const (*state).ral.ramp_weight) };
    if weight == 0 {
        return normal_put_sp;
    }

    let rpm_axis = unsafe { &raw const (*cal).ral.boost_rpm_axis };
    let target_curve = unsafe { &raw const (*cal).ral.boost_target_vs_rpm };
    let ral_target = lookup_1d_u16_volatile(rpm_axis, target_curve, rpm_n);
    let capped_target = ral_target.min(effective_map_put_sp);

    blend_u16_q8(normal_put_sp, capped_target, weight)
}

/// Apply optional rich-side lambda ceiling inside `scoom_mm_lambda_lookup` (`Q10`: `1024 = 1.0`).
///
/// Never leans out a map that is already richer than `cal.ral.lambda_ceiling`.
/// Setting `cal.ral.lambda_ceiling == 0` disables lambda override completely.
#[inline]
pub unsafe fn apply_ral_lambda(
    state: *const MultiMapState,
    cal: *const MultiMapCal,
    normal_lambda: u16,
) -> u16 {
    let weight = unsafe { read_volatile(&raw const (*state).ral.ramp_weight) };
    if weight == 0 {
        return normal_lambda;
    }
    let ceiling = unsafe { read_volatile(&raw const (*cal).ral.lambda_ceiling) };
    if ceiling == 0 || normal_lambda <= ceiling {
        return normal_lambda;
    }

    blend_u16_q8(normal_lambda, ceiling, weight)
}

/// Compute target ignition angle (`0.375 deg/LSB`, offset `95`) including fast crank-sync
/// proportional RPM-error trim while active.
#[inline(always)]
pub const fn compute_ral_ign_target(
    phase: u8,
    base_ign_raw: u8,
    target_rpm: u16,
    live_rpm: u16,
    ign_kp: u8,
    ign_max_trim: u8,
    ign_min_floor: u8,
) -> u8 {
    let trim = if phase == RAL_PHASE_ACTIVE && ign_kp > 0 && ign_max_trim > 0 {
        let rpm_err = (target_rpm as i32) - (live_rpm as i32);
        let max_t = ign_max_trim as i32;
        // ign_kp is 0.01 deg/RPM; 1 deg = 8/3 LSB => (rpm_err * kp * 8) / 300.
        let raw_trim = (rpm_err * (ign_kp as i32) * 8) / 300;
        if raw_trim < -max_t {
            -max_t
        } else if raw_trim > max_t {
            max_t
        } else {
            raw_trim
        }
    } else {
        0
    };
    let raw = (base_ign_raw as i32) + trim;
    let floored = if raw < ign_min_floor as i32 {
        ign_min_floor as i32
    } else {
        raw
    };
    sat_u8(floored)
}

// ============================================================================
// Target-Generic Hook Runners
// ============================================================================

/// Target-generic `TQSP_Torque_coord` hook: records stock `tqi_sp_slow` and clamps
/// `tqi_sp_slow = min(stock, ral.tqi_slow_cap)` while RAL throttle modulation is active.
/// Never increases torque above stock and leaves `tqi_sp` (fast path) untouched.
#[inline(always)]
pub unsafe fn run_ral_tqsp<T: RollingAntilagSignals + RollingAntilagAsw>(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
) {
    unsafe {
        T::call_stock_tqsp_coord();
        let _ = ensure_state_initialized(state, cal);
        let stock_slow = T::read_tqi_sp_slow();
        write_volatile(&raw mut (*state).ral.last_stock_tqi_slow, stock_slow);

        if read_volatile(&raw const (*state).ral.thr_cap_active) != 0 {
            let cap = read_volatile(&raw const (*state).ral.tqi_slow_cap).max(0);
            if cap < stock_slow {
                T::write_tqi_sp_slow(cap);
            }
        }
    }
}

/// Target-generic `thr_post` hook: clears Simos 18's forced-WOT override gate
/// (`lv_prs_thr_sp_1_ena = 0`) while RAL throttle modulation is active so mooned
/// `prs_im_sp_fast` / `tqi_sp_slow_wout_tra` never bypasses `tqi_sp_slow`.
#[inline(always)]
pub unsafe fn run_ral_thr_post<T: RollingAntilagSignals + RollingAntilagAsw>(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
) {
    unsafe {
        T::call_stock_thr_post();
        let _ = ensure_state_initialized(state, cal);
        if read_volatile(&raw const (*state).ral.thr_cap_active) != 0 {
            T::write_wot_thr_gate_ena(0);
        }
    }
}

/// Target-generic `IGSP_final_iga` hook (installed at both crank-sync and 10 ms call sites):
/// applies EGT-compensated ATDC base retard + fast proportional RPM-error trim across all
/// 4 cylinders (`iga_av[0..3]`), strictly retard-only (`<= stock_iga_av`).
#[inline(always)]
pub unsafe fn run_ral_iga<T: EngineSignals + RollingAntilagSignals + RollingAntilagAsw>(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
) {
    unsafe {
        T::call_stock_igsp_final_iga();
        let _ = ensure_state_initialized(state, cal);

        let weight = read_volatile(&raw const (*state).ral.ramp_weight);
        if weight == 0 {
            return;
        }

        let phase = read_volatile(&raw const (*state).ral.phase);
        let base_ign = read_volatile(&raw const (*state).ral.base_ign_raw);
        let target_rpm = read_volatile(&raw const (*state).ral.target_rpm);
        let live_rpm = T::read_engine_speed_n();

        let ign_kp = read_volatile(&raw const (*cal).ral.ign_kp);
        let ign_max_trim = read_volatile(&raw const (*cal).ral.ign_max_trim);
        let ign_min_floor = read_volatile(&raw const (*cal).ral.ign_min_floor);

        let target_ign = compute_ral_ign_target(
            phase,
            base_ign,
            target_rpm,
            live_rpm,
            ign_kp,
            ign_max_trim,
            ign_min_floor,
        );

        let mut cyl = 0usize;
        while cyl < 4 {
            let stock_iga = T::read_iga_av(cyl);
            let out_iga = blend_ign_retard_q8(stock_iga, target_ign, weight);
            T::write_iga_av(cyl, out_iga);
            if cyl == 0 {
                write_volatile(&raw mut (*state).ral.last_ign_applied, out_iga);
            }
            cyl += 1;
        }
    }
}

/// Target-generic `MIS_inhibit` hook: holds `lv_inh_app_det_mis = 1` while RAL is active,
/// ramping out, or within the post-release misfire inhibit tail.
#[inline(always)]
pub unsafe fn run_ral_mis_inh<T: RollingAntilagSignals + RollingAntilagAsw>(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
) {
    unsafe {
        T::call_stock_mis_inhibit();
        let _ = ensure_state_initialized(state, cal);

        let weight = read_volatile(&raw const (*state).ral.ramp_weight);
        let tail = read_volatile(&raw const (*state).ral.mis_tail_ticks);
        if weight != 0 || tail != 0 {
            T::write_misfire_inhibit(1);
        }
    }
}

/// Target-generic MIL output task hook: drives `lv_mil` with the 2.5 Hz blink phase while RAL
/// is active and MIL blinking is enabled. Stock MIL task immediately restores true lamp state
/// once `mil_blink_active` clears.
#[inline(always)]
pub unsafe fn run_ral_mil<T: RollingAntilagSignals + RollingAntilagAsw>(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
) {
    unsafe {
        T::call_stock_mil_task();
        let _ = ensure_state_initialized(state, cal);

        if read_volatile(&raw const (*state).ral.mil_blink_active) != 0 {
            let phase = read_volatile(&raw const (*state).ral.mil_blink_phase);
            T::write_mil_lamp(phase);
        }
    }
}

//! Cruise-stalk map-switching state machine and cluster tachometer display override.

use crate::antilag::{RalInputs, RalState, step_ral_state};
use crate::cal::{
    FlexFuelState, MultiMapCal, MultiMapState, STATE_MAGIC, TRIGGER_CRUISE_RESUME, clamp_map_slot,
    ensure_state_initialized,
};
use crate::flex::update_flex_weights;
use core::ptr::{read_volatile, write_volatile};
use simos18::signals::{
    EngineSignals, FlexFuelSignals, MultiMapAsw, MultiMapSignals, RollingAntilagSignals,
};
use simos18::state::{DEBOUNCE_LATCHED, poll_debounced_edge};

/// Cruise control state `VLCSt_st_VW == 2` (active vehicle speed regulation).
pub const VLC_STATE_ACTIVE_CONTROL: u8 = 2;

/// Snapshot of live cruise-stalk inputs sampled on each 10 ms cruise task tick.
#[derive(Clone, Copy, Debug, Default)]
pub struct SwitchInputs {
    pub cruise_off: bool,
    pub cruise_resu: bool,
    pub cruise_set: bool,
    pub cruise_up: bool,
    pub cruise_down: bool,
    pub cruise_main: bool,
    pub vlc_state: u8,
}

#[derive(Clone, Copy)]
struct SwitchConfig {
    map_count: u8,
    trigger_mode: u8,
    debounce_ticks: u8,
    enter_hold_ticks: u16,
    menu_timeout_ticks: u16,
}

#[inline(always)]
fn entry_pressed(cfg: SwitchConfig, inp: SwitchInputs) -> bool {
    if cfg.trigger_mode == TRIGGER_CRUISE_RESUME {
        inp.cruise_resu
    } else {
        inp.cruise_off
    }
}

#[inline]
fn step_menu_closed(s: &mut MultiMapState, cfg: SwitchConfig, inp: SwitchInputs) {
    if !entry_pressed(cfg, inp) {
        s.enter_hold_count = 0;
        return;
    }

    s.enter_hold_count = s.enter_hold_count.saturating_add(1);
    if s.enter_hold_count < cfg.enter_hold_ticks {
        return;
    }

    s.enter_hold_count = 0;
    s.pending_map = s.active_map;
    s.menu_ticks = cfg.menu_timeout_ticks;
    // Keep timeout paused until the entry button is released.
    s.entry_latched = 1;
    // Ignore buttons already held at entry so they cannot immediately step or confirm.
    s.up_debounce = if inp.cruise_up { DEBOUNCE_LATCHED } else { 0 };
    s.down_debounce = if inp.cruise_down { DEBOUNCE_LATCHED } else { 0 };
    s.set_debounce = if inp.cruise_set { DEBOUNCE_LATCHED } else { 0 };
}

#[inline]
fn step_menu_open(s: &mut MultiMapState, cfg: SwitchConfig, inp: SwitchInputs) {
    if s.entry_latched != 0 && !entry_pressed(cfg, inp) {
        s.entry_latched = 0;
    }

    let mut pending = clamp_map_slot(s.pending_map, cfg.map_count);
    let up = poll_debounced_edge(&mut s.up_debounce, inp.cruise_up, cfg.debounce_ticks);
    let down = poll_debounced_edge(&mut s.down_debounce, inp.cruise_down, cfg.debounce_ticks);
    let confirmed = poll_debounced_edge(&mut s.set_debounce, inp.cruise_set, cfg.debounce_ticks);

    if up && pending + 1 < cfg.map_count {
        pending += 1;
    }
    if down {
        pending = pending.saturating_sub(1);
    }
    s.pending_map = pending;

    if confirmed {
        s.active_map = pending;
        s.menu_ticks = 0;
        s.entry_latched = 0;
        return;
    }

    // Reset timeout while the entry button is still held or the driver just stepped maps.
    if s.entry_latched != 0 || up || down {
        s.menu_ticks = cfg.menu_timeout_ticks;
        return;
    }

    s.menu_ticks = s.menu_ticks.saturating_sub(1);
    if s.menu_ticks == 0 {
        s.active_map = pending;
    }
}

/// Read switch-owned fields individually (avoids wide volatile struct loads in `llvm-cbe`).
#[inline(always)]
unsafe fn read_switch_state(state: *const MultiMapState, active_map: u8) -> MultiMapState {
    unsafe {
        MultiMapState {
            magic: STATE_MAGIC,
            active_map,
            pending_map: read_volatile(&raw const (*state).pending_map),
            up_debounce: read_volatile(&raw const (*state).up_debounce),
            down_debounce: read_volatile(&raw const (*state).down_debounce),
            set_debounce: read_volatile(&raw const (*state).set_debounce),
            entry_latched: read_volatile(&raw const (*state).entry_latched),
            enter_hold_count: read_volatile(&raw const (*state).enter_hold_count),
            menu_ticks: read_volatile(&raw const (*state).menu_ticks),
            last_map_put_sp: 0,
            flex: FlexFuelState::zeroed(),
            ral: RalState::zeroed(),
        }
    }
}

/// Write back only switch-owned fields so `last_map_put_sp` and `flex` are never clobbered.
#[inline(always)]
unsafe fn write_switch_state(state: *mut MultiMapState, s: &MultiMapState) {
    unsafe {
        write_volatile(&raw mut (*state).active_map, s.active_map);
        write_volatile(&raw mut (*state).pending_map, s.pending_map);
        write_volatile(&raw mut (*state).up_debounce, s.up_debounce);
        write_volatile(&raw mut (*state).down_debounce, s.down_debounce);
        write_volatile(&raw mut (*state).set_debounce, s.set_debounce);
        write_volatile(&raw mut (*state).entry_latched, s.entry_latched);
        write_volatile(&raw mut (*state).enter_hold_count, s.enter_hold_count);
        write_volatile(&raw mut (*state).menu_ticks, s.menu_ticks);
    }
}

/// Advance the 10 ms map-switching state machine by one tick.
///
/// Returns `true` if the stock cruise-control task should execute on this tick, or `false`
/// when stock cruise button processing should be suppressed while selecting a map.
pub unsafe fn step_switch_state(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
    inp: SwitchInputs,
) -> bool {
    let (active_map, map_count) = unsafe { ensure_state_initialized(state, cal) };
    let cfg = SwitchConfig {
        map_count,
        trigger_mode: unsafe { read_volatile(&raw const (*cal).switch_trigger) },
        debounce_ticks: unsafe { read_volatile(&raw const (*cal).debounce_ticks) }.clamp(1, 250),
        enter_hold_ticks: unsafe { read_volatile(&raw const (*cal).enter_hold_ticks) }.max(1),
        menu_timeout_ticks: unsafe { read_volatile(&raw const (*cal).menu_timeout_ticks) }.max(1),
    };

    let mut s = unsafe { read_switch_state(state, active_map) };
    let was_in_menu = s.menu_ticks > 0;

    if was_in_menu {
        step_menu_open(&mut s, cfg, inp);
    } else {
        step_menu_closed(&mut s, cfg, inp);
    }

    unsafe { write_switch_state(state, &s) };

    // Suppress stock cruise buttons during selection unless speed control is already active.
    let menu_active = was_in_menu || s.menu_ticks > 0;
    !menu_active || (inp.vlc_state == VLC_STATE_ACTIVE_CONTROL && inp.cruise_main)
}

/// Compute tachometer override (`NDispOptm_n_VW`) when the map-select menu is open.
pub unsafe fn tach_override_value(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
) -> Option<u16> {
    let (_, map_count) = unsafe { ensure_state_initialized(state, cal) };
    let menu_ticks = unsafe { read_volatile(&raw const (*state).menu_ticks) };
    if menu_ticks == 0 {
        return None;
    }
    let pending = clamp_map_slot(
        unsafe { read_volatile(&raw const (*state).pending_map) },
        map_count,
    );
    let step = unsafe { read_volatile(&raw const (*cal).tach_step_raw) };
    let prod = ((pending as u32) + 1) * (step as u32);
    Some(if prod > u16::MAX as u32 {
        u16::MAX
    } else {
        prod as u16
    })
}

/// Target-generic 10 ms cruise-stalk map-switching, flex-fuel weight refresh, and
/// rolling-antilag state machine hook.
#[inline(always)]
pub unsafe fn run_cruise_task<
    T: EngineSignals + MultiMapSignals + FlexFuelSignals + RollingAntilagSignals + MultiMapAsw,
>(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
) {
    let eth_ratio = unsafe { T::read_ethanol_ratio() };
    unsafe { update_flex_weights(state, cal, eth_ratio) };

    let inputs = unsafe {
        SwitchInputs {
            cruise_off: T::read_cruise_off(),
            cruise_resu: T::read_cruise_resu(),
            cruise_set: T::read_cruise_set(),
            cruise_up: T::read_cruise_up(),
            cruise_down: T::read_cruise_down(),
            cruise_main: T::read_cruise_main(),
            vlc_state: T::read_vlc_state(),
        }
    };
    let menu_was_open = unsafe { read_volatile(&raw const (*state).menu_ticks) } > 0;
    let allow_cruise_switch = unsafe { step_switch_state(state, cal, inputs) };
    let menu_active =
        menu_was_open || (unsafe { read_volatile(&raw const (*state).menu_ticks) } > 0);

    let ral_inputs = unsafe {
        RalInputs {
            cruise_set: inputs.cruise_set,
            cruise_resu: inputs.cruise_resu,
            menu_active,
            rpm_n: T::read_engine_speed_n(),
            speed_kph: T::read_vehicle_speed_vs(),
            gear: T::read_actual_gear(),
            pedal_pv_av_h: T::read_pedal_pv_av_h(),
            oil_temp: T::read_oil_temp_toil(),
            coolant_temp: T::read_coolant_temp_tco(),
            egt_tur_up: T::read_egt_tur_up(),
            brake_pressed: T::read_brake_switch(),
            clutch_pressed: T::read_clutch_switch(),
            is_manual_trans: T::read_is_manual_trans(),
            tqi_bas: T::read_tqi_bas(),
        }
    };
    let (suppress_cruise_ral, clear_wot_gate) = unsafe { step_ral_state(state, cal, ral_inputs) };
    if clear_wot_gate {
        // Clear WOT override gate immediately on the activation tick before ar_thr_calc runs.
        unsafe { T::write_wot_thr_gate_ena(0) };
    }

    if allow_cruise_switch && !suppress_cruise_ral {
        unsafe { T::call_stock_cruise_task() };
    }
}

/// Target-generic cluster tachometer display hook over any Simos 18 / 18.10 `T`.
#[inline(always)]
pub unsafe fn run_tach_display<T: MultiMapSignals + MultiMapAsw>(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
) {
    unsafe {
        T::call_stock_tach_display_task();
        if let Some(tach_raw) = tach_override_value(state, cal) {
            T::write_tach_display_n(tach_raw);
        }
    }
}

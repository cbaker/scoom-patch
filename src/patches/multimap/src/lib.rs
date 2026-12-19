//! Multi-Map (`multimap`) switching and Flex-Fuel tuning patch for Continental Simos 18 / 18.10.
//!
//! ## Modules
//! - [`cal`] — `CAL_CAVE` calibration tables (`MultiMapCal`, `FlexFuelCal`, `RalCal`) & `PATCH_RAM` state.
//! - [`nvm`] — Stock 104-byte NVM block persistence (`+40` spare halfword, tagged `0xA500`).
//! - [`switch`] — 10 ms cruise-stalk map-switching state machine and tachometer display override.
//! - [`antilag`] — Quiet non-SCC rolling antilag (dual-loop `tqi_sp_slow` throttle + crank-sync `iga_av` retard + `put_sp` spool).
//! - [`flex`] — Ethanol-content (`fac_afu_ratio`) Q7 weight curves and core flex-fuel tuning channels:
//!   - `put_sp` (`N x gear` per-map boost setpoint + flex adder + RAL boost override)
//!   - `ign` (`ip_iga_bas` / `ip_iga_bas_cmb_mod_cor` ignition timing flex adder)
//!   - `lambda` (`ip_lamb_bas_hpdi` / `ip_lamb_bas_mpi` lambda setpoint flex adder + RAL ceiling)
//!   - `mpi` (`ip_fac_opp_mpi_2_pls_1(_max)` MPI split factor flex adder)
//!   - `ign_temp_pos_fac` (`ip_iga_bas_temp_pos_fac` IAT ignition pull flex multiplier)

#![cfg_attr(target_os = "none", no_std)]

pub mod antilag;
pub mod cal;
pub mod flex;
pub mod nvm;
pub mod switch;

#[cfg(test)]
mod tests;

pub use antilag::{
    DEFAULT_RAL_BOOST_RPM_AXIS, DEFAULT_RAL_BOOST_TARGET_VS_RPM, DEFAULT_RAL_IGN_BASE_VS_EGT,
    DEFAULT_RAL_IGN_EGT_AXIS, RAL_BOOST_AXIS_LEN, RAL_EXIT_BRAKE, RAL_EXIT_CLUTCH, RAL_EXIT_EGT,
    RAL_EXIT_GEAR_OR_MENU, RAL_EXIT_NONE_OR_BUTTON, RAL_EXIT_OVERSPEED, RAL_EXIT_PEDAL_LIFT,
    RAL_EXIT_SPEED, RAL_EXIT_TIMEOUT, RAL_IGN_EGT_AXIS_LEN, RAL_MIL_BLINK_HALF_PERIOD_TICKS,
    RAL_PHASE_ACTIVE, RAL_PHASE_COOLDOWN, RAL_PHASE_IDLE, RAL_PHASE_RAMP_OUT,
    RAL_TRIGGER_CRUISE_RESUME, RAL_TRIGGER_CRUISE_SET, RalCal, RalInputs, RalState,
    apply_ral_lambda, apply_ral_put_sp, blend_ign_retard_q8, blend_u16_q8, compute_ral_ign_target,
    run_ral_iga, run_ral_mil, run_ral_mis_inh, run_ral_thr_post, run_ral_tqsp, step_ral_state,
};

pub use cal::{
    DEFAULT_ETH_AXIS, DEFAULT_LINEAR_WEIGHT, DEFAULT_TACH_STEP_RAW, DEFAULT_UNITY_WEIGHT,
    FLEX_IGN_LEN, FLEX_IGN_X_LEN, FLEX_IGN_Y_LEN, FLEX_IGN_ZERO_OFFSET, FLEX_LAMBDA_LEN,
    FLEX_MPI_LEN, FLEX_MPI_ZERO_OFFSET, FLEX_NUM_WEIGHTS, FLEX_U16_ZERO_OFFSET,
    FLEX_WEIGHT_AXIS_LEN, FLEX_WEIGHT_UNITY, FlexFuelCal, FlexFuelState, FlexMapEnables,
    MultiMapCal, MultiMapState, NUM_MAPS, NVM_SLOT_U16_INDEX, NVM_TAG_MASK, NVM_TAG_VALUE,
    PUT_SP_DEFAULT_4000_HPA_RAW, PUT_SP_X_LEN, PUT_SP_Y_LEN, STATE_MAGIC, StateCell,
    TRIGGER_CRUISE_CANCEL, TRIGGER_CRUISE_RESUME, WEIGHT_IGN, WEIGHT_IGN_TEMP_FAC, WEIGHT_LAMBDA,
    WEIGHT_MPI, WEIGHT_PUT_SP, ensure_state_initialized,
};
pub use flex::{
    apply_flex_ign, apply_flex_ign_temp_fac, apply_flex_lambda, apply_flex_mpi,
    evaluate_map_put_sp, run_ign_lookup, run_ign_temp_fac_lookup, run_lambda_lookup,
    run_mpi_lookup, run_put_sp_lookup, update_flex_weights,
};
pub use nvm::{
    nvm_load_state, nvm_reset_state, nvm_store_state, run_nvm_load, run_nvm_reset, run_nvm_store,
};
pub use switch::{
    SwitchInputs, VLC_STATE_ACTIVE_CONTROL, run_cruise_task, run_tach_display, step_switch_state,
    tach_override_value,
};

use simos18::targets::ActiveTarget;

/// Exported `CAL_CAVE` calibration table block (`PFLASH1`).
#[cfg_attr(target_os = "none", unsafe(link_section = ".cal_cave"))]
#[unsafe(no_mangle)]
pub static MULTIMAP_CAL: MultiMapCal = MultiMapCal::default_cal();

/// Exported `PATCH_RAM` runtime state block (`DSPR`, `NOLOAD`).
#[cfg_attr(target_os = "none", unsafe(link_section = ".patch_ram"))]
#[unsafe(no_mangle)]
pub static MULTIMAP_STATE: StateCell = StateCell::new(MultiMapState::zeroed());

// ============================================================================
// TriCore TC1791 `extern "C"` Hook Entry Points (`KEEP(*(.text.scoom_*))`)
// ============================================================================

#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_mm_nvm_load(nvm_buf: *const u16) {
    unsafe { run_nvm_load::<ActiveTarget>(MULTIMAP_STATE.get(), &raw const MULTIMAP_CAL, nvm_buf) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_mm_nvm_store(nvm_buf: *mut u16) {
    unsafe {
        run_nvm_store::<ActiveTarget>(MULTIMAP_STATE.get(), &raw const MULTIMAP_CAL, nvm_buf)
    };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_mm_nvm_reset() {
    unsafe { run_nvm_reset::<ActiveTarget>(MULTIMAP_STATE.get(), &raw const MULTIMAP_CAL) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_mm_cruise_task() {
    unsafe { run_cruise_task::<ActiveTarget>(MULTIMAP_STATE.get(), &raw const MULTIMAP_CAL) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_mm_tach_display() {
    unsafe { run_tach_display::<ActiveTarget>(MULTIMAP_STATE.get(), &raw const MULTIMAP_CAL) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_mm_put_sp_lookup(
    stock_map_ptr: *const u16,
    x_dist: *const u8,
    y_dist: *const u8,
) -> u32 {
    unsafe {
        run_put_sp_lookup::<ActiveTarget>(
            MULTIMAP_STATE.get(),
            &raw const MULTIMAP_CAL,
            stock_map_ptr,
            x_dist,
            y_dist,
        )
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_mm_ign_lookup(
    stock_map_ptr: *const u8,
    x_dist: *const u8,
    y_dist: *const u8,
) -> u32 {
    unsafe {
        run_ign_lookup::<ActiveTarget>(
            MULTIMAP_STATE.get(),
            &raw const MULTIMAP_CAL,
            stock_map_ptr,
            x_dist,
            y_dist,
        )
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_mm_lambda_lookup(
    stock_map_ptr: *const u16,
    x_dist: *const u8,
    y_dist: *const u8,
) -> u32 {
    unsafe {
        run_lambda_lookup::<ActiveTarget>(
            MULTIMAP_STATE.get(),
            &raw const MULTIMAP_CAL,
            stock_map_ptr,
            x_dist,
            y_dist,
        )
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_mm_mpi_lookup(
    stock_map_ptr: *const u8,
    x_dist: *const u8,
    y_dist: *const u8,
) -> u32 {
    unsafe {
        run_mpi_lookup::<ActiveTarget>(
            MULTIMAP_STATE.get(),
            &raw const MULTIMAP_CAL,
            stock_map_ptr,
            x_dist,
            y_dist,
        )
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_mm_ign_temp_fac_lookup(
    stock_map_ptr: *const u8,
    x_axis_ptr: *const u8,
    y_axis_ptr: *const u16,
    x_u8_zext: u32,
    y_u16_zext: u32,
) -> u32 {
    unsafe {
        run_ign_temp_fac_lookup::<ActiveTarget>(
            MULTIMAP_STATE.get(),
            &raw const MULTIMAP_CAL,
            stock_map_ptr,
            x_axis_ptr,
            y_axis_ptr,
            x_u8_zext,
            y_u16_zext,
        )
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_mm_ral_tqsp() {
    unsafe { run_ral_tqsp::<ActiveTarget>(MULTIMAP_STATE.get(), &raw const MULTIMAP_CAL) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_mm_ral_thr_post() {
    unsafe { run_ral_thr_post::<ActiveTarget>(MULTIMAP_STATE.get(), &raw const MULTIMAP_CAL) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_mm_ral_iga() {
    unsafe { run_ral_iga::<ActiveTarget>(MULTIMAP_STATE.get(), &raw const MULTIMAP_CAL) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_mm_ral_mis_inh() {
    unsafe { run_ral_mis_inh::<ActiveTarget>(MULTIMAP_STATE.get(), &raw const MULTIMAP_CAL) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_mm_ral_mil() {
    unsafe { run_ral_mil::<ActiveTarget>(MULTIMAP_STATE.get(), &raw const MULTIMAP_CAL) };
}

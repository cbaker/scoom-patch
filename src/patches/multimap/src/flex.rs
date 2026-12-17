//! Flex-fuel ethanol weighting and core tuning adder channels (`put_sp`, `ign`, `lambda`,
//! `torque_max`, `mpi`, and `ign_temp_pos_fac`).
//!
//! Flex-fuel weighting and adder model:
//! - Ethanol content (`fac_afu_ratio`, `u8`, `0..=128` -> `0%..=100%`) is mapped through
//!   6 independent 8-point Q7 (`128 == 1.0x`) weight curves on every 10 ms tick.
//! - Each of the 5 map slots has independent per-channel enable flags (`FlexMapEnables`).
//! - Signed adder tables use offset-binary encoding (`0x8000` for `u16`, `95` for ignition `u8`,
//!   `128` for MPI `u8`), scaled by `(signed_adder * weight) / 128` (truncated toward zero).

use crate::cal::{
    FLEX_IGN_ZERO_OFFSET, FLEX_MPI_ZERO_OFFSET, FLEX_NUM_WEIGHTS, FLEX_U16_ZERO_OFFSET,
    MultiMapCal, MultiMapState, NUM_MAPS, WEIGHT_IGN, WEIGHT_IGN_TEMP_FAC, WEIGHT_LAMBDA,
    WEIGHT_MPI, WEIGHT_PUT_SP, WEIGHT_TORQUE, ensure_state_initialized,
};
use core::ptr::{read_volatile, write_volatile};
use simos18::cal::{lookup_1d_u8_volatile, lookup_2d_u16_volatile};
use simos18::signals::{
    AxisLookupAsw, EngineSignals, FlexFuelAsw, FlexFuelSignals, Map2dLookupAsw, MultiMapSignals,
};

/// Scale a signed delta by a Q7 unsigned weight (`0..=255`, `128 = 1.0x`), truncating toward zero.
#[inline(always)]
pub const fn scale_signed_q7(delta: i32, weight_q7: u8) -> i32 {
    (delta * (weight_q7 as i32)) / 128
}

/// Saturate an `i32` into `u16` (`0..=65535`).
#[inline(always)]
const fn sat_u16(val: i32) -> u16 {
    if val <= 0 {
        0
    } else if val >= u16::MAX as i32 {
        u16::MAX
    } else {
        val as u16
    }
}

/// Saturate an `i32` into `u8` (`0..=255`).
#[inline(always)]
const fn sat_u8(val: i32) -> u8 {
    if val <= 0 {
        0
    } else if val >= u8::MAX as i32 {
        u8::MAX
    } else {
        val as u8
    }
}

/// Refresh all 6 Q7 flex-fuel weights in `state.flex.weights` from live `ethanol_ratio` (`0..=128`).
pub unsafe fn update_flex_weights(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
    ethanol_ratio: u8,
) {
    let _ = unsafe { ensure_state_initialized(state, cal) };
    unsafe { write_volatile(&raw mut (*state).flex.ethanol_ratio, ethanol_ratio) };

    let eth_axis = unsafe { &raw const (*cal).flex.eth_axis };
    let mut ch = 0usize;
    while ch < FLEX_NUM_WEIGHTS {
        let curve = unsafe { (&raw const (*cal).flex.weights[0]).add(ch) };
        let w = lookup_1d_u8_volatile(eth_axis, curve, ethanol_ratio);
        unsafe { write_volatile((&raw mut (*state).flex.weights[0]).add(ch), w) };
        ch += 1;
    }
}

/// Evaluate the active map's 2D `(X = N, Y = gear)` `put_sp` setpoint + flex-fuel adder,
/// then cap `stock_put_sp` so part-throttle and stock protection limits remain intact.
pub unsafe fn evaluate_map_put_sp(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
    stock_put_sp: u16,
    rpm_n: u16,
    gear: u8,
) -> u16 {
    let (active_map, _) = unsafe { ensure_state_initialized(state, cal) };
    let map_idx = (active_map as usize).min(NUM_MAPS - 1);

    let x_axis = unsafe { &raw const (*cal).put_sp_x_n_rpm };
    let y_axis = unsafe { &raw const (*cal).put_sp_y_gear };
    let table = unsafe { (&raw const (*cal).put_sp_maps[0]).add(map_idx) };

    let mut map_put_sp = lookup_2d_u16_volatile(x_axis, y_axis, table, rpm_n, gear as u16) as i32;

    let flex_en = unsafe {
        read_volatile(&raw const (*(&raw const (*cal).flex.map_enables[0]).add(map_idx)).put_sp)
    };
    let flex_delta = if flex_en != 0 {
        let adder_table = unsafe { &raw const (*cal).flex.put_sp_adder };
        let raw_adder = lookup_2d_u16_volatile(x_axis, y_axis, adder_table, rpm_n, gear as u16);
        let weight = unsafe { read_volatile(&raw const (*state).flex.weights[WEIGHT_PUT_SP]) };
        let signed = (raw_adder as i32) - (FLEX_U16_ZERO_OFFSET as i32);
        scale_signed_q7(signed, weight)
    } else {
        0
    };

    map_put_sp += flex_delta;
    let effective_map_put_sp = sat_u16(map_put_sp);

    unsafe {
        write_volatile(&raw mut (*state).last_map_put_sp, effective_map_put_sp);
        write_volatile(
            &raw mut (*state).flex.last_put_sp_delta,
            flex_delta.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
        );
    }

    stock_put_sp.min(effective_map_put_sp)
}

/// Apply the weighted flex-fuel ignition adder (`offset 95`, `0.375 deg/LSB`) to `stock_ign`.
pub unsafe fn apply_flex_ign(
    state: *mut MultiMapState,
    stock_ign: u8,
    raw_flex_ign_adder: u8,
    flex_enabled: bool,
) -> u8 {
    let delta = if flex_enabled {
        let weight = unsafe { read_volatile(&raw const (*state).flex.weights[WEIGHT_IGN]) };
        let signed = (raw_flex_ign_adder as i32) - (FLEX_IGN_ZERO_OFFSET as i32);
        scale_signed_q7(signed, weight)
    } else {
        0
    };

    let diag = sat_u8(delta + (FLEX_IGN_ZERO_OFFSET as i32));
    unsafe { write_volatile(&raw mut (*state).flex.last_ign_adder, diag) };

    sat_u8((stock_ign as i32) + delta)
}

/// Apply the weighted flex-fuel lambda adder (`offset 32768`) to `stock_lambda`.
pub unsafe fn apply_flex_lambda(
    state: *mut MultiMapState,
    stock_lambda: u16,
    raw_flex_lambda_adder: u16,
    flex_enabled: bool,
) -> u16 {
    let delta = if flex_enabled {
        let weight = unsafe { read_volatile(&raw const (*state).flex.weights[WEIGHT_LAMBDA]) };
        let signed = (raw_flex_lambda_adder as i32) - (FLEX_U16_ZERO_OFFSET as i32);
        scale_signed_q7(signed, weight)
    } else {
        0
    };

    unsafe {
        write_volatile(
            &raw mut (*state).flex.last_lambda_delta,
            delta.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
        );
    }

    sat_u16((stock_lambda as i32) + delta)
}

/// Apply the weighted unsigned flex-fuel max-torque adder to `stock_torque`.
pub unsafe fn apply_flex_torque(
    state: *mut MultiMapState,
    stock_torque: u16,
    raw_flex_torque_adder: u16,
    flex_enabled: bool,
) -> u16 {
    let delta = if flex_enabled {
        let weight = unsafe { read_volatile(&raw const (*state).flex.weights[WEIGHT_TORQUE]) };
        (((raw_flex_torque_adder as u32) * (weight as u32)) >> 7) as i32
    } else {
        0
    };

    unsafe { write_volatile(&raw mut (*state).flex.last_torque_delta, sat_u16(delta)) };

    sat_u16((stock_torque as i32) + delta)
}

/// Apply the weighted flex-fuel MPI split factor adder (`offset 128`, 2x step) to `stock_mpi`.
pub unsafe fn apply_flex_mpi(
    state: *mut MultiMapState,
    stock_mpi: u8,
    raw_flex_mpi_adder: u8,
    flex_enabled: bool,
) -> u8 {
    let delta = if flex_enabled {
        let weight = unsafe { read_volatile(&raw const (*state).flex.weights[WEIGHT_MPI]) };
        let signed = (raw_flex_mpi_adder as i32) - (FLEX_MPI_ZERO_OFFSET as i32);
        scale_signed_q7(signed, weight)
    } else {
        0
    };

    let diag = sat_u8(delta + (FLEX_MPI_ZERO_OFFSET as i32));
    unsafe { write_volatile(&raw mut (*state).flex.last_mpi_adder, diag) };

    // Apply 2x step so signed `-128..+127` spans the full `-256..+254` factor range.
    sat_u8((stock_mpi as i32) + (delta * 2))
}

/// Apply the Q7 flex-fuel multiplier to `ip_iga_bas_temp_pos_fac` (`stock_fac`).
pub unsafe fn apply_flex_ign_temp_fac(
    state: *mut MultiMapState,
    stock_fac: u8,
    flex_enabled: bool,
) -> u8 {
    let out = if flex_enabled {
        let weight =
            unsafe { read_volatile(&raw const (*state).flex.weights[WEIGHT_IGN_TEMP_FAC]) };
        sat_u8((((stock_fac as u32) * (weight as u32)) >> 7) as i32)
    } else {
        stock_fac
    };

    unsafe { write_volatile(&raw mut (*state).flex.last_ign_temp_fac, out) };
    out
}

// ============================================================================
// Target-Generic Hook Runners
// ============================================================================

/// Target-generic `put_sp` 2D lookup hook (`X = N`, `Y = gear`) + flex-fuel adder.
#[inline(always)]
pub unsafe fn run_put_sp_lookup<T: EngineSignals + MultiMapSignals + Map2dLookupAsw>(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
    stock_map_ptr: *const u16,
    x_dist: *const u8,
    y_dist: *const u8,
) -> u32 {
    let stock_put_sp = unsafe { T::srv_map_2d_lookup_u16(stock_map_ptr, x_dist, y_dist) };
    let rpm_n = unsafe { T::read_engine_speed_n() };
    let gear = unsafe { T::read_actual_gear() };
    unsafe { evaluate_map_put_sp(state, cal, stock_put_sp, rpm_n, gear) as u32 }
}

/// Target-generic ignition 2D `u8` lookup hook (`0x8089B486`, `0x8089B4E8`) + flex-fuel adder.
#[inline(always)]
pub unsafe fn run_ign_lookup<T: EngineSignals + FlexFuelSignals + AxisLookupAsw + FlexFuelAsw>(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
    stock_map_ptr: *const u8,
    x_dist: *const u8,
    y_dist: *const u8,
) -> u32 {
    let stock_ign = unsafe { T::srv_map_2d_lookup_u8(stock_map_ptr, x_dist, y_dist) };
    let (active_map, _) = unsafe { ensure_state_initialized(state, cal) };
    let map_idx = (active_map as usize).min(NUM_MAPS - 1);
    let flex_en = unsafe {
        read_volatile(&raw const (*(&raw const (*cal).flex.map_enables[0]).add(map_idx)).ign)
    } != 0;

    let raw_adder = if flex_en {
        let mut n_dist = [0u8; 4];
        let mut maf_dist = [0u8; 4];
        let rpm_n = unsafe { T::read_engine_speed_n() };
        let maf = unsafe { T::read_ign_load_maf() };
        unsafe {
            T::srv_axis_lookup_u16(T::IGN_N_AXIS_ADDR as *const u16, n_dist.as_mut_ptr(), rpm_n);
            T::srv_axis_lookup_u16(
                T::IGN_MAF_AXIS_ADDR as *const u16,
                maf_dist.as_mut_ptr(),
                maf,
            );
            T::srv_map_2d_lookup_u8(
                &raw const (*cal).flex.ign_adder[0],
                n_dist.as_ptr(),
                maf_dist.as_ptr(),
            )
        }
    } else {
        FLEX_IGN_ZERO_OFFSET
    };

    unsafe { apply_flex_ign(state, stock_ign, raw_adder, flex_en) as u32 }
}

/// Target-generic lambda 2D `u16` lookup hook (`0x800AE1BC`, `0x800AE1D2`) + flex-fuel adder.
#[inline(always)]
pub unsafe fn run_lambda_lookup<T: Map2dLookupAsw>(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
    stock_map_ptr: *const u16,
    x_dist: *const u8,
    y_dist: *const u8,
) -> u32 {
    let stock_lambda = unsafe { T::srv_map_2d_lookup_u16(stock_map_ptr, x_dist, y_dist) };
    let (active_map, _) = unsafe { ensure_state_initialized(state, cal) };
    let map_idx = (active_map as usize).min(NUM_MAPS - 1);
    let flex_en = unsafe {
        read_volatile(&raw const (*(&raw const (*cal).flex.map_enables[0]).add(map_idx)).lambda)
    } != 0;

    let raw_adder = if flex_en {
        unsafe { T::srv_map_2d_lookup_u16(&raw const (*cal).flex.lambda_adder[0], x_dist, y_dist) }
    } else {
        FLEX_U16_ZERO_OFFSET
    };

    unsafe { apply_flex_lambda(state, stock_lambda, raw_adder, flex_en) as u32 }
}

/// Target-generic max clutch torque 2D `u16` lookup hook (`0x801E89B2`) + flex-fuel adder.
#[inline(always)]
pub unsafe fn run_torque_lookup<T: Map2dLookupAsw>(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
    stock_map_ptr: *const u16,
    x_dist: *const u8,
    y_dist: *const u8,
) -> u32 {
    let stock_tq = unsafe { T::srv_map_2d_lookup_u16(stock_map_ptr, x_dist, y_dist) };
    let (active_map, _) = unsafe { ensure_state_initialized(state, cal) };
    let map_idx = (active_map as usize).min(NUM_MAPS - 1);
    let flex_en = unsafe {
        read_volatile(&raw const (*(&raw const (*cal).flex.map_enables[0]).add(map_idx)).torque)
    } != 0;

    let raw_adder = if flex_en {
        unsafe { T::srv_map_2d_lookup_u16(&raw const (*cal).flex.torque_adder[0], x_dist, y_dist) }
    } else {
        0
    };

    unsafe { apply_flex_torque(state, stock_tq, raw_adder, flex_en) as u32 }
}

/// Target-generic MPI split factor 2D `u8` lookup hook (`0x800960D0`, `0x80096114`) + flex-fuel adder.
#[inline(always)]
pub unsafe fn run_mpi_lookup<T: FlexFuelAsw>(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
    stock_map_ptr: *const u8,
    x_dist: *const u8,
    y_dist: *const u8,
) -> u32 {
    let stock_mpi = unsafe { T::srv_map_2d_lookup_u8(stock_map_ptr, x_dist, y_dist) };
    let (active_map, _) = unsafe { ensure_state_initialized(state, cal) };
    let map_idx = (active_map as usize).min(NUM_MAPS - 1);
    let flex_en = unsafe {
        read_volatile(&raw const (*(&raw const (*cal).flex.map_enables[0]).add(map_idx)).mpi)
    } != 0;

    let raw_adder = if flex_en {
        unsafe { T::srv_map_2d_lookup_u8(&raw const (*cal).flex.mpi_adder[0], x_dist, y_dist) }
    } else {
        FLEX_MPI_ZERO_OFFSET
    };

    unsafe { apply_flex_mpi(state, stock_mpi, raw_adder, flex_en) as u32 }
}

/// Target-generic `ip_iga_bas_temp_pos_fac` lookup hook (`0x801C396A`) + flex-fuel weight multiplier.
#[inline(always)]
pub unsafe fn run_ign_temp_fac_lookup<T: FlexFuelAsw>(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
    stock_map_ptr: *const u8,
    x_axis_ptr: *const u8,
    y_axis_ptr: *const u16,
    x_u8_zext: u32,
    y_u16_zext: u32,
) -> u32 {
    let stock_fac = unsafe {
        T::srv_axis_map_2d_lookup_u8(stock_map_ptr, x_axis_ptr, y_axis_ptr, x_u8_zext, y_u16_zext)
    };
    let (active_map, _) = unsafe { ensure_state_initialized(state, cal) };
    let map_idx = (active_map as usize).min(NUM_MAPS - 1);
    let flex_en = unsafe {
        read_volatile(
            &raw const (*(&raw const (*cal).flex.map_enables[0]).add(map_idx)).ign_temp_fac,
        )
    } != 0;

    unsafe { apply_flex_ign_temp_fac(state, stock_fac, flex_en) as u32 }
}

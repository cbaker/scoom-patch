//! Calibration (`CAL_CAVE`) and runtime scratch-RAM (`PATCH_RAM`) layouts for `multimap`.

use crate::antilag::{RalCal, RalState, reset_ral_state};
use core::ptr::{read_volatile, write_volatile};
use simos18::cal::Q7_UNITY;
use simos18::state::PatchStateCell;

/// Maximum number of calibration map slots compiled into `CAL_CAVE` (Maps 1..=5).
pub const NUM_MAPS: usize = 5;
/// Number of engine-speed (`N`, RPM) X-axis breakpoints for `put_sp`.
pub const PUT_SP_X_LEN: usize = 12;
/// Number of gear (`0..=7`) Y-axis breakpoints for `put_sp`.
pub const PUT_SP_Y_LEN: usize = 8;

/// Number of breakpoints in the shared ethanol-content weight axis (`0%..=100%`).
pub const FLEX_WEIGHT_AXIS_LEN: usize = 8;
/// Number of independent flex-fuel weighting channels (`put_sp`, `ign`, `lambda`, `mpi`, `ign_temp_fac`).
pub const FLEX_NUM_WEIGHTS: usize = 5;

/// Flex-fuel 2D table sizes matching OEM Simos 18.1 (`SC800S50`) / 18.10 (`SCGA050`) map dimensions.
pub const FLEX_LAMBDA_LEN: usize = 12 * 8; // 96 x u16 (192 B), `ip_lamb_bas_hpdi/mpi`
/// Stock ignition `N` axis length (`16` on Simos 18.1 `S50`, `18` on Simos 18.10 `A05`).
#[cfg(feature = "target-a05")]
pub const FLEX_IGN_X_LEN: usize = 18;
/// Stock ignition `N` axis length (`16` on Simos 18.1 `S50`, `18` on Simos 18.10 `A05`).
#[cfg(not(feature = "target-a05"))]
pub const FLEX_IGN_X_LEN: usize = 16;
pub const FLEX_IGN_Y_LEN: usize = 16;
pub const FLEX_IGN_LEN: usize = FLEX_IGN_X_LEN * FLEX_IGN_Y_LEN; // 256 B (S50) / 288 B (A05)
pub const FLEX_MPI_LEN: usize = 8 * 10; // 80 x u8 (80 B), `ip_fac_opp_mpi_2_pls_1(_max)`

/// Weight channel indices inside `FlexFuelCal::weights` and `FlexFuelState::weights`.
pub const WEIGHT_PUT_SP: usize = 0;
pub const WEIGHT_IGN: usize = 1;
pub const WEIGHT_LAMBDA: usize = 2;
pub const WEIGHT_MPI: usize = 3;
pub const WEIGHT_IGN_TEMP_FAC: usize = 4;

/// Neutral/zero-delta raw values for offset-binary flex adder tables.
pub const FLEX_U16_ZERO_OFFSET: u16 = 0x8000; // 32768 -> 0.0 hPa / 0.0 lambda
pub const FLEX_IGN_ZERO_OFFSET: u8 = 95; // 0x5F -> 0.0 deg (`0.375 deg/LSB`)
pub const FLEX_MPI_ZERO_OFFSET: u8 = 128; // 0x80 -> 0.0 split factor
/// Q7 unity weight (`128 == 1.0x`), re-exported from `simos18::cal::Q7_UNITY`.
pub const FLEX_WEIGHT_UNITY: u8 = Q7_UNITY;

/// Default ethanol-content axis breakpoints (`fac_afu_ratio`, `128 == 100%`):
/// `[0%, 15%, 30%, 45%, 60%, 75%, 90%, 100%]`.
pub const DEFAULT_ETH_AXIS: [u8; FLEX_WEIGHT_AXIS_LEN] = [0, 19, 38, 58, 77, 96, 115, 128];

/// Default linear 0% -> 100% weight curve (`0..=128` in Q7).
pub const DEFAULT_LINEAR_WEIGHT: [u8; FLEX_WEIGHT_AXIS_LEN] = [0, 19, 38, 58, 77, 96, 115, 128];

/// Default unity 1.0x weight curve (`128` across all ethanol levels) for `ign_temp_pos_fac`.
pub const DEFAULT_UNITY_WEIGHT: [u8; FLEX_WEIGHT_AXIS_LEN] =
    [FLEX_WEIGHT_UNITY; FLEX_WEIGHT_AXIS_LEN];

/// Default non-limiting `put_sp` ceiling (`4000.0 hPa` * `12.060177 LSB/hPa` = `48241`).
pub const PUT_SP_DEFAULT_4000_HPA_RAW: u16 = 48_241;
/// Default MQB tachometer step per map slot (`NDispOptm_n_VW`, `0.25 RPM/LSB` + gauge offset ≈ 1000 RPM).
pub const DEFAULT_TACH_STEP_RAW: u16 = 4_064;

/// Magic word guarding uninitialized `(NOLOAD)` DSPR `.patch_ram` on cold boot (`"SCMM"`).
pub const STATE_MAGIC: u32 = 0x5343_4D4D;

/// `u16` index (`+40` bytes) inside the stock 104-byte NVM block (`0..=39` bytes used by stock).
pub const NVM_SLOT_U16_INDEX: usize = 20;
/// Upper-byte validity tag written alongside `active_map` in NVM (`0xA500 | slot`).
pub const NVM_TAG_MASK: u16 = 0xFF00;
pub const NVM_TAG_VALUE: u16 = 0xA500;

/// Menu entry trigger selection (`MultiMapCal::switch_trigger`).
pub const TRIGGER_CRUISE_CANCEL: u8 = 0;
pub const TRIGGER_CRUISE_RESUME: u8 = 1;

/// Per-map flex-fuel channel enable flags (`5` bytes per map slot; `0` = disabled, non-zero = enabled).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlexMapEnables {
    pub put_sp: u8,
    pub ign: u8,
    pub lambda: u8,
    pub mpi: u8,
    pub ign_temp_fac: u8,
}

impl FlexMapEnables {
    pub const fn disabled() -> Self {
        Self {
            put_sp: 0,
            ign: 0,
            lambda: 0,
            mpi: 0,
            ign_temp_fac: 0,
        }
    }

    pub const fn all_enabled() -> Self {
        Self {
            put_sp: 1,
            ign: 1,
            lambda: 1,
            mpi: 1,
            ign_temp_fac: 1,
        }
    }
}

/// Flash-resident (`CAL_CAVE`) flex-fuel calibration block (`794` B on S50, `826` B on A05, zero padding).
///
/// All `u16` tables are grouped first for strict 2-byte alignment with zero hidden padding.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlexFuelCal {
    /// 2D `put_sp` flex adder (`[gear_y][rpm_x]`, signed offset `32768`, `12.060177 LSB/hPa`).
    pub put_sp_adder: [[u16; PUT_SP_X_LEN]; PUT_SP_Y_LEN],
    /// 2D lambda setpoint flex adder (`12 x 8` matching `ip_lamb_bas_hpdi/mpi`, signed offset `32768`).
    pub lambda_adder: [u16; FLEX_LAMBDA_LEN],
    /// 2D ignition timing flex adder (`16 x 16` S50 / `18 x 16` A05 on stock `N x MAF` axes, signed offset `95`).
    pub ign_adder: [u8; FLEX_IGN_LEN],
    /// 2D MPI split factor flex adder (`8 x 10` matching `ip_fac_opp_mpi_2_pls_1`, signed offset `128`, 2x step).
    pub mpi_adder: [u8; FLEX_MPI_LEN],
    /// Shared 8-point ethanol content X-axis (`fac_afu_ratio`, `0..=128` -> `0%..=100%`).
    pub eth_axis: [u8; FLEX_WEIGHT_AXIS_LEN],
    /// Per-channel 8-point ethanol-to-weight curves (`Q7`: `0 = 0.0`, `128 = 1.0`, `255 ≈ 1.992`).
    /// Indexed by `WEIGHT_PUT_SP..=WEIGHT_IGN_TEMP_FAC`.
    pub weights: [[u8; FLEX_WEIGHT_AXIS_LEN]; FLEX_NUM_WEIGHTS],
    /// Per-map flex-fuel enable matrix (`[map_slot]`).
    pub map_enables: [FlexMapEnables; NUM_MAPS],
    /// Explicit trailing alignment byte so `FlexFuelCal` has even size with zero hidden padding.
    pub _reserved: u8,
}

impl FlexFuelCal {
    #[inline(always)]
    pub const fn default_cal() -> Self {
        Self {
            put_sp_adder: [[FLEX_U16_ZERO_OFFSET; PUT_SP_X_LEN]; PUT_SP_Y_LEN],
            lambda_adder: [FLEX_U16_ZERO_OFFSET; FLEX_LAMBDA_LEN],
            ign_adder: [FLEX_IGN_ZERO_OFFSET; FLEX_IGN_LEN],
            mpi_adder: [FLEX_MPI_ZERO_OFFSET; FLEX_MPI_LEN],
            eth_axis: DEFAULT_ETH_AXIS,
            weights: [
                DEFAULT_LINEAR_WEIGHT, // WEIGHT_PUT_SP
                DEFAULT_LINEAR_WEIGHT, // WEIGHT_IGN
                DEFAULT_LINEAR_WEIGHT, // WEIGHT_LAMBDA
                DEFAULT_LINEAR_WEIGHT, // WEIGHT_MPI
                DEFAULT_UNITY_WEIGHT,  // WEIGHT_IGN_TEMP_FAC (1.0x = stock)
            ],
            map_enables: [FlexMapEnables::disabled(); NUM_MAPS],
            _reserved: 0,
        }
    }
}

/// Flash-resident (`CAL_CAVE`) calibration block for `multimap` (`1896` B S50 / `1928` B A05, zero padding).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MultiMapCal {
    /// Number of enabled maps (`1..=5`, default `5`).
    pub map_count: u8,
    /// Fallback/initial map index (`0..map_count - 1`, default `0` = Map 1).
    pub default_map: u8,
    /// Menu entry trigger (`0` = Cruise Cancel, `1` = Cruise Resume).
    pub switch_trigger: u8,
    /// Button debounce threshold in 10 ms ticks (default `5` = 50 ms).
    pub debounce_ticks: u8,
    /// Entry hold duration in 10 ms ticks (default `200` = 2.0 s).
    pub enter_hold_ticks: u16,
    /// Menu auto-commit timeout in 10 ms ticks (default `300` = 3.0 s).
    pub menu_timeout_ticks: u16,
    /// Cluster tachometer step per 1-based map slot (`NDispOptm_n_VW`, default `4064` ≈ 1000 RPM).
    pub tach_step_raw: u16,
    /// Shared 12-point X axis: engine speed `N` in RPM (`1.0 RPM/LSB`).
    pub put_sp_x_n_rpm: [u16; PUT_SP_X_LEN],
    /// Shared 8-point Y axis: actual `gear` (`0..=7`, `1.0 gear/LSB`).
    pub put_sp_y_gear: [u16; PUT_SP_Y_LEN],
    /// Per-map 2D `put_sp` setpoint tables (`[map][gear_y][rpm_x]`, `12.060177 LSB/hPa`).
    pub put_sp_maps: [[[u16; PUT_SP_X_LEN]; PUT_SP_Y_LEN]; NUM_MAPS],
    /// Flex-fuel weight curves, per-map enable flags, and core adder tables.
    pub flex: FlexFuelCal,
    /// Quiet non-SCC rolling antilag calibration parameters and curves.
    pub ral: RalCal,
}

impl MultiMapCal {
    #[inline(always)]
    pub const fn default_cal() -> Self {
        Self {
            map_count: NUM_MAPS as u8,
            default_map: 0,
            switch_trigger: TRIGGER_CRUISE_CANCEL,
            debounce_ticks: 5,
            enter_hold_ticks: 200,
            menu_timeout_ticks: 300,
            tach_step_raw: DEFAULT_TACH_STEP_RAW,
            put_sp_x_n_rpm: [
                2000, 2500, 3000, 3500, 4000, 4500, 5000, 5500, 6000, 6500, 7000, 7500,
            ],
            put_sp_y_gear: [0, 1, 2, 3, 4, 5, 6, 7],
            put_sp_maps: [[[PUT_SP_DEFAULT_4000_HPA_RAW; PUT_SP_X_LEN]; PUT_SP_Y_LEN]; NUM_MAPS],
            flex: FlexFuelCal::default_cal(),
            ral: RalCal::default_cal(),
        }
    }
}

/// Runtime flex-fuel weights and diagnostic observables inside `PATCH_RAM` (`16` bytes, zero padding).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlexFuelState {
    /// Latest sampled `fac_afu_ratio` (`0..=128` -> `0%..=100%`).
    pub ethanol_ratio: u8,
    /// Computed Q7 weights (`0..=255`, `128 = 1.0x`) indexed by `WEIGHT_*`.
    pub weights: [u8; FLEX_NUM_WEIGHTS],
    /// Latest applied ignition flex adder (offset-95 diagnostic, `95` = 0 deg).
    pub last_ign_adder: u8,
    /// Latest applied MPI flex adder (offset-128 diagnostic, `128` = 0 factor).
    pub last_mpi_adder: u8,
    /// Latest applied `ip_iga_bas_temp_pos_fac` scaled output (diagnostic).
    pub last_ign_temp_fac: u8,
    /// Explicit alignment padding byte.
    pub _pad: u8,
    /// Latest applied `put_sp` flex delta (signed raw `12.060177 LSB/hPa`).
    pub last_put_sp_delta: i16,
    /// Latest applied lambda flex delta (signed raw).
    pub last_lambda_delta: i16,
    /// Reserved diagnostic halfword (keeps `FlexFuelState` 16 bytes / 4-byte aligned).
    pub _reserved: u16,
}

impl FlexFuelState {
    pub const fn zeroed() -> Self {
        Self {
            ethanol_ratio: 0,
            weights: [0, 0, 0, 0, FLEX_WEIGHT_UNITY],
            last_ign_adder: FLEX_IGN_ZERO_OFFSET,
            last_mpi_adder: FLEX_MPI_ZERO_OFFSET,
            last_ign_temp_fac: 0,
            _pad: 0,
            last_put_sp_delta: 0,
            last_lambda_delta: 0,
            _reserved: 0,
        }
    }
}

/// Uninitialized DSPR scratch-RAM state (`PATCH_RAM`, `60` bytes, 4-byte aligned, zero padding).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MultiMapState {
    /// `STATE_MAGIC` (`0x5343_4D4D`) once initialized.
    pub magic: u32,
    /// Active map slot (`0..map_count - 1`).
    pub active_map: u8,
    /// Candidate map slot previewed on tachometer while `menu_ticks > 0`.
    pub pending_map: u8,
    /// Increment button debounce state (`DEBOUNCE_LATCHED` while waiting for release).
    pub up_debounce: u8,
    /// Decrement button debounce state.
    pub down_debounce: u8,
    /// Immediate-confirm (`SET`) button debounce state.
    pub set_debounce: u8,
    /// `1` while the entry trigger is still held immediately after opening the menu.
    pub entry_latched: u8,
    /// 10 ms tick counter while holding the entry trigger prior to menu activation.
    pub enter_hold_count: u16,
    /// Remaining 10 ms ticks before auto-committing `pending_map` (`0` = menu closed).
    pub menu_ticks: u16,
    /// Latest per-map `(N, gear)` `put_sp` target lookup result (diagnostic RAM observable).
    pub last_map_put_sp: u16,
    /// Live flex-fuel weights and channel diagnostics.
    pub flex: FlexFuelState,
    /// Live quiet non-SCC rolling antilag controller state.
    pub ral: RalState,
}

impl MultiMapState {
    pub const fn zeroed() -> Self {
        Self {
            magic: 0,
            active_map: 0,
            pending_map: 0,
            up_debounce: 0,
            down_debounce: 0,
            set_debounce: 0,
            entry_latched: 0,
            enter_hold_count: 0,
            menu_ticks: 0,
            last_map_put_sp: 0,
            flex: FlexFuelState::zeroed(),
            ral: RalState::zeroed(),
        }
    }
}

/// Sync wrapper placing mutable patch state in `.patch_ram` without `static mut` references.
pub type StateCell = PatchStateCell<MultiMapState>;

#[inline(always)]
pub(crate) unsafe fn read_effective_map_count(cal: *const MultiMapCal) -> u8 {
    let raw = unsafe { read_volatile(&raw const (*cal).map_count) };
    if raw == 0 {
        1
    } else if raw > NUM_MAPS as u8 {
        NUM_MAPS as u8
    } else {
        raw
    }
}

#[inline(always)]
pub(crate) const fn clamp_map_slot(slot: u8, map_count: u8) -> u8 {
    if slot >= map_count {
        map_count.saturating_sub(1)
    } else {
        slot
    }
}

#[inline(always)]
pub(crate) unsafe fn read_default_map(cal: *const MultiMapCal, map_count: u8) -> u8 {
    let raw = unsafe { read_volatile(&raw const (*cal).default_map) };
    clamp_map_slot(raw, map_count)
}

/// Zero/neutral-initialize all flex-fuel runtime state fields in `.patch_ram`.
#[inline]
pub(crate) unsafe fn reset_flex_state(state: *mut MultiMapState) {
    unsafe {
        write_volatile(&raw mut (*state).flex.ethanol_ratio, 0);
        write_volatile(&raw mut (*state).flex.weights[WEIGHT_PUT_SP], 0);
        write_volatile(&raw mut (*state).flex.weights[WEIGHT_IGN], 0);
        write_volatile(&raw mut (*state).flex.weights[WEIGHT_LAMBDA], 0);
        write_volatile(&raw mut (*state).flex.weights[WEIGHT_MPI], 0);
        write_volatile(
            &raw mut (*state).flex.weights[WEIGHT_IGN_TEMP_FAC],
            FLEX_WEIGHT_UNITY,
        );
        write_volatile(&raw mut (*state).flex.last_ign_adder, FLEX_IGN_ZERO_OFFSET);
        write_volatile(&raw mut (*state).flex.last_mpi_adder, FLEX_MPI_ZERO_OFFSET);
        write_volatile(&raw mut (*state).flex.last_ign_temp_fac, 0);
        write_volatile(&raw mut (*state).flex._pad, 0);
        write_volatile(&raw mut (*state).flex.last_put_sp_delta, 0);
        write_volatile(&raw mut (*state).flex.last_lambda_delta, 0);
        write_volatile(&raw mut (*state).flex._reserved, 0);
    }
}

/// Initialize `state` deterministically if `.patch_ram` has not yet been initialized.
/// Always clamps `active_map` and `pending_map` to `< map_count`.
pub unsafe fn ensure_state_initialized(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
) -> (u8, u8) {
    let map_count = unsafe { read_effective_map_count(cal) };
    let magic = unsafe { read_volatile(&raw const (*state).magic) };
    if magic != STATE_MAGIC {
        let def_map = unsafe { read_default_map(cal, map_count) };
        unsafe {
            write_volatile(&raw mut (*state).active_map, def_map);
            write_volatile(&raw mut (*state).pending_map, def_map);
            write_volatile(&raw mut (*state).up_debounce, 0);
            write_volatile(&raw mut (*state).down_debounce, 0);
            write_volatile(&raw mut (*state).set_debounce, 0);
            write_volatile(&raw mut (*state).entry_latched, 0);
            write_volatile(&raw mut (*state).enter_hold_count, 0);
            write_volatile(&raw mut (*state).menu_ticks, 0);
            write_volatile(&raw mut (*state).last_map_put_sp, 0);
            reset_flex_state(state);
            reset_ral_state(state);
            write_volatile(&raw mut (*state).magic, STATE_MAGIC);
        }
        return (def_map, map_count);
    }

    let cur = clamp_map_slot(
        unsafe { read_volatile(&raw const (*state).active_map) },
        map_count,
    );
    unsafe { write_volatile(&raw mut (*state).active_map, cur) };
    (cur, map_count)
}

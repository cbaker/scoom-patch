//! Target-agnostic typed RAM variable descriptors and ASW capability traits.
//!
//! Patch crates should depend on these traits (resolved via `crate::targets::ActiveTarget`)
//! rather than importing box-code modules like `targets::s50` directly, so building the
//! same patch for `a05` or another ASW only requires `--target=<id>` and a per-target
//! `patch.<id>.json` manifest.

use crate::mmio;
use core::marker::PhantomData;

/// Types that support single-instruction volatile reads/writes on TriCore TC1791.
pub trait VolatileValue: Copy {
    unsafe fn read_at(addr: usize) -> Self;
    unsafe fn write_at(addr: usize, val: Self);
}

impl VolatileValue for u8 {
    #[inline(always)]
    unsafe fn read_at(addr: usize) -> Self {
        unsafe { mmio::read_u8(addr) }
    }
    #[inline(always)]
    unsafe fn write_at(addr: usize, val: Self) {
        unsafe { mmio::write_u8(addr, val) }
    }
}

impl VolatileValue for u16 {
    #[inline(always)]
    unsafe fn read_at(addr: usize) -> Self {
        unsafe { mmio::read_u16(addr) }
    }
    #[inline(always)]
    unsafe fn write_at(addr: usize, val: Self) {
        unsafe { mmio::write_u16(addr, val) }
    }
}

impl VolatileValue for i16 {
    #[inline(always)]
    unsafe fn read_at(addr: usize) -> Self {
        unsafe { mmio::read_i16(addr) }
    }
    #[inline(always)]
    unsafe fn write_at(addr: usize, val: Self) {
        unsafe { mmio::write_i16(addr, val) }
    }
}

impl VolatileValue for u32 {
    #[inline(always)]
    unsafe fn read_at(addr: usize) -> Self {
        unsafe { mmio::read_u32(addr) }
    }
    #[inline(always)]
    unsafe fn write_at(addr: usize, val: Self) {
        unsafe { mmio::write_u32(addr, val) }
    }
}

impl VolatileValue for f32 {
    #[inline(always)]
    unsafe fn read_at(addr: usize) -> Self {
        unsafe { mmio::read_f32(addr) }
    }
    #[inline(always)]
    unsafe fn write_at(addr: usize, val: Self) {
        unsafe { mmio::write_f32(addr, val) }
    }
}

/// Zero-cost read-only volatile RAM variable descriptor (`DSPR` or `LMU_RAM`).
///
/// Intentionally exposes no `.write()` method so stock ECU sensor/model signals
/// cannot be overwritten accidentally by patch code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoRamVar<T> {
    addr: usize,
    _ty: PhantomData<T>,
}

impl<T> RoRamVar<T> {
    #[inline(always)]
    pub const fn new(addr: usize) -> Self {
        Self {
            addr,
            _ty: PhantomData,
        }
    }

    #[inline(always)]
    pub const fn addr(self) -> usize {
        self.addr
    }
}

impl<T: VolatileValue> RoRamVar<T> {
    #[inline(always)]
    pub unsafe fn read(self) -> T {
        unsafe { T::read_at(self.addr) }
    }
}

/// Zero-cost read/write volatile RAM variable descriptor for verified writable RAM.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RwRamVar<T> {
    addr: usize,
    _ty: PhantomData<T>,
}

impl<T> RwRamVar<T> {
    #[inline(always)]
    pub const fn new(addr: usize) -> Self {
        Self {
            addr,
            _ty: PhantomData,
        }
    }

    #[inline(always)]
    pub const fn addr(self) -> usize {
        self.addr
    }
}

impl<T: VolatileValue> RwRamVar<T> {
    #[inline(always)]
    pub unsafe fn read(self) -> T {
        unsafe { T::read_at(self.addr) }
    }

    #[inline(always)]
    pub unsafe fn write(self, val: T) {
        unsafe { T::write_at(self.addr, val) }
    }
}

/// Stock Simos 18 / 18.10 1D `u16` axis search service function pointer type.
///
/// TriCore EABI: `(a4 = axis_ptr, a5 = distrib_out, d4 = x_u16_zext)`.
pub type SrvAxisLookupU16Fn =
    unsafe extern "C" fn(axis_ptr: *const u16, distrib_out: *mut u8, x_u16_zext: u32);

/// Stock Simos 18 / 18.10 2D `u16` bilinear map interpolation service function pointer type.
///
/// TriCore EABI: `(a4 = map_ptr, a5 = x_dist, a6 = y_dist) -> u16_zext in d2`.
pub type SrvMap2dLookupU16Fn =
    unsafe extern "C" fn(map_ptr: *const u16, x_dist: *const u8, y_dist: *const u8) -> u32;

/// Stock Simos 18 / 18.10 2D `u8` bilinear map interpolation service function pointer type.
///
/// TriCore EABI: `(a4 = map_ptr, a5 = x_dist, a6 = y_dist) -> u8_zext in d2`.
pub type SrvMap2dLookupU8Fn =
    unsafe extern "C" fn(map_ptr: *const u8, x_dist: *const u8, y_dist: *const u8) -> u32;

/// Stock Simos 18 / 18.10 combined `(u8 X-axis, u16 Y-axis)` 2D `u8` map lookup service.
///
/// TriCore EABI: `(a4 = map_ptr, a5 = x_axis_u8, a6 = y_axis_u16, d4 = x_u8_zext, d5 = y_u16_zext) -> u8_zext in d2`.
pub type SrvAxisMap2dLookupU8Fn = unsafe extern "C" fn(
    map_ptr: *const u8,
    x_axis_ptr: *const u8,
    y_axis_ptr: *const u16,
    x_u8_zext: u32,
    y_u16_zext: u32,
) -> u32;

/// Zero-argument stock periodic ASW task function pointer type.
pub type VoidTaskFn = unsafe extern "C" fn();

/// Stock NVM load callback (`a4 = nvm_block_buf: *const u16`).
pub type NvmLoadFn = unsafe extern "C" fn(nvm_buf: *const u16);

/// Stock NVM store callback (`a4 = nvm_block_buf: *mut u16`).
pub type NvmStoreFn = unsafe extern "C" fn(nvm_buf: *mut u16);

/// Stock CBOOT application/calibration block-validation routine function pointer type.
///
/// TriCore EABI: `(d4 = boot_arg: u32) -> u32 in d2` (`1` = all blocks valid, `0` = invalid).
pub type CbootValidateBlocksFn = unsafe extern "C" fn(boot_arg: u32) -> u32;

/// Stock ASW software-reset routine function pointer type.
///
/// TriCore EABI: `(d4 = reset_code: u32)`.
pub type SwResetFn = unsafe extern "C" fn(reset_code: u32);

/// Stock BSW PWM channel write routine (`bsw_pwm_set_duty` / `bsw_pwm_set_period`).
///
/// TriCore EABI: `(d4 = channel: u32, d5 = value: u32)`.
pub type BswPwmWriteFn = unsafe extern "C" fn(channel: u32, value: u32);

/// Core engine operating-point RAM signals shared across Simos 18 & 18.10 ASWs.
///
/// Whether a box stores these in `DSPR` (`0xD001xxxx` on Simos 18.1 `S50`) or
/// `LMU_RAM` (`0xB000xxxx` on Simos 18.10 `A05`), patches read them identically.
pub trait EngineSignals {
    /// `n` (`u16`) — Engine speed (RPM).
    const ENGINE_SPEED_N: RoRamVar<u16>;
    /// `put_sp` (`u16`) — Pressure upstream of throttle setpoint (`prs_up_thr` control).
    const PUT_SP: RoRamVar<u16>;

    #[inline(always)]
    unsafe fn read_engine_speed_n() -> u16 {
        unsafe { Self::ENGINE_SPEED_N.read() }
    }

    #[inline(always)]
    unsafe fn read_put_sp() -> u16 {
        unsafe { Self::PUT_SP.read() }
    }
}

/// Driver controls, gearbox state, and cluster tachometer RAM signals used by `multimap`.
pub trait MultiMapSignals {
    /// `gear` (`u8`) — Actual engaged gear (`0` = neutral, `1..=7` = forward gears).
    const ACTUAL_GEAR: RoRamVar<u8>;
    /// `lv_can_crus_down` (`u8`) — Cruise control `-` / `DOWN` button.
    const CRUISE_DOWN: RoRamVar<u8>;
    /// `lv_can_crus_main` (`u8`) — Cruise control main switch on.
    const CRUISE_MAIN: RoRamVar<u8>;
    /// `lv_can_crus_off` (`u8`) — Cruise control `CANCEL` / `OFF` switch.
    const CRUISE_OFF: RoRamVar<u8>;
    /// `lv_can_crus_resu` (`u8`) — Cruise control `RESUME` button.
    const CRUISE_RESU: RoRamVar<u8>;
    /// `lv_can_crus_set` (`u8`) — Cruise control `SET` button.
    const CRUISE_SET: RoRamVar<u8>;
    /// `lv_can_crus_up` (`u8`) — Cruise control `+` / `UP` button.
    const CRUISE_UP: RoRamVar<u8>;
    /// `VLCSt_st_VW` (`u8`) — Cruise control state machine (`2` = active speed control).
    const VLC_STATE: RoRamVar<u8>;
    /// `NDispOptm_n_VW` (`u16`) — Dashboard tachometer engine speed (`0.25 RPM/LSB`).
    const TACH_DISPLAY_N: RwRamVar<u16>;

    #[inline(always)]
    unsafe fn read_actual_gear() -> u8 {
        unsafe { Self::ACTUAL_GEAR.read() }
    }

    #[inline(always)]
    unsafe fn read_cruise_down() -> bool {
        unsafe { Self::CRUISE_DOWN.read() != 0 }
    }

    #[inline(always)]
    unsafe fn read_cruise_main() -> bool {
        unsafe { Self::CRUISE_MAIN.read() != 0 }
    }

    #[inline(always)]
    unsafe fn read_cruise_off() -> bool {
        unsafe { Self::CRUISE_OFF.read() != 0 }
    }

    #[inline(always)]
    unsafe fn read_cruise_resu() -> bool {
        unsafe { Self::CRUISE_RESU.read() != 0 }
    }

    #[inline(always)]
    unsafe fn read_cruise_set() -> bool {
        unsafe { Self::CRUISE_SET.read() != 0 }
    }

    #[inline(always)]
    unsafe fn read_cruise_up() -> bool {
        unsafe { Self::CRUISE_UP.read() != 0 }
    }

    #[inline(always)]
    unsafe fn read_vlc_state() -> u8 {
        unsafe { Self::VLC_STATE.read() }
    }

    #[inline(always)]
    unsafe fn write_tach_display_n(raw_quarter_rpm: u16) {
        unsafe { Self::TACH_DISPLAY_N.write(raw_quarter_rpm) };
    }
}

/// Stock ASW 1D axis lookup service capability.
///
/// Only implement this trait for an ECU target after its exact function address and
/// TriCore EABI register contract have been verified in Ghidra against a stock `.bin`.
pub trait AxisLookupAsw {
    /// Verified PFLASH0 entry point of the stock 1D `u16` axis distribution helper.
    const SRV_AXIS_LOOKUP_U16_ADDR: usize;

    #[inline(always)]
    unsafe fn srv_axis_lookup_u16(axis_ptr: *const u16, distrib_out: *mut u8, x: u16) {
        let raw_fn = Self::SRV_AXIS_LOOKUP_U16_ADDR as *const ();
        let srv_lookup: SrvAxisLookupU16Fn = unsafe { core::mem::transmute(raw_fn) };
        unsafe { srv_lookup(axis_ptr, distrib_out, x as u32) };
    }
}

/// Stock ASW 2D bilinear map lookup service capability.
pub trait Map2dLookupAsw {
    /// Verified PFLASH0 entry point of the stock 2D `u16` bilinear map interpolation helper.
    const SRV_MAP_2D_LOOKUP_U16_ADDR: usize;

    #[inline(always)]
    unsafe fn srv_map_2d_lookup_u16(
        map_ptr: *const u16,
        x_dist: *const u8,
        y_dist: *const u8,
    ) -> u16 {
        let raw_fn = Self::SRV_MAP_2D_LOOKUP_U16_ADDR as *const ();
        let srv_lookup: SrvMap2dLookupU16Fn = unsafe { core::mem::transmute(raw_fn) };
        (unsafe { srv_lookup(map_ptr, x_dist, y_dist) } & 0xFFFF) as u16
    }
}

/// Verified stock ASW functions wrapped by `multimap` hooks (cruise, tach, NVM persistence).
pub trait MultiMapAsw {
    /// Stock 10 ms cruise-control evaluation routine intercepted by `scoom_mm_cruise_task`.
    const STOCK_CRUISE_TASK_ADDR: usize;
    /// Stock cluster tachometer routine (`NDispOptm`) intercepted by `scoom_mm_tach_display`.
    const STOCK_TACH_DISPLAY_TASK_ADDR: usize;
    /// Stock NVM load callback (`a4 = 104-byte block`, bytes `0..=39` used by stock).
    const STOCK_NVM_LOAD_ADDR: usize;
    /// Stock NVM store callback (`a4 = 104-byte block`, bytes `0..=39` used by stock).
    const STOCK_NVM_STORE_ADDR: usize;
    /// Stock NVM default/reset callback.
    const STOCK_NVM_RESET_ADDR: usize;

    #[inline(always)]
    unsafe fn call_stock_cruise_task() {
        let f: VoidTaskFn = unsafe { core::mem::transmute(Self::STOCK_CRUISE_TASK_ADDR) };
        unsafe { f() };
    }

    #[inline(always)]
    unsafe fn call_stock_tach_display_task() {
        let f: VoidTaskFn = unsafe { core::mem::transmute(Self::STOCK_TACH_DISPLAY_TASK_ADDR) };
        unsafe { f() };
    }

    #[inline(always)]
    unsafe fn call_stock_nvm_load(nvm_buf: *const u16) {
        let f: NvmLoadFn = unsafe { core::mem::transmute(Self::STOCK_NVM_LOAD_ADDR) };
        unsafe { f(nvm_buf) };
    }

    #[inline(always)]
    unsafe fn call_stock_nvm_store(nvm_buf: *mut u16) {
        let f: NvmStoreFn = unsafe { core::mem::transmute(Self::STOCK_NVM_STORE_ADDR) };
        unsafe { f(nvm_buf) };
    }

    #[inline(always)]
    unsafe fn call_stock_nvm_reset() {
        let f: VoidTaskFn = unsafe { core::mem::transmute(Self::STOCK_NVM_RESET_ADDR) };
        unsafe { f() };
    }
}

/// Ethanol content and ignition load RAM signals used by flex-fuel tuning.
pub trait FlexFuelSignals {
    /// `fac_afu_ratio` (`u8`) — Alternative fuel (ethanol) content ratio (`0..=128` -> `0%..=100%`).
    const ETHANOL_RATIO: RoRamVar<u8>;
    /// `maf_fg_cyl_ign[0][2]` (`u16`) — Fresh gas mass flow per stroke used for ignition maps.
    const IGN_LOAD_MAF: RoRamVar<u16>;

    #[inline(always)]
    unsafe fn read_ethanol_ratio() -> u8 {
        unsafe { Self::ETHANOL_RATIO.read() }
    }

    #[inline(always)]
    unsafe fn read_ign_load_maf() -> u16 {
        unsafe { Self::IGN_LOAD_MAF.read() }
    }
}

/// Verified stock ASW lookup helpers and calibration axes used by flex-fuel hooks.
pub trait FlexFuelAsw {
    /// Verified PFLASH0 entry point of the stock 2D `u8` bilinear map interpolation helper.
    const SRV_MAP_2D_LOOKUP_U8_ADDR: usize;
    /// Verified PFLASH0 entry point of the stock combined `(u8 X, u16 Y) -> u8` 2D map helper.
    const SRV_AXIS_MAP_2D_LOOKUP_U8_ADDR: usize;
    /// Stock 16-point ignition engine-speed (`N`) axis (`ldpm_n_ip_iga_bas_igsp`).
    const IGN_N_AXIS_ADDR: usize;
    /// Stock 16-point ignition load (`MAF`) axis (`ldpm_maf_ip_iga_bas_igsp`).
    const IGN_MAF_AXIS_ADDR: usize;

    #[inline(always)]
    unsafe fn srv_map_2d_lookup_u8(map_ptr: *const u8, x_dist: *const u8, y_dist: *const u8) -> u8 {
        let raw_fn = Self::SRV_MAP_2D_LOOKUP_U8_ADDR as *const ();
        let srv_lookup: SrvMap2dLookupU8Fn = unsafe { core::mem::transmute(raw_fn) };
        (unsafe { srv_lookup(map_ptr, x_dist, y_dist) } & 0xFF) as u8
    }

    #[inline(always)]
    unsafe fn srv_axis_map_2d_lookup_u8(
        map_ptr: *const u8,
        x_axis_ptr: *const u8,
        y_axis_ptr: *const u16,
        x_u8_zext: u32,
        y_u16_zext: u32,
    ) -> u8 {
        let raw_fn = Self::SRV_AXIS_MAP_2D_LOOKUP_U8_ADDR as *const ();
        let srv_lookup: SrvAxisMap2dLookupU8Fn = unsafe { core::mem::transmute(raw_fn) };
        (unsafe { srv_lookup(map_ptr, x_axis_ptr, y_axis_ptr, x_u8_zext, y_u16_zext) } & 0xFF) as u8
    }
}

/// Verified RAM signals used by non-SCC rolling antilag (throttle modulation, ignition retard,
/// safety interlocks, misfire detection inhibit, and MIL blink feedback).
pub trait RollingAntilagSignals {
    /// `vs` (`u8`) — Vehicle speed (`1.0 km/h/LSB`).
    const VEHICLE_SPEED_VS: RoRamVar<u8>;
    /// `pv_av_h` (`u16`) — High-resolution accelerator pedal value (`% = raw / 10.24`).
    const PEDAL_PV_AV_H: RoRamVar<u16>;
    /// `toil` (`u8`) — Engine oil temperature (`degC = raw - 40`).
    const OIL_TEMP_TOIL: RoRamVar<u8>;
    /// `tco` (`u8`) — Engine coolant temperature (`degC = raw * 0.75 - 48`).
    const COOLANT_TEMP_TCO: RoRamVar<u8>;
    /// `teg_tur_up` (`u16`) — Modeled exhaust gas temperature upstream of turbine (`degC = raw / 32 - 273.15`).
    const EGT_TUR_UP: RoRamVar<u16>;
    /// `lv_bls` (`u8`) — Brake light switch active flag.
    const BRAKE_SWITCH: RoRamVar<u8>;
    /// `lv_clu_swi` (`u8`) — Clutch pedal switch active flag (manual transmission).
    const CLUTCH_SWITCH: RoRamVar<u8>;
    /// `lv_mt` (`u8`) — Manual transmission fitted flag (`0` = DSG/AT, `1` = MT).
    const IS_MANUAL_TRANS: RoRamVar<u8>;
    /// `tqi_bas` (`i16`) — Basic indicated engine torque from actual cylinder airmass (`Nm = raw / 32`).
    const TQI_BAS: RoRamVar<i16>;
    /// `tqi_sp_slow` (`i16`) — Slow-path indicated torque setpoint driving `m_air_cyl_sp -> tps_sp` (`Nm = raw / 32`).
    const TQI_SP_SLOW: RwRamVar<i16>;
    /// `lv_prs_thr_sp_1_ena` (`u8`) — WOT throttle override gate in `ar_thr_calc` (`0` disables forced WOT).
    const WOT_THR_GATE_ENA: RwRamVar<u8>;
    /// `iga_av[0]` (`[u8; 4]`) — Applied cylinder-selective final ignition angle (`degBTDC = (raw - 95) * 0.375`).
    const IGA_AV_BASE_ADDR: usize;
    /// `lv_inh_app_det_mis` (`u8`) — Application-specific misfire detection inhibit flag.
    const MISFIRE_INHIBIT: RwRamVar<u8>;
    /// `lv_mil` (`u8`) — Physical MIL / Check Engine Light lamp output flag.
    const MIL_LAMP: RwRamVar<u8>;

    #[inline(always)]
    unsafe fn read_vehicle_speed_vs() -> u8 {
        unsafe { Self::VEHICLE_SPEED_VS.read() }
    }

    #[inline(always)]
    unsafe fn read_pedal_pv_av_h() -> u16 {
        unsafe { Self::PEDAL_PV_AV_H.read() }
    }

    #[inline(always)]
    unsafe fn read_oil_temp_toil() -> u8 {
        unsafe { Self::OIL_TEMP_TOIL.read() }
    }

    #[inline(always)]
    unsafe fn read_coolant_temp_tco() -> u8 {
        unsafe { Self::COOLANT_TEMP_TCO.read() }
    }

    #[inline(always)]
    unsafe fn read_egt_tur_up() -> u16 {
        unsafe { Self::EGT_TUR_UP.read() }
    }

    #[inline(always)]
    unsafe fn read_brake_switch() -> bool {
        unsafe { Self::BRAKE_SWITCH.read() != 0 }
    }

    #[inline(always)]
    unsafe fn read_clutch_switch() -> bool {
        unsafe { Self::CLUTCH_SWITCH.read() != 0 }
    }

    #[inline(always)]
    unsafe fn read_is_manual_trans() -> bool {
        unsafe { Self::IS_MANUAL_TRANS.read() != 0 }
    }

    #[inline(always)]
    unsafe fn read_tqi_bas() -> i16 {
        unsafe { Self::TQI_BAS.read() }
    }

    #[inline(always)]
    unsafe fn read_tqi_sp_slow() -> i16 {
        unsafe { Self::TQI_SP_SLOW.read() }
    }

    #[inline(always)]
    unsafe fn write_tqi_sp_slow(raw_tqi: i16) {
        unsafe { Self::TQI_SP_SLOW.write(raw_tqi) };
    }

    #[inline(always)]
    unsafe fn write_wot_thr_gate_ena(val: u8) {
        unsafe { Self::WOT_THR_GATE_ENA.write(val) };
    }

    #[inline(always)]
    unsafe fn read_iga_av(cyl: usize) -> u8 {
        unsafe { mmio::read_u8(Self::IGA_AV_BASE_ADDR + cyl) }
    }

    #[inline(always)]
    unsafe fn write_iga_av(cyl: usize, raw_iga: u8) {
        unsafe { mmio::write_u8(Self::IGA_AV_BASE_ADDR + cyl, raw_iga) };
    }

    #[inline(always)]
    unsafe fn write_misfire_inhibit(val: u8) {
        unsafe { Self::MISFIRE_INHIBIT.write(val) };
    }

    #[inline(always)]
    unsafe fn read_mil_lamp() -> u8 {
        unsafe { Self::MIL_LAMP.read() }
    }

    #[inline(always)]
    unsafe fn write_mil_lamp(val: u8) {
        unsafe { Self::MIL_LAMP.write(val) };
    }
}

/// Verified stock ASW functions wrapped by rolling antilag hooks.
pub trait RollingAntilagAsw {
    /// Stock `TQSP_Torque_coord` routine writing `tqi_sp_slow` and `tqi_sp`.
    const STOCK_TQSP_COORD_ADDR: usize;
    /// Stock `thr_post` routine writing `lv_prs_thr_sp_1_ena`.
    const STOCK_THR_POST_ADDR: usize;
    /// Stock `IGSP_final_iga` routine writing `iga_av[0..3]` (before `iga_av_mv` averaging).
    const STOCK_IGSP_FINAL_IGA_ADDR: usize;
    /// Stock `MIS_inhibit` routine writing `lv_inh_app_det_mis`.
    const STOCK_MIS_INHIBIT_ADDR: usize;
    /// Stock MIL lamp task updating `lv_mil`.
    const STOCK_MIL_TASK_ADDR: usize;

    #[inline(always)]
    unsafe fn call_stock_tqsp_coord() {
        let f: VoidTaskFn = unsafe { core::mem::transmute(Self::STOCK_TQSP_COORD_ADDR) };
        unsafe { f() };
    }

    #[inline(always)]
    unsafe fn call_stock_thr_post() {
        let f: VoidTaskFn = unsafe { core::mem::transmute(Self::STOCK_THR_POST_ADDR) };
        unsafe { f() };
    }

    #[inline(always)]
    unsafe fn call_stock_igsp_final_iga() {
        let f: VoidTaskFn = unsafe { core::mem::transmute(Self::STOCK_IGSP_FINAL_IGA_ADDR) };
        unsafe { f() };
    }

    #[inline(always)]
    unsafe fn call_stock_mis_inhibit() {
        let f: VoidTaskFn = unsafe { core::mem::transmute(Self::STOCK_MIS_INHIBIT_ADDR) };
        unsafe { f() };
    }

    #[inline(always)]
    unsafe fn call_stock_mil_task() {
        let f: VoidTaskFn = unsafe { core::mem::transmute(Self::STOCK_MIL_TASK_ADDR) };
        unsafe { f() };
    }
}

/// Verified CBOOT persistent reset-status RAM and block-validation hook contract
/// used by `cbrick` (anti-brick crash-recovery).
pub trait CbootRecovery {
    /// Persistent reset-reason byte in uncached LMU RAM (`0xB000003D` on `S50`,
    /// offset `+5` of the `0xB0000038` boot-shared reset-info struct).
    ///
    /// Values `< FATAL_RESET_MIN` (`0xA4`) represent normal/intentional resets
    /// (`0x02` cleared, `0x12` cold/POR, `0xA2` controlled SW reset such as UDS
    /// programming session). Values `>= FATAL_RESET_MIN` represent abnormal/fatal
    /// resets (`0xA4` CPU trap, `0xA5` HW/SCU/watchdog trap, `0xA6`/`0xA7`/`0xF0`
    /// fatal resets).
    const RESET_REASON: RoRamVar<u8>;
    /// Minimum `RESET_REASON` value treated as a fatal/crash reset (`0xA4` = `164`).
    const FATAL_RESET_MIN: u8;
    /// Verified PFLASH entry point of stock CBOOT block-validation routine (`0x8001E9C4` on `S50`).
    const STOCK_CBOOT_VALIDATE_BLOCKS_ADDR: usize;

    #[inline(always)]
    unsafe fn read_reset_reason() -> u8 {
        unsafe { Self::RESET_REASON.read() }
    }

    #[inline(always)]
    unsafe fn call_stock_cboot_validate_blocks(boot_arg: u32) -> u32 {
        let f: CbootValidateBlocksFn =
            unsafe { core::mem::transmute(Self::STOCK_CBOOT_VALIDATE_BLOCKS_ADDR) };
        unsafe { f(boot_arg) }
    }
}

/// Verified exhaust-overheating-prevention (OHP) torque-limit RAM variables used by `cop_off`.
///
/// The stock OHP coordinator combines turbine protection (`tqi_teg_max_tur`) with catalyst
/// (and on Simos 18.10, particulate-filter) overheating protection into `tqi_max_ohp`.
pub trait OhpTorqueLimit {
    /// `tqi_teg_max_tur` (`u16`) — Indicated torque limit due to turbine overheating prevention (`Nm = raw / 32`).
    const TQI_TEG_MAX_TUR: RoRamVar<u16>;
    /// `tqi_max_ohp` (`u16`) — Combined exhaust-component OHP indicated torque limit (`Nm = raw / 32`).
    const TQI_MAX_OHP: RwRamVar<u16>;

    #[inline(always)]
    unsafe fn read_tqi_teg_max_tur() -> u16 {
        unsafe { Self::TQI_TEG_MAX_TUR.read() }
    }

    #[inline(always)]
    unsafe fn write_tqi_max_ohp(raw_tqi: u16) {
        unsafe { Self::TQI_MAX_OHP.write(raw_tqi) };
    }
}

/// Verified CBOOT programming-session magic bytes and ASW software-reset routine
/// used by UDS bootloader-entry hooks (e.g. `hsl`).
pub trait UdsBootControl {
    /// First persistent LMU RAM magic byte for CBOOT programming-session entry (`0xE2`).
    const PROG_SESSION_MAGIC_0: RwRamVar<u8>;
    /// Second persistent LMU RAM magic byte for CBOOT programming-session entry (`0x1D`).
    const PROG_SESSION_MAGIC_1: RwRamVar<u8>;
    /// Verified PFLASH entry point of stock ASW software-reset routine (`fn(reset_code: u32)`).
    const STOCK_SW_RESET_ADDR: usize;

    #[inline(always)]
    unsafe fn write_prog_session_magic(b0: u8, b1: u8) {
        unsafe { Self::PROG_SESSION_MAGIC_0.write(b0) };
        unsafe { Self::PROG_SESSION_MAGIC_1.write(b1) };
    }

    #[inline(always)]
    unsafe fn call_stock_sw_reset(reset_code: u32) {
        let f: SwResetFn = unsafe { core::mem::transmute(Self::STOCK_SW_RESET_ADDR) };
        unsafe { f(reset_code) };
    }
}

/// Verified BSW GPTA PWM channel descriptor and writer routines for pneumatic
/// wastegate solenoid output (`PWM_WG` on ECU pin A21).
pub trait PneumaticWastegateBsw {
    /// Logical BSW PWM channel mapped to ECU pin A21 (GPTA cell `0x1000244` / `0x1000001`).
    const PWM_WG_CHANNEL: u32;
    /// GPTA timer clock driving the `PWM_WG` channel period divider (Hz).
    const PWM_WG_TIMER_HZ: u32;
    /// Verified PFLASH0 entry point of `bsw_pwm_set_duty(channel, duty_14)`.
    const BSW_PWM_SET_DUTY_ADDR: usize;
    /// Verified PFLASH0 entry point of `bsw_pwm_set_period(channel, period_ticks)`.
    const BSW_PWM_SET_PERIOD_ADDR: usize;

    #[inline(always)]
    unsafe fn bsw_pwm_set_duty(channel: u32, duty_14: u32) {
        let f: BswPwmWriteFn = unsafe { core::mem::transmute(Self::BSW_PWM_SET_DUTY_ADDR) };
        unsafe { f(channel, duty_14) };
    }

    #[inline(always)]
    unsafe fn bsw_pwm_set_period(channel: u32, period_ticks: u32) {
        let f: BswPwmWriteFn = unsafe { core::mem::transmute(Self::BSW_PWM_SET_PERIOD_ADDR) };
        unsafe { f(channel, period_ticks) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ram_vars_work_against_host_memory() {
        let mut backing: u16 = 4321;
        let addr = (&raw mut backing) as usize;

        let ro = RoRamVar::<u16>::new(addr);
        assert_eq!(ro.addr(), addr);
        assert_eq!(unsafe { ro.read() }, 4321);

        let rw = RwRamVar::<u16>::new(addr);
        unsafe { rw.write(6789) };
        assert_eq!(unsafe { ro.read() }, 6789);
    }
}

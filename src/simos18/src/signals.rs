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

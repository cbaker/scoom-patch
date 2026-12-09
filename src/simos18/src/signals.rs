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

/// Core engine operating-point RAM signals shared across Simos 18 & 18.10 ASWs.
///
/// Whether a box stores these in `DSPR` (`0xD001xxxx` on Simos 18.1 `S50`) or
/// `LMU_RAM` (`0xB000xxxx` on Simos 18.10 `A05`), patches read them identically.
pub trait EngineSignals {
    /// `n` (`u16`) — Engine speed (RPM).
    const ENGINE_SPEED_N: RoRamVar<u16>;
    /// `put_sp` (`u16`) — Pressure upstream of throttle setpoint (`prs_up_thr` control).
    const PUT_SP: RoRamVar<u16>;
    /// `amp` (`u16`) — Ambient pressure (measured or adapted).
    const AMP: RoRamVar<u16>;

    #[inline(always)]
    unsafe fn read_engine_speed_n() -> u16 {
        unsafe { Self::ENGINE_SPEED_N.read() }
    }

    #[inline(always)]
    unsafe fn read_put_sp() -> u16 {
        unsafe { Self::PUT_SP.read() }
    }

    #[inline(always)]
    unsafe fn read_amp() -> u16 {
        unsafe { Self::AMP.read() }
    }
}

/// Turbine / wastegate precontrol adaptation RAM signals (`CHRG_Turbocharger_turbine_control`).
pub trait TurbineSignals: EngineSignals {
    /// `fac_1_put_ad` (`u16`) — First parameter for turbine precontrol and adaptation.
    const FAC_1_PUT_AD: RoRamVar<u16>;
    /// `fac_2_put_ad` (`u16`) — Second parameter for turbine precontrol and adaptation.
    const FAC_2_PUT_AD: RoRamVar<u16>;

    #[inline(always)]
    unsafe fn read_fac_1_put_ad() -> u16 {
        unsafe { Self::FAC_1_PUT_AD.read() }
    }

    #[inline(always)]
    unsafe fn read_fac_2_put_ad() -> u16 {
        unsafe { Self::FAC_2_PUT_AD.read() }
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

//! Volatile memory access helpers for Simos 18 RAM, CAL, and TC1791 SFRs.
//!
//! `core::ptr::read_volatile` and `write_volatile` lower to LLVM `load volatile` /
//! `store volatile`, which `llvm-cbe` emits as C `volatile` pointer dereferences.

use core::ptr;

#[inline(always)]
pub unsafe fn read_u8(addr: usize) -> u8 {
    unsafe { ptr::read_volatile(addr as *const u8) }
}

#[inline(always)]
pub unsafe fn write_u8(addr: usize, val: u8) {
    unsafe { ptr::write_volatile(addr as *mut u8, val) }
}

#[inline(always)]
pub unsafe fn read_u16(addr: usize) -> u16 {
    unsafe { ptr::read_volatile(addr as *const u16) }
}

#[inline(always)]
pub unsafe fn write_u16(addr: usize, val: u16) {
    unsafe { ptr::write_volatile(addr as *mut u16, val) }
}

#[inline(always)]
pub unsafe fn read_i16(addr: usize) -> i16 {
    unsafe { ptr::read_volatile(addr as *const i16) }
}

#[inline(always)]
pub unsafe fn write_i16(addr: usize, val: i16) {
    unsafe { ptr::write_volatile(addr as *mut i16, val) }
}

#[inline(always)]
pub unsafe fn read_u32(addr: usize) -> u32 {
    unsafe { ptr::read_volatile(addr as *const u32) }
}

#[inline(always)]
pub unsafe fn write_u32(addr: usize, val: u32) {
    unsafe { ptr::write_volatile(addr as *mut u32, val) }
}

#[inline(always)]
pub unsafe fn read_f32(addr: usize) -> f32 {
    unsafe { ptr::read_volatile(addr as *const f32) }
}

#[inline(always)]
pub unsafe fn write_f32(addr: usize, val: f32) {
    unsafe { ptr::write_volatile(addr as *mut f32, val) }
}

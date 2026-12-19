//! Core `#![no_std]` support library for Continental Simos 18 / 18.10 (Infineon TriCore TC1791)
//! custom ECU patches written in Rust and transpiled to C for `tricore-elf-gcc`.
//!
//! Design constraints for clean Rust-to-C transpilation:
//! - Strictly `#![no_std]`, zero heap allocation, no unwinding.
//! - Use fixed-width integer types (`u8`, `u16`, `u32`, `i16`, `i32`, `f32`) and `#[repr(C)]`
//!   for all structs shared with stock ECU RAM/CAL or TriCore C shims.
//! - Keep memory accesses explicit via `mmio` volatile helpers so the downstream TriCore
//!   compiler preserves exact load/store ordering and widths.

#![cfg_attr(target_os = "none", no_std)]

pub mod cal;
pub mod memory;
pub mod mmio;
pub mod signals;
pub mod state;
pub mod targets;

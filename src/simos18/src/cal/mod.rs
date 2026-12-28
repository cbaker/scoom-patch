//! Calibration math, fixed-point scaling, saturating casts, offset-binary codecs,
//! Q8 blending, and volatile lookup-table helpers shared across Simos 18 / 18.10 ECU patches.
//!
//! Organized by the primary operand type each helper operates on:
//! - [`u8_ops`] — `u8` clamps, saturating casts, offset-binary codecs, Q8 blends, and 1D/2D volatile lookups.
//! - [`u16_ops`] — `u16` clamps, saturating casts, offset-binary codecs, Q8 blends, and 1D/2D/`u16->u8` volatile lookups.
//! - [`i8_ops`] — signed `i8` clamps and saturating casts.
//! - [`i16_ops`] — signed `i16` clamps and saturating casts.
//! - [`fixed`] — fixed-point Q7/Q8 constants, scaling, and ramp-step helpers.
//!
//! All helpers are re-exported at `simos18::cal::*` for concise imports. All functions
//! avoid panics, division-by-zero, and float exceptions so transpiled C stays compact
//! and deterministic on TC1791.

pub mod fixed;
pub mod i16_ops;
pub mod i8_ops;
pub mod u16_ops;
pub mod u8_ops;

pub use fixed::*;
pub use i8_ops::*;
pub use i16_ops::*;
pub use u8_ops::*;
pub use u16_ops::*;

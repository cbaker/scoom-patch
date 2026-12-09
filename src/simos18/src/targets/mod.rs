//! Box-code-specific Simos 18 / 18.10 target definitions and compile-time target selector.
//!
//! Each submodule isolates flash partitions, verified caves, RAM variables, and
//! hook sites for a specific ECU software family. Patch crates should program
//! against `ActiveTarget` and the traits in `crate::signals` rather than importing
//! a single box-code module directly.

pub mod a05;
pub mod s50;

pub use a05::A05;
pub use s50::S50;

#[cfg(all(feature = "target-s50", feature = "target-a05"))]
compile_error!(
    "Enable only one ECU target feature at a time (e.g. `--no-default-features --features target-a05`)."
);

#[cfg(not(any(feature = "target-s50", feature = "target-a05")))]
compile_error!("At least one ECU target feature must be enabled (`target-s50` or `target-a05`).");

/// Active ECU target selected at compile time via Cargo feature (`target-s50`, `target-a05`, ...).
#[cfg(feature = "target-s50")]
pub type ActiveTarget = S50;

/// Active ECU target selected at compile time via Cargo feature (`target-s50`, `target-a05`, ...).
#[cfg(feature = "target-a05")]
pub type ActiveTarget = A05;

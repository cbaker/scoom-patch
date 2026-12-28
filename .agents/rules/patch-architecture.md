---
trigger: always_on
description: Keep generic calibration math in type-organized simos18::cal submodules and keep patch state machines modular
---

# Patch & SDK (`simos18`) Architecture Conventions

- **Put reusable calibration & math helpers in `src/simos18/src/cal/` (by operand type)**:
  - Never implement generic clamps, saturating casts, offset-binary codecs, Q7/Q8 fixed-point scaling, Q8 blends/ramps, or 1D/2D volatile table lookups inside a patch crate (`src/patches/<name>`).
  - Check `src/simos18/src/cal/` first and add new generic helpers to the submodule matching the primary operand type:
    - `u8_ops.rs` — `u8` operations (`clamp_u8`, `sat_u8`, offset-binary, Q8 blends, 1D/2D lookups)
    - `u16_ops.rs` — `u16` operations (`clamp_u16`, `sat_u16`, offset-binary, Q8 blends, 1D/2D & `u16->u8` lookups)
    - `i8_ops.rs` / `i16_ops.rs` — signed `i8` / `i16` operations (add `i32_ops.rs` / `u32_ops.rs` if 32-bit helpers are needed)
    - `fixed.rs` — fixed-point Q7/Q8 constants, scaling, and ramp-step helpers
  - Avoid naming submodules `u8.rs`/`u16.rs`/`i8.rs`/`i16.rs` (which shadow primitive types inside `cal`); use `<type>_ops.rs`, keep colocated `#[cfg(test)]` unit tests in each submodule, and re-export all public items from `src/simos18/src/cal/mod.rs`.
- **Keep patch crates focused and readable**:
  - Patch crates (`src/patches/<name>`) should contain only ECU-feature logic and hook wiring.
  - Decompose periodic state machines and controllers into a single volatile config-loading helper (`read_*_config` -> `*Config` struct) plus small, pure, safe per-phase helper functions rather than monolithic nested functions.

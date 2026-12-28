---
name: build-stp-patch
description: >-
  Workflow for authoring, building, testing, and packing #![no_std] Rust
  patches for Simos 18 / 18.10 (TriCore TC1791) into .stp Scoom Patch files and
  patched ECU binaries. Use when creating or editing a patch crate, running the
  Rust-to-C-to-TriCore pipeline, or invoking the stp CLI.
---

# Building & Packing Simos 18 / 18.10 Rust Patches (`.stp`)

## Pipeline Overview

Upstream LLVM has no mainline TriCore backend, so patches compile via C transpilation:

`#![no_std] Rust` -> `riscv32i-unknown-none-elf` `.bc` -> `llvm-cbe` `.cbe.c` -> `stp find-cave` (`auto_caves.ld`) + `tricore-elf-gcc -Wl,-q` (TC1791 `.elf` with preserved relocations) -> `stp pack --elf` -> relocatable `patches/<name>.stp` (v2) + `build/<name>/<name>.bin`.

## Build & Test Commands

```bash
make test                                              # Host unit tests (cargo test --workspace)
make docker-image                                      # One-time build of llvm-cbe + tricore-elf-gcc image
make bc PATCH=<name>                                   # Stage 1 only: local Rust -> LLVM bitcode
make c PATCH=<name>                                    # Stage 1-2: -> transpiled C
make elf PATCH=<name> [TARGET=s50|a05]                # Stage 1-3: -> TC1791 ELF, .sym, .disasm, cave .bins
make patch PATCH=<name> [TARGET=s50|a05] [STOCK=...]  # Stage 1-4: -> patches/<name>.stp + build/<name>/<name>.bin
```

`./tools/build_patch.sh <name> [--stage=bc|c|elf|stp] [--target=<id>] [--ld=<path>] [--stock=<path>] [--docker|--local]` auto-uses Docker (`scoom-patch-tricore:latest`) if `tricore-elf-gcc` is not installed locally, and can also read `"linker_script"` and `"stock"` from `src/patches/<name>/patch.json`.

## `stp` CLI (`src/stp`)

```bash
cargo run --release -p stp -- find-cave [<patch.json>] [--stock firmware/stock/<file>.bin] [--sw-id <SW_ID>]
cargo run --release -p stp -- inspect patches/<name>.stp [--stock firmware/stock/<file>.bin]
cargo run --release -p stp -- inject patches/a.stp [patches/b.stp ...] [--stock <file>.bin] -o build/patched.bin [--emit-cal-map build/cal.json]
cargo run --release -p stp -- check patches/a.stp [patches/b.stp ...] --bin build/patched.bin
cargo run --release -p stp -- remove patches/a.stp [patches/b.stp ...] --bin build/patched.bin -o build/cleaned.bin
cargo run --release -p stp -- create build/modified.bin --stock <file>.bin --name <name> --sw-id <SW_ID> -o patches/<name>.stp
```

`stp inject` dynamically allocates & relocates `.stp` v2 `CODE_CAVE` / `CAL_CAVE` blocks across stacked patches, verifies stock bytes, and rejects overlapping hook/raw hunks (use `--force` only when intentionally overriding).

## Authoring Rules for Patch Crates (`src/patches/<name>`)

- **Discover & reuse `src/simos18` utilities first (and upstream generic helpers)**:
  - Before implementing math, fixed-point scaling, Q8 blends/ramps, saturating casts, offset-binary encoding, 1D/2D table interpolation, `.patch_ram` state wrappers, or button debouncers inside a patch crate, inspect `src/simos18/src/` (`cal/`, `state.rs`, `signals.rs`, `mmio.rs`, `memory.rs`).
  - Keep `src/patches/<name>` focused purely on feature logic and hook wiring. Whenever a new helper is target-agnostic and reusable across patches (e.g. fixed-point/ECU math, Q8 blending/ramping, table lookups, timers/debouncers, `.patch_ram` containers, or ASW/RAM capability traits), place it in `src/simos18` with colocated unit tests rather than duplicating it in a patch crate.
  - **`src/simos18/src/cal/` is organized by primary operand type** (`u8_ops.rs`, `u16_ops.rs`, `i8_ops.rs`, `i16_ops.rs`, `fixed.rs`, re-exported via `cal/mod.rs`). Add new calibration/math helpers to the matching `<type>_ops.rs` (or `fixed.rs`) submodule—avoid bare primitive module names like `u8.rs` that shadow built-in types—and re-export them from `cal/mod.rs`.
- **Modularize multi-feature patch crates & state machines**:
  - Once a patch crate grows beyond a single hook or concern, split `src/patches/<name>/src/` into focused submodules (e.g. `cal.rs`, `nvm.rs`, `switch.rs`, `<feature>.rs`, `tests.rs`) with `lib.rs` acting as the crate root for re-exports, `.cal_cave`/`.patch_ram` statics, and `scoom_*` `extern "C"` hook entry points. Cargo compiles the crate into a single `.bc` unit with zero code-size penalty.
  - Keep periodic state machines concise and low-complexity by isolating volatile `CAL_CAVE` loads into a `read_*_config` helper (`*Config` struct) and dispatching each state phase to a small, pure, safe helper function.
- Add new patch crates to workspace `members` in root `Cargo.toml` and forward target features (`default = ["target-s50"]`, `target-s50 = ["simos18/target-s50"]`, `target-a05 = ["simos18/target-a05"]`).
- Keep target code strictly `#![no_std]` (`#![cfg_attr(target_os = "none", no_std)]`), zero heap, panic-free.
- **Abstract RAM & ASW calls**: Program against `simos18::signals` capability traits (`EngineSignals`, `AxisLookupAsw`, `Map2dLookupAsw`, `FlexFuelSignals`, `FlexFuelAsw`, `RoRamVar<T>`, `RwRamVar<T>`) and `simos18::targets::ActiveTarget` instead of hardcoding `targets::s50` in patch crates, so building for `a05` or another ASW only requires `TARGET=<id>`.
- Use `#[repr(C)]`, fixed-width types (`u8`/`u16`/`u32`/`i16`/`i32`/`f32`), and `#[unsafe(no_mangle)] pub extern "C"` for hook entry points so symbols survive into `.sym`.
- Linker sections (`tricore/simos18_sections.ld`, paired with auto-generated `build/<name>/auto_caves.ld` from `stp find-cave`):
  - `.text` / `.rodata` -> `CODE_CAVE` (`KEEP(*(.text.scoom_*))`)
  - `#[cfg_attr(target_os = "none", unsafe(link_section = ".cal_cave"))]` -> `CAL_CAVE`
  - `.patch_ram` / `.bss` -> `NOLOAD` scratch RAM (no initialized `.data`—there is no C startup copy routine).
- Include per-target `src/patches/<name>/patch.<target>.json` (e.g. `patch.s50.json`, `patch.a05.json`, or `patch.json` fallback) with required `"sw_id"` (e.g. `"SC800S50"`, `"SCGA050"`), optional `"stock"`, and `"hooks"`. `"code_cave"` and `"cal_cave"` are auto-discovered by default (specify `"address"` only when pinning for a static TunerPro `.xdf`).

## Verification

1. Run `make test` to verify host-side logic.
2. Inspect `build/<name>/<name>.disasm` and `build/<name>/<name>.sym` after `make elf`.
3. Run `stp inspect patches/<name>.stp --stock <stock.bin>` to confirm stock-byte checks and cave bounds pass.

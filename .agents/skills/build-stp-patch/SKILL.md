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

`#![no_std] Rust` -> `riscv32i-unknown-none-elf` `.bc` -> `llvm-cbe` `.cbe.c` -> `tricore-elf-gcc` (TC1791 `.elf` + `code_cave.bin` / `cal_cave.bin` + `.sym` / `.disasm`) -> `stp pack` -> `patches/<name>.stp` + `build/<name>/<name>.bin`.

## Build & Test Commands

```bash
make test                                              # Host unit tests (cargo test --workspace)
make docker-image                                      # One-time build of llvm-cbe + tricore-elf-gcc image
make bc PATCH=<name>                                   # Stage 1 only: local Rust -> LLVM bitcode
make c PATCH=<name>                                    # Stage 1-2: -> transpiled C
make elf PATCH=<name> [TARGET=s50|ga05]                # Stage 1-3: -> TC1791 ELF, .sym, .disasm, cave .bins
make patch PATCH=<name> [TARGET=s50|ga05] [STOCK=...]  # Stage 1-4: -> patches/<name>.stp + build/<name>/<name>.bin
```

`./tools/build_patch.sh <name> [--stage=bc|c|elf|stp] [--target=<id>] [--ld=<path>] [--stock=<path>] [--docker|--local]` auto-uses Docker (`scoom-patch-tricore:latest`) if `tricore-elf-gcc` is not installed locally, and can also read `"linker_script"` and `"stock"` from `src/patches/<name>/patch.json`.

## `stp` CLI (`tools/stp`)

```bash
cargo run --release -p stp -- inspect patches/<name>.stp [--stock firmware/stock/<file>.bin]
cargo run --release -p stp -- inject patches/a.stp [patches/b.stp ...] [--stock <file>.bin] -o build/patched.bin
cargo run --release -p stp -- create build/modified.bin --stock <file>.bin --name <name> --sw-id <SW_ID> -o patches/<name>.stp
```

`stp inject` verifies stock bytes and rejects overlapping hunks across patches (use `--force` only when intentionally overriding).

## Authoring Rules for Patch Crates (`src/patches/<name>`)

- Add new patch crates to workspace `members` in root `Cargo.toml`.
- Keep target code strictly `#![no_std]` (`#![cfg_attr(target_os = "none", no_std)]`), zero heap, panic-free.
- Import box-code addresses from `simos18::targets::<target>` (e.g. `s50`, `ga05`).
- Use `#[repr(C)]`, fixed-width types (`u8`/`u16`/`u32`/`i16`/`i32`/`f32`), and `#[unsafe(no_mangle)] pub extern "C"` for hook entry points so symbols survive into `.sym`.
- Use `simos18::mmio` volatile helpers for ECU RAM/SFR access so `tricore-elf-gcc` preserves width and ordering.
- Linker sections (`tricore/simos18_<target>.ld`, created from `tricore/simos18_template.ld`):
  - `.text` / `.rodata` -> `CODE_CAVE`
  - `#[unsafe(link_section = ".cal_cave")]` -> `CAL_CAVE`
  - `.patch_ram` / `.bss` -> `NOLOAD` scratch RAM (no initialized `.data`—there is no C startup copy routine).
- Include `src/patches/<name>/patch.json` with required `"sw_id"` (e.g. `"SC800S50"`, `"SCGA050"`), optional `"stock"` and `"linker_script"`, caves, and hooks.

## Verification

1. Run `make test` to verify host-side logic.
2. Inspect `build/<name>/<name>.disasm` and `build/<name>/<name>.sym` after `make elf`.
3. Run `stp inspect patches/<name>.stp --stock <stock.bin>` to confirm stock-byte checks and cave bounds pass.

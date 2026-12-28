---
name: repo-overview
description: >-
  Provides a concise map of the scoom-patch repository layout, target Simos 18 /
  18.10 ECU memory layouts, reference assets, and which tools perform which
  tasks. Use when orienting in this repository or choosing the right tool.
---

# scoom-patch Repository Overview

Reverse-engineering and `#![no_std]` Rust custom-patching workspace for **Continental Simos 18 & 18.10** ECUs (Infineon TriCore **TC1791**, e.g. Simos 18.1 `SC800S50` / `5G0906259L__0002`, Simos 18.10 `SCGA050` / `SCGA0531`).

## Directory Map

- `firmware/stock/` — Unmodified stock ECU binaries (3 MiB or 4 MiB flat TC1791 dumps, e.g. `5G0906259L__0002.bin`).
- `reference/` — Reverse-engineering references:
  - `SC8S5031_C_OEM.a2l` (58 MiB, Simos 18.1 S50) and `SCGA0531_C_OEM.a2l` (67 MiB, Simos 18.10 A05).
- `ghidra/` — Reproducible Ghidra project (`scoom-patch.gpr`, gitignored), `bootstrap.sh`, and Java scripts (`SetupSimos18MemoryMap.java`, `AnnotateStpPatch.java`).
- `src/simos18/` — Shared `#![no_std]` Rust SDK crate for all ECU patches (check here before writing helpers in a patch crate):
  - `cal/` — Panic-free calibration math split by primary operand type and re-exported at `simos18::cal::*`:
    - `u8_ops.rs` — `u8` clamps, `sat_u8`, offset-binary codecs (`decode_offset_u8`/`encode_offset_u8`), Q8 blends (`blend_u8_q8`, `blend_u8_min_q8`), and 1D/2D volatile flash lookups (`lookup_1d_u8*`, `lookup_2d_u8*`).
    - `u16_ops.rs` — `u16` clamps, `sat_u16`, offset-binary codecs (`decode_offset_u16`/`encode_offset_u16`), Q8 blend (`blend_u16_q8`), and 1D/2D/`u16->u8` volatile flash lookups (`lookup_1d_u16*`, `lookup_2d_u16*`).
    - `i8_ops.rs` / `i16_ops.rs` — signed clamps (`clamp_i8`, `clamp_i16`) and saturating narrowing casts (`sat_i8`, `sat_i16`).
    - `fixed.rs` — fixed-point Q7/Q8 constants (`Q7_UNITY`, `Q8_UNITY`), Q7 scaling (`scale_signed_q7`, `scale_unsigned_q7`), and Q8 ramp-step calculation (`ramp_step_q8`).
  - `state.rs` — `.patch_ram` (`NOLOAD`) static state cell (`PatchStateCell<T>`) and periodic-task edge-triggered button debouncer (`poll_debounced_edge`, `DEBOUNCE_LATCHED`).
  - `signals.rs` — Target-agnostic typed RAM descriptors (`RoRamVar<T>`, `RwRamVar<T>`) and capability traits (`EngineSignals`, `MultiMapSignals`, `FlexFuelSignals`, `RollingAntilagSignals`, `AxisLookupAsw`, `Map2dLookupAsw`, `FlexFuelAsw`, `MultiMapAsw`, `RollingAntilagAsw`).
  - `mmio.rs` & `memory.rs` — Volatile load/store primitives and TC1791 address space mapping.
  - `targets/` — Per-box-code verified RAM, CAL axis, and ASW function addresses (`s50.rs`, `a05.rs`, ...).
- `src/patches/<name>/` — Custom `#![no_std]` Rust patch crates + `patch.json` manifests.
- `tricore/` — Per-target TC1791 linker scripts (`simos18_s50.ld`, `simos18_template.ld`), freestanding `cbe_compat.h`, and `tricore_intrinsics.c`.
- `docker/Dockerfile.tricore` — Container bundling `llvm-cbe` and `tricore-elf-gcc` (`scoom-patch-tricore:latest`).
- `src/stp/` — Native Rust `stp` CLI (`find-cave`, `pack`, `inspect`, `inject`, `check`, `remove`, `create`).
- `tools/` — Build & patching utilities (`build_patch.sh`, `make_synthetic_stock.py`).
- `patches/` — Output `.stp` (Scoom Patch) files.
- `build/` — Gitignored intermediate/output build artifacts (`.bc`, `.cbe.c`, `.elf`, `.sym`, `.disasm`, `.bin`).

## TC1791 Address Map & Variant Differences

All Simos 18 / 18.10 TC1791 binaries share the same physical flash/RAM mapping (`0xA0xxxxxx` is the uncached mirror of `0x80xxxxxx`):

| Region | TC1791 Address | File Offset | Notes |
| :--- | :--- | :--- | :--- |
| `PFLASH0` | `0x80000000–0x801FFFFF` | `0x000000–0x1FFFFF` | 2 MiB cached code/ASW |
| `PFLASH1` | `0x80800000–0x809FFFFF` | `0x200000–EOF` | 1–2 MiB cached (3 MiB or 4 MiB dump) |
| `LMU_RAM` / `DSPR` | `0xB0000000` / `0xD0000000` | — | 128 KiB LMU/OVRAM, 256 KiB DSPR (verify unused in Ghidra) |

Software partitions differ by generation (see `src/simos18/src/targets/`):
- **Simos 18.1 (`s50` / `SC800S50`)**: `CBOOT` at `0x8001C000`, `ASW` at `0x80040000` & `0x80140000`, `CAL` at `0x80800000` (`EPK` `0xA0800008`).
- **Simos 18.10 (`a05` / `SCGA050`)**: `ASW` at `0x80020000` & `0x80100000`, `CBOOT` moved to `0x80800000`, `CAL` at `0x80820000` (`EPK` `0xA0820008`).

## Tool Selector (What to Use for What)

| Goal | Tool / Command |
| :--- | :--- |
| Run Rust host unit tests | `make test` (`cargo test --workspace`) |
| Compile Rust patch -> `.bc` / `.c` / `.elf` / `.stp` | `make bc\|c\|elf\|patch PATCH=<name> [TARGET=<id>] [STOCK=<bin>]` |
| Build TriCore Docker toolchain | `make docker-image` |
| Pack, inspect, inject, or diff `.stp` patches | `cargo run --release -p stp -- <pack\|inspect\|inject\|create>` |
| Bootstrap Ghidra project or import a `.bin`/`.stp` | `./ghidra/bootstrap.sh [path/to/firmware.bin\|patch.stp]` |
| Live decompilation, disassembly, xrefs, renaming | `ghidra` MCP server (when CodeBrowser + GhidraMCP are open) |
| Look up OEM RAM/CAL/function names & addresses | Search `reference/*.a2l` with `rg`/`grep`/Python |

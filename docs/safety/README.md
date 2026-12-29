# Safety Proofs & Verification Methodology

This directory documents the **static, structural, and mathematical safety proofs** for every patch in `scoom-patch` across **Continental Simos 18.1 (`S50` / `SC800S50`)** and **Simos 18.10 (`A05` / `SCGA050`)**.

> [!IMPORTANT]
> **Scope & Honesty Disclaimer**
> Static proofs and host unit tests **cannot** prove everything about a running automotive ECU.
> - **Proven here (automated in CI):** zero panic/trap/FPU paths, bounded stack and internal CSA call depth, zero recursion, TriCore EABI & hook-site alignment/leaf invariants, flash/RAM partition isolation (including SBOOT, signature trailers, CBOOT exclusivity, and SimosTools/VW_Flash HSL RAM), CRC32 integrity, bit-exact patch removal/stacking, and exhaustive/invariant logic checks on control & safety interlocks.
> - **Not proven statically (requires bench + on-car testing):** peak real-time ISR latency under full engine load, physical CAN/UDS bus timing, electrical sensor noise, hardware thermal/combustion limits, and aftermarket calibration choices. See the [Physical Test Inventory](../../README.md#physical-test-inventory) for current hardware test status.

---

## Proof Properties (`P1`–`P7`)

| ID | Property | How It Is Proven |
| :--- | :--- | :--- |
| **`P1`** | **Panic-, Trap-, & FPU-Free** | `tools/verify_proofs.py --mode=ir` verifies zero panic/unwrap/abort/`llvm.trap` calls, zero `unreachable` terminators, zero floating-point ops, zero non-`llvm.*` external declarations, and zero dynamic `alloca` in LLVM IR (`.ll`). `--mode=elf` verifies zero forbidden privileged/trap TC1791 opcodes (`debug`, `trapv`, `trapsv`, `syscall`, `disable`, `enable`, `mtcr`, `mfcr`, `rfe`, `rstv`, `bisr`, `wait`, `isync`, `dsync`). |
| **`P2`** | **Bounded Execution, Stack, & CSA** | `--mode=elf` builds the internal call graph from `.disasm`, proves it is acyclic (DAG / zero recursion), and enforces strict per-entry stack and internal CSA depth budgets (`0 B` / `0` CSA for all patches except `multimap`, budgeted `<= 256 B` / `<= 4` CSA). Division ops are audited (`0` in 6 of 8 patches; `1` guarded reset-init `div.u` in `sewg`; guarded in `multimap`). |
| **`P3`** | **TriCore EABI & Hook Soundness** | `--mode=elf` verifies every hook `target_symbol` exists in `.sym`/`.disasm`, `call`/`j` hook addresses are 2-byte aligned, `ptr32` hook addresses are 4-byte aligned, and every `kind: "j"` target is a 0-byte-stack leaf function ending in `ret` so caller `%a11` is preserved. Struct offsets are guarded by compile-time assertions on 32-bit targets where raw ECU structs are mapped (`hsl`). |
| **`P4`** | **Flash & RAM Partition Isolation** | `--mode=manifest` validates all 16 `patch.{s50,a05}.json` manifests (zero cross-patch hook collisions, required 4-byte `orig_bytes`, zero `patch_ram` overlap with SimosTools/VW_Flash HSL RAM `0xB001E700..0xB001FF00` / `0x9001E700..0x9001FF00`). `--mode=stp` validates all 16 CI/release-built `.stp` v2 binaries (zero hunks in SBOOT `0x80000000..0x8001C000`, zero hunks in `0x600`-byte partition signature trailers, only `cbrick` in CBOOT and `CODE=pinned`). `--mode=elf` enforces `.data`/`.sdata == 0` and `.patch_ram <= manifest max_size`. |
| **`P5`** | **CRC32 & Bit-Exact Reversibility** | `tools/build_all_patches.sh` builds all 16 `.stp` v2 patches, verifies format, CRC32, and `Stock Check: OK` via `stp inspect`, injects/checks/removes stacked patches against synthetic `s50`/`a05` stock images, and asserts byte-for-byte restoration (`cmp -s`). |
| **`P6`** | **Exhaustive Logic & Interlock Invariants** | `cargo test --workspace` runs deterministic host unit tests plus exhaustive/property-style `proof_*` tests covering safety interlocks, buffer-overflow guards, NVM corruption sanitization, offset-binary round-trips, Q7/Q8 bounds, and ramp termination. |
| **`P7`** | **Residual Risks & Preconditions** | Each per-patch dossier documents an FMEA table, preserved OEM protections, known preconditions, and items requiring physical bench/on-car verification. |

---

## Master Proof Matrix

Metrics below are produced by `tools/verify_proofs.py` against current `s50` and `a05` synthetic-stock builds produced by `tools/build_all_patches.sh`.

| Patch | Target | `.text` (ELF) | `.cal_cave` | `.patch_ram` | Max Stack | Max CSA | Div (IR / TC) | Hooks | `.stp` CRC32 | Placement | Status | Dossier |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :--- |
| **`cbrick`** | `s50` | 20 B | 0 B | 0 B | 0 B | 0 | 0 / 0 | 1 (`call`) | `0x2085c51b` | pinned (CBOOT) | **PASS** | [cbrick.md](cbrick.md) |
| **`cbrick`** | `a05` | 28 B | 0 B | 0 B | 0 B | 0 | 0 / 0 | 1 (`call`) | `0x22a18a6b` | pinned (CBOOT) | **PASS** | [cbrick.md](cbrick.md) |
| **`cop_off`** | `s50` | 24 B | 0 B | 0 B | 0 B | 0 | 0 / 0 | 1 (`j`) | `0x02afd1fb` | auto-reloc | **PASS** | [cop_off.md](cop_off.md) |
| **`cop_off`** | `a05` | 24 B | 0 B | 0 B | 0 B | 0 | 0 / 0 | 1 (`j`) | `0x89bb2d49` | auto-reloc | **PASS** | [cop_off.md](cop_off.md) |
| **`free_sap`** | `s50` | 4 B | 0 B | 0 B | 0 B | 0 | 0 / 0 | 1 (`j`) | `0x0d88337b` | auto-reloc | **PASS** | [free_sap.md](free_sap.md) |
| **`free_sap`** | `a05` | 4 B | 0 B | 0 B | 0 B | 0 | 0 / 0 | 1 (`j`) | `0x3db91e5e` | auto-reloc | **PASS** | [free_sap.md](free_sap.md) |
| **`hsl`** | `s50` | 596 B | 0 B | 0 B | 0 B | 0 | 0 / 0 | 1 (`ptr32`) | `0x01db6c3a` | auto-reloc | **PASS** | [hsl.md](hsl.md) |
| **`hsl`** | `a05` | 604 B | 0 B | 0 B | 0 B | 0 | 0 / 0 | 1 (`ptr32`) | `0x5e8b480c` | auto-reloc | **PASS** | [hsl.md](hsl.md) |
| **`immo_off`** | `s50` | 8 B | 0 B | 0 B | 0 B | 0 | 0 / 0 | 1 (`j`) | `0xab5fa45b` | auto-reloc | **PASS** | [immo_off.md](immo_off.md) |
| **`immo_off`** | `a05` | 8 B | 0 B | 0 B | 0 B | 0 | 0 / 0 | 1 (`j`) | `0x295f3852` | auto-reloc | **PASS** | [immo_off.md](immo_off.md) |
| **`multimap`** | `s50` | 6,228 B | 1,896 B | 60 B | 176 B | 2 | 21 / 5 | 20 (3 `ptr32`, 17 `call`) | `0x0a1d7bf8` | auto-reloc | **PASS** | [multimap.md](multimap.md) |
| **`multimap`** | `a05` | 6,248 B | 1,928 B | 60 B | 176 B | 2 | 21 / 5 | 20 (3 `ptr32`, 17 `call`) | `0x49bc4cca` | auto-reloc | **PASS** | [multimap.md](multimap.md) |
| **`sewg`** | `s50` | 104 B | 0 B | 0 B | 0 B | 0 | 1 / 1 | 5 (2 `call`, 3 `j`) | `0x0f9337ed` | auto-reloc | **PASS** | [sewg.md](sewg.md) |
| **`sewg`** | `a05` | 104 B | 0 B | 0 B | 0 B | 0 | 1 / 1 | 5 (2 `call`, 3 `j`) | `0x5f3325a4` | auto-reloc | **PASS** | [sewg.md](sewg.md) |
| **`swg`** | `s50` | 32 B | 0 B | 0 B | 0 B | 0 | 0 / 0 | 2 (`call`) | `0xb0ec010f` | auto-reloc | **PASS** | [swg.md](swg.md) |
| **`swg`** | `a05` | 32 B | 0 B | 0 B | 0 B | 0 | 0 / 0 | 2 (`call`) | `0x9f4e458d` | auto-reloc | **PASS** | [swg.md](swg.md) |

All 32 hook sites per target (`s50` and `a05`) are verified collision-free and carry explicit 4-byte `orig_bytes` signatures in `patch.{s50,a05}.json`.

---

## How to Reproduce

```bash
# Host unit tests + exhaustive logic proof tests
make test

# LLVM IR proofs + manifest checks (no Docker needed)
make verify-ir

# Full suite: test + verify-ir + build & verify all 16 .stp v2 patches (A05 & S50)
make verify
```

In GitHub Actions (`.github/workflows/ci.yml`), `rust-and-tools` runs `make verify-ir` equivalents (`--mode=ir` and `--mode=stp`) on every push/PR, and `tricore-pipeline` runs `--mode=elf` after building each patch in Docker against synthetic `s50` and `a05` stock images.

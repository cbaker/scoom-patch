# scoom-patch

A reverse-engineering and custom-patch workspace for **Continental Simos 18 & 18.10** ECUs (Infineon TriCore TC1791 — e.g. Simos 18.1 `SC800S50` / `5G0906259L__0002`, Simos 18.10 `SCGA050` / `SCGA0531`), set up to author custom patches in `#![no_std]` Rust, compile them for TC1791 via **Rust-to-C transpilation**, and inject `.stp` (**Scoom Patch**) files into firmware binaries using a native Rust CLI.

> **New to ECU reverse-engineering jargon?** Check out [glossary.md](glossary.md) for plain-English ("explain like I'm 5") definitions of terms like *code cave*, *cal cave*, *hook*, *hunk*, *A2L*, *XDF*, and the Rust-to-TriCore pipeline.
>
> **Patch inventory:** See [patches.md](patches.md) for the full catalog of available patches, feature guides, and supported ECU targets.
>
> **Safety proofs & verification:** See [docs/safety/README.md](docs/safety/README.md) for automated static verification (`P1`–`P7`), per-patch proof dossiers, and FMEA notes.

## Physical Test Inventory

Tracks hardware verification status for every patch across both supported ECU architectures. Update entries as patches complete bench and on-car testing.

- **Untested** — Static proofs and host unit tests pass; awaiting physical hardware testing.
- **Bench Verified** — Verified on a powered bench ECU (boot, diagnostics, and/or hook behavior confirmed).
- **On-Car Verified** — Verified in a running vehicle across normal and boundary operating conditions.

| Patch | Simos 18.1 (`S50` / `SC800S50`) | Simos 18.10 (`A05` / `SCGA050`) | Safety Proof | Notes |
| :--- | :---: | :---: | :--- | :--- |
| **`multimap`** | Untested | Untested | [multimap.md](docs/safety/multimap.md) | 20 hooks, 176 B worst-case stack, 60 B `.patch_ram` |
| **`hsl`** | Untested | Untested | [hsl.md](docs/safety/hsl.md) | Test SimosTools & VW_Flash logging + `n == 0` prog reboot |
| **`swg`** | Untested | Untested | [swg.md](docs/safety/swg.md) | Re-axis `ip_fac_bpa_sp[0..1]` for `(n, put_sp)` (auto-exported `.xdf`) |
| **`sewg`** | Untested | Untested | [sewg.md](docs/safety/sewg.md) | Set `lc_idx_bpa_swi=0`, `lc_idx_bpa_typ=0`, `lc_bpa_ctl_ena=0`, keep `c_conf_pin_var=0`; test pin A21 PWM (auto-exported `.xdf`) |
| **`cbrick`** | Untested | Untested | [cbrick.md](docs/safety/cbrick.md) | Pinned CBOOT cave; test normal vs fatal (`>= 0xA4`) reset |
| **`cop_off`** | Untested | Untested | [cop_off.md](docs/safety/cop_off.md) | Verify `tqi_teg_max_tur` and `lamb_ohp` stay active |
| **`free_sap`** | Untested | Untested | [free_sap.md](docs/safety/free_sap.md) | Confirm MSC1 `0x2003` relay stays off; SAV untouched |
| **`immo_off`** | Untested | Untested | [immo_off.md](docs/safety/immo_off.md) | `A05` hook structurally matched; pending bench/car check |

## Repository Layout

- `firmware/stock/` — User-supplied unmodified stock ECU binaries (not tracked in git; see [firmware/stock/README.md](firmware/stock/README.md) for placement paths and synthetic test images).
- `reference/` — Optional user-supplied OEM `.a2l` files for reverse-engineering (not tracked in git; see [reference/README.md](reference/README.md)).
- `ghidra/` — Reproducible Ghidra project setup (`bootstrap.sh`), TC1791 memory map (`SetupSimos18MemoryMap.java`), and `.stp` annotation script (`AnnotateStpPatch.java`).
- `src/simos18/` — `#![no_std]` Rust support crate (TC1791 memory map, volatile MMIO helpers, panic-free calibration math/interpolation, and per-box-code definitions under `src/targets/` such as `s50` and `a05`).
- `src/patches/` — Custom `#![no_std]` Rust patch crates + `patch.json` manifests.
- `tricore/` — Shared TC1791 linker section script (`simos18_sections.ld`, paired with `stp find-cave --emit-ld`), manual override scripts (`simos18_s50.ld`, `simos18_template.ld`), freestanding `llvm-cbe` compatibility header (`cbe_compat.h`), and TriCore C/asm intrinsics (`tricore_intrinsics.c`).
- `docker/` — Reproducible container (`Dockerfile.tricore`) bundling `llvm-cbe` and `tricore-elf-gcc` for macOS Apple Silicon and Linux.
- `src/stp/` — Native Rust CLI (`stp`) to auto-discover safe flash caves (`find-cave`), pack relocatable `.stp` v2 patches (`pack`), inspect patches (`inspect`), dynamically relocate/stack patches (`inject`), check if patches are installed (`check`), and cleanly uninstall patches (`remove`).
- `tools/build_patch.sh` — End-to-end Rust -> LLVM bitcode -> C -> TriCore ELF -> `.stp` + patched `.bin` build script.
- `tools/verify_proofs.py` — Automated static safety verifier for LLVM IR, TriCore ELF/disassembly, manifests, and `.stp` v2 patches.
- `docs/safety/` — Safety proof methodology ([docs/safety/README.md](docs/safety/README.md)) and per-patch proof dossiers.
- `patches/` — Output directory for locally built `.stp` patch files (kept empty via `.gitkeep`; prebuilt `.stp` patches and `SHA256SUMS.txt` are published on GitHub Releases).

## Rust-to-C-to-TriCore Build Pipeline

Upstream LLVM does not ship a mainline TriCore backend, so `scoom-patch` compiles `#![no_std]` Rust into TC1791 machine code via C transpilation:

```text
#![no_std] Rust (src/patches/<name>)
   │  cargo rustc --target riscv32i-unknown-none-elf --release -- --emit=llvm-bc
   │  (32-bit little-endian, fat LTO, single codegen unit, panic=abort)
   ▼
LLVM Bitcode (build/<name>/<name>.bc)
   │  llvm-cbe
   ▼
Freestanding C (build/<name>/<name>.cbe.c)
   │  stp find-cave -> build/<name>/auto_caves.ld
   │  tricore-elf-gcc -mcpu=tc1791 -Os -ffreestanding -nostdlib -T auto_caves.ld -Wl,--gc-sections,-q
   ▼
TriCore TC1791 ELF (with preserved .rela.text / .rela.cal_cave relocations)
   │  cargo run --release -p stp -- pack patch.json --elf <name>.elf ...
   ▼
Relocatable Scoom Patch (patches/<name>.stp v2) + Patched ECU Binary (build/<name>/<name>.bin)
```

### Quick Start

```bash
# 1. Run host unit tests & exhaustive logic proof tests (simos18, patches, and stp injector)
make test

# 2. Verify LLVM IR proofs + manifests + tracked .stp v2 patches (no Docker needed)
make verify-ir

# 3. Emit 32-bit LE LLVM bitcode locally (no Docker/TriCore toolchain needed)
make bc PATCH=example_patch

# 4. Build the Docker image containing llvm-cbe + tricore-elf-gcc (one-time)
make docker-image

# 5. Run full Rust -> C -> TriCore ELF -> .stp + patched .bin build
make patch PATCH=my_patch TARGET=s50
# (or TARGET=a05 STOCK=firmware/stock/<a05>.bin)

# 6. Run full safety verification (test + verify-ir + TriCore ELF/disasm proofs for S50 & A05)
make verify
```

## Scoom Patch (`.stp`) Injector CLI (`src/stp`)

```bash
# Build the Rust stp CLI
make stp

# Auto-discover safe ASW code caves and CAL caves in a stock binary
cargo run --release -p stp -- find-cave --stock firmware/stock/5G0906259L__0002.bin --sw-id SC800S50

# Inspect a .stp patch and verify it against stock firmware
cargo run --release -p stp -- inspect patches/swg.stp

# Inject and dynamically relocate/stack multiple .stp patches into stock firmware
# (automatically emits build/patched.xdf when any patch has CAL_CAVE data or embedded OEM cal_defs, e.g. multimap/swg/sewg; use --emit-xdf / --emit-xml / --no-xdf to customize)
cargo run --release -p stp -- inject patches/swg.stp patches/multimap.stp -o build/patched.bin --emit-xml build/patched.xml --emit-cal-map build/cal_map.json

# Check whether one or more .stp patches are installed in a binary (supports relocated .stp v2)
cargo run --release -p stp -- check patches/swg.stp --bin build/patched.bin

# Cleanly remove one or more .stp patches from a binary without disturbing other stacked patches
cargo run --release -p stp -- remove patches/swg.stp --bin build/patched.bin -o build/unpatched.bin

# Create a fixed-address (.stp v1) patch by diffing a modified binary against stock
cargo run --release -p stp -- create build/custom.bin --stock firmware/stock/<stock>.bin --name my_patch --sw-id SCGA050 -o patches/my_patch.stp
```

### Verified S50 (`5G0906259L__0002`) Flash Caves

| Region | TC1791 Address Range | File Offset Range | Size | Linker Section |
| :--- | :--- | :--- | :--- | :--- |
| `CODE_CAVE` (Primary) | `0x80131100–0x8013FA00` | `0x131100–0x13FA00` | ~58 KiB | `.text`, `.rodata` |
| `CAL_CAVE` (Primary) | `0x8087CB10–0x8087FA00` | `0x27CB10–0x27FA00` | ~11.7 KiB | `.cal_cave` |

## License

This project is licensed under the **GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`)** — see [LICENSE](LICENSE) for full terms. Any project or codebase that incorporates this source code must also be open-sourced under the same license, both when distributing binaries/patches and when running modified versions as a network/hosted service.

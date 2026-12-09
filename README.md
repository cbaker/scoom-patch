# scoom-patch

A clean-room reverse-engineering and custom-patch workspace for **Continental Simos 18** ECUs (starting with `5G0906259L__0002`, `SC800S50` box code), set up to author custom patches in `#![no_std]` Rust, compile them for Infineon TriCore TC1791 via **Rust-to-C transpilation**, and inject `.stp` (**Scoom Patch**) files into firmware binaries using a native Rust CLI.

## Repository Layout

- `firmware/stock/` — Unmodified stock ECU binary (`5G0906259L__0002.bin`) used as the Ghidra baseline and patch target.
- `ghidra/` — Reproducible Ghidra project setup (`bootstrap.sh`), TC1791 memory map (`SetupSimos18MemoryMap.java`), and `.stp` annotation script (`AnnotateStpPatch.java`).
- `src/simos18/` — `#![no_std]` Rust support crate (TC1791 memory map, verified S50 flash caves, volatile MMIO helpers, panic-free calibration math/interpolation, S50 address definitions).
- `src/patches/` — Custom `#![no_std]` Rust patch crates (starting with `example_patch/` + `patch.json` manifest).
- `tricore/` — Infineon TriCore TC1791 linker script (`simos18_s50.ld`), freestanding `llvm-cbe` compatibility header (`cbe_compat.h`), and TriCore C/asm intrinsics (`tricore_intrinsics.c`).
- `docker/` — Reproducible container (`Dockerfile.tricore`) bundling `llvm-cbe` and `tricore-elf-gcc` for macOS Apple Silicon and Linux.
- `tools/stp/` — Native Rust CLI (`stp`) to pack, inspect, and inject `.stp` patches into Simos 18 firmware binaries.
- `tools/build_patch.sh` — End-to-end Rust -> LLVM bitcode -> C -> TriCore ELF -> `.stp` + patched `.bin` build script.
- `patches/` — Generated custom `.stp` patch files.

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
   │  tricore-elf-gcc -mcpu=tc1791 -Os -ffreestanding -nostdlib -T tricore/simos18_s50.ld
   ▼
TriCore TC1791 ELF + raw cave binaries (code_cave.bin, cal_cave.bin)
   │  cargo run --release -p stp -- pack patch.json ...
   ▼
Scoom Patch (patches/<name>.stp) + Patched ECU Binary (build/<name>/<name>.bin)
```

### Quick Start

```bash
# 1. Run host unit tests (simos18, patches, and stp injector)
make test

# 2. Emit 32-bit LE LLVM bitcode locally (no Docker/TriCore toolchain needed)
make bc PATCH=example_patch

# 3. Build the Docker image containing llvm-cbe + tricore-elf-gcc (one-time)
make docker-image

# 4. Run full Rust -> C -> TriCore ELF -> .stp + patched .bin build
make patch PATCH=example_patch
```

## Scoom Patch (`.stp`) Injector CLI (`tools/stp`)

```bash
# Build the Rust stp CLI
make stp

# Inspect a .stp patch and verify it against stock firmware
cargo run --release -p stp -- inspect patches/example_patch.stp

# Inject one or more .stp patches into stock firmware (checks stock bytes & hunk collisions)
cargo run --release -p stp -- inject patches/example_patch.stp -o build/patched.bin

# Create a .stp patch by diffing a modified 4 MiB binary against stock
cargo run --release -p stp -- create build/custom.bin --name my_patch -o patches/my_patch.stp
```

### Verified S50 (`5G0906259L__0002`) Flash Caves

| Region | TC1791 Address Range | File Offset Range | Size | Linker Section |
| :--- | :--- | :--- | :--- | :--- |
| `CODE_CAVE` (Primary) | `0x80131100–0x8013FA00` | `0x131100–0x13FA00` | ~58 KiB | `.text`, `.rodata` |
| `CAL_CAVE` (Primary) | `0x8087CB10–0x8087FA00` | `0x27CB10–0x27FA00` | ~11.7 KiB | `.cal_cave` |

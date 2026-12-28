# Scoom-Patch Feature Guide

Open-source ECU patches built in Rust for **Continental Simos 18.1 (`S50` / MK7)** and **Simos 18.10 (`A05` / MK7.5)**. Designed to be safer, cleaner, and easier to live with than the public freeware binary patches—while staying completely transparent.

> Want the deeper engineering breakdown or ECU jargon translated? Check out [README.md](README.md) and [glossary.md](glossary.md).

---

## Why Choose `scoom-patch`?

- **Open-source, unit-tested, and auditable by the community:** No mystery black-box blobs. Every patch is readable Rust backed by automated tests you can inspect and run yourself.
- **Stack freely, remove cleanly:** Mix and match patches in a single pass with zero conflict headaches. Check what's installed or pull a single patch back out without rebuilding from scratch.
- **Auto-generated TunerPro XDFs:** Tuning definitions live right inside the patch and export automatically on inject—no hunting through forums for outdated XDFs or broken offsets.
- **Built for both MK7 & MK7.5:** One unified codebase powers Simos 18.1 (`S50`) and Simos 18.10 (`A05`), so improvements land on both platforms together.
- **Plays nice with community loggers:** Live logging compatibility with **SimosTools** and **VW_Flash** is protected automatically so patches never step on your logs.
- **Built-in safety checks:** Every patch verifies it matches the right stock software and passes checksum validation before touching your binary.

---

## Available Patches

| Patch | What It Does | Targets |
| :--- | :--- | :--- |
| **`multimap`** | Cruise-stalk map switching, ethanol flex fuel, and quiet rolling antilag | `S50`, `A05` |
| **`hsl`** | High-speed OBD data logging and flashing support | `S50`, `A05` |
| **`swg`** | Simple direct **RPM × Target Boost** wastegate control | `S50`, `A05` |
| **`cbrick`** | Bootloader crash recovery to help prevent bricked ECUs | `S50`, `A05` |
| **`cop_off`** | Removes the catalyst/GPF torque ceiling for high-power builds | `S50`, `A05` |
| **`free_sap`** | Keeps the Secondary Air Pump output permanently off | `S50`, `A05` |
| **`immo_off`** | Software immobilizer bypass for swaps, bench ECUs, and race cars | `S50`, `A05`* |

*\*`immo_off` on `A05` is structurally matched and awaiting on-car verification.*

---

### `multimap` — Map Switching, Flex Fuel, & Quiet Rolling Antilag
Switch between up to five custom maps right from your cruise-control stalk, with a live tachometer needle indicator and memory that survives turning the key off. Built-in ethanol flex-fuel blending smoothly adjusts boost, timing, fueling, port/direct injection split, and intake-temp ignition trim per map.

On top of that, it includes **quiet rolling antilag**—no harsh spark or cylinder cuts—tuned to stay smooth on both torque-based and max-boost setups, with safety limits for pedal, brake, clutch, speed, EGT, and cooldown. Compared to the public freeware multi-map patch, you get a cleaner footprint, real rolling antilag out of the box, per-map flex toggles, automatic TunerPro XDF generation, and community-auditable tests.

### `hsl` — High-Speed Logger
Unlocks fast OBD memory logging and flashing support compatible with **SimosTools** and **VW_Flash**, including an engine-off safety-interlocked reboot into programming mode. Unlike the public freeware logger patch, it relocates automatically to stack cleanly with anything else, is unit-tested for buffer safety, and is built to keep community logger memory protected.

### `swg` — Simple Wastegate
Replaces the complicated factory turbine physics model with a straightforward **RPM × Target Boost** wastegate table—a huge win when dialing in a bigger turbo—while keeping factory valve-lift switching and safety controls intact. Lightweight, zero extra calibration clutter, and cleanly engineered for both `S50` and `A05` instead of fragile raw binary edits.

### `cbrick` — Anti-Brick Crash Recovery
A safety net for your ECU: if something crashes hard instead of performing a normal shutdown, the ECU stays in OBD-recoverable bootloader mode instead of endlessly boot-looping. Unlike the public freeware recovery patch, it is cleanly aligned, self-contained inside the bootloader (so it still works even if the engine app is erased), and exhaustively unit-tested against every possible reset state.

### `cop_off` — Catalyst Overheating Torque-Limit Bypass
Lifts the factory catalyst overheating power/torque ceiling (and GPF torque limit on Simos 18.10) that quietly holds back high-power builds, while keeping turbocharger overheating protection and fuel-enrichment cooling active. Delivered as a clean, auditable, reversible patch instead of an inline hex overwrite.

### `free_sap` — Secondary Air Pump Disable
Keeps the Secondary Air Pump output off on pump-deleted setups without disturbing the air valve or diagnostics. Replaces an unverified raw byte tweak with a readable, checksum-verified patch you can easily inspect, verify, or uninstall.

### `immo_off` — Immobilizer Bypass
Bypasses the software immobilizer check for bench testing, engine swaps, and dedicated motorsport builds (`A05` awaiting on-car verification). Same story as the rest of the suite: transparent, verified, and cleanly removable instead of an opaque hex edit.

---

## Stack & Go

```bash
# Stack multiple patches into one binary (+ auto-export TunerPro XDF)
cargo run --release -p stp -- inject \
  patches/cbrick.stp patches/hsl.stp patches/swg.stp patches/cop_off.stp patches/multimap.stp \
  -o build/patched.bin

# Check what's installed
cargo run --release -p stp -- check patches/hsl.stp patches/multimap.stp --bin build/patched.bin

# Remove one patch without touching the rest
cargo run --release -p stp -- remove patches/cop_off.stp --bin build/patched.bin -o build/unpatched.bin
```

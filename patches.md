# Scoom-Patch Feature Guide

Open-source ECU patches built in Rust for **Continental Simos 18.1 (`S50` / MK7)** and **Simos 18.10 (`A05` / MK7.5)**. Designed to be transparent, easy to stack, and pleasant to tune.

> Want the deeper engineering breakdown, safety proofs, or ECU jargon translated? Check out [README.md](README.md), [docs/safety/README.md](docs/safety/README.md), and [glossary.md](glossary.md).

---

## Why Choose `scoom-patch`?

- **Open-source, unit-tested, and auditable by the community:** No mystery black-box blobs. Every patch is readable Rust backed by automated tests you can inspect and run yourself.
- **Stack freely, remove cleanly:** Mix and match patches in a single pass with zero conflict headaches. Check what's installed or pull a single patch back out without rebuilding from scratch.
- **Auto-generated TunerPro XDFs:** Tuning definitions live right inside the patch and export automatically on inject—covering both relocated `CAL_CAVE` tables (`multimap`) and re-axised/OEM flash tables on zero-`CAL_CAVE` patches (`swg`, `sewg`), with no hunting through forums for outdated XDFs or broken offsets.
- **Built for both MK7 & MK7.5:** One unified codebase powers Simos 18.1 (`S50`) and Simos 18.10 (`A05`), so improvements land on both platforms together.
- **Plays nice with community loggers:** Live logging compatibility with **SimosTools** and **VW_Flash** is protected automatically so patches never step on your logs.
- **Built-in safety checks:** Every patch verifies it matches the right stock software and passes checksum validation before touching your binary.

---

## Available Patches

| Patch | What It Does | Targets | Safety Proof |
| :--- | :--- | :--- | :--- |
| **`multimap`** | Cruise-stalk map switching, ethanol flex fuel, and quiet rolling antilag | `S50`, `A05` | [multimap.md](docs/safety/multimap.md) |
| **`hsl`** | High-speed OBD data logging and flashing support | `S50`, `A05` | [hsl.md](docs/safety/hsl.md) |
| **`swg`** | Simple direct **RPM × Target Boost** wastegate control | `S50`, `A05` | [swg.md](docs/safety/swg.md) |
| **`sewg`** | Simple **external/pneumatic** wastegate (`RPM × Target Boost` + pin A21 `PWM_WG`) | `S50`, `A05` | [sewg.md](docs/safety/sewg.md) |
| **`cbrick`** | Bootloader crash recovery to help prevent bricked ECUs | `S50`, `A05` | [cbrick.md](docs/safety/cbrick.md) |
| **`cop_off`** | Removes the catalyst/GPF torque ceiling for high-power builds | `S50`, `A05` | [cop_off.md](docs/safety/cop_off.md) |
| **`free_sap`** | Keeps the Secondary Air Pump output permanently off | `S50`, `A05` | [free_sap.md](docs/safety/free_sap.md) |
| **`immo_off`** | Software immobilizer bypass for swaps, bench ECUs, and race cars | `S50`, `A05`* | [immo_off.md](docs/safety/immo_off.md) |

*\*`immo_off` on `A05` is structurally matched and awaiting on-car verification.*

---

### `multimap` — Map Switching, Flex Fuel, & Quiet Rolling Antilag
Switch between up to five custom maps right from your cruise-control stalk, with a live tachometer needle indicator and memory that survives turning the key off. Built-in ethanol flex-fuel blending smoothly adjusts boost, timing, fueling, port/direct injection split, and intake-temp ignition trim—with **independent per-map enable toggles for each channel**.

Unlike the public freeware multi-map patch, this one also includes **quiet, non-SCC rolling antilag**: instead of violent spark or cylinder cuts, it pairs a **PI controller for throttle modulation** with a **P controller for ignition retard** (backed by EGT-compensated base timing and safety limits for pedal, brake, clutch, speed, EGT, and cooldown). It's built to stay smooth on both torque-based and max-boost tunes, and ships with built-in TunerPro XDF definitions that export automatically.

### `hsl` — High-Speed Logger
Unlocks fast OBD memory logging and flashing support compatible with **SimosTools** and **VW_Flash**, including an engine-off safety-interlocked reboot into programming mode. Unlike the public freeware logger patch (which sits at a fixed flash address), it **auto-relocates** so it stacks cleanly alongside anything else, and adds hardened buffer-length bounds checks verified by unit tests.

### `swg` — Simple Wastegate
Replaces the complicated factory turbine physics model with a straightforward **RPM × Target Boost** wastegate table for easier big-turbo tuning, while keeping factory valve-lift switching and safety controls intact. Auto-exports a TunerPro `.xdf` pointing directly to the re-axised OEM `ip_fac_bpa_sp[0..1]` tables and `(n, put_sp)` axes on inject.

### `sewg` — Simple External (Pneumatic) Wastegate
Enables **RPM × Target Boost** pneumatic / MAC-valve external wastegate control on ECU **pin A21** (`PWM_WG`) safely—detaching `SAV` from the shared PWM channel, keeping `c_conf_pin_var = 0` so `S50`'s electric coolant thermostat (`RVC` / N493) stays active, and replacing the stubbed-out `PWM_WG` BSW functions on `A05`. Auto-exports a TunerPro `.xdf` covering the re-axised precontrol maps, pneumatic switch/frequency scalars, and EPC/manual MAC-valve PWM tables on inject.

### `cbrick` — Anti-Brick Crash Recovery
A safety net for your ECU: after an abnormal crash or watchdog trap, it keeps the ECU in OBD-recoverable bootloader mode instead of endlessly boot-looping into a broken engine app. Normal shutdowns and power cycles pass straight through untouched.

### `cop_off` — Catalyst Overheating Torque-Limit Bypass
Lifts the factory catalyst overheating power/torque ceiling (and GPF torque limit on Simos 18.10) that quietly holds back high-power builds, while keeping turbocharger overheating protection and fuel-enrichment cooling active.

### `free_sap` — Secondary Air Pump Disable
Keeps the Secondary Air Pump output off on pump-deleted setups without disturbing the air valve or diagnostics.

### `immo_off` — Immobilizer Bypass
Bypasses the software immobilizer check for bench testing, engine swaps, and dedicated motorsport builds (`A05` awaiting on-car verification).

---

## Stack & Go

Prebuilt `.stp` patches (plus `SHA256SUMS.txt`) are published on **GitHub Releases**. You can also build all 16 patches locally into `patches/` with `make patches` (no OEM firmware required).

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

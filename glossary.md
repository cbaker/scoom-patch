# Scoom-Patch Plain-English Glossary (ELI5 Edition)

ECU reverse-engineering and embedded compilers throw around a lot of intimidating 3-letter acronyms and wizard jargon. Almost all of them are actually very simple ideas hiding behind scary names.

Here is every term used in `scoom-patch`—across the tooling, SDK, and all patch crates in `src/patches/`—explained like you're 5, followed by how it actually shows up in this repo.

---

## 1. Patching & Reverse-Engineering Jargon

### Code Cave (`CODE_CAVE`)
- **ELI5:** Imagine a printed hardcover book. You want to add a new paragraph to Chapter 4, but there's no room on page 50—if you shoved words in, every page number in the rest of the book would shift and break the index. Luckily, pages 180–195 were left **completely blank** by the publisher! That blank space is a **code cave**: an empty corner of the book where you can write your new instructions without bumping anything else out of place.
- **In Simos 18:** Continental didn't fill 100% of the 2 MiB program flash chip (`PFLASH0`). On S50, `0x80131100` to `0x8013FA00` (~58 KiB) is all zeros and nothing uses it. Rather than hardcoding cave addresses by hand, `stp find-cave` automatically discovers safe flash caves inside whitelisted ASW and CAL partitions while guarding signature/CRC trailers (like `0xXXFA00–0xXXFFFF`). Bootloader patches like `cbrick` are the exception: they pin their `code_cave` inside blank **CBOOT** flash (`0x80036E00` on `s50`, `0x80818D00` on `a05`) so recovery stays self-contained even if ASW is erased.

### Cal Cave (`CAL_CAVE`)
- **ELI5:** Just like a code cave, except instead of writing *verb instructions* ("do this, add that"), you use blank pages in the back of the book to write *adjustable numbers and tables* (like a map count, a boost ceiling, or a flex-fuel curve) that a tuner can edit later without touching your code.
- **In Simos 18:** Empty space inside the Calibration flash chip (`PFLASH1`, e.g. `0x8087CB10–0x8087FA00` on S50). When a patch tags a Rust struct with `.cal_cave` (like `MULTIMAP_CAL` in `src/patches/multimap`), it lands here. `stp` reads the manifest's `cal_defs` metadata and exports tuner-friendly `.xdf`, `.xml`, and `cal_map.json` files adjusted to wherever the cave lands. Stateless patches (`swg`, `sewg`, `cbrick`, `cop_off`, `free_sap`, `hsl`, and `immo_off`) need zero `CAL_CAVE`—though `swg` and `sewg` still embed `cal_defs` pointing directly to fixed OEM flash addresses so `stp inject` auto-exports ready-to-use `.xdf`/`.xml` definitions for them.

### Hook (and Callsite)
- **ELI5:** Writing new instructions on blank page 180 (`CODE_CAVE`) doesn't do anything unless the reader actually flips there! A **hook** is crossing out *one tiny sentence* on page 50 and replacing it with a sticky note that says: *"Flip to page 180, follow the instructions there, and then come right back here!"* The exact spot on page 50 where you stick that note is the **callsite**.
- **In Simos 18:** Every `patch.<target>.json` manifest uses one of three hook kinds:
  - **`call`**: A 4-byte TriCore `call` instruction. Hardware automatically saves the Upper Context and returns straight to the next stock instruction when our function finishes (used by `swg`, `sewg`'s pneumatic axis lookups, `cbrick`, and most `multimap` hooks).
  - **`j`**: A 4-byte tail-jump that preserves the caller's return address register (`a11`), so our function's `ret` returns directly to the original caller with no extra stack frame (used by `cop_off`, `free_sap`, `immo_off`, and `sewg`'s BSW `PWM_WG` duty/frequency and `SAV` no-op hooks).
  - **`ptr32`**: Replacing a 32-bit function pointer inside a stock dispatch or callback table instead of overwriting executable instructions (used by `hsl` for the UDS `0x3E` handler and `multimap` for NVM load/store/reset callbacks).

### Hunk
- **ELI5:** One individual "sticker" inside a patch file. Instead of sharing an entire 4-megabyte copy of the book just to change three spots, a patch lists a few **hunks**: *"At page X, replace these old bytes with these new bytes."*
- **In Simos 18:** Our `swg.stp` patch has **3 hunks**: 1 hunk for the code cave and 2 tiny 4-byte `call` hook hunks (no cal cave). `sewg.stp` has **6 hunks**: 1 code cave hunk, 2 `call` hooks, and 3 `j` hooks (also zero cal cave). By contrast, `multimap.stp` has a code cave hunk, a cal cave hunk, and 20 hook hunks. Each hunk also remembers the original stock bytes so `stp` refuses to patch the wrong file by accident.

### Scratch RAM (`PATCH_RAM`)
- **ELI5:** A small whiteboard. Flash caves (`CODE_CAVE` and `CAL_CAVE`) are etched in permanent ink while the engine is running—the ECU can *read* them, not scribble on them. If your patch needs to remember something that changes every millisecond (like "was the cruise-control button held down for 2 seconds?"), it needs a blank corner of the ECU's whiteboard (**RAM**) that the factory code isn't already using.
- **In Simos 18:** An unused slice of `DSPR` or `LMU` RAM. Always double-check in Ghidra that stock code never touches an address before writing to RAM! `multimap` stores `MULTIMAP_STATE` in `.patch_ram` at `0xD000F900` (`NOLOAD`, guarded on cold boot by `STATE_MAGIC` `"SCMM"`), while stateless patches like `swg`, `sewg`, `cbrick`, `cop_off`, `free_sap`, `hsl`, and `immo_off` need zero `PATCH_RAM`. To avoid colliding with external community tools, `stp` also blacklists reserved RAM windows—specifically the SimosTools / `VW_Flash` HSL descriptor buffer at `0xB001E700–0xB001FF00` (and its cached mirror `0x9001E700–0x9001FF00`).

### `.stp` (Scoom Patch)
- **ELI5:** An envelope format for mailing hunks around. An older **v1** envelope says *"paste this strictly on page 180,"* while **v2** adds a note saying *"put this on any blank page and update the page numbers inside it"*—so multiple patches can share the same book without stepping on each other.
- **In Simos 18:** `.stp` (**Scoom Patch**) is our own format built and verified by `src/stp`. Every `.stp` file starts with a `SCOOMSTP` header (target software ID like `SC800S50` or `SCGA050`, patch name, and CRC32 integrity checksum) followed by hunks containing original stock bytes and replacement bytes. There are two versions:
  - **`.stp` v1 (fixed-address):** Bakes hunks at one hardcoded flash address with no relocation metadata. Still used when diffing a modified `.bin` against stock with `stp create` (where no compiler `.elf` exists), when packing raw binaries without an `.elf`, or when passing `--v1` to `stp pack`.
  - **`.stp` v2 (relocatable — default for all compiled Rust patches):** Adds up to two optional trailers: `STPR` (cave alignment/pinning metadata, TriCore relocations, exported symbols, and symbolic hooks) and `STPC` (`cal_defs` calibration metadata—supporting both relocated `CAL_CAVE` offsets and fixed absolute OEM TC1791 flash addresses `>= 0x80000000`, enabling `.xdf`/`.xml` export even for zero-`CAL_CAVE` patches like `swg` and `sewg`). Because v2 patches are **relocatable**, `stp inject` can dynamically place and stack multiple patches into free flash caves without overlap (even alongside fixed v1 patches), emit `.xdf`/`.xml` tuner files adjusted to wherever `CAL_CAVE` landed, and let `stp check` and `stp remove` verify or cleanly uninstall a relocated patch without disturbing the others.

---

## 2. ECU Hardware & Memory Words

### ECU (Engine Control Unit) & Simos 18 / 18.10
- **ELI5:** The car's brain. Thousands of times a second, it reads sensors (pedal position, RPM, boost pressure, oxygen) and commands actuators (spark plugs, fuel injectors, throttle, wastegate). **Continental Simos 18** (VW/Audi MQB Gen 3, e.g. MK7 Golf R / GTI) and **Simos 18.10** (MK7.5) are specific models of that brain.

### Box Code / SW ID (`5G0906259L__0002`, `SC800S50`, `8V0906259Q__0002`, `SCGA050`, `EPK`)
- **ELI5:** Editions of the textbook. Even on the exact same car engine family, VW/Audi released different software editions. On different editions, functions and tables move to different page numbers—so a patch built for `SC800S50` must only be applied to `SC800S50`! The **EPK** is a short version stamp printed inside the calibration area so tools can verify which edition is loaded.
- **In `scoom-patch`:** Our primary targets are:
  - **`s50` (Simos 18.1):** box code `5G0906259L__0002`, SW ID `SC800S50`.
  - **`a05` (Simos 18.10):** box code `8V0906259Q__0002`, SW ID `SCGA050`.

### TriCore (`TC1791`)
- **ELI5:** The specific brand and language of the CPU chip inside Simos 18 (made by Infineon). Just like your Mac speaks ARM (`aarch64`) and a PC speaks Intel/AMD (`x86_64`), the Simos 18 brain speaks **TriCore TC1791**.

### Stock Binary (`.bin`)
- **ELI5:** A complete, byte-for-byte photocopy of the factory book inside the ECU (`firmware/stock/5G0906259L__0002.bin` for `s50` and `firmware/stock/8V0906259Q__0002.bin` for `a05`, stored as 4 MiB / 4,194,304-byte dumps; some Simos 18.10 logical images are 3 MiB).

### SBOOT, CBOOT, BSW, ASW, and CAL
- **ELI5:** The sections of the ECU's book:
  - **SBOOT / CBOOT (Bootloaders):** The wake-up and flashing front desk. Checks signatures and handles OBD/bench flashing. Leave this alone unless you know exactly what you're doing (and keep anti-brick patches like `cbrick` strictly self-contained inside CBOOT).
  - **BSW (Basic Software):** The low-level plumbing/driver layer—digital I/O and smart power-stage drivers (DIO/MSC), GPTA hardware PWM drivers, non-volatile memory (NVM) callbacks, and UDS diagnostic transport—that `free_sap`, `sewg`, `hsl`, and `multimap` interface with.
  - **ASW (Application Software):** All the actual engine-running logic ("read RPM, look up boost table, move wastegate"). Lives in `PFLASH0`.
  - **CAL (Calibration):** All the lookup tables, axes, and limits that VW engineers (and aftermarket tuners) adjust for different power levels or climates. Lives in `PFLASH1`.

### Flash (`PFLASH0`, `PFLASH1`) vs. RAM (`DSPR`, `LMU`)
- **ELI5:**
  - **Flash (`PFLASH0`, `PFLASH1`):** Permanent storage (like a book or SSD). Keeps its data when you turn the car off. Cannot be scribbled on casually during normal driving.
  - **RAM (`DSPR`, `LMU`):** Working memory / whiteboard. Super fast to read and write every microsecond (live RPM, live boost target), wiped clean whenever the ECU loses power:
    - **`DSPR` (`0xD000xxxx`):** Core-local scratchpad RAM (super fast; used for `multimap`'s `PATCH_RAM` and most S50 engine signals).
    - **`LMU` (`0x9000xxxx` cached / `0xB000xxxx` uncached):** Shared RAM that survives warm/soft resets—used for `cbrick`'s persistent reset-reason byte, `hsl`'s programming-session magic bytes, and A05 engine signals like `n` and `put_sp`.

### NVM (Non-Volatile Memory)
- **ELI5:** A tiny sticky-note vault that remembers a few settings even after you turn the car off and disconnect the key (unlike normal RAM, which forgets).
- **In Simos 18:** `multimap` hooks the stock 104-byte NVM block's load/store/reset callbacks and persists the active map slot in spare halfword `+40` (tagged `0xA500 | slot` so uninitialized garbage is safely ignored).

### Cached (`0x80xxxxxx`) vs. Uncached (`0xA0xxxxxx`) Mirror
- **ELI5:** Two windows looking into the **exact same room**. On the TC1791 chip, address `0x80800008` and `0xA0800008` point to the exact same physical byte in flash! The `0x80...` window uses a fast CPU speed-reader cache (great for code), while the `0xA0...` window bypasses the cache and reads straight from flash every time (OEM `.a2l` files usually list calibration tables using `0xA0...`). The same idea applies to LMU RAM: `0x90xxxxxx` is cached and `0xB0xxxxxx` is uncached.

### Registers (`d0–d15`, `a0–a15`) & Small Data Area (`a0`)
- **ELI5:** The CPU's hands. Before the CPU can add two numbers or jump to an address, it picks them up from RAM/Flash into tiny ultra-fast slots right inside the processor:
  - **`d0–d15` (Data registers):** Hold numbers (like RPM = `3500`).
  - **`a0–a15` (Address registers):** Hold memory pointers ("go look at address `0xD0012400`").
  - **`a0` (Small Data Area / SDA):** A special "bookmark" register permanently parked in the middle of RAM (`0xD0018000` on S50 ASW) so stock code can grab popular RAM variables using short, compact instructions like `[a0 - 0x5C00]` instead of spelling out full 32-bit addresses every time. *(Rule: patches must never change `a0`, `a1`, `a8`, or `a9`!)*

### Calling Convention / EABI (Upper vs. Lower Context)
- **ELI5:** Polite rules for borrowing tools when one function calls another. If Function A calls Function B, who is responsible for putting the registers ("hands") back the way they were?
  - On TriCore, pointers passed into a function go in `a4, a5, ...` and numbers go in `d4, d5, ...`.
  - When a `call` instruction runs, TriCore hardware **automatically** snapshots `d8–d15` and `a10–a15` (**Upper Context**) and restores them on `ret`.
  - `d0–d7` and `a2–a7` (**Lower Context**) are scratch pads that any normal `call` is allowed to overwrite. That's why hooking an existing `call` instruction is so safe!

### `volatile` / MMIO (`simos18::mmio`)
- **ELI5:** Compilers love taking shortcuts. If normal code reads a variable twice without changing it, a clever compiler says *"I already know what's in there, I won't bother checking again!"* Marking a read or write **`volatile`** tells the compiler: **"Do NOT guess or skip this! Outside hardware or another ECU task changes this RAM/flash behind your back—actually go read/write the exact memory address right now!"**

---

## 3. Reverse-Engineering, Tuning, & Math Terms

### Ghidra (Disassembly, Decompilation, & Xrefs)
- **ELI5:** An X-ray machine for binary files:
  - **Disassembly:** Translates raw hex bytes (`b9 04 40 0a`) into human-readable CPU instructions (`ld.hu d4, [a0]-0x5C00`).
  - **Decompilation:** Translates stacks of CPU instructions back into approximate C code (`if` statements, loops, function calls) so humans can read the logic fast.
  - **Xrefs (Cross-References):** Answers *"Who uses this?"* Give Ghidra a RAM address (like `0xD0012400` for RPM) or a table address, and xrefs list every single function in the ECU that reads or writes it.

### A2L File (`.a2l`)
- **ELI5:** The factory Rosetta Stone! When Continental compiled the ECU firmware, their build system spit out a giant text dictionary (`reference/SC8S5031_C_OEM.a2l` for S50, `reference/SCGA0531_C_OEM.a2l` for A05) listing the real engineering name, description, memory address, data type, and math formula (scaling) for tens of thousands of RAM variables and calibration maps.

### XDF File (`.xdf`) & `cal_defs`
- **ELI5:** A smaller, tuner-friendly map legend used by **TunerPro** (similar to a Map Pack / `.kp` in WinOLS). It tells tuning software *"At address `0x8087CB10`, show a slider called `Active Map Count`"* so tuners can edit tables with nice graphs instead of a raw hex editor.
- **In `scoom-patch`:** Whenever a patch defines `cal_defs` in its manifest, `stp inject` automatically generates an `.xdf` file (plus optional `.xml` via `--emit-xml`). That works both for relocated `CAL_CAVE` entries (like `multimap`'s `Active Map Count`, per-map `put_sp` boost ceilings, flex-fuel adders, and rolling antilag settings) and for fixed absolute OEM flash addresses on zero-`CAL_CAVE` patches (`swg`'s re-axised `ip_fac_bpa_sp[0..1]` + `(n, put_sp)` axes, and `sewg`'s 20-entry pneumatic config/frequency/EPC/PWM set).

### Axis, Map (1D / 2D), & Interpolation
- **ELI5:** A multiplication-style grid chart.
  - An **Axis** is the row or column header (e.g., `1000, 2000, 3000, 4000 RPM`).
  - A **Map** is the grid of output values inside the table.
  - **Interpolation** is blending smoothly in between grid lines: if 2000 RPM says `40%` wastegate and 3000 RPM says `60%` wastegate, then at 2500 RPM interpolation smoothly gives `50%` instead of jerking abruptly.

### Fixed-Point (`Q7`, `Q8`, `Q10`) & Offset-Binary Encoding
- **ELI5:** Bare-metal ECUs avoid slow floating-point decimals like `0.75` or `-3.5`. Instead, everyone agrees on a hidden multiplier: *"pretend every number is really divided by 128."* And to store negative numbers inside an unsigned (`0..=255`) slot, you shift zero up to the middle!
- **In `scoom-patch` (`src/simos18/src/cal/`):**
  - **`Q7` (`128 == 1.0x`):** Used for flex-fuel ethanol weight curves (`0 = 0.0x`, `128 = 1.0x`, `255 ≈ 1.99x`).
  - **`Q8` (`255 == 100%`):** Used for rolling antilag blends and ramp steps.
  - **`Q10` (`1024 == 1.000`):** Used for lambda targets (e.g. `819 = 0.800`).
  - **Offset-Binary:** Unsigned bytes/halfwords representing signed deltas—`0x8000` (`32768`) = `0.0` for `u16` (`put_sp`/`lambda`), `95` (`0x5F`) = `0.0°` for ignition `u8` (`0.375°/LSB`), and `128` (`0x80`) = `0.0` for MPI split `u8`.

### Debounce, Hysteresis, & PI Controller (Slew Rate / Deadband)
- **ELI5:** Smoothness tricks so buttons and engines don't twitch:
  - **Debounce:** Wait until a button stays pressed for several ticks (e.g. 50 ms) before believing it, ignoring electrical flicker.
  - **Hysteresis:** Use one threshold to turn *on* and a slightly easier threshold to stay *on* (e.g. pedal ≥ 75% to enter RAL, ≥ 50% to hold it) so tiny foot wobbles don't rapidly flip it on and off.
  - **PI Controller (Proportional + Integral):** A smart cruise-control math loop. *P* reacts immediately to how far off target you are; *I* steadily nudges out any leftover drift over time.
  - **Deadband & Slew Rate:** A **deadband** ignores tiny harmless error (e.g. ±25 RPM) so the controller rests; a **slew rate** caps how fast an output is allowed to change per second (e.g. Nm/s) so transitions feel smooth instead of jerky.

---

## 4. Patches & Engine-Control Features (`src/patches/`)

### Simple Wastegate (`swg`), `n`, `put_sp`, & `VVL`
- **ELI5:** From the factory, Simos 18 calculates base wastegate position using a complicated physics simulation of exhaust turbine mass flow (`fac_1_put_ad` and `fac_2_put_ad`). When you bolt on a bigger aftermarket turbo, that factory model gets confused. **Simple Wastegate (`swg`)** swaps those two inputs so the stock wastegate precontrol table (`ip_fac_bpa_sp`) simply looks up **Engine RPM (`n`) × Target Boost Pressure (`put_sp`, Pressure Upstream of Throttle SetPoint)** directly!
- **In `scoom-patch`:** `swg` needs no `CAL_CAVE` and no `PATCH_RAM`. On **VVL** (Variable Valve Lift) engines, `ip_fac_bpa_sp[0]` and `ip_fac_bpa_sp[1]` share both axes and keep switching automatically, so tuners edit both tables for `(n, put_sp)`. `swg` embeds OEM `cal_defs` so `stp inject` auto-exports an `.xdf` pointing directly to the re-axised `(n, put_sp)` axes and column-major `ip_fac_bpa_sp[0..1]` maps.

### Simple External / Pneumatic Wastegate (`sewg`), `PWM_WG`, `GPTA`, `EPC`, & `RVC`
- **ELI5:** Stock MK7/MK7.5 turbos use an electric motor to move the wastegate, while many big-turbo builds switch to a traditional **pneumatic external wastegate** controlled by a buzzing solenoid valve (like a **MAC valve** or **N75**) pulsed on and off rapidly (**PWM**). **GPTA** is the built-in stopwatch/timer hardware inside the TC1791 chip that pulses **ECU pin A21 (`PWM_WG`)** smoothly at the valve's preferred frequency (around 25–33 Hz). **EPC** (*Electro-Pneumatic Converter*) is just Continental's name for the maps converting target actuator pressure into solenoid PWM duty cycle.
- **In `scoom-patch`:** `sewg` brings direct **RPM × Target Boost (`n`, `put_sp`)** pneumatic wastegate control to both `S50` and `A05` with zero `CAL_CAVE` and zero `PATCH_RAM` (5 hooks, `104 B` `.text`):
  - **Why it beats flipping `c_conf_pin_var = 1`:** On `S50`, setting `c_conf_pin_var = 1` enables the OEM N75 driver—*but also disables **`RVC`**, the electric coolant rotary valve / thermostat (N493)*, risking overheating. On `A05`, the BSW `PWM_WG` driver calls are stubbed out to bare `ret` instructions. `sewg` keeps `c_conf_pin_var = 0`, detaches `SAV` from the shared pin A21 PWM channel (`scoom_sewg_sav_noop`), and drives the GPTA timers directly (`ch 21`, `351,562 Hz` = `90 MHz / 256` on `S50`; `ch 22`, `312,500 Hz` = `80 MHz / 256` on `A05`).
  - **Hooks:** `scoom_sewg_axis1`/`axis2` (`call` on the pneumatic branch, `lc_idx_bpa_swi == 0`), `scoom_sewg_pwm_duty` (`j`, scales `u16` duty to 14-bit `0..=16384`), `scoom_sewg_pwm_freq` (`j`, clamps `c_pwm_wg_frq` to `10..=1024 Hz` and writes GPTA period ticks), and `scoom_sewg_sav_noop` (`j`, detaches `SAV`).
  - **Auto-exported `.xdf`:** Embeds 20 OEM `cal_defs` covering the re-axised precontrol maps (`ip_fac_bpa_sp[0..1]` + `(n, put_sp)`), pneumatic switches/frequency (`lc_idx_bpa_swi`, `lc_idx_bpa_typ`, `lc_bpa_ctl_ena`, `lc_bpa_typ_sel_geol`, `c_pwm_wg_frq`, `c_typ_epc_wg_acr`, `lc_pwm_wg_cll_deac`, `lc_pwm_wg_acr_epc_man_act`), and EPC/manual MAC-valve PWM tables (`ip_pwm_wg_opl`, `ip_pwm_wg_opl2`, `ip_pwm_wg_acr_epc_man`).

### CBOOT Anti-Brick Crash Recovery (`cbrick`) & Reset Reasons / Traps
- **ELI5:** When a CPU crashes badly (a **trap** or **watchdog** timeout), the chip reboots. Without protection, a buggy patch or bad tune can make the ECU boot, crash, reboot, and crash forever (**boot loop**), locking you out of OBD flashing. `cbrick` checks the "why did we just reboot?" note in memory: if it was a crash, it pretends the app isn't valid so the ECU stays safely parked in **CBOOT** bootloader mode waiting for you to reflash.
- **In `scoom-patch`:** Hooks CBOOT's app/cal block-validity check and reads the persistent LMU reset-reason byte (`0xB000003D` on `s50`, `0xB0003D3D` on `a05`). Normal power-on/controlled resets (`< 0xA4`) pass straight through; abnormal/fatal resets (`>= 0xA4`, covering CPU traps `0xA4`, HW/SCU/watchdog traps `0xA5`, and fatal SW resets `0xA6`/`0xA7`/`0xF0`) force `0`. Its `code_cave` stays pinned inside CBOOT flash.

### Catalyst Overheating Prevention Bypass (`cop_off`), `OHP`, & `GPF`
- **ELI5:** To stop the exhaust catalytic converter (or **GPF**, Gasoline Particulate Filter on Simos 18.10) from melting during hard pulls, the ECU has **OHP** (Overheating Protection) limits that pull torque/power or dump extra fuel. On Simos 18.1 (`s50`), the catalyst-protection power cap (`pow_max_cop`) is stored as a `u16` that tops out at **439.22 kW (~589 indicated hp)**, secretly clamping torque above ~4096 RPM on high-power builds!
- **In `scoom-patch`:** `cop_off` uses a `j` hook in the OHP torque-limit coordinator to drop torque-based catalyst OHP (`tqi_teg_max_cop`, plus GPF `tqi_teg_max_cop_pf_gsl` on `a05`) while leaving **turbine** overheating protection (`tqi_teg_max_tur`) and fuel-enrichment OHP (`lamb_ohp`) intact.

### Free Secondary Air Pump (`free_sap`), `SAIR`, `SAV`, & `DIO` / `MSC`
- **ELI5:** On cold starts, VW pumps fresh air into the exhaust with an electric **SAP** (Secondary Air Pump, controlled by `SAIR` logic) to warm up the catalytic converter faster. Many modified cars remove the pump physically and want to reuse or disable that electrical output.
- **In `scoom-patch`:** `free_sap` uses a `j` hook to replace the SAP output wrapper with a bare `ret` no-op, disconnecting `SAIR` from the low-level BSW **DIO** (Digital I/O) / **MSC** (Micro Second Channel) smart power-stage driver (channel `0x2003`, `MSC1_DD` bit 3). Boot init still drives the pin off so the relay stays off. The Secondary Air Valve (`SAV`, `lv_sav[0]`), RAM flag `lv_sap`, and DTC diagnostics are left untouched. (By contrast, `sewg` detaches `SAV` to free ECU pin A21 for `PWM_WG`.)

### High-Speed Logger (`hsl`), `UDS` (`0x3E`), `PDU`, `NRC`, & Scatter/Gather
- **ELI5:** Normally, talking to the ECU over OBD uses **UDS** (Unified Diagnostic Services)—a polite question-and-answer protocol made of **PDUs** (messages), where errors reply with an **NRC** (Negative Response Code). One boring UDS service is **`0x3E` (`TesterPresent`)**, which normally just says *"I'm still here!"* **HSL** upgrades `0x3E` into a super-fast memory reader/writer so logging and flashing apps can grab dozens of engine sensors in a single request instead of asking for them one by one (**scatter/gather**).
- **In `scoom-patch`:** Replaces the `0x3E` dispatch-table `ptr32` to handle standard `TesterPresent` (`len == 2`) plus custom subfunctions: `0x01` (query max PDU length), `0x02` (write memory), `0x03` (read memory), `0x04` (scatter/gather list read using 5-byte `[size: u8, addr_be32]` descriptors), and `0x10 0x02` (reboot into CBOOT programming session, safety-interlocked to `n == 0` RPM).

### Immobilizer Bypass (`immo_off`)
- **ELI5:** The **immobilizer** is the car's anti-theft bouncer that checks the key chip before letting the engine run. For engine swaps, bench testing, or race cars where the stock cluster/key isn't matched, `immo_off` bypasses that software check.
- **In `scoom-patch`:** Uses a `j` hook on an ASW RAM-byte getter (`0x8011BC60` on `s50`, `0x800BC6E8` on `a05`) so it always returns the constant `0x58` (`88`).

### Multi-Map Switching (`multimap`) & Tachometer Override
- **ELI5:** Instead of reflashing the ECU every time you switch from street gas to track fuel or valet mode, `multimap` holds **5 selectable map slots** inside `CAL_CAVE`. You hold a cruise-control stalk button to enter the menu, tap up/down to pick a slot, and watch the dashboard **tachometer needle** briefly jump to show which map (1–5) is selected (`NDispOptm_n_VW`). Your choice is saved to **NVM** so it remembers after shutting the car off.

### Flex Fuel (`fac_afu_ratio`, `HPDI` vs. `MPI`, `Lambda`, & `IAT`)
- **ELI5:** Ethanol (like E85) lets engines make more power safely, and pump fuel blends vary from E0 to E85+. A flex-fuel sensor reports ethanol content (**`fac_afu_ratio`**, `0..=128` = `0%..=100%`). Every 10 ms, `multimap` runs that percentage through 5 independent Q7 weight curves to smoothly blend between your base tune and your ethanol adders!
- **In `scoom-patch`:** Per-map enable flags control 5 flex channels:
  - **`put_sp`:** `N × gear` per-map boost ceiling + flex adder.
  - **`ign`:** Ignition timing adder (`ip_iga_bas` / `ip_iga_bas_cmb_mod_cor`).
  - **`lambda`:** Air/fuel ratio target adder (`ip_lamb_bas_hpdi` / `ip_lamb_bas_mpi`). **Lambda** `1.000` is stoichiometric (chemically balanced); `< 1.0` is richer (more fuel, cooler).
  - **`mpi`:** Split factor adder (`ip_fac_opp_mpi_2_pls_1(_max)`) controlling how fuel is divided between **MPI** (Multi-Port Injection in the intake runner) and **HPDI** (High-Pressure Direct Injection inside the cylinder).
  - **`ign_temp_pos_fac`:** Flex multiplier on the **IAT** (Intake Air Temperature) ignition-retard table (`ip_iga_bas_temp_pos_fac`).

### Rolling Antilag (`RAL`), Non-SCC, `BTDC` / `ATDC`, `EGT`, `WOT`, & `MIL` / Misfire Inhibit
- **ELI5:** On a turbocharged car, pressing the gas at low boost takes time for the turbo to spool up. **Rolling antilag** lets you hold your speed at full pedal while spinning the turbo up early so the car launches hard the instant you release the button! **Non-SCC** means *no Spark/Cylinder Cut*—instead of loud bang-bang fuel/spark cuts, it stays quiet and smooth by partially closing the throttle and lighting the spark late to push extra heat/energy into the turbo.
- **In `scoom-patch` (inside `multimap`):**
  - **Slow loop (10 ms PI):** Caps `tqi_sp_slow` to hold RPM steady and clears the forced-**WOT** (Wide-Open Throttle) gate (`lv_prs_thr_sp_1_ena`) so the throttle blade can actually modulate.
  - **Fast loop (crank-sync):** Retards ignition timing (`iga_av`) into **ATDC** (After Top Dead Center, negative **BTDC** = Before Top Dead Center) based on turbine-inlet **EGT** (Exhaust Gas Temperature, `teg_tur_up`) plus an RPM-error trim.
  - **Pre-spool & cooling:** Overrides `put_sp` with an RPM-indexed target and can apply a rich **lambda** ceiling.
  - **Safety & feedback:** Inhibits misfire detection (`lv_inh_app_det_mis`) during RAL and its tail, enforces pedal/brake/clutch/speed/gear/temp/EGT/overspeed/timeout/cooldown limits, and can blink the **MIL** (Malfunction Indicator Lamp / Check Engine Light, `lv_mil`) while active.

---

## 5. Our Rust-to-TriCore Build Pipeline Words

### `#![no_std]` Rust, `simos18` SDK, & `ActiveTarget`
- **ELI5:** Normal desktop Rust (`std`) assumes an operating system (macOS/Linux/Windows) is underneath to provide files, threads, heap memory (`Vec`, `String`), and error printing. Inside a bare-metal car ECU flash cave, **there is no OS**. `#![no_std]` switches Rust into pure bare-metal mode: zero OS calls, zero heap allocations, zero crashes/panics—just pure math and memory reads/writes, while still keeping Rust's type safety and `cargo test` unit tests on your Mac!
- **In `scoom-patch`:** Patch crates stay mostly target-agnostic by talking through the `simos18` SDK (`src/simos18/`). `ActiveTarget` automatically resolves verified RAM and function addresses for the target being built (`TARGET=s50` or `TARGET=a05`), and shared math/cal helpers live under `src/simos18/src/cal/`.

### Transpilation, LLVM Bitcode (`.bc`), & `llvm-cbe` (`.cbe.c`)
- **ELI5:** Translating through a bridge language. There is no mainline Rust-to-TriCore backend—*but* there is a Rust-to-C path and a rock-solid C-to-TriCore compiler!
  1. `rustc` compiles our `#![no_std]` Rust (`riscv32i-unknown-none-elf`, 32-bit little-endian) into **LLVM Bitcode (`.bc`)**.
  2. **`llvm-cbe`** ("LLVM C Backend") translates that `.bc` file into clean, freestanding **C code (`.cbe.c`)**.

### Cross-Compiler (`tricore-elf-gcc`)
- **ELI5:** A compiler running on one kind of computer (your Mac / Docker Linux container) that spits out machine code for a *totally different* CPU (the car's Infineon TriCore TC1791).

### Linker Scripts, Auto-Caves, Relocatable ELF (`-Wl,-q`), & `stp` CLI
- **ELI5:** The floor plan and packing machine that turns compiled code into a ready-to-inject patch:
  - **Auto-Caves (`stp find-cave --emit-ld`):** Scans whitelisted flash partitions in the stock binary and emits `build/<patch>/auto_caves.ld`, paired with the shared section layout `tricore/simos18_sections.ld`. (Manual scripts like `tricore/simos18_s50.ld` and `tricore/simos18_template.ld` remain available as overrides.)
  - **Relocatable ELF (`.elf` with `-Wl,--gc-sections,-q`):** The packaged output from `tricore-elf-gcc` that keeps `.rela.*` relocation records intact so `stp` knows how to move the code and cal caves later if multiple patches are stacked.
  - **`stp pack`:** Reads the `.elf` symbols and relocations directly (no separate `.sym` file needed) together with `patch.<target>.json`, producing a self-contained, relocatable `.stp` v2 patch in `patches/`.

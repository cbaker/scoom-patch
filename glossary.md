# Scoom-Patch Plain-English Glossary (ELI5 Edition)

ECU reverse-engineering and embedded compilers throw around a lot of intimidating 3-letter acronyms and wizard jargon. Almost all of them are actually very simple ideas hiding behind scary names.

Here is every term used in `scoom-patch`, explained like you're 5, followed by how it actually shows up in this repo.

---

## 1. Patching & Reverse-Engineering Jargon

### Code Cave (`CODE_CAVE`)
- **ELI5:** Imagine a printed hardcover book. You want to add a new paragraph to Chapter 4, but there's no room on page 50—if you shoved words in, every page number in the rest of the book would shift and break the index. Luckily, pages 180–195 were left **completely blank** by the publisher! That blank space is a **code cave**: an empty corner of the book where you can write your new instructions without bumping anything else out of place.
- **In Simos 18:** Continental didn't fill 100% of the 2 MiB program flash chip (`PFLASH0`). On S50, `0x80131100` to `0x8013FA00` (~58 KiB) is all zeros and nothing uses it. Our compiled Rust patch functions live there.

### Cal Cave (`CAL_CAVE`)
- **ELI5:** Just like a code cave, except instead of writing *verb instructions* ("do this, add that"), you use blank pages in the back of the book to write *adjustable numbers and tables* (like an ON/OFF switch or a boost table) that a tuner can edit later without touching your code.
- **In Simos 18:** Empty space inside the Calibration flash chip (`PFLASH1`, e.g. `0x8087CB10` on S50). When you tag a Rust struct with `.cal_cave` (like `SWG_CAL`), it lands here so TunerPro/WinOLS can edit it.

### Hook (and Callsite)
- **ELI5:** Writing new instructions on blank page 180 (`CODE_CAVE`) doesn't do anything unless the reader actually flips there! A **hook** is crossing out *one tiny sentence* on page 50 and replacing it with a sticky note that says: *"Flip to page 180, follow the instructions there, and then come right back here!"* The exact spot on page 50 where you stick that note is the **callsite**.
- **In Simos 18:** Usually a 4-byte TriCore `call` instruction (or `j` jump / `ptr32` function pointer) that redirects stock ECU code into our `CODE_CAVE` function and returns cleanly when finished.

### Hunk
- **ELI5:** One individual "sticker" inside a patch file. Instead of sharing an entire 4-megabyte copy of the book just to change three spots, a patch lists a few **hunks**: *"At page X, replace these old bytes with these new bytes."*
- **In Simos 18:** Our `swg.stp` patch has 4 hunks: 1 hunk for the code cave, 1 hunk for the cal cave, and 2 tiny 4-byte hunks for the hooks. Each hunk also remembers the original stock bytes so `stp` refuses to patch the wrong file by accident.

### Scratch RAM (`PATCH_RAM`)
- **ELI5:** A small whiteboard. Flash caves (`CODE_CAVE` and `CAL_CAVE`) are etched in permanent ink while the engine is running—the ECU can *read* them, not scribble on them. If your patch needs to remember something that changes every millisecond (like "was the cruise-control button held down for 2 seconds?"), it needs a blank corner of the ECU's whiteboard (**RAM**) that the factory code isn't already using.
- **In Simos 18:** An unused slice of `DSPR` or `LMU` RAM. Always double-check in Ghidra that stock code never touches an address before writing to RAM! (Stateless patches like `swg` need zero `PATCH_RAM`.)

### `.stp` (Scoom Patch)
- **ELI5:** An envelope format for mailing hunks around.
- **In Simos 18:** `.stp` (**Scoom Patch**) is our own format built and verified by `tools/stp`. It stores the target software ID (`SC800S50`), CRC32 integrity checksum, original stock bytes, and replacement bytes, and prevents two patches from accidentally overwriting the same bytes.

### Clean-Room Reverse Engineering
- **ELI5:** Studying how an existing gadget works so you understand the physics and rules, then sitting down at a blank sheet of paper and designing/writing your own original version in Rust—rather than photocopying someone else's bytes.

---

## 2. ECU Hardware & Memory Words

### ECU (Engine Control Unit) & Simos 18 / 18.10
- **ELI5:** The car's brain. Thousands of times a second, it reads sensors (pedal position, RPM, boost pressure, oxygen) and commands actuators (spark plugs, fuel injectors, throttle, wastegate). **Continental Simos 18** (VW/Audi MQB Gen 3, e.g. MK7 Golf R / GTI) and **Simos 18.10** (MK7.5) are specific models of that brain.

### Box Code / SW ID (`5G0906259L__0002`, `SC800S50`, `EPK`)
- **ELI5:** Editions of the textbook. Even on the exact same car engine, VW released different software editions (`5G0906259L` version `0002`, internal ID `SC800S50`). On different editions, functions and tables move to different page numbers—so a patch built for `SC800S50` must only be applied to `SC800S50`! The **EPK** is a short version stamp printed inside the calibration area so tools can verify which edition is loaded.

### TriCore (`TC1791`)
- **ELI5:** The specific brand and language of the CPU chip inside Simos 18 (made by Infineon). Just like your Mac speaks ARM (`aarch64`) and a PC speaks Intel/AMD (`x86_64`), the Simos 18 brain speaks **TriCore TC1791**.

### Stock Binary (`.bin`)
- **ELI5:** A complete, byte-for-byte photocopy of the factory book inside the ECU (`firmware/stock/5G0906259L__0002.bin`, 4 MiB / 4,194,304 bytes).

### SBOOT, CBOOT, ASW, and CAL
- **ELI5:** The sections of the ECU's book:
  - **SBOOT / CBOOT (Bootloaders):** The wake-up and flashing front desk. Checks signatures and handles OBD/bench flashing. Don't mess with this unless you enjoy bricked ECUs.
  - **ASW (Application Software):** All the actual engine-running logic ("read RPM, look up boost table, move wastegate"). Lives in `PFLASH0`.
  - **CAL (Calibration):** All the lookup tables, axes, and limits that VW engineers (and aftermarket tuners) adjust for different power levels or climates. Lives in `PFLASH1`.

### Flash (`PFLASH0`, `PFLASH1`) vs. RAM (`DSPR`, `LMU`)
- **ELI5:**
  - **Flash (`PFLASH0`, `PFLASH1`):** Permanent storage (like a book or SSD). Keeps its data when you turn the car off. Cannot be scribbled on casually during normal driving.
  - **RAM (`DSPR`, `LMU`):** Working memory / whiteboard. Super fast to read and write every microsecond (live RPM, live boost target), wiped clean whenever the ECU powers down.

### Cached (`0x80xxxxxx`) vs. Uncached (`0xA0xxxxxx`) Mirror
- **ELI5:** Two windows looking into the **exact same room**. On the TC1791 chip, address `0x80800008` and `0xA0800008` point to the exact same physical byte in flash! The `0x80...` window uses a fast CPU speed-reader cache (great for code), while the `0xA0...` window bypasses the cache and reads straight from flash every time (OEM `.a2l` files usually list calibration tables using `0xA0...`).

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

## 3. Reverse-Engineering & Tuning Tools

### Ghidra (Disassembly, Decompilation, & Xrefs)
- **ELI5:** An X-ray machine for binary files:
  - **Disassembly:** Translates raw hex bytes (`b9 04 40 0a`) into human-readable CPU instructions (`ld.hu d4, [a0]-0x5C00`).
  - **Decompilation:** Translates stacks of CPU instructions back into approximate C code (`if` statements, loops, function calls) so humans can read the logic fast.
  - **Xrefs (Cross-References):** Answers *"Who uses this?"* Give Ghidra a RAM address (like `0xD0012400` for RPM) or a table address, and xrefs list every single function in the ECU that reads or writes it.

### A2L File (`.a2l`)
- **ELI5:** The factory Rosetta Stone! When Continental compiled the ECU firmware, their build system spit out a giant text dictionary (`reference/SC8S5031_C_OEM.a2l`) listing the real engineering name, description, memory address, data type, and math formula (scaling) for tens of thousands of RAM variables and calibration maps.

### XDF File (`.xdf`)
- **ELI5:** A smaller, tuner-friendly map legend used by **TunerPro** (similar to a Map Pack / `.kp` in WinOLS). It tells tuning software *"At address `0x8087CB10`, show a checkbox called `SWG Enable`"* so tuners can edit tables with nice graphs instead of a raw hex editor.

### Axis, Map (1D / 2D), & Interpolation
- **ELI5:** A multiplication-style grid chart.
  - An **Axis** is the row or column header (e.g., `1000, 2000, 3000, 4000 RPM`).
  - A **Map** is the grid of output values inside the table.
  - **Interpolation** is blending smoothly in between grid lines: if 2000 RPM says `40%` wastegate and 3000 RPM says `60%` wastegate, then at 2500 RPM interpolation smoothly gives `50%` instead of jerking abruptly.

### Simple Wastegate (`SWG`), `n`, and `put_sp`
- **ELI5:** From the factory, Simos 18 calculates base wastegate position using a super complicated physics simulation of exhaust turbine mass flow (`fac_1_put_ad` and `fac_2_put_ad`). When you bolt on a bigger aftermarket turbo, that factory physics model loses its mind. **Simple Wastegate (`SWG`)** bypasses those two confusing modeled inputs so the ECU's wastegate precontrol table (`ip_fac_bpa_sp`) simply looks up **Engine RPM (`n`) × Target Boost Pressure (`put_sp`, Pressure Upstream of Throttle SetPoint)** directly!

---

## 4. Our Rust-to-TriCore Build Pipeline Words

### `#![no_std]` Rust
- **ELI5:** Normal desktop Rust (`std`) assumes an operating system (macOS/Linux/Windows) is underneath to provide files, threads, heap memory (`Vec`, `String`), and error printing. Inside a bare-metal car ECU flash cave, **there is no OS**. `#![no_std]` switches Rust into pure bare-metal mode: zero OS calls, zero heap allocations, zero crashes/panics—just pure math and memory reads/writes, while still keeping Rust's type safety and `cargo test` unit tests on your Mac!

### Transpilation, LLVM Bitcode (`.bc`), & `llvm-cbe` (`.cbe.c`)
- **ELI5:** Translating through a bridge language. Imagine you write a poem in **Rust**, and you need it in **TriCore**, and there's no direct Rust-to-TriCore translator—*but* there is a great Rust-to-C translator and a rock-solid C-to-TriCore compiler!
  1. `rustc` compiles our `#![no_std]` Rust into **LLVM Bitcode (`.bc`)** (the universal intermediate representation used inside the Rust compiler).
  2. **`llvm-cbe`** ("LLVM C Backend") translates that `.bc` file into clean, freestanding **C code (`.cbe.c`)**.

### Cross-Compiler (`tricore-elf-gcc`)
- **ELI5:** A compiler running on one kind of computer (your Mac / Docker Linux container) that spits out machine code for a *totally different* CPU (the car's Infineon TriCore TC1791).

### Linker Script (`.ld`), ELF (`.elf`), & Symbol Table (`.sym`)
- **ELI5:**
  - **Linker Script (`tricore/simos18_s50.ld`):** The floor plan you hand to the compiler saying: *"Put all code starting at exact address `0x80131100` (`CODE_CAVE`), and put all `.cal_cave` settings starting at exact address `0x8087CB10` (`CAL_CAVE`)."*
  - **ELF (`.elf`):** The packaged output from `tricore-elf-gcc` containing both the final TriCore machine bytes and labels for where everything landed.
  - **Symbol Table (`.sym`):** A simple phonebook generated from the `.elf` (`80131100 T scoom_swg_axis1`) so `stp pack` knows the exact address to wire your hooks to!

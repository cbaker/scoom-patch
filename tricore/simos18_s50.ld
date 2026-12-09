/* Linker script for Continental Simos 18 (Infineon TriCore TC1791)
 * Target stock firmware: 5G0906259L__0002.bin (SC800S50)
 *
 * Memory regions below correspond to verified zero-filled flash caves in the
 * stock binary (`firmware/stock/5G0906259L__0002.bin`):
 *   - CODE_CAVE : PFLASH0 0x80131100..0x8013FA00 (file 0x131100..0x13FA00, ~58 KiB)
 *   - CAL_CAVE  : PFLASH1 0x8087CB10..0x8087FA00 (file 0x27CB10..0x27FA00, ~11.7 KiB)
 *
 * IMPORTANT:
 *   PATCH_RAM is a placeholder NOLOAD section at the top of DSPR. Before using
 *   any mutable static RAM in a live ECU patch, verify an unused DSPR/LMU range
 *   in Ghidra (`ghidra/scoom-patch.gpr`) and update `ORIGIN`/`LENGTH` below.
 */

OUTPUT_FORMAT("elf32-tricore")
OUTPUT_ARCH(tricore)

MEMORY
{
    CODE_CAVE (rx)  : ORIGIN = 0x80131100, LENGTH = 0x0000E900
    CAL_CAVE  (r)   : ORIGIN = 0x8087CB10, LENGTH = 0x00002EF0
    PATCH_RAM (rw)  : ORIGIN = 0xD003F000, LENGTH = 0x00001000
}

SECTIONS
{
    /* Injected TriCore machine code + read-only constants in PFLASH0 cave */
    .text : ALIGN(4)
    {
        __code_cave_start = .;
        KEEP(*(.text.scoom_*))
        *(.text .text.*)
        . = ALIGN(4);
        *(.rodata .rodata.*)
        . = ALIGN(4);
        __code_cave_end = .;
    } > CODE_CAVE

    /* Calibration tables / XDF-tunable constants in PFLASH1 cave */
    .cal_cave : ALIGN(4)
    {
        __cal_cave_start = .;
        KEEP(*(.cal_cave .cal_cave.*))
        . = ALIGN(4);
        __cal_cave_end = .;
    } > CAL_CAVE

    /* Uninitialized patch state in verified scratch RAM (not flashed into .bin) */
    .patch_ram (NOLOAD) : ALIGN(4)
    {
        __patch_ram_start = .;
        *(.patch_ram .patch_ram.*)
        *(.bss .bss.* COMMON)
        . = ALIGN(4);
        __patch_ram_end = .;
    } > PATCH_RAM

    /* Disallow initialized .data in flash patches (no C startup copy routine) */
    .data :
    {
        *(.data .data.*)
    } > PATCH_RAM

    /DISCARD/ :
    {
        *(.comment)
        *(.eh_frame*)
        *(.note*)
        *(.debug*)
    }
}

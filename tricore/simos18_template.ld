/* Template linker script for Continental Simos 18 / 18.10 (Infineon TriCore TC1791).
 *
 * Copy to `tricore/simos18_<target>.ld` (e.g. `simos18_a05.ld`) and fill in
 * verified zero-filled flash cave addresses and scratch RAM from Ghidra before
 * building a patch for a live ECU.
 *
 * Reference partition differences:
 *   - Simos 18.1  (e.g. SC800S50): CBOOT @ 0x8001C000, CAL @ 0x80800000
 *   - Simos 18.10 (e.g. SCGA050) : CBOOT @ 0x80800000, CAL @ 0x80820000
 */

OUTPUT_FORMAT("elf32-tricore")
OUTPUT_ARCH(tricore)

MEMORY
{
    /* Replace ORIGIN/LENGTH with verified zero-filled flash caves for your target binary */
    CODE_CAVE (rx)  : ORIGIN = 0x801F0000, LENGTH = 0x00008000
    CAL_CAVE  (r)   : ORIGIN = 0x808B8000, LENGTH = 0x00002000
    PATCH_RAM (rw)  : ORIGIN = 0xD003F000, LENGTH = 0x00001000
}

SECTIONS
{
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

    .cal_cave : ALIGN(4)
    {
        __cal_cave_start = .;
        KEEP(*(.cal_cave .cal_cave.*))
        . = ALIGN(4);
        __cal_cave_end = .;
    } > CAL_CAVE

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

/* Shared section layout for Continental Simos 18 / 18.10 (Infineon TriCore TC1791).
 *
 * Paired with a `MEMORY { CODE_CAVE ... CAL_CAVE ... PATCH_RAM ... }` block
 * generated automatically by `stp find-cave --emit-ld`.
 */

OUTPUT_FORMAT("elf32-tricore")
OUTPUT_ARCH(tricore)

SECTIONS
{
    /* Injected TriCore machine code + read-only constants in PFLASH ASW cave */
    .text : ALIGN(4)
    {
        __code_cave_start = .;
        KEEP(*(.text.scoom_*))
        *(.text .text.*)
        . = ALIGN(4);
        *(.rodata .rodata.* .srodata .srodata.*)
        . = ALIGN(4);
        __code_cave_end = .;
    } > CODE_CAVE

    /* Calibration tables / XDF-tunable constants in PFLASH1 CAL cave */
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
        *(.bss .bss.* .sbss .sbss.* COMMON)
        . = ALIGN(4);
        __patch_ram_end = .;
    } > PATCH_RAM

    /* Disallow initialized .data in flash patches (no C startup copy routine);
     * `stp pack --elf` rejects any non-empty .data section. */
    .data :
    {
        *(.data .data.* .sdata .sdata.*)
    } > PATCH_RAM

    /DISCARD/ :
    {
        *(.callinfo)
        *(.comment)
        *(.eh_frame*)
        *(.note*)
        *(.debug*)
    }
}

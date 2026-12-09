// Sets up the Continental Simos 18 / 18.10 (Infineon TriCore TC1791) memory map
// before Ghidra auto-analysis runs.
//
// Expects a flat binary loaded at base address 0x80000000 (3 MiB or 4 MiB):
//   - File 0x000000..0x1FFFFF -> PFLASH0 (0x80000000..0x801FFFFF, cached, 2 MiB)
//                               + PFLASH0_UNCACHED (0xA0000000..0xA01FFFFF, byte-mapped)
//   - File 0x200000..EOF      -> PFLASH1 (0x80800000.., cached, 1-2 MiB)
//                               + PFLASH1_UNCACHED (0xA0800000.., byte-mapped)
// Plus uninitialized TC1791 RAM (PSPR, DSPR, LMU/OVRAM), DFLASH, and SFR blocks.
//
//@category Simos18

import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.mem.Memory;
import ghidra.program.model.mem.MemoryBlock;

public class SetupSimos18MemoryMap extends GhidraScript {

    private static final long PFLASH0_ADDR = 0x80000000L;
    private static final long PFLASH0_SIZE = 0x00200000L; // 2 MiB
    private static final long PFLASH1_OLD  = 0x80200000L;
    private static final long PFLASH1_ADDR = 0x80800000L;
    private static final long PFLASH1_SIZE = 0x00200000L; // 2 MiB

    private static final long PFLASH0_UNCACHED = 0xA0000000L;
    private static final long PFLASH1_UNCACHED = 0xA0800000L;

    @Override
    protected void run() throws Exception {
        Memory mem = currentProgram.getMemory();
        Address base = toAddr(PFLASH0_ADDR);
        MemoryBlock ramBlock = mem.getBlock(base);

        if (ramBlock == null) {
            throw new IllegalStateException("Expected initial memory block at 0x80000000");
        }

        long pflash0Size = Math.min(ramBlock.getSize(), PFLASH0_SIZE);
        long pflash1Size = 0;

        // If the image extends past 2 MiB (e.g. 3 MiB or 4 MiB Simos 18 / 18.10),
        // split off PMU1 and relocate it to 0x80800000.
        if (ramBlock.getSize() > PFLASH0_SIZE && ramBlock.getSize() <= PFLASH0_SIZE + PFLASH1_SIZE) {
            pflash1Size = ramBlock.getSize() - PFLASH0_SIZE;
            println("Splitting flash block at 0x80200000 (PFLASH1 size = 0x"
                    + Long.toHexString(pflash1Size) + ")...");
            mem.split(ramBlock, toAddr(PFLASH1_OLD));

            MemoryBlock pflash0 = mem.getBlock(toAddr(PFLASH0_ADDR));
            pflash0.setName("PFLASH0");
            pflash0.setRead(true);
            pflash0.setWrite(false);
            pflash0.setExecute(true);
            pflash0.setComment("TC1791 PMU0 Program Flash (cached, file 0x000000-0x1FFFFF)");

            MemoryBlock pflash1 = mem.getBlock(toAddr(PFLASH1_OLD));
            println("Moving PFLASH1 from 0x80200000 to 0x80800000...");
            mem.moveBlock(pflash1, toAddr(PFLASH1_ADDR), monitor);
            pflash1 = mem.getBlock(toAddr(PFLASH1_ADDR));
            pflash1.setName("PFLASH1");
            pflash1.setRead(true);
            pflash1.setWrite(false);
            pflash1.setExecute(true);
            pflash1.setComment("TC1791 PMU1 Program Flash / CAL (cached, file 0x200000-EOF)");
        } else {
            println("Initial block size is 0x" + Long.toHexString(ramBlock.getSize()) + "; skipping split/move.");
            MemoryBlock existingPflash1 = mem.getBlock(toAddr(PFLASH1_ADDR));
            if (existingPflash1 != null) {
                pflash1Size = existingPflash1.getSize();
            }
        }

        // Byte-mapped uncached mirrors (Segment 10: 0xA0xxxxxx)
        addByteMappedMirror(mem, "PFLASH0_UNCACHED", PFLASH0_UNCACHED, PFLASH0_ADDR, pflash0Size,
                "Uncached mirror of PFLASH0");
        if (pflash1Size > 0) {
            addByteMappedMirror(mem, "PFLASH1_UNCACHED", PFLASH1_UNCACHED, PFLASH1_ADDR, pflash1Size,
                    "Uncached mirror of PFLASH1");
        }

        // Uninitialized TC1791 RAM, DFLASH, and peripheral SFR regions
        addUninitBlock(mem, "DFLASH",   0xAF000000L, 0x00080000L, true, true, false, false,
                "TC1791 Data Flash / Emulated EEPROM");
        addUninitBlock(mem, "LMU_RAM",  0xB0000000L, 0x00020000L, true, true, false, false,
                "TC1791 Local Memory Unit / OVRAM (128 KiB)");
        addUninitBlock(mem, "PSPR",     0xC0000000L, 0x00010000L, true, true, true,  false,
                "TC1791 Program Scratch-Pad RAM");
        addUninitBlock(mem, "DSPR",     0xD0000000L, 0x00040000L, true, true, false, false,
                "TC1791 Data Scratch-Pad RAM");
        addUninitBlock(mem, "SFR_LOW",  0xF0000000L, 0x00400000L, true, true, false, true,
                "TC1791 Peripheral SFRs (0xF0000000)");
        addUninitBlock(mem, "SFR_HIGH", 0xF7E00000L, 0x01200000L, true, true, false, true,
                "TC1791 Core/System SFRs (0xF7E00000-0xF8FFFFFF)");

        println("Simos 18 TC1791 memory map configured successfully.");
    }

    private void addByteMappedMirror(Memory mem, String name, long targetAddr, long sourceAddr,
            long size, String comment) throws Exception {
        Address addr = toAddr(targetAddr);
        if (mem.getBlock(addr) != null) {
            return;
        }
        MemoryBlock block = mem.createByteMappedBlock(name, addr, toAddr(sourceAddr), size, false);
        block.setRead(true);
        block.setWrite(false);
        block.setExecute(true);
        block.setComment(comment);
    }

    private void addUninitBlock(Memory mem, String name, long startAddr, long size,
            boolean r, boolean w, boolean x, boolean isVolatile, String comment) throws Exception {
        Address addr = toAddr(startAddr);
        if (mem.getBlock(addr) != null) {
            return;
        }
        MemoryBlock block = mem.createUninitializedBlock(name, addr, size, false);
        block.setRead(r);
        block.setWrite(w);
        block.setExecute(x);
        block.setVolatile(isVolatile);
        block.setComment(comment);
    }
}

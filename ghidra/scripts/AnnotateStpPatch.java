// Annotates every hunk of a Scoom Patch (.stp v1 or v2) file in the current Simos 18
// Ghidra program with bookmarks, pre-comments, disassembly, embedded .stp v2 symbols,
// and optional ELF symbols from `build/<patch>/<patch>.sym` (`tricore-elf-nm -n`).
//
// Usage:
//   - Headless: -postScript AnnotateStpPatch.java "/path/to/patch.stp" ["/path/to/patch.sym"]
//   - GUI:      Run from Script Manager and select a .stp file when prompted.
//
//@category Simos18

import java.io.File;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.List;

import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.listing.Function;
import ghidra.program.model.mem.Memory;
import ghidra.program.model.symbol.SourceType;
import ghidra.program.model.symbol.Symbol;

public class AnnotateStpPatch extends GhidraScript {

    private static final int HEADER_SIZE = 72; // 0x48
    private static final String STP_MAGIC = "SCOOMSTP";

    @Override
    protected void run() throws Exception {
        String[] args = getScriptArgs();
        File stpFile;
        File symFile = null;

        if (args != null && args.length >= 1 && !args[0].isEmpty()) {
            stpFile = new File(args[0]);
            if (args.length >= 2 && !args[1].isEmpty()) {
                File candidate = new File(args[1]);
                if (candidate.isFile()) {
                    symFile = candidate;
                }
            }
        } else {
            stpFile = askFile("Select Scoom Patch (.stp) file", "Annotate");
        }

        if (!stpFile.isFile()) {
            throw new IllegalArgumentException("STP file not found: " + stpFile.getAbsolutePath());
        }

        byte[] data = Files.readAllBytes(stpFile.toPath());
        if (data.length < HEADER_SIZE) {
            throw new IllegalArgumentException("STP file too small: " + data.length + " bytes");
        }

        String magic = new String(data, 0, 8, StandardCharsets.US_ASCII);
        if (!STP_MAGIC.equals(magic)) {
            throw new IllegalArgumentException("Invalid STP magic: " + magic);
        }

        ByteBuffer buf = ByteBuffer.wrap(data).order(ByteOrder.LITTLE_ENDIAN);
        int version = Short.toUnsignedInt(buf.getShort(0x08));
        String swId = readFixedStr(data, 0x10, 16);
        String patchName = readFixedStr(data, 0x20, 32);
        int hunkCount = buf.getInt(0x40);
        String category = "STP: " + patchName;

        Memory mem = currentProgram.getMemory();
        int pos = HEADER_SIZE;
        int disassembledCaves = 0;

        for (int i = 0; i < hunkCount; i++) {
            int kindId = data[pos] & 0xFF;
            long tcAddr = Integer.toUnsignedLong(buf.getInt(pos + 4));
            long offset = Integer.toUnsignedLong(buf.getInt(pos + 8));
            int length = buf.getInt(pos + 12);
            pos += 16;

            byte[] orig = new byte[length];
            byte[] patched = new byte[length];
            System.arraycopy(data, pos, orig, 0, length);
            pos += length;
            System.arraycopy(data, pos, patched, 0, length);
            pos += length;

            String kindLabel = hunkKindLabel(kindId);
            Address addr = toAddr(tcAddr);
            String summary = String.format(
                    "[%s v%d %s] hunk #%d (%s, %dB @ file 0x%06x): %s -> %s",
                    patchName, version, swId, i, kindLabel, length, offset,
                    fmtHex(orig, 10), fmtHex(patched, 10));

            createBookmark(addr, category, summary);
            appendPreComment(addr, summary);

            // Disassemble injected code caves and call/jump hooks on patched binaries
            boolean isCodeHunk = (kindId == 1 || kindId == 3 || kindId == 4);
            if (isCodeHunk && matchesMemory(mem, addr, patched)) {
                if (currentProgram.getListing().getInstructionAt(addr) == null) {
                    if (disassemble(addr)) {
                        disassembledCaves++;
                    }
                }
            }
        }

        int labeledSyms = 0;
        if (symFile != null) {
            labeledSyms = applyNmSymbols(symFile, category);
        } else if (version == 2 && pos + 4 <= data.length
                && "STPR".equals(new String(data, pos, 4, StandardCharsets.US_ASCII))) {
            labeledSyms = applyEmbeddedV2Symbols(data, buf, pos, category);
        }

        println(String.format(
                "Annotated %d hunk(s) from %s (%s, disassembled %d code hunk(s), applied %d symbol(s)).",
                hunkCount, stpFile.getName(), swId, disassembledCaves, labeledSyms));
    }

    private int applyEmbeddedV2Symbols(byte[] data, ByteBuffer buf, int trailerPos, String category)
            throws Exception {
        int p = trailerPos + 4; // skip "STPR"
        if (p + 28 > data.length) {
            return 0;
        }
        long codeBase = Integer.toUnsignedLong(buf.getInt(p + 8));
        long calBase = Integer.toUnsignedLong(buf.getInt(p + 20));
        p += 24;

        int relocCount = buf.getInt(p);
        p += 4 + relocCount * 12;
        if (p + 4 > data.length) {
            return 0;
        }

        int symCount = buf.getInt(p);
        p += 4;
        int count = 0;
        for (int i = 0; i < symCount; i++) {
            if (p + 14 > data.length) {
                break;
            }
            int secId = data[p] & 0xFF;
            long secOff = Integer.toUnsignedLong(buf.getInt(p + 4));
            int nameLen = Short.toUnsignedInt(buf.getShort(p + 12));
            p += 14;
            if (p + nameLen > data.length) {
                break;
            }
            String symName = new String(data, p, nameLen, StandardCharsets.UTF_8);
            p += nameLen;

            long base = (secId == 0) ? codeBase : calBase;
            if (base == 0) {
                continue;
            }
            Address addr = toAddr(base + secOff);
            if (secId == 0) {
                if (currentProgram.getListing().getInstructionAt(addr) == null) {
                    disassemble(addr);
                }
                Function fn = getFunctionAt(addr);
                if (fn == null) {
                    createFunction(addr, symName);
                } else if (!fn.getName().equals(symName)) {
                    fn.setName(symName, SourceType.USER_DEFINED);
                }
                createBookmark(addr, category, "Patch fn: " + symName);
                count++;
            } else {
                ensureLabel(addr, symName);
                createBookmark(addr, category, "Patch cal/data: " + symName);
                count++;
            }
        }
        return count;
    }

    private int applyNmSymbols(File symFile, String category) throws Exception {
        List<String> lines = Files.readAllLines(symFile.toPath(), StandardCharsets.UTF_8);
        int count = 0;
        for (String line : lines) {
            String[] parts = line.trim().split("\\s+");
            if (parts.length < 3) {
                continue;
            }
            long rawAddr;
            try {
                rawAddr = Long.parseUnsignedLong(parts[0], 16);
            } catch (NumberFormatException e) {
                continue;
            }
            String symType = parts[1];
            String symName = parts[2];

            // Skip linker boundary markers & end markers so entry labels stay clean
            if (symName.startsWith("__") || symName.endsWith("_end")) {
                continue;
            }

            Address addr = toAddr(rawAddr);
            if ("T".equals(symType) || "t".equals(symType)) {
                if (currentProgram.getListing().getInstructionAt(addr) == null) {
                    disassemble(addr);
                }
                Function fn = getFunctionAt(addr);
                if (fn == null) {
                    fn = createFunction(addr, symName);
                } else if (!fn.getName().equals(symName)) {
                    fn.setName(symName, SourceType.USER_DEFINED);
                }
                createBookmark(addr, category, "Patch fn: " + symName);
                count++;
            } else if ("R".equals(symType) || "r".equals(symType) || "D".equals(symType)) {
                ensureLabel(addr, symName);
                createBookmark(addr, category, "Patch cal/data: " + symName);
                count++;
            }
        }
        return count;
    }

    private void ensureLabel(Address addr, String name) throws Exception {
        for (Symbol sym : currentProgram.getSymbolTable().getSymbols(addr)) {
            if (sym.getName().equals(name)) {
                return;
            }
        }
        createLabel(addr, name, true, SourceType.USER_DEFINED);
    }

    private void appendPreComment(Address addr, String comment) {
        String existing = getPreComment(addr);
        if (existing == null || existing.isEmpty()) {
            setPreComment(addr, comment);
        } else if (!existing.contains(comment)) {
            setPreComment(addr, existing + "\n" + comment);
        }
    }

    private String hunkKindLabel(int kind) {
        switch (kind) {
            case 0: return "raw";
            case 1: return "code-cave";
            case 2: return "cal-cave";
            case 3: return "hook-call";
            case 4: return "hook-j";
            case 5: return "hook-ptr32";
            default: return "kind-" + kind;
        }
    }

    private String readFixedStr(byte[] data, int off, int maxLen) {
        int end = off;
        int limit = Math.min(data.length, off + maxLen);
        while (end < limit && data[end] != 0) {
            end++;
        }
        return new String(data, off, end - off, StandardCharsets.UTF_8);
    }

    private boolean matchesMemory(Memory mem, Address addr, byte[] expected) {
        try {
            int checkLen = Math.min(expected.length, 16);
            byte[] actual = new byte[checkLen];
            mem.getBytes(addr, actual);
            for (int i = 0; i < checkLen; i++) {
                if (actual[i] != expected[i]) {
                    return false;
                }
            }
            return true;
        } catch (Exception e) {
            return false;
        }
    }

    private String fmtHex(byte[] bytes, int maxBytes) {
        StringBuilder sb = new StringBuilder();
        int n = Math.min(bytes.length, maxBytes);
        for (int i = 0; i < n; i++) {
            if (i > 0) {
                sb.append(' ');
            }
            sb.append(String.format("%02x", bytes[i] & 0xFF));
        }
        if (bytes.length > maxBytes) {
            sb.append(" ...");
        }
        return sb.toString();
    }
}

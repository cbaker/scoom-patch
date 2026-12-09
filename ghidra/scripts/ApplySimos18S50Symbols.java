// Applies verified Continental Simos 18.1 (SC800S50 / 5G0906259L__0002) symbols,
// functions, RAM/CAL labels, SDA (a0) context, comments, and bookmarks to the
// current Ghidra program.
//
// Keeps reverse-engineering progress version-controlled as code rather than
// committing large binary .gpr/.rep databases. Safe to re-run (idempotent).
//
//@category Simos18

import java.math.BigInteger;
import java.nio.charset.StandardCharsets;

import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.lang.Register;
import ghidra.program.model.listing.Function;
import ghidra.program.model.mem.Memory;
import ghidra.program.model.symbol.SourceType;
import ghidra.program.model.symbol.Symbol;

public class ApplySimos18S50Symbols extends GhidraScript {

    private static final String BOOKMARK_CAT = "Simos18: S50";
    private static final long EPK_ADDR = 0x80800008L;
    private static final long SDA_A0_BASE = 0xD0018000L;

    @Override
    protected void run() throws Exception {
        if (!isS50Firmware()) {
            println("ApplySimos18S50Symbols: EPK at 0x80800008 is not SC8S500; skipping S50 symbol map.");
            return;
        }

        // 1. Verified DSPR RAM variables (SC800S50 matches SC8S5031_C_OEM.a2l 1:1)
        labelData(0xD0000B93L, "lv_state_vvl_tcha", "u8 (bit 0) - Valve lift state for turbocharger model");
        labelData(0xD0011E04L, "fac_1_put_ad", "u16 - First parameter for turbine precontrol and adaptation");
        labelData(0xD0011E08L, "fac_2_put_ad", "u16 - Second parameter for turbine precontrol and adaptation");
        labelData(0xD0011EEEL, "put_sp", "u16 - Pressure upstream of throttle setpoint (prs_up_thr-control)");
        labelData(0xD0012400L, "n", "u16 - Engine speed (RPM)");
        labelData(0xD0013C76L, "amp", "u16 - Ambient pressure (measured or adapted)");

        // 2. Verified PFLASH1 calibration tables & EPK
        labelData(EPK_ADDR, "EPK_SC8S500", "OEM EPK identifier (SC8S500)");
        labelData(0x808196FAL, "ldp_fac_1_ip_fac_bpa_sp", "16-pt u16 X-axis for ip_fac_bpa_sp (SWG: RPM n)");
        labelData(0x80819748L, "ldp_fac_2_ip_fac_bpa_sp", "10-pt u16 Y-axis for ip_fac_bpa_sp (SWG: boost setpoint put_sp)");
        labelData(0x808199F6L, "ip_fac_bpa_sp_0", "16x10 u16 boost pressure actuator precontrol map 0");
        labelData(0x80819B36L, "ip_fac_bpa_sp_1", "16x10 u16 boost pressure actuator precontrol map 1");

        // 3. Verified zero-filled flash caves
        labelCave(0x80131100L, "CODE_CAVE_PRIMARY", "Primary PFLASH0 code cave (0x80131100..0x8013FA00, ~58 KiB)");
        labelCave(0x80036E00L, "CODE_CAVE_SECONDARY", "Secondary PFLASH0 code cave (0x80036E00..0x8003FBE0, ~35 KiB)");
        labelCave(0x801FE3A4L, "CODE_CAVE_TAIL", "Tail PFLASH0 code cave (0x801FE3A4..0x801FFA00, ~5.5 KiB)");
        labelCave(0x8087CB10L, "CAL_CAVE_PRIMARY", "Primary PFLASH1 calibration cave (0x8087CB10..0x8087FA00, ~11.7 KiB)");

        // 4. Verified stock ASW helper functions
        labelFunction(
                0x80085526L,
                "SRV_AXIS_LOOKUP_U16",
                "Stock 1D u16 axis search / interpolation distribution helper.\n"
                        + "TriCore EABI: (a4 = axis_ptr, a5 = distrib_out[4], d4 = x_u16_zext)");
        labelFunction(
                0x80085B20L,
                "SRV_MAP_2D_LOOKUP_U16",
                "Stock 2D u16 bilinear map interpolation helper.\n"
                        + "TriCore EABI: (a4 = map_ptr, a5 = x_dist, a6 = y_dist) -> u16 in d2");

        // 5. CHRG_Turbocharger_turbine_control SWG hook region (0x80194B60..0x80194BD4)
        Address blockStart = toAddr(0x80194B60L);
        Address blockEnd = toAddr(0x80194BD4L);
        Register a0Reg = currentProgram.getLanguage().getRegister("a0");
        if (a0Reg != null) {
            try {
                currentProgram.getProgramContext().setValue(
                        a0Reg, blockStart, blockEnd, BigInteger.valueOf(SDA_A0_BASE));
            } catch (Exception e) {
                println("Note: could not set a0 SDA context on 0x80194B60..0x80194BD4: " + e.getMessage());
            }
        }
        disassemble(blockStart);

        labelHookSite(
                0x80194B80L,
                "SWG_AXIS1_CALLSITE",
                "CHRG_Turbocharger_turbine_control: Axis 1 (ldp_fac_1_ip_fac_bpa_sp) callsite.\n"
                        + "Stock passes fac_1_put_ad; SWG hooks this call to substitute engine speed n (0xD0012400).");
        labelHookSite(
                0x80194B94L,
                "SWG_AXIS2_CALLSITE",
                "CHRG_Turbocharger_turbine_control: Axis 2 (ldp_fac_2_ip_fac_bpa_sp) callsite.\n"
                        + "Stock passes fac_2_put_ad; SWG hooks this call to substitute boost setpoint put_sp (0xD0011EEE).");
        labelHookSite(
                0x80194BB4L,
                "SWG_MAP_2D_CALLSITE",
                "CHRG_Turbocharger_turbine_control: Untouched 2D bilinear lookup on ip_fac_bpa_sp[lv_state_vvl_tcha].");

        println("Applied verified Simos 18.1 (SC800S50) symbols, functions, and bookmarks.");
    }

    private boolean isS50Firmware() {
        try {
            Memory mem = currentProgram.getMemory();
            byte[] buf = new byte[7];
            mem.getBytes(toAddr(EPK_ADDR), buf);
            String epk = new String(buf, StandardCharsets.US_ASCII);
            return epk.startsWith("SC8S500");
        } catch (Exception e) {
            return false;
        }
    }

    private void labelData(long rawAddr, String name, String comment) throws Exception {
        Address addr = toAddr(rawAddr);
        ensureLabel(addr, name);
        appendPreComment(addr, comment);
        createBookmark(addr, BOOKMARK_CAT, name + " — " + comment);
    }

    private void labelCave(long rawAddr, String name, String comment) throws Exception {
        Address addr = toAddr(rawAddr);
        ensureLabel(addr, name);
        appendPreComment(addr, comment);
        createBookmark(addr, BOOKMARK_CAT, name + " — " + comment);
    }

    private void labelHookSite(long rawAddr, String name, String comment) throws Exception {
        Address addr = toAddr(rawAddr);
        ensureLabel(addr, name);
        appendPreComment(addr, comment);
        createBookmark(addr, BOOKMARK_CAT, name + " — " + comment.split("\n")[0]);
    }

    private void labelFunction(long rawAddr, String name, String comment) throws Exception {
        Address addr = toAddr(rawAddr);
        if (currentProgram.getListing().getInstructionAt(addr) == null) {
            disassemble(addr);
        }
        Function fn = getFunctionAt(addr);
        if (fn == null) {
            fn = createFunction(addr, name);
        } else if (!fn.getName().equals(name)) {
            fn.setName(name, SourceType.USER_DEFINED);
        }
        appendPreComment(addr, comment);
        createBookmark(addr, BOOKMARK_CAT, name + " — " + comment.split("\n")[0]);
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
}

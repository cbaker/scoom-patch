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
        labelData(0xD0000C02L, "lv_bls", "u8 (bit 0) - Brake light switch active");
        labelData(0xD000EEDDL, "lv_can_crus_down", "u8 - Cruise control DOWN / - switch");
        labelData(0xD000EEDEL, "lv_can_crus_main", "u8 - Cruise control main switch on");
        labelData(0xD000EEDFL, "lv_can_crus_off", "u8 - Cruise control OFF / CANCEL switch");
        labelData(0xD000EEE0L, "lv_can_crus_resu", "u8 - Cruise control RESUME switch");
        labelData(0xD000EEE1L, "lv_can_crus_set", "u8 - Cruise control SET switch");
        labelData(0xD000EEE2L, "lv_can_crus_up", "u8 - Cruise control UP / + switch");
        labelData(0xD000F39AL, "gear", "u8 - Actual engaged gear (0..=15)");
        labelCave(0xD000F900L, "PATCH_RAM_MULTIMAP", "Verified zero-xref DSPR scratch RAM (0xD000F800..0xD0010000 unused)");
        labelData(0xD0011E04L, "fac_1_put_ad", "u16 - First parameter for turbine precontrol and adaptation");
        labelData(0xD0011E08L, "fac_2_put_ad", "u16 - Second parameter for turbine precontrol and adaptation");
        labelData(0xD0011EEEL, "put_sp", "u16 - Pressure upstream of throttle setpoint (prs_up_thr-control)");
        labelData(0xD0012028L, "pv_av_h", "u16 - Accelerator pedal activation (high resolution)");
        labelData(0xD0012400L, "n", "u16 - Engine speed (RPM)");
        labelData(0xD0013C76L, "amp", "u16 - Ambient pressure (measured or adapted)");
        labelData(0xD001B308L, "NDispOptm_n_VW", "u16 - Engine speed for dashboard tachometer (0.25 RPM/LSB)");
        labelData(0xD001B6CDL, "VLCSt_st_VW", "u8 - Cruise control VLCSt state machine (2 = active speed control)");

        // 2. Verified PFLASH1 calibration tables & EPK
        labelData(EPK_ADDR, "EPK_SC8S500", "OEM EPK identifier (SC8S500)");
        labelData(0x808196FAL, "ldp_fac_1_ip_fac_bpa_sp", "16-pt u16 X-axis for ip_fac_bpa_sp (SWG: RPM n)");
        labelData(0x80819748L, "ldp_fac_2_ip_fac_bpa_sp", "10-pt u16 Y-axis for ip_fac_bpa_sp (SWG: boost setpoint put_sp)");
        labelData(0x808199F6L, "ip_fac_bpa_sp_0", "16x10 u16 boost pressure actuator precontrol map 0");
        labelData(0x80819B36L, "ip_fac_bpa_sp_1", "16x10 u16 boost pressure actuator precontrol map 1");
        labelData(0x8081B6E2L, "ip_put_sp", "6x4 u16 pressure upstream of throttle setpoint map (n x prs_im_sp)");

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
        labelFunction(
                0x800E3F8CL,
                "STOCK_NVM_BLOCK_RESET",
                "Stock 104-byte NVM block default/reset callback (slot 0x8005F98C).");
        labelFunction(
                0x800E3FECL,
                "STOCK_NVM_BLOCK_LOAD",
                "Stock 104-byte NVM block load callback (slot 0x8005F980; bytes 0..=39 used, 40..=103 spare).");
        labelFunction(
                0x800E4090L,
                "STOCK_NVM_BLOCK_STORE",
                "Stock 104-byte NVM block store callback (slot 0x8005F984; bytes 0..=39 used, 40..=103 spare).");
        labelFunction(
                0x8014C858L,
                "STOCK_TACH_DISPLAY_TASK",
                "Stock dashboard tachometer update routine (NDispOptm -> NDispOptm_n_VW @ 0xD001B308).");
        labelFunction(
                0x8018101CL,
                "STOCK_CRUISE_TASK_10MS",
                "Stock 10 ms cruise-control evaluation task (called at 0x801DE5CA).");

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

        // 6. Multi-Map (multimap) hook sites
        labelHookSite(
                0x8005F980L,
                "MULTIMAP_NVM_LOAD_PTR",
                "104-byte NVM descriptor load callback pointer (stock 0x800E3FEC -> scoom_mm_nvm_load).");
        labelHookSite(
                0x8005F984L,
                "MULTIMAP_NVM_STORE_PTR",
                "104-byte NVM descriptor store callback pointer (stock 0x800E4090 -> scoom_mm_nvm_store).");
        labelHookSite(
                0x8005F98CL,
                "MULTIMAP_NVM_RESET_PTR",
                "104-byte NVM descriptor reset callback pointer (stock 0x800E3F8C -> scoom_mm_nvm_reset).");
        labelHookSite(
                0x80190178L,
                "MULTIMAP_PUT_SP_CALLSITE",
                "ip_put_sp 2D lookup callsite -> scoom_mm_put_sp_lookup (caps put_sp by active map's N x gear table).");
        labelHookSite(
                0x801DE5CAL,
                "MULTIMAP_CRUISE_10MS_CALLSITE",
                "10 ms periodic task callsite (stock 0x8018101C -> scoom_mm_cruise_task).");
        labelHookSite(
                0x808B0EF4L,
                "MULTIMAP_TACH_DISPLAY_CALLSITE",
                "Dashboard tachometer update callsite (stock 0x8014C858 -> scoom_mm_tach_display).");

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

//! TunerPro `.xdf` (XML Definition Format v1.70) and generic `.xml` patch-map generators
//! for dynamically relocated `.stp` patches.

use std::fmt::Write as _;

use crate::caldef::{CalAxisSpec, CalDataType, CalDef, CalDefKind};
use crate::format::simos18_addr_to_file_offset;
use crate::reloc::SectionId;

/// Minimal symbol placement descriptor passed to XDF/XML generators.
#[derive(Debug, Clone)]
pub struct ExportPlacedSymbol {
    pub name: String,
    pub section: SectionId,
    pub address: u32,
    pub file_offset: u32,
    pub size: u32,
}

/// Complete resolved placement of a single injected patch.
#[derive(Debug, Clone)]
pub struct ExportPatchPlacement {
    pub patch_name: String,
    pub sw_id: String,
    pub code_cave: Option<(u32, u32, bool)>,
    pub cal_cave: Option<(u32, u32, bool)>,
    pub symbols: Vec<ExportPlacedSymbol>,
    pub cal_defs: Vec<CalDef>,
}

impl ExportPatchPlacement {
    /// Returns `true` if this patch contributes at least one calibration entry
    /// (either rich `cal_defs`, exported `CAL_CAVE` symbols, or a raw `CAL_CAVE` block).
    pub fn has_calibration_data(&self) -> bool {
        !self.cal_defs.is_empty()
            || self.cal_cave.is_some()
            || self.symbols.iter().any(|s| s.section == SectionId::CalCave)
    }
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

#[derive(Debug, Clone)]
struct ResolvedAxis {
    tc1791_address: u32,
    file_offset: u32,
    data_type: CalDataType,
    count: u16,
    units: String,
    equation: String,
    decimals: u8,
}

#[derive(Debug, Clone)]
struct ResolvedCalItem {
    patch_name: String,
    kind: CalDefKind,
    name: String,
    description: String,
    category: String,
    tc1791_address: u32,
    file_offset: u32,
    data_type: CalDataType,
    rows: u16,
    cols: u16,
    col_major: bool,
    units: String,
    equation: String,
    decimals: u8,
    min: Option<f64>,
    max: Option<f64>,
    x_axis: Option<ResolvedAxis>,
    y_axis: Option<ResolvedAxis>,
}

fn resolve_axis(cal_base: Option<u32>, ax: &CalAxisSpec) -> Result<ResolvedAxis, String> {
    // Values >= 0x8000_0000 encode an absolute TC1791 flash address (e.g. stock OEM `AXIS_PTS`);
    // smaller values are relative byte offsets inside `CAL_CAVE`.
    let addr = if ax.cal_offset >= 0x8000_0000 {
        ax.cal_offset
    } else {
        let base = cal_base
            .ok_or_else(|| "relative calibration axis requires a non-empty CAL_CAVE".to_string())?;
        base.checked_add(ax.cal_offset)
            .ok_or_else(|| "calibration axis address overflow".to_string())?
    };
    let file_offset = simos18_addr_to_file_offset(addr)?;
    Ok(ResolvedAxis {
        tc1791_address: addr,
        file_offset,
        data_type: ax.data_type,
        count: ax.count,
        units: ax.units.clone(),
        equation: ax.equation.clone(),
        decimals: ax.decimals,
    })
}

fn collect_resolved_cal_items(
    placements: &[ExportPatchPlacement],
) -> Result<Vec<ResolvedCalItem>, String> {
    let mut items = Vec::new();

    for p in placements {
        let cal_base = p.cal_cave.map(|(base, _, _)| base);

        if !p.cal_defs.is_empty() {
            for def in &p.cal_defs {
                let addr = if def.cal_offset >= 0x8000_0000 {
                    def.cal_offset
                } else {
                    let base = cal_base.ok_or_else(|| {
                        format!(
                            "cal_def '{}' uses relative CAL_CAVE offset 0x{:X} but patch '{}' has no CAL_CAVE",
                            def.name, def.cal_offset, p.patch_name
                        )
                    })?;
                    base.checked_add(def.cal_offset)
                        .ok_or_else(|| format!("cal_def '{}' address overflow", def.name))?
                };
                let file_offset = simos18_addr_to_file_offset(addr)?;
                let category = if def.category.is_empty() {
                    p.patch_name.clone()
                } else {
                    def.category.clone()
                };
                let x_axis = def
                    .x_axis
                    .as_ref()
                    .map(|ax| resolve_axis(cal_base, ax))
                    .transpose()?;
                let y_axis = def
                    .y_axis
                    .as_ref()
                    .map(|ax| resolve_axis(cal_base, ax))
                    .transpose()?;

                items.push(ResolvedCalItem {
                    patch_name: p.patch_name.clone(),
                    kind: def.kind,
                    name: def.name.clone(),
                    description: def.description.clone(),
                    category,
                    tc1791_address: addr,
                    file_offset,
                    data_type: def.data_type,
                    rows: def.rows,
                    cols: def.cols,
                    col_major: def.col_major,
                    units: def.units.clone(),
                    equation: def.equation.clone(),
                    decimals: def.decimals,
                    min: def.min,
                    max: def.max,
                    x_axis,
                    y_axis,
                });
            }
            continue;
        }

        let Some((cal_base, cal_len, _)) = p.cal_cave else {
            continue;
        };

        // Fallback for patches without embedded STPC `cal_defs`: emit raw byte-block tables
        // for each exported CAL_CAVE symbol (or the whole CAL_CAVE hunk if no symbols exist).
        let cal_syms: Vec<&ExportPlacedSymbol> = p
            .symbols
            .iter()
            .filter(|s| s.section == SectionId::CalCave)
            .collect();

        if !cal_syms.is_empty() {
            for sym in cal_syms {
                let size = sym.size.max(1);
                let (rows, cols) = fallback_grid_dims(size);
                items.push(ResolvedCalItem {
                    patch_name: p.patch_name.clone(),
                    kind: if rows == 1 {
                        CalDefKind::Table1D
                    } else {
                        CalDefKind::Table2D
                    },
                    name: format!("{} (raw)", sym.name),
                    description: format!(
                        "Raw CAL_CAVE symbol '{}' ({} bytes @ TC1791 0x{:08X}). \
                         Add 'cal_defs' to patch.json for typed scalars and tables.",
                        sym.name, sym.size, sym.address
                    ),
                    category: p.patch_name.clone(),
                    tc1791_address: sym.address,
                    file_offset: sym.file_offset,
                    data_type: CalDataType::U8,
                    rows,
                    cols,
                    col_major: false,
                    units: "raw".into(),
                    equation: "X".into(),
                    decimals: 0,
                    min: None,
                    max: None,
                    x_axis: None,
                    y_axis: None,
                });
            }
        } else if cal_len > 0 {
            let file_offset = simos18_addr_to_file_offset(cal_base)?;
            let (rows, cols) = fallback_grid_dims(cal_len);
            items.push(ResolvedCalItem {
                patch_name: p.patch_name.clone(),
                kind: if rows == 1 {
                    CalDefKind::Table1D
                } else {
                    CalDefKind::Table2D
                },
                name: format!("{} CAL_CAVE (raw)", p.patch_name),
                description: format!(
                    "Raw CAL_CAVE block ({} bytes @ TC1791 0x{:08X}). \
                     Add 'cal_defs' to patch.json for typed scalars and tables.",
                    cal_len, cal_base
                ),
                category: p.patch_name.clone(),
                tc1791_address: cal_base,
                file_offset,
                data_type: CalDataType::U8,
                rows,
                cols,
                col_major: false,
                units: "raw".into(),
                equation: "X".into(),
                decimals: 0,
                min: None,
                max: None,
                x_axis: None,
                y_axis: None,
            });
        }
    }

    Ok(items)
}

fn fallback_grid_dims(byte_len: u32) -> (u16, u16) {
    if byte_len <= 16 {
        (1, byte_len.max(1) as u16)
    } else {
        let cols = 16u16;
        let rows = byte_len.div_ceil(16).min(u16::MAX as u32) as u16;
        (rows, cols)
    }
}

fn write_xdf_axis_flash(out: &mut String, axis_id: &str, ax: &ResolvedAxis) {
    let type_flags = ax.data_type.xdf_type_flags();
    let elem_bits = ax.data_type.bit_size();
    let count_attr = if axis_id == "y" {
        "mmedrowcount"
    } else {
        "mmedcolcount"
    };
    let _ = writeln!(out, "    <XDFAXIS id=\"{axis_id}\" uniqueid=\"0x0\">");
    let _ = writeln!(
        out,
        "      <EMBEDDEDDATA mmedtypeflags=\"0x{type_flags:02X}\" mmedaddress=\"0x{:X}\" \
         mmedelementsizebits=\"{elem_bits}\" {count_attr}=\"{}\" mmedmajorstridebits=\"{elem_bits}\" \
         mmedminorstridebits=\"0\" />",
        ax.file_offset, ax.count
    );
    if !ax.units.is_empty() {
        let _ = writeln!(out, "      <units>{}</units>", xml_escape(&ax.units));
    }
    let _ = writeln!(out, "      <indexcount>{}</indexcount>", ax.count);
    let _ = writeln!(out, "      <decimalpl>{}</decimalpl>", ax.decimals);
    let _ = writeln!(out, "      <embedinfo type=\"1\" />");
    let _ = writeln!(out, "      <datatype>0</datatype>");
    let _ = writeln!(out, "      <unittype>0</unittype>");
    let _ = writeln!(out, "      <DALINK index=\"0\" />");
    let _ = writeln!(
        out,
        "      <MATH equation=\"{}\">",
        xml_escape(&ax.equation)
    );
    let _ = writeln!(out, "        <VAR id=\"X\" />");
    let _ = writeln!(out, "      </MATH>");
    let _ = writeln!(out, "    </XDFAXIS>");
}

fn write_xdf_axis_indexed(out: &mut String, axis_id: &str, count: u16) {
    let _ = writeln!(out, "    <XDFAXIS id=\"{axis_id}\" uniqueid=\"0x0\">");
    let _ = writeln!(
        out,
        "      <EMBEDDEDDATA mmedelementsizebits=\"16\" mmedmajorstridebits=\"-32\" mmedminorstridebits=\"0\" />"
    );
    let _ = writeln!(out, "      <indexcount>{count}</indexcount>");
    let _ = writeln!(out, "      <outputtype>4</outputtype>");
    let _ = writeln!(out, "      <datatype>0</datatype>");
    let _ = writeln!(out, "      <unittype>0</unittype>");
    let _ = writeln!(out, "      <DALINK index=\"0\" />");
    for idx in 0..count {
        let _ = writeln!(out, "      <LABEL index=\"{idx}\" value=\"{idx}\" />");
    }
    let _ = writeln!(out, "      <MATH equation=\"X\">");
    let _ = writeln!(out, "        <VAR id=\"X\" />");
    let _ = writeln!(out, "      </MATH>");
    let _ = writeln!(out, "    </XDFAXIS>");
}

/// Generate a TunerPro `.xdf` (v1.70 XML) file for the injected patches.
pub fn generate_tunerpro_xdf(
    placements: &[ExportPatchPlacement],
    target_size: u32,
) -> Result<String, String> {
    let items = collect_resolved_cal_items(placements)?;

    // Collect unique categories in insertion order
    let mut categories: Vec<String> = Vec::new();
    for item in &items {
        if !categories.contains(&item.category) {
            categories.push(item.category.clone());
        }
    }

    let patch_names: Vec<&str> = placements.iter().map(|p| p.patch_name.as_str()).collect();
    let sw_ids: Vec<&str> = {
        let mut ids = Vec::new();
        for p in placements {
            if !p.sw_id.is_empty() && !ids.contains(&p.sw_id.as_str()) {
                ids.push(p.sw_id.as_str());
            }
        }
        ids
    };

    let title = if sw_ids.is_empty() {
        format!("Scoom Patch ({})", patch_names.join(", "))
    } else {
        format!(
            "Scoom Patch - {} ({})",
            sw_ids.join("/"),
            patch_names.join(", ")
        )
    };
    let desc = format!(
        "Dynamically generated by stp for injected patch(es): {}",
        patch_names.join(", ")
    );

    let mut out = String::with_capacity(4096);
    out.push_str("<!-- Written by stp (scoom-patch) -->\n");
    out.push_str("<XDFFORMAT version=\"1.70\">\n");
    out.push_str("  <XDFHEADER>\n");
    out.push_str("    <flags>0x1</flags>\n");
    out.push_str("    <fileversion>1.0</fileversion>\n");
    let _ = writeln!(out, "    <deftitle>{}</deftitle>", xml_escape(&title));
    let _ = writeln!(out, "    <description>{}</description>", xml_escape(&desc));
    out.push_str("    <author>stp (scoom-patch)</author>\n");
    out.push_str("    <baseoffset offset=\"0\" subtract=\"0\" />\n");
    out.push_str(
        "    <DEFAULTS datasizeinbits=\"16\" sigdigits=\"2\" outputtype=\"1\" signed=\"0\" \
         lsbfirst=\"1\" float=\"0\" />\n",
    );
    let _ = writeln!(
        out,
        "    <REGION type=\"0xFFFFFFFF\" startaddress=\"0x0\" size=\"0x{target_size:X}\" \
         regioncolor=\"0x0\" regionflags=\"0x0\" name=\"Binary File\" \
         desc=\"Simos 18 flash binary\" />"
    );
    for (idx, cat) in categories.iter().enumerate() {
        let _ = writeln!(
            out,
            "    <CATEGORY index=\"0x{idx:X}\" name=\"{}\" />",
            xml_escape(cat)
        );
    }
    out.push_str("  </XDFHEADER>\n");

    for (idx, item) in items.iter().enumerate() {
        let uid = 0x1000u32 + idx as u32;
        // TunerPro CATEGORYMEM uses 1-based category IDs (header index + 1)
        let cat_id = categories
            .iter()
            .position(|c| c == &item.category)
            .map(|i| i + 1)
            .unwrap_or(1);

        let mut type_flags = item.data_type.xdf_type_flags();
        if item.col_major {
            type_flags |= 0x04;
        }
        let elem_bits = item.data_type.bit_size();

        let range_flags: u32 = (if item.min.is_some() { 0x10 } else { 0 })
            | (if item.max.is_some() { 0x20 } else { 0 });

        match item.kind {
            CalDefKind::Scalar => {
                let _ = writeln!(
                    out,
                    "  <XDFCONSTANT uniqueid=\"0x{uid:X}\" flags=\"0x{range_flags:X}\">"
                );
                let _ = writeln!(out, "    <title>{}</title>", xml_escape(&item.name));
                if !item.description.is_empty() {
                    let _ = writeln!(
                        out,
                        "    <description>{}</description>",
                        xml_escape(&item.description)
                    );
                }
                let _ = writeln!(out, "    <CATEGORYMEM index=\"0\" category=\"{cat_id}\" />");
                let _ = writeln!(
                    out,
                    "    <EMBEDDEDDATA mmedtypeflags=\"0x{type_flags:02X}\" \
                     mmedaddress=\"0x{:X}\" mmedelementsizebits=\"{elem_bits}\" \
                     mmedmajorstridebits=\"0\" mmedminorstridebits=\"0\" />",
                    item.file_offset
                );
                if !item.units.is_empty() {
                    let _ = writeln!(out, "    <units>{}</units>", xml_escape(&item.units));
                }
                let _ = writeln!(out, "    <decimalpl>{}</decimalpl>", item.decimals);
                let _ = writeln!(out, "    <datatype>0</datatype>");
                let _ = writeln!(out, "    <unittype>0</unittype>");
                let _ = writeln!(out, "    <DALINK index=\"0\" />");
                if let Some(max) = item.max {
                    let _ = writeln!(out, "    <rangehigh>{max:.6}</rangehigh>");
                }
                if let Some(min) = item.min {
                    let _ = writeln!(out, "    <rangelow>{min:.6}</rangelow>");
                }
                let _ = writeln!(
                    out,
                    "    <MATH equation=\"{}\">",
                    xml_escape(&item.equation)
                );
                let _ = writeln!(out, "      <VAR id=\"X\" />");
                let _ = writeln!(out, "    </MATH>");
                out.push_str("  </XDFCONSTANT>\n");
            }
            CalDefKind::Table1D | CalDefKind::Table2D => {
                let _ = writeln!(
                    out,
                    "  <XDFTABLE uniqueid=\"0x{uid:X}\" flags=\"0x{range_flags:X}\">"
                );
                let _ = writeln!(out, "    <title>{}</title>", xml_escape(&item.name));
                if !item.description.is_empty() {
                    let _ = writeln!(
                        out,
                        "    <description>{}</description>",
                        xml_escape(&item.description)
                    );
                }
                let _ = writeln!(out, "    <CATEGORYMEM index=\"0\" category=\"{cat_id}\" />");

                if let Some(x_ax) = &item.x_axis {
                    write_xdf_axis_flash(&mut out, "x", x_ax);
                } else {
                    write_xdf_axis_indexed(&mut out, "x", item.cols);
                }

                if let Some(y_ax) = &item.y_axis {
                    write_xdf_axis_flash(&mut out, "y", y_ax);
                } else {
                    write_xdf_axis_indexed(&mut out, "y", item.rows);
                }

                out.push_str("    <XDFAXIS id=\"z\">\n");
                let _ = writeln!(
                    out,
                    "      <EMBEDDEDDATA mmedtypeflags=\"0x{type_flags:02X}\" \
                     mmedaddress=\"0x{:X}\" mmedelementsizebits=\"{elem_bits}\" \
                     mmedrowcount=\"{}\" mmedcolcount=\"{}\" \
                     mmedmajorstridebits=\"0\" mmedminorstridebits=\"0\" />",
                    item.file_offset, item.rows, item.cols
                );
                if !item.units.is_empty() {
                    let _ = writeln!(out, "      <units>{}</units>", xml_escape(&item.units));
                }
                let _ = writeln!(out, "      <decimalpl>{}</decimalpl>", item.decimals);
                if let Some(min) = item.min {
                    let _ = writeln!(out, "      <min>{min:.6}</min>");
                    let _ = writeln!(out, "      <rangelow>{min:.6}</rangelow>");
                }
                if let Some(max) = item.max {
                    let _ = writeln!(out, "      <max>{max:.6}</max>");
                    let _ = writeln!(out, "      <rangehigh>{max:.6}</rangehigh>");
                }
                out.push_str("      <outputtype>1</outputtype>\n");
                let _ = writeln!(
                    out,
                    "      <MATH equation=\"{}\">",
                    xml_escape(&item.equation)
                );
                out.push_str("        <VAR id=\"X\" />\n");
                out.push_str("      </MATH>\n");
                out.push_str("    </XDFAXIS>\n");
                out.push_str("  </XDFTABLE>\n");
            }
        }
    }

    out.push_str("</XDFFORMAT>\n");
    Ok(out)
}

/// Generate a generic, tool-agnostic XML map describing placed caves, symbols, and
/// resolved calibration definitions (with both TC1791 addresses and flat `.bin` file offsets).
pub fn generate_patch_xml(
    placements: &[ExportPatchPlacement],
    target_size: u32,
) -> Result<String, String> {
    let resolved_all = collect_resolved_cal_items(placements)?;

    let mut out = String::with_capacity(4096);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = writeln!(
        out,
        "<scoom-patch-map version=\"1\" target_size=\"0x{target_size:X}\">"
    );

    for p in placements {
        let _ = writeln!(
            out,
            "  <patch name=\"{}\" sw_id=\"{}\">",
            xml_escape(&p.patch_name),
            xml_escape(&p.sw_id)
        );
        if let Some((addr, len, moved)) = p.code_cave {
            let off = simos18_addr_to_file_offset(addr)?;
            let _ = writeln!(
                out,
                "    <code_cave address=\"0x{addr:08X}\" file_offset=\"0x{off:06X}\" \
                 size=\"{len}\" relocated=\"{moved}\" />"
            );
        }
        if let Some((addr, len, moved)) = p.cal_cave {
            let off = simos18_addr_to_file_offset(addr)?;
            let _ = writeln!(
                out,
                "    <cal_cave address=\"0x{addr:08X}\" file_offset=\"0x{off:06X}\" \
                 size=\"{len}\" relocated=\"{moved}\" />"
            );
        }

        if !p.symbols.is_empty() {
            out.push_str("    <symbols>\n");
            for s in &p.symbols {
                let _ = writeln!(
                    out,
                    "      <symbol name=\"{}\" section=\"{}\" address=\"0x{:08X}\" \
                     file_offset=\"0x{:06X}\" size=\"{}\" />",
                    xml_escape(&s.name),
                    s.section.label(),
                    s.address,
                    s.file_offset,
                    s.size
                );
            }
            out.push_str("    </symbols>\n");
        }

        let patch_cals: Vec<&ResolvedCalItem> = resolved_all
            .iter()
            .filter(|c| c.patch_name == p.patch_name)
            .collect();
        if !patch_cals.is_empty() {
            out.push_str("    <calibrations>\n");
            for c in patch_cals {
                let _ = write!(
                    out,
                    "      <calibration kind=\"{}\" name=\"{}\" category=\"{}\" \
                     address=\"0x{:08X}\" file_offset=\"0x{:06X}\" type=\"{}\" \
                     rows=\"{}\" cols=\"{}\" units=\"{}\" equation=\"{}\" decimals=\"{}\"",
                    c.kind.as_str(),
                    xml_escape(&c.name),
                    xml_escape(&c.category),
                    c.tc1791_address,
                    c.file_offset,
                    c.data_type.as_str(),
                    c.rows,
                    c.cols,
                    xml_escape(&c.units),
                    xml_escape(&c.equation),
                    c.decimals
                );
                if let Some(min) = c.min {
                    let _ = write!(out, " min=\"{min}\"");
                }
                if let Some(max) = c.max {
                    let _ = write!(out, " max=\"{max}\"");
                }
                if c.description.is_empty() && c.x_axis.is_none() && c.y_axis.is_none() {
                    out.push_str(" />\n");
                } else {
                    out.push_str(">\n");
                    if !c.description.is_empty() {
                        let _ = writeln!(
                            out,
                            "        <description>{}</description>",
                            xml_escape(&c.description)
                        );
                    }
                    if let Some(ax) = &c.x_axis {
                        let _ = writeln!(
                            out,
                            "        <x_axis address=\"0x{:08X}\" file_offset=\"0x{:06X}\" \
                             type=\"{}\" count=\"{}\" units=\"{}\" equation=\"{}\" decimals=\"{}\" />",
                            ax.tc1791_address,
                            ax.file_offset,
                            ax.data_type.as_str(),
                            ax.count,
                            xml_escape(&ax.units),
                            xml_escape(&ax.equation),
                            ax.decimals
                        );
                    }
                    if let Some(ax) = &c.y_axis {
                        let _ = writeln!(
                            out,
                            "        <y_axis address=\"0x{:08X}\" file_offset=\"0x{:06X}\" \
                             type=\"{}\" count=\"{}\" units=\"{}\" equation=\"{}\" decimals=\"{}\" />",
                            ax.tc1791_address,
                            ax.file_offset,
                            ax.data_type.as_str(),
                            ax.count,
                            xml_escape(&ax.units),
                            xml_escape(&ax.equation),
                            ax.decimals
                        );
                    }
                    out.push_str("      </calibration>\n");
                }
            }
            out.push_str("    </calibrations>\n");
        }

        out.push_str("  </patch>\n");
    }

    out.push_str("</scoom-patch-map>\n");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xdf_and_xml_reflect_relocated_cal_cave_addresses_and_escape_xml() {
        let patch_a = ExportPatchPlacement {
            patch_name: "patch_a".into(),
            sw_id: "SC800S50".into(),
            code_cave: Some((0x8013_1100, 32, false)),
            cal_cave: Some((0x8087_CD00, 64, false)),
            symbols: vec![ExportPlacedSymbol {
                name: "CAL_A".into(),
                section: SectionId::CalCave,
                address: 0x8087_CD00,
                file_offset: 0x27_CD00,
                size: 64,
            }],
            cal_defs: vec![CalDef {
                kind: CalDefKind::Scalar,
                name: "Limit <A & B>".into(),
                description: "Checks \"escaping\"".into(),
                category: "Patch A".into(),
                cal_offset: 0x04,
                data_type: CalDataType::U16,
                rows: 1,
                cols: 1,
                col_major: false,
                units: "RPM".into(),
                equation: "X*0.25".into(),
                decimals: 1,
                min: Some(0.0),
                max: Some(8000.0),
                x_axis: None,
                y_axis: None,
            }],
        };

        let patch_b = ExportPatchPlacement {
            patch_name: "patch_b".into(),
            sw_id: "SC800S50".into(),
            code_cave: Some((0x8013_1120, 64, true)),
            cal_cave: Some((0x8087_D100, 512, true)),
            symbols: vec![],
            cal_defs: vec![CalDef {
                kind: CalDefKind::Table2D,
                name: "Boost Target".into(),
                description: "Relocated 2D map".into(),
                category: "Patch B".into(),
                cal_offset: 0x32,
                data_type: CalDataType::U16,
                rows: 8,
                cols: 12,
                col_major: false,
                units: "hPa".into(),
                equation: "X/12.060177".into(),
                decimals: 1,
                min: Some(0.0),
                max: Some(4000.0),
                x_axis: Some(CalAxisSpec {
                    cal_offset: 0x0A,
                    data_type: CalDataType::U16,
                    count: 12,
                    units: "RPM".into(),
                    equation: "X".into(),
                    decimals: 0,
                }),
                y_axis: Some(CalAxisSpec {
                    cal_offset: 0x22,
                    data_type: CalDataType::U16,
                    count: 8,
                    units: "gear".into(),
                    equation: "X".into(),
                    decimals: 0,
                }),
            }],
        };

        let placements = vec![patch_a, patch_b];
        let xdf = generate_tunerpro_xdf(&placements, 0x40_0000).unwrap();
        assert!(xdf.contains("<XDFFORMAT version=\"1.70\">"));
        assert!(xdf.contains("size=\"0x400000\""));
        assert!(xdf.contains("<CATEGORY index=\"0x0\" name=\"Patch A\" />"));
        assert!(xdf.contains("<CATEGORY index=\"0x1\" name=\"Patch B\" />"));
        assert!(xdf.contains("<title>Limit &lt;A &amp; B&gt;</title>"));
        assert!(xdf.contains("<description>Checks &quot;escaping&quot;</description>"));
        // Patch A scalar at 0x8087CD04 -> file offset 0x27CD04
        assert!(xdf.contains("mmedtypeflags=\"0x02\" mmedaddress=\"0x27CD04\""));
        // Patch B relocated 2D table + axes at 0x8087D100 + {0x32, 0x0A, 0x22}
        assert!(xdf.contains("mmedaddress=\"0x27D132\""));
        assert!(xdf.contains("mmedaddress=\"0x27D10A\""));
        assert!(xdf.contains("mmedaddress=\"0x27D122\""));
        assert!(xdf.contains("<CATEGORYMEM index=\"0\" category=\"2\" />"));

        let xml = generate_patch_xml(&placements, 0x40_0000).unwrap();
        assert!(xml.contains("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
        assert!(xml.contains("address=\"0x8087D132\" file_offset=\"0x27D132\""));
        assert!(xml.contains("<x_axis address=\"0x8087D10A\" file_offset=\"0x27D10A\""));
        assert!(xml.contains("<y_axis address=\"0x8087D122\" file_offset=\"0x27D122\""));
    }

    #[test]
    fn xdf_fallback_for_symbol_only_patch_and_skips_code_only_patch() {
        let code_only = ExportPatchPlacement {
            patch_name: "swg_s50".into(),
            sw_id: "SC800S50".into(),
            code_cave: Some((0x8013_1100, 36, false)),
            cal_cave: None,
            symbols: vec![],
            cal_defs: vec![],
        };
        assert!(!code_only.has_calibration_data());

        let sym_only = ExportPatchPlacement {
            patch_name: "legacy_cal".into(),
            sw_id: "SC800S50".into(),
            code_cave: None,
            cal_cave: Some((0x8087_CE00, 32, true)),
            symbols: vec![ExportPlacedSymbol {
                name: "LEGACY_TABLE".into(),
                section: SectionId::CalCave,
                address: 0x8087_CE00,
                file_offset: 0x27_CE00,
                size: 32,
            }],
            cal_defs: vec![],
        };
        assert!(sym_only.has_calibration_data());

        let xdf = generate_tunerpro_xdf(&[code_only, sym_only], 0x40_0000).unwrap();
        assert!(xdf.contains("<title>LEGACY_TABLE (raw)</title>"));
        assert!(xdf.contains("mmedaddress=\"0x27CE00\""));
        assert!(xdf.contains("mmedrowcount=\"2\" mmedcolcount=\"16\""));
    }

    #[test]
    fn xdf_and_xml_export_absolute_oem_cal_defs_without_cal_cave() {
        let oem_patch = ExportPatchPlacement {
            patch_name: "swg_s50".into(),
            sw_id: "SC800S50".into(),
            code_cave: Some((0x8013_1100, 32, false)),
            cal_cave: None,
            symbols: vec![],
            cal_defs: vec![
                CalDef {
                    kind: CalDefKind::Table1D,
                    name: "SWG X-Axis: Engine Speed (n)".into(),
                    description: "RPM axis".into(),
                    category: "Simple Wastegate (SWG)".into(),
                    cal_offset: 0xA081_96FC,
                    data_type: CalDataType::U16,
                    rows: 1,
                    cols: 16,
                    col_major: false,
                    units: "RPM".into(),
                    equation: "X".into(),
                    decimals: 0,
                    min: Some(0.0),
                    max: Some(8000.0),
                    x_axis: None,
                    y_axis: None,
                },
                CalDef {
                    kind: CalDefKind::Table2D,
                    name: "SWG Precontrol VVL 0 (ip_fac_bpa_sp[0])".into(),
                    description: "Column-major OEM map".into(),
                    category: "Simple Wastegate (SWG)".into(),
                    cal_offset: 0xA081_99F6,
                    data_type: CalDataType::U16,
                    rows: 10,
                    cols: 16,
                    col_major: true,
                    units: "-".into(),
                    equation: "(X-32768)/16384".into(),
                    decimals: 4,
                    min: Some(-2.0),
                    max: Some(2.0),
                    x_axis: Some(CalAxisSpec {
                        cal_offset: 0xA081_96FC,
                        data_type: CalDataType::U16,
                        count: 16,
                        units: "RPM".into(),
                        equation: "X".into(),
                        decimals: 0,
                    }),
                    y_axis: Some(CalAxisSpec {
                        cal_offset: 0xA081_974A,
                        data_type: CalDataType::U16,
                        count: 10,
                        units: "hPa".into(),
                        equation: "X/12.060177".into(),
                        decimals: 1,
                    }),
                },
            ],
        };

        assert!(oem_patch.has_calibration_data());
        let xdf = generate_tunerpro_xdf(std::slice::from_ref(&oem_patch), 0x40_0000).unwrap();
        assert!(xdf.contains("mmedtypeflags=\"0x06\" mmedaddress=\"0x2199F6\""));
        assert!(xdf.contains("mmedaddress=\"0x2196FC\""));
        assert!(xdf.contains("mmedaddress=\"0x21974A\""));
        assert!(xdf.contains("mmedrowcount=\"10\" mmedcolcount=\"16\""));

        let xml = generate_patch_xml(&[oem_patch], 0x40_0000).unwrap();
        assert!(xml.contains("address=\"0xA08199F6\" file_offset=\"0x2199F6\""));
        assert!(xml.contains("<x_axis address=\"0xA08196FC\" file_offset=\"0x2196FC\""));
        assert!(xml.contains("<y_axis address=\"0xA081974A\" file_offset=\"0x21974A\""));
    }
}

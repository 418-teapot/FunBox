//! Scala/Chisel ISA definition generator backed by this crate as the single
//! source of truth.

#[cfg(test)]
mod test;

use std::fmt::{Debug, Write as _};

use crate::{
    AccessWidth, AddressSpace, CachePolicy, Category, Condition, Extension,
    FieldKind, FieldSpec, FormatSpec, GPR_COUNT, GPR_ZERO, INSTRUCTIONS,
    Opcode, PC_BITS, PC_RESET, PREDICATE_COUNT, PREDICATE_TRUE, RoundingMode,
    Type,
};

const INSTR_WIDTH: u32 = u64::BITS;
const INSTR_BYTES: usize = std::mem::size_of::<u64>();
const XLEN: u32 = u64::BITS;

/// Renders `funbox.isa` constants, bit-field layouts, opcodes, and encodings
/// as Scala source code for Chisel compilation.
///
/// # Errors
///
/// Returns an error if the static ISA definitions violate generator invariants
/// (such as non-power-of-two register counts, mismatched opcode field layouts,
/// duplicate format/opcode identifiers, or non-contiguous integer type codes).
pub fn render() -> Result<String, String> {
    let gpr_addr_width = power_of_two_bits("GPR_COUNT", GPR_COUNT)?;
    let pred_addr_width =
        power_of_two_bits("PREDICATE_COUNT", PREDICATE_COUNT)?;
    let formats = collect_formats()?;
    let opcode_field = common_opcode_field(&formats)?;
    let type_width = common_field_width(&formats, FieldKind::Type)?;
    let max_int_type = contiguous_max_int_type()?;
    let (min_float_type, max_float_type) = contiguous_float_range()?;

    validate_instruction_ids()?;

    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Generated from Rust crate `isa` by `fun-isa-scala`. Do not edit."
    );
    let _ = writeln!(out, "package funbox.isa");
    let _ = writeln!(out);
    let _ = writeln!(out, "import chisel3._");
    let _ = writeln!(out);

    write_constants(&mut out, gpr_addr_width, pred_addr_width);
    write_formats(&mut out, opcode_field, &formats);
    write_opcodes(&mut out, opcode_field);
    write_operand_types(
        &mut out,
        max_int_type,
        min_float_type,
        max_float_type,
        type_width,
    );
    write_enum_object(
        &mut out,
        "Rounding mode encodings generated from `isa`.",
        "RoundingMode",
        RoundingMode::ALL,
        RoundingMode::code,
    );
    write_enum_object(
        &mut out,
        "Comparison condition encodings generated from `isa`.",
        "Condition",
        Condition::ALL,
        Condition::code,
    );
    write_enum_object(
        &mut out,
        "Memory address space encodings generated from `isa`.",
        "AddressSpace",
        AddressSpace::ALL,
        AddressSpace::code,
    );
    write_enum_object(
        &mut out,
        "Memory access width encodings generated from `isa`.",
        "AccessWidth",
        AccessWidth::ALL,
        AccessWidth::code,
    );
    write_enum_object(
        &mut out,
        "Load value extension mode encodings generated from `isa`.",
        "Extension",
        Extension::ALL,
        Extension::code,
    );
    write_enum_object(
        &mut out,
        "Cache policy encodings generated from `isa`.",
        "CachePolicy",
        CachePolicy::ALL,
        CachePolicy::code,
    );

    Ok(out)
}

fn power_of_two_bits(label: &str, count: usize) -> Result<u32, String> {
    if !count.is_power_of_two() || count < 2 {
        return Err(format!("{label} ({count}) must be a power of two >= 2"));
    }

    Ok(count.ilog2())
}

fn collect_formats() -> Result<Vec<&'static FormatSpec>, String> {
    let mut formats: Vec<&'static FormatSpec> = Vec::new();

    for spec in INSTRUCTIONS.iter().copied() {
        let format = spec.format;

        if format.name.is_empty() {
            return Err(format!(
                "instruction `{}` has an empty format name",
                spec.id
            ));
        }

        if let Some(existing) =
            formats.iter().copied().find(|f| f.name == format.name)
        {
            if !std::ptr::eq(existing, format) && existing != format {
                return Err(format!("duplicate format name `{}`", format.name));
            }
            continue;
        }

        formats.push(format);
    }

    if formats.is_empty() {
        return Err("ISA defines no instruction formats".to_owned());
    }

    Ok(formats)
}

fn common_opcode_field(
    formats: &[&'static FormatSpec],
) -> Result<&'static FieldSpec, String> {
    let mut common: Option<&'static FieldSpec> = None;

    for format in formats.iter().copied() {
        let opcodes: Vec<&'static FieldSpec> = format
            .fields
            .iter()
            .filter(|field| matches!(field.kind, FieldKind::Opcode))
            .collect();

        let [field] = opcodes.as_slice() else {
            return Err(format!(
                "format `{}` must have exactly one opcode field",
                format.name
            ));
        };

        if let Some(prev) = common {
            if prev.msb != field.msb || prev.lsb != field.lsb {
                return Err(format!(
                    "format `{}` opcode [{}:{}] differs from [{}:{}]",
                    format.name, field.msb, field.lsb, prev.msb, prev.lsb
                ));
            }
        } else {
            common = Some(field);
        }
    }

    let field = common
        .ok_or_else(|| "no opcode field found in ISA formats".to_owned())?;
    let expected_width = 1 + Opcode::GROUP_WIDTH + Opcode::MINOR_WIDTH;
    if field.width() != expected_width {
        return Err(format!(
            "opcode field width {} does not match 1+{}+{} ({expected_width})",
            field.width(),
            Opcode::GROUP_WIDTH,
            Opcode::MINOR_WIDTH
        ));
    }

    Ok(field)
}

fn common_field_width(
    formats: &[&'static FormatSpec],
    kind: FieldKind,
) -> Result<u32, String> {
    let mut width: Option<u32> = None;

    for format in formats.iter().copied() {
        for field in format.fields {
            if field.kind != kind {
                continue;
            }

            if let Some(prev) = width {
                if prev != field.width() {
                    return Err(format!(
                        "inconsistent `{kind:?}` field widths: {prev} vs {}",
                        field.width()
                    ));
                }
            } else {
                width = Some(field.width());
            }
        }
    }

    width.ok_or_else(|| format!("no `{kind:?}` field found in ISA formats"))
}

fn contiguous_max_int_type() -> Result<Type, String> {
    let mut ints: Vec<Type> = Type::ALL
        .iter()
        .copied()
        .filter(|ty| ty.is_integer())
        .collect();
    ints.sort_by_key(|ty| ty.code());

    for (expected, ty) in ints.iter().copied().enumerate() {
        if ty.code() != expected as u64 {
            return Err(format!(
                "integer type codes must be contiguous from 0; expected {expected} for {ty:?}, got {}",
                ty.code()
            ));
        }
    }

    ints.last()
        .copied()
        .ok_or_else(|| "ISA defines no integer operand types".to_owned())
}

fn contiguous_float_range() -> Result<(Type, Type), String> {
    let mut floats: Vec<Type> = Type::ALL
        .iter()
        .copied()
        .filter(|ty| ty.is_float())
        .collect();
    floats.sort_by_key(|ty| ty.code());

    let Some(&first) = floats.first() else {
        return Err("ISA defines no floating-point operand types".to_owned());
    };

    for (offset, ty) in floats.iter().copied().enumerate() {
        let expected = first.code() + offset as u64;
        if ty.code() != expected {
            return Err(format!(
                "floating-point type codes must be contiguous; expected {expected} for {ty:?}, got {}",
                ty.code()
            ));
        }
    }

    let Some(&last) = floats.last() else {
        return Err("ISA defines no floating-point operand types".to_owned());
    };

    Ok((first, last))
}

fn validate_instruction_ids() -> Result<(), String> {
    for (index, spec) in INSTRUCTIONS.iter().copied().enumerate() {
        if spec.id.is_empty() {
            return Err(format!(
                "instruction `{}` (opcode {:#x}) has an empty id",
                spec.name,
                spec.opcode.code()
            ));
        }

        for other in INSTRUCTIONS[index + 1..].iter().copied() {
            if spec.id == other.id {
                return Err(format!("duplicate instruction id `{}`", spec.id));
            }
        }
    }

    Ok(())
}

fn write_constants(
    out: &mut String,
    gpr_addr_width: u32,
    pred_addr_width: u32,
) {
    let _ = writeln!(
        out,
        "/** Architectural widths, register counts, and reset defaults. */"
    );
    let _ = writeln!(out, "object IsaConstants {{");
    let _ = writeln!(out, "  val InstrWidth = {INSTR_WIDTH}");
    let _ = writeln!(out, "  val InstrBytes = {INSTR_BYTES}");
    let _ = writeln!(out, "  val PcWidth = {PC_BITS}");
    let _ = writeln!(out, "  val Xlen = {XLEN}");
    let _ = writeln!(out, "  val GprCount = {GPR_COUNT}");
    let _ = writeln!(out, "  val GprAddrWidth = {gpr_addr_width}");
    let _ = writeln!(out, "  val GprZero = {GPR_ZERO}");
    let _ = writeln!(out, "  val PredCount = {PREDICATE_COUNT}");
    let _ = writeln!(out, "  val PredAddrWidth = {pred_addr_width}");
    let _ = writeln!(out, "  val PredTrue = {PREDICATE_TRUE}");
    let _ = writeln!(out, "  val PcReset = {PC_RESET}L");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
}

fn write_formats(
    out: &mut String,
    opcode_field: &FieldSpec,
    formats: &[&'static FormatSpec],
) {
    let _ = writeln!(
        out,
        "/** Instruction field layouts generated from `isa`. */"
    );
    let _ = writeln!(out, "object Format {{");
    let _ = writeln!(
        out,
        "  val Opcode = BitField({}, {})",
        opcode_field.msb, opcode_field.lsb
    );

    for format in formats.iter().copied() {
        let _ = writeln!(out);
        let _ = writeln!(out, "  object {} {{", format.name);
        for field in format.fields {
            if matches!(field.kind, FieldKind::Opcode | FieldKind::Reserved) {
                continue;
            }
            let ident = to_pascal_case(field.name);
            let _ = writeln!(
                out,
                "    val {ident} = BitField({}, {})",
                field.msb, field.lsb
            );
        }
        let _ = writeln!(out, "  }}");
    }

    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
}

fn write_opcodes(out: &mut String, opcode_field: &FieldSpec) {
    let base = opcode_field.lsb;
    let vector_bit = base + Opcode::VECTOR_BIT;
    let group_start = base + Opcode::GROUP_LSB;
    let group_end = group_start + Opcode::GROUP_WIDTH - 1;
    let minor_start = base + Opcode::MINOR_LSB;
    let minor_end = minor_start + Opcode::MINOR_WIDTH - 1;

    let _ = writeln!(
        out,
        "/** Sub-fields of the 1+3+5 structured primary opcode generated from `isa`. */"
    );
    let _ = writeln!(out, "object OpcodeField {{");
    let _ =
        writeln!(out, "  val Vector = BitField({vector_bit}, {vector_bit})");
    let _ = writeln!(out, "  val Group = BitField({group_end}, {group_start})");
    let _ = writeln!(out, "  val Minor = BitField({minor_end}, {minor_start})");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    let _ = writeln!(
        out,
        "/** Functional group encodings (`group[{group_end}:{group_start}]`) generated from `isa`. */"
    );
    let _ = writeln!(out, "object OpcodeGroup {{");
    for category in Category::ALL.iter().copied() {
        let _ = writeln!(out, "  val {category:?} = {}", category.code());
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    let _ = writeln!(
        out,
        "/** Minor opcode encodings (`minor[{minor_end}:{minor_start}]`) within each group generated from `isa`. */"
    );
    let _ = writeln!(out, "object OpcodeMinor {{");
    for spec in INSTRUCTIONS.iter().copied() {
        let _ = writeln!(out, "  val {} = {}", spec.id, spec.opcode.minor());
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
}

fn write_operand_types(
    out: &mut String,
    max_int: Type,
    min_float: Type,
    max_float: Type,
    type_width: u32,
) {
    let _ = writeln!(
        out,
        "/** Operand element type encodings generated from `isa`. */"
    );
    let _ = writeln!(out, "object OperandType {{");
    for ty in Type::ALL.iter().copied() {
        let _ = writeln!(out, "  val {ty:?} = {}", ty.code());
    }
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "  def isInt(opType: UInt): Bool = opType <= {max_int:?}.U({type_width}.W)"
    );
    let _ = writeln!(
        out,
        "  def isFloat(opType: UInt): Bool = opType >= {min_float:?}.U({type_width}.W) && opType <= {max_float:?}.U({type_width}.W)"
    );
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
}

fn write_enum_object<T: Copy + Debug>(
    out: &mut String,
    doc: &str,
    name: &str,
    values: &[T],
    code: fn(T) -> u64,
) {
    let _ = writeln!(out, "/** {doc} */");
    let _ = writeln!(out, "object {name} {{");
    for value in values.iter().copied() {
        let _ = writeln!(out, "  val {value:?} = {}", code(value));
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
}

fn to_pascal_case(snake: &str) -> String {
    let mut out = String::with_capacity(snake.len());

    for part in snake.split('_').filter(|segment| !segment.is_empty()) {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.push_str(chars.as_str());
        }
    }

    out
}

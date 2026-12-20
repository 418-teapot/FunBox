use isa::{
    Category, ElementKind, ElementSpec, FieldKind, FieldSpec, FormatSpec,
    INSTRUCTIONS, InstructionSpec, Operation, SlotSpec, SyntaxSpec,
};

use super::TestResult;
use crate::{SourceErrorKind as Kind, parse, sema};

static RMW_FORMAT: FormatSpec = FormatSpec {
    name: "RmwTest",
    syntax: SyntaxSpec {
        guard: None,
        lhs: &[SlotSpec::Field("rd"), SlotSpec::Element("address")],
        modifiers: &[],
        operands: &[SlotSpec::Element("address"), SlotSpec::Field("rs")],
        suffix: Some(SlotSpec::Field("type")),
    },
    fields: &[
        FieldSpec {
            name: "opcode",
            msb: 63,
            lsb: 55,
            kind: FieldKind::Opcode,
        },
        FieldSpec {
            name: "space",
            msb: 54,
            lsb: 52,
            kind: FieldKind::Space,
        },
        FieldSpec {
            name: "type",
            msb: 51,
            lsb: 47,
            kind: FieldKind::Type,
        },
        FieldSpec {
            name: "rd",
            msb: 46,
            lsb: 41,
            kind: FieldKind::Gpr,
        },
        FieldSpec {
            name: "base",
            msb: 40,
            lsb: 35,
            kind: FieldKind::Gpr,
        },
        FieldSpec {
            name: "rs",
            msb: 34,
            lsb: 29,
            kind: FieldKind::Gpr,
        },
        FieldSpec {
            name: "reserved",
            msb: 28,
            lsb: 24,
            kind: FieldKind::Reserved,
        },
        FieldSpec {
            name: "offset",
            msb: 23,
            lsb: 0,
            kind: FieldKind::Offset,
        },
    ],
    elements: &[ElementSpec {
        label: "address",
        kind: ElementKind::Address {
            space: "space",
            base: "base",
            offset: "offset",
        },
    }],
};

static RMW_SPEC: InstructionSpec = InstructionSpec {
    id: "RmwTest",
    name: "rmw",
    summary: "Synthetic RMW test instruction.",
    category: Category::Memory,
    operation: Operation::Load,
    format: &RMW_FORMAT,
    opcode: INSTRUCTIONS[0].opcode,
};

#[test]
fn shared_element_across_lhs_and_operands_must_match() -> TestResult {
    let ok_src = "r1, global[ r2 + 4 ] = rmw global[r2+4], r3 : u32";
    let ok_prog = parse(ok_src)?;
    let ok_lines: Vec<&str> = ok_src.lines().collect();
    let checked =
        sema::check_program_with_specs(&ok_prog, &ok_lines, &[&RMW_SPEC])?;
    assert_eq!(checked.len(), 1);

    let bad_src = "r1, global[r2+4] = rmw global[r2+8], r3 : u32";
    let bad_prog = parse(bad_src)?;
    let bad_lines: Vec<&str> = bad_src.lines().collect();
    let err =
        sema::check_program_with_specs(&bad_prog, &bad_lines, &[&RMW_SPEC])
            .err()
            .ok_or("expected mismatched operand error")?;
    assert_eq!((err.line(), err.column()), (1, 24));
    assert_eq!(err.kind(), &Kind::MismatchedOperand("address".to_owned()));

    Ok(())
}

use crate::test::{PREDICATED_OP, TestResult};
use crate::{
    AccessWidth, AddressSpace, CachePolicy, Condition, Error, Extension, Guard,
    MemoryAddr, PREDICATE_TRUE, RegOrImm, RoundingMode, SemanticInst, Type,
    Value, decode,
};

#[test]
fn semantic_round_trips_all_instruction_forms_against_documented_words()
-> TestResult {
    let cases = [
        (
            SemanticInst::Add {
                rd: 1,
                rs1: 2,
                rhs: RegOrImm::Reg(3),
                ty: Type::U64,
                rounding: RoundingMode::None,
                sat: false,
            },
            0x0080_0042_0c00_0000_u64,
        ),
        (
            SemanticInst::Add {
                rd: 1,
                rs1: 2,
                rhs: RegOrImm::Imm(0xdead_beef),
                ty: Type::U64,
                rounding: RoundingMode::None,
                sat: false,
            },
            0x0100_0042_dead_beef,
        ),
        (
            SemanticInst::Cmp {
                pd: 0,
                rs1: 1,
                rhs: RegOrImm::Reg(2),
                ty: Type::U64,
                cond: Condition::Oeq,
            },
            0x0280_4001_0800_0000,
        ),
        (
            SemanticInst::Cmp {
                pd: 3,
                rs1: 5,
                rhs: RegOrImm::Imm(0xdead_beef),
                ty: Type::S32,
                cond: Condition::Olt,
            },
            0x030d_00c5_dead_beef,
        ),
        (
            SemanticInst::Load {
                guard: Guard {
                    pred: 7,
                    inverted: false,
                },
                rd: 63,
                addr: MemoryAddr {
                    space: AddressSpace::Param,
                    base: 62,
                    offset: -1,
                },
                width: AccessWidth::W64,
                ext: Extension::Sign,
                cache: CachePolicy::Cv,
            },
            0x01de_7ffe_01ff_ffff,
        ),
        (
            SemanticInst::Store {
                guard: Guard {
                    pred: 7,
                    inverted: false,
                },
                addr: MemoryAddr {
                    space: AddressSpace::Local,
                    base: 62,
                    offset: -1,
                },
                rs: 63,
                width: AccessWidth::W64,
                cache: CachePolicy::Wt,
            },
            0x023f_703e_fcff_ffff,
        ),
        (
            SemanticInst::Br {
                guard: Guard {
                    pred: 3,
                    inverted: true,
                },
                offset: -2,
            },
            0x0380_3000_02ff_fffe,
        ),
        (SemanticInst::Exit, 0x0400_0000_0000_0000),
    ];

    for (semantic, expected_word) in cases {
        let encoded = semantic.encode()?;
        assert_eq!(encoded.word(), expected_word, "encoding of {semantic:?}");
        assert_eq!(decode(expected_word)?.semantic()?, semantic);
        assert_eq!(encoded.semantic()?, semantic);
    }

    Ok(())
}

#[test]
fn semantic_round_trips_boundary_values_and_clears_reserved_bits() -> TestResult
{
    let boundaries = [
        SemanticInst::Add {
            rd: 63,
            rs1: 63,
            rhs: RegOrImm::Reg(63),
            ty: Type::F32,
            rounding: RoundingMode::Rmm,
            sat: true,
        },
        SemanticInst::Add {
            rd: 0,
            rs1: 0,
            rhs: RegOrImm::Imm(u32::MAX),
            ty: Type::Bool,
            rounding: RoundingMode::None,
            sat: true,
        },
        SemanticInst::Cmp {
            pd: 7,
            rs1: 63,
            rhs: RegOrImm::Reg(0),
            ty: Type::F16,
            cond: Condition::True,
        },
        SemanticInst::Load {
            guard: Guard {
                pred: 0,
                inverted: true,
            },
            rd: 63,
            addr: MemoryAddr {
                space: AddressSpace::Global,
                base: 63,
                offset: -8_388_608,
            },
            width: AccessWidth::W8,
            ext: Extension::Zero,
            cache: CachePolicy::Ca,
        },
        SemanticInst::Store {
            guard: Guard {
                pred: 7,
                inverted: true,
            },
            addr: MemoryAddr {
                space: AddressSpace::Shared,
                base: 63,
                offset: 8_388_607,
            },
            rs: 63,
            width: AccessWidth::W16,
            cache: CachePolicy::Wb,
        },
        SemanticInst::Br {
            guard: Guard {
                pred: 0,
                inverted: false,
            },
            offset: -8_388_608,
        },
        SemanticInst::Br {
            guard: Guard {
                pred: 7,
                inverted: true,
            },
            offset: 8_388_607,
        },
        SemanticInst::Exit,
    ];

    for semantic in boundaries {
        let encoded = semantic.encode()?;
        assert_eq!(encoded.semantic()?, semantic);
    }

    let dirty_exit = decode(0x047f_ffff_ffff_ffff)?;
    assert_eq!(dirty_exit.semantic()?, SemanticInst::Exit);
    assert_eq!(SemanticInst::Exit.encode()?.word(), 0x0400_0000_0000_0000);

    let dirty_br = decode(0x0380_7000_0000_0004 | (1 << 50))?;
    let expected_br = SemanticInst::Br {
        guard: Guard {
            pred: u8::try_from(PREDICATE_TRUE)?,
            inverted: false,
        },
        offset: 4,
    };
    assert_eq!(dirty_br.semantic()?, expected_br);
    assert_eq!(expected_br.encode()?.word(), 0x0380_7000_0000_0004);

    Ok(())
}

#[test]
fn semantic_encode_rejects_out_of_range_registers_and_predicates() {
    let guard = Guard {
        pred: 7,
        inverted: false,
    };
    let addr = MemoryAddr {
        space: AddressSpace::Global,
        base: 0,
        offset: 0,
    };
    let add = |rd, rs1, rhs| SemanticInst::Add {
        rd,
        rs1,
        rhs,
        ty: Type::U64,
        rounding: RoundingMode::None,
        sat: false,
    };
    let cmp = |pd, rs1, rhs| SemanticInst::Cmp {
        pd,
        rs1,
        rhs,
        ty: Type::U64,
        cond: Condition::Oeq,
    };

    let invalid_cases = [
        (add(64, 0, RegOrImm::Reg(0)), "rd"),
        (add(0, 64, RegOrImm::Imm(1)), "rs1"),
        (add(0, 0, RegOrImm::Reg(64)), "rs2"),
        (cmp(8, 0, RegOrImm::Reg(0)), "pd"),
        (cmp(0, 64, RegOrImm::Imm(0)), "rs1"),
        (
            SemanticInst::Load {
                guard,
                rd: 64,
                addr,
                width: AccessWidth::W32,
                ext: Extension::Zero,
                cache: CachePolicy::Ca,
            },
            "rd",
        ),
        (
            SemanticInst::Load {
                guard: Guard {
                    pred: 8,
                    inverted: false,
                },
                rd: 0,
                addr,
                width: AccessWidth::W32,
                ext: Extension::Zero,
                cache: CachePolicy::Ca,
            },
            "pred",
        ),
        (
            SemanticInst::Store {
                guard,
                addr: MemoryAddr { base: 64, ..addr },
                rs: 0,
                width: AccessWidth::W32,
                cache: CachePolicy::Wb,
            },
            "base",
        ),
        (
            SemanticInst::Store {
                guard,
                addr,
                rs: 64,
                width: AccessWidth::W32,
                cache: CachePolicy::Wb,
            },
            "rs",
        ),
        (
            SemanticInst::Br {
                guard: Guard {
                    pred: 8,
                    inverted: false,
                },
                offset: 0,
            },
            "pred",
        ),
    ];

    for (semantic, field) in invalid_cases {
        assert_eq!(
            semantic.encode(),
            Err(Error::RegisterOutOfRange(field.to_owned())),
            "expected out-of-range error for {field}"
        );
    }
}

#[test]
fn semantic_encode_rejects_invalid_offsets_and_values() {
    let guard = Guard {
        pred: 7,
        inverted: false,
    };
    let addr = MemoryAddr {
        space: AddressSpace::Global,
        base: 0,
        offset: 0,
    };

    let invalid_cases = [
        (
            SemanticInst::Load {
                guard,
                rd: 0,
                addr: MemoryAddr {
                    offset: 8_388_608,
                    ..addr
                },
                width: AccessWidth::W32,
                ext: Extension::Zero,
                cache: CachePolicy::Ca,
            },
            Error::TooWide("offset".to_owned()),
        ),
        (
            SemanticInst::Load {
                guard,
                rd: 0,
                addr,
                width: AccessWidth::W32,
                ext: Extension::Zero,
                cache: CachePolicy::Wb,
            },
            Error::UnsupportedValue("cache".to_owned()),
        ),
        (
            SemanticInst::Store {
                guard,
                addr: MemoryAddr {
                    space: AddressSpace::Const,
                    ..addr
                },
                rs: 0,
                width: AccessWidth::W32,
                cache: CachePolicy::Wb,
            },
            Error::UnsupportedValue("space".to_owned()),
        ),
        (
            SemanticInst::Store {
                guard,
                addr: MemoryAddr {
                    offset: -8_388_609,
                    ..addr
                },
                rs: 0,
                width: AccessWidth::W32,
                cache: CachePolicy::Wb,
            },
            Error::TooWide("offset".to_owned()),
        ),
        (
            SemanticInst::Br {
                guard,
                offset: 8_388_608,
            },
            Error::TooWide("offset".to_owned()),
        ),
        (
            SemanticInst::Br {
                guard,
                offset: -8_388_609,
            },
            Error::TooWide("offset".to_owned()),
        ),
    ];

    for (semantic, expected_err) in invalid_cases {
        assert_eq!(
            semantic.encode(),
            Err(expected_err),
            "expected error encoding {semantic:?}"
        );
    }
}

#[test]
fn semantic_reports_missing_field_on_incomplete_synthetic_format() -> TestResult
{
    let inst = PREDICATED_OP
        .builder()
        .set("pd", Value::Predicate(1))?
        .set("rs1", Value::Gpr(2))?
        .build()?;

    assert_eq!(inst.semantic(), Err(Error::UnknownField("rd".to_owned())));
    Ok(())
}

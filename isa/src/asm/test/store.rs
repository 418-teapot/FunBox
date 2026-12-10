use crate::asm::{self, SourceErrorKind as Kind};
use crate::test::{TestResult, assert_error};

fn assembled(
    text: &str,
) -> Result<crate::Instruction, Box<dyn std::error::Error>> {
    let mut instructions = asm::assemble(text)?;

    if instructions.len() != 1 {
        return Err(format!(
            "{text:?} assembled to {} instructions",
            instructions.len()
        )
        .into());
    }

    Ok(instructions.remove(0))
}

#[test]
fn documented_stores_round_trip() -> TestResult {
    let cases = [
        (
            "@p0 store.gpr.global.u32.wb [r2+4], r1",
            "@p0 store.gpr.global.u32 [r2+4], r1",
            0x021a_8002_0400_0004_u64,
        ),
        (
            "store.gpr.global.u32 [r2+4], r1",
            "store.gpr.global.u32 [r2+4], r1",
            0x021a_f002_0400_0004,
        ),
        (
            "@pt store.gpr.global.s32.wb [r2+4], r1",
            "store.gpr.global.u32 [r2+4], r1",
            0x021a_f002_0400_0004,
        ),
        (
            "@p0 store.gpr.global.u32.cg [r2+4], r1",
            "@p0 store.gpr.global.u32.cg [r2+4], r1",
            0x0218_8002_0400_0004,
        ),
        (
            "store.gpr.global.u64.wt [r1], r2",
            "store.gpr.global.u64.wt [r1], r2",
            0x021f_7001_0800_0000,
        ),
        (
            "@pt store.gpr.local.s64.wt [r62-1], r63",
            "store.gpr.local.u64.wt [r62-1], r63",
            0x023f_703e_fcff_ffff,
        ),
        (
            "@p0 store.gpr.generic.u8 [r0], r0",
            "@p0 store.gpr.generic.u8 [r0], r0",
            0x0202_8000_0000_0000,
        ),
        (
            "@p6 store.gpr.shared.u16.cs [r8+8388607], r7",
            "@p6 store.gpr.shared.u16.cs [r8+8388607], r7",
            0x0225_6008_1c7f_ffff,
        ),
    ];

    for (written, canonical, word) in cases {
        let instruction = assembled(written)?;

        assert_eq!(instruction.word(), word, "{written:?}");
        assert_eq!(asm::text(&instruction), canonical, "{written:?}");

        let decoded = crate::decode(word)?;

        assert_eq!(asm::text(&decoded), canonical);
        assert_eq!(asm::assemble(&asm::text(&decoded))?[0].word(), word);
    }

    Ok(())
}

#[test]
fn store_types_encode_width_and_normalize_to_unsigned() -> TestResult {
    let cases = [
        ("u8", "u8", 0_u64),
        ("u16", "u16", 1),
        ("u32", "u32", 2),
        ("u64", "u64", 3),
        ("s8", "u8", 0),
        ("s16", "u16", 1),
        ("s32", "u32", 2),
        ("s64", "u64", 3),
        ("f16", "u16", 1),
        ("bf16", "u16", 1),
        ("f32", "u32", 2),
        ("tf32", "u32", 2),
        ("f8e8m0fnu", "u8", 0),
        ("f8e5m2", "u8", 0),
        ("f8e5m2fnuz", "u8", 0),
        ("f8e4m3fn", "u8", 0),
        ("f8e4m3fnuz", "u8", 0),
    ];

    for (written, canonical, width_code) in cases {
        let text = format!("@p0 store.gpr.generic.{written} [r2], r1");
        let instruction = assembled(&text)?;
        let word = 0x0202_8000_0000_0000 | width_code << 50 | 2 << 32 | 1 << 26;

        assert_eq!(instruction.word(), word, "{text:?}");
        assert_eq!(
            asm::text(&instruction),
            format!("@p0 store.gpr.generic.{canonical} [r2], r1")
        );
    }

    Ok(())
}

#[test]
fn invalid_store_modifiers_report_column() -> TestResult {
    let cases = [
        (
            "@p0 store.gpr.const.u32 [r2], r1",
            15,
            Kind::UnsupportedSpace("const".to_owned()),
        ),
        (
            "@p0 store.gpr.param.u32 [r2], r1",
            15,
            Kind::UnsupportedSpace("param".to_owned()),
        ),
        (
            "@p0 store.gpr.global.u32.ca [r2], r1",
            26,
            Kind::UnsupportedCache("ca".to_owned()),
        ),
        (
            "@p0 store.gpr.global.u32.lu [r2], r1",
            26,
            Kind::UnsupportedCache("lu".to_owned()),
        ),
        (
            "@p0 store.gpr.global.u32.cv [r2], r1",
            26,
            Kind::UnsupportedCache("cv".to_owned()),
        ),
        (
            "@p0 store.gpr.generic.bool [r2], r1",
            23,
            Kind::UnsupportedType("bool".to_owned()),
        ),
        (
            "@p0 store.gpr.generic.f4e2m1fn [r2], r1",
            23,
            Kind::UnsupportedType("f4e2m1fn".to_owned()),
        ),
    ];

    for (source, column, kind) in cases {
        assert_error(source, 1, column, &kind)?;
    }

    Ok(())
}

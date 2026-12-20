use crate::test::{TestResult, spec};
use crate::test_utils::{br, exit};
use crate::{Error, Instruction, PREDICATE_TRUE, Value, decode};

#[test]
fn br_encodes_documented_word_and_accessors() -> TestResult {
    let forward = br(PREDICATE_TRUE, false, 4)?;
    assert_eq!(forward.word(), 0x0380_7000_0000_0004);
    assert_eq!(forward.predicate_of("pred"), Some(PREDICATE_TRUE));
    assert_eq!(forward.flag_of("pred_inv"), Some(false));
    assert_eq!(forward.offset_of("offset"), Some(4));
    assert_eq!(decode(forward.word())?, forward);

    let negated = br(3, true, -2)?;
    assert_eq!(negated.word(), 0x0380_3000_02ff_fffe);
    assert_eq!(negated.predicate_of("pred"), Some(3));
    assert_eq!(negated.flag_of("pred_inv"), Some(true));
    assert_eq!(negated.offset_of("offset"), Some(-2));
    assert_eq!(decode(negated.word())?, negated);

    let negated_pt = br(PREDICATE_TRUE, true, 0)?;
    assert_eq!(negated_pt.word(), 0x0380_7000_0200_0000);
    assert_eq!(negated_pt.predicate_of("pred"), Some(PREDICATE_TRUE));
    assert_eq!(negated_pt.flag_of("pred_inv"), Some(true));
    assert_eq!(negated_pt.offset_of("offset"), Some(0));
    assert_eq!(decode(negated_pt.word())?, negated_pt);

    Ok(())
}

#[test]
fn br_offset_enforces_signed_24bit_bounds() -> TestResult {
    let br_spec = spec("br")?;
    for (offset, low) in [
        (-8_388_608, 0x0080_0000_u64),
        (-1, 0x00ff_ffff),
        (0, 0x0000_0000),
        (1, 0x0000_0001),
        (8_388_607, 0x007f_ffff),
    ] {
        let inst = br(0, false, offset)?;
        assert_eq!(inst.word() & 0x00ff_ffff, low);
        assert_eq!(inst.offset_of("offset"), Some(offset));
        assert_eq!(decode(inst.word())?, inst);
    }

    for offset in [-8_388_609, 8_388_608, i32::MIN, i32::MAX] {
        assert_eq!(
            br_spec.builder().set("offset", Value::Offset(offset)).err(),
            Some(Error::TooWide("offset".to_owned()))
        );
    }

    Ok(())
}

#[test]
fn exit_encodes_documented_word_and_decodes_with_reserved_bits() -> TestResult {
    let inst = exit()?;
    assert_eq!(inst.word(), 0x0400_0000_0000_0000);
    assert_eq!(decode(inst.word())?, inst);

    let exit_spec = spec("exit")?;
    let with_reserved = 0x047f_ffff_ffff_ffff;
    let decoded = decode(with_reserved)?;
    assert_eq!(decoded.spec().id, "Exit");
    assert_eq!(Instruction::new(exit_spec, with_reserved)?, decoded);

    Ok(())
}

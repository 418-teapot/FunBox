use crate::ast::{Item, OperandAst};
use crate::{SourceErrorKind as Kind, parse};

use super::TestResult;

#[test]
fn parses_multiple_lhs_operands_for_future_rmw_instructions() -> TestResult {
    let program =
        parse("r1, global[r2 + 4] = atomic.add global[r2 + 4], r3 : u32\n")?;
    assert_eq!(program.items.len(), 1);
    let Item::Inst(inst) = &program.items[0] else {
        return Err("expected instruction".into());
    };
    assert_eq!(inst.lhs.len(), 2);
    assert!(matches!(
        &inst.lhs[0],
        OperandAst::Atom(atom) if atom.value == "r1"
    ));
    assert!(
        matches!(&inst.lhs[1], OperandAst::Addr(addr) if addr.space.value == "global")
    );
    assert_eq!(inst.mnemonic.value, "atomic");
    assert_eq!(inst.modifiers.len(), 1);
    assert_eq!(inst.modifiers[0].value, "add");
    assert_eq!(inst.operands.len(), 2);
    Ok(())
}

#[test]
fn rejects_whitespace_between_bang_and_predicate_in_guard() -> TestResult {
    let err = parse("@! p0 r1 = load generic[r2] : u8")
        .err()
        .ok_or("expected parse error for `@! p0`")?;
    assert_eq!((err.line(), err.column()), (1, 3));
    assert_eq!(err.kind(), &Kind::InvalidRegister(String::new()));

    let err2 = parse("@ !p0 r1 = load generic[r2] : u8")
        .err()
        .ok_or("expected parse error for `@ !p0`")?;
    assert_eq!((err2.line(), err2.column()), (1, 2));
    assert_eq!(err2.kind(), &Kind::InvalidRegister(String::new()));

    Ok(())
}

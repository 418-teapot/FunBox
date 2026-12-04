use super::{GPR_COUNT, GPR_ZERO, PREDICATE_COUNT, PREDICATE_TRUE};

#[test]
fn the_isa_states_the_documented_registers_and_predicates() {
    assert_eq!(GPR_COUNT, 64, "the general-purpose registers of the ISA");
    assert_eq!(GPR_ZERO, 0, "the general-purpose register that holds zero");
    assert_eq!(PREDICATE_COUNT, 8, "the predicates of the ISA");
    assert_eq!(PREDICATE_TRUE, 7, "the predicate that holds true");
}

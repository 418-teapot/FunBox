use super::{
    GPR_COUNT, GPR_ZERO, PC_BITS, PC_RESET, PREDICATE_COUNT, PREDICATE_TRUE,
};

#[test]
fn the_isa_states_the_documented_registers_and_predicates() {
    assert_eq!(GPR_COUNT, 64, "the general-purpose registers of the ISA");
    assert_eq!(GPR_ZERO, 0, "the general-purpose register that holds zero");
    assert_eq!(PREDICATE_COUNT, 8, "the predicates of the ISA");
    assert_eq!(PREDICATE_TRUE, 7, "the predicate that holds true");
}

#[test]
fn the_isa_states_the_documented_program_counter() {
    assert_eq!(PC_BITS, 64, "the width of the program counter in bits");
    assert_eq!(PC_RESET, 0, "the program counter of the reset core");
}

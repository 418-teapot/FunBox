# RUN: %fun-as --verify-diagnostics %s -o %t.bin
# RUN: test ! -e %t.bin

add.gpr.u64 r1, r2, r3
add.gpr.u128 r1, r2, r3 # expected-error {{the ISA has no type "u128"}}

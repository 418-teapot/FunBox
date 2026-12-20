# RUN: %fun-as --verify-diagnostics %s -o %t.bin
# RUN: test ! -e %t.bin

r1 = add r2, r3 : u64
r1 = add r2, r3 : u128 # expected-error {{the ISA has no type "u128"}}

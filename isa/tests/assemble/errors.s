# RUN: %not %fun-as %s -o %t.bin 2> %t.err
# RUN: %FileCheck --match-full-lines %s < %t.err
# RUN: test ! -e %t.bin

# CHECK-NOT: {{.}}
# CHECK: fun-as: {{.*}}errors.s: 10:9: the ISA has no type "u128"
# CHECK-NOT: {{.}}

add.gpr.u64 r1, r2, r3
add.gpr.u128 r1, r2, r3

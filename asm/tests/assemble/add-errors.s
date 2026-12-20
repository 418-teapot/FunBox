# RUN: rm -f %t.bin
# RUN: %fun-as --verify-diagnostics %s -o %t.bin
# RUN: test ! -e %t.bin
# RUN: %not %fun-as %s -o %t.bin 2>&1 | %FileCheck %s --check-prefix=BOOL
# BOOL: 18:19: the type "bool" is not supported here
#
# RUN: printf 'r1 = add.rne r2, 0x1 : u64\n' > %t.int_round.asm
# RUN: %not %fun-as %t.int_round.asm -o %t.bin 2>&1 | %FileCheck %s --check-prefix=INT-ROUND
# INT-ROUND: 1:10: the rounding mode "rne" is not supported here
#
# RUN: printf 'r1 = add.sat r2, r3 : f32\n' > %t.float_none.asm
# RUN: %not %fun-as %t.float_none.asm -o %t.bin 2>&1 | %FileCheck %s --check-prefix=FLOAT-NONE
# FLOAT-NONE: 1:9: expected a rounding mode

r1 = add r2, r3 : u64
r1 = add.sat r2, 0x1 : s32
r1 = add.rne.sat r2, r3 : f32
r1 = add r2, r3 : bool # expected-error {{the type "bool" is not supported here}}

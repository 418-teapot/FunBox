# RUN: rm -f %t.out.jsonl
# RUN: printf 'r1 = add r0, 0x1 : u64\n' > %t.noexit.asm
# RUN: %fun-as %t.noexit.asm -o %t.noexit.bin
# RUN: %not %fun-iss %t.noexit.bin -o %t.out.jsonl 2>&1 | %FileCheck %s --check-prefix=NOEXIT
# NOEXIT: noexit.bin: step 1: program counter 0x0000000000000008 out of bounds (program size 8 bytes, missing `exit`?)
#
# RUN: printf '\377\377\377\000\000\160\200\003' > %t.underflow.bin
# RUN: %not %fun-iss %t.underflow.bin -o %t.out.jsonl 2>&1 | %FileCheck %s --check-prefix=UNDERFLOW
# UNDERFLOW: underflow.bin: step 0 at byte offset 0: program counter overflow computing 0x0000000000000000 + (-8)
# RUN: test ! -e %t.out.jsonl

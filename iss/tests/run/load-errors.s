# RUN: printf '\001\002\003\004' > %t.data.bin
# RUN: printf 'sentinel\n' > %t.sentinel.exp
# RUN: cp %t.sentinel.exp %t.sentinel.jsonl
# RUN: printf 'load.gpr.global.u32 r1, [r0+4097]\n' > %t.unaligned.asm
# RUN: printf 'load.gpr.global.u32 r1, [r0+8192]\n' > %t.unmapped.asm
# RUN: printf 'load.gpr.global.u8 r1, [r0-1]\n' > %t.overflow.asm
# RUN: %fun-as %S/program.asm -o %t.program.bin
# RUN: %fun-as %t.unaligned.asm -o %t.unaligned.bin
# RUN: %fun-as %t.unmapped.asm -o %t.unmapped.bin
# RUN: %fun-as %t.overflow.asm -o %t.overflow.bin
# RUN: %not %fun-iss %t.program.bin --mem global:0x1000=%t.missing.bin -o %t.sentinel.jsonl 2>&1 | %FileCheck %s --check-prefix=MISSING
# MISSING: missing.bin:
# RUN: %not %fun-iss %t.program.bin --mem global:0x1000=%t.data.bin --mem global:0x1002=%t.data.bin -o %t.sentinel.jsonl 2>&1 | %FileCheck %s --check-prefix=OVERLAP
# OVERLAP: data.bin: global segment 0x0000000000001002..=0x0000000000001005 overlaps an existing segment
# RUN: %not %fun-iss %t.program.bin --mem global:0xfffffffffffffffe=%t.data.bin -o %t.sentinel.jsonl 2>&1 | %FileCheck %s --check-prefix=MEM-OVERFLOW
# MEM-OVERFLOW: data.bin: global segment at 0xfffffffffffffffe of 4 bytes overflows 64-bit address space
# RUN: %not %fun-iss %t.unaligned.bin --mem global:0x1000=%t.data.bin -o %t.sentinel.jsonl 2>&1 | %FileCheck %s --check-prefix=UNALIGNED
# UNALIGNED: unaligned.bin: step 0 at byte offset 0: unaligned 4-byte access in global at 0x0000000000001001
# RUN: %not %fun-iss %t.unmapped.bin --mem global:0x1000=%t.data.bin -o %t.sentinel.jsonl 2>&1 | %FileCheck %s --check-prefix=UNMAPPED
# UNMAPPED: unmapped.bin: step 0 at byte offset 0: unmapped 4-byte access in global at 0x0000000000002000
# RUN: %not %fun-iss %t.overflow.bin -o %t.sentinel.jsonl 2>&1 | %FileCheck %s --check-prefix=OVERFLOW
# OVERFLOW: overflow.bin: step 0 at byte offset 0: address overflow computing 0x0000000000000000 + (-1)
# RUN: cmp %t.sentinel.exp %t.sentinel.jsonl

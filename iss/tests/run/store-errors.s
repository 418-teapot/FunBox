# RUN: printf '\001\002\003\004' > %t.data.bin
# RUN: printf 'sentinel\n' > %t.sentinel.exp
# RUN: cp %t.sentinel.exp %t.sentinel.jsonl
# RUN: printf 'dump-sentinel\n' > %t.dump_sentinel.exp
# RUN: cp %t.dump_sentinel.exp %t.dump_sentinel.bin
# RUN: printf 'global[r0+8192] = store r0 : u32\n' > %t.unmapped.asm
# RUN: printf 'global[r0+4096] = store r0 : u32\nexit\n' > %t.valid.asm
# RUN: %fun-as %t.unmapped.asm -o %t.unmapped.bin
# RUN: %fun-as %t.valid.asm -o %t.valid.bin
# RUN: %not %fun-iss %t.unmapped.bin --mem global:0x1000=%t.data.bin --dump-mem global:0x1000:4=%t.dump_sentinel.bin -o %t.sentinel.jsonl 2>&1 | %FileCheck %s --check-prefix=UNMAPPED
# UNMAPPED: unmapped.bin: step 0 at byte offset 0: unmapped 4-byte access in global at 0x0000000000002000
# RUN: %not %fun-iss %t.valid.bin --mem global:0x1000=%t.data.bin --dump-mem global:0x1000:4=%t.dump_sentinel.bin --dump-mem global:0x2000:4=%t.missing_dump.bin -o %t.sentinel.jsonl 2>&1 | %FileCheck %s --check-prefix=MISSING-DUMP
# MISSING-DUMP: missing_dump.bin: unmapped 4-byte range in global at 0x0000000000002000
# RUN: %not %fun-iss %t.valid.bin --mem global:0x1000=%t.data.bin --dump-mem global:0xfffffffffffffffe:4=%t.overflow_dump.bin -o %t.sentinel.jsonl 2>&1 | %FileCheck %s --check-prefix=OVERFLOW-DUMP
# OVERFLOW-DUMP: overflow_dump.bin: global segment at 0xfffffffffffffffe of 4 bytes overflows 64-bit address space
# RUN: cmp %t.sentinel.exp %t.sentinel.jsonl
# RUN: cmp %t.dump_sentinel.exp %t.dump_sentinel.bin
# RUN: test ! -e %t.missing_dump.bin
# RUN: test ! -e %t.overflow_dump.bin

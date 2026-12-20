# RUN: printf 'r1 = add r0, 0x00000005 : u64\n' > %t.step0.asm
# RUN: %fun-as %t.step0.asm -o %t.failing.bin
# RUN: printf '\000\000\000\004\201\000\374\000' >> %t.failing.bin
# RUN: printf 'sentinel\n' > %t.sentinel.exp
# RUN: cp %t.sentinel.exp %t.sentinel.jsonl
# RUN: %not %fun-iss %t.failing.bin -o %t.sentinel.jsonl 2>&1 | %FileCheck %s
# CHECK: failing.bin: step 1 at byte offset 8: unsupported type Bool
# RUN: cmp %t.sentinel.exp %t.sentinel.jsonl

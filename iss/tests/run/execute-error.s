# RUN: %fun-as %S/failing.asm -o %t.failing.bin
# RUN: printf 'sentinel\n' > %t.sentinel.exp
# RUN: cp %t.sentinel.exp %t.sentinel.jsonl
# RUN: %not %fun-iss %t.failing.bin -o %t.sentinel.jsonl 2>&1 | %FileCheck %s
# CHECK: failing.bin: step 1 at byte offset 8: unsupported type Bool
# RUN: cmp %t.sentinel.exp %t.sentinel.jsonl

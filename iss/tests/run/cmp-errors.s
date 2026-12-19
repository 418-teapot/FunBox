# RUN: printf 'sentinel\n' > %t.sentinel.exp
# RUN: cp %t.sentinel.exp %t.sentinel.jsonl
# RUN: printf '\000\000\000\010\001\000\202\002' > %t.bad_cond.bin
# RUN: printf '\000\000\000\010\001\100\374\002' > %t.bad_bool.bin
# RUN: %not %fun-iss %t.bad_cond.bin -o %t.sentinel.jsonl 2>&1 | %FileCheck %s --check-prefix=BAD-COND
# BAD-COND: bad_cond.bin: step 0 at byte offset 0: unsupported condition Uno
# RUN: %not %fun-iss %t.bad_bool.bin -o %t.sentinel.jsonl 2>&1 | %FileCheck %s --check-prefix=BAD-BOOL
# BAD-BOOL: bad_bool.bin: step 0 at byte offset 0: unsupported type Bool
# RUN: cmp %t.sentinel.exp %t.sentinel.jsonl

# RUN: %fun-as %S/failing.asm -o %t.failing.bin
# RUN: printf 'sentinel\n' > %t.sentinel.jsonl
# RUN: %not %fun-iss %t.failing.bin -o %t.sentinel.jsonl 2> %t.log
# RUN: %FileCheck --match-full-lines %s < %t.log
# RUN: %FileCheck --match-full-lines %s --check-prefix=SENTINEL < %t.sentinel.jsonl

# CHECK-NOT: {{.}}
# CHECK: fun-iss: {{.*}}failing.bin: step 1 at byte offset 8: unsupported type Bool
# CHECK-NOT: {{.}}
# SENTINEL-NOT: {{.}}
# SENTINEL: sentinel
# SENTINEL-NOT: {{.}}

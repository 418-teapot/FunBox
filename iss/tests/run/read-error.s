# RUN: %not %fun-iss %t.missing.bin -o %t.missing.jsonl 2> %t.log
# RUN: %FileCheck --match-full-lines %s < %t.log
# RUN: test ! -e %t.missing.jsonl

# CHECK-NOT: {{.}}
# CHECK: fun-iss: cannot read {{.*}}missing.bin: {{.*}}
# CHECK-NOT: {{.}}

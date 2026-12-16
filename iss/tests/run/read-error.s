# RUN: %not %fun-iss %t.missing.bin -o %t.missing.jsonl 2>&1 | %FileCheck %s
# CHECK: fun-iss: cannot read {{.*}}missing.bin:
# RUN: test ! -e %t.missing.jsonl

# RUN: printf '' > %t.empty.bin
# RUN: %fun-iss %t.empty.bin -o %t.empty.jsonl > %t.stdout
# RUN: %FileCheck %s < %t.empty.jsonl
# RUN: %not test -s %t.stdout

# CHECK-NOT: {{.}}
# CHECK: {{^}}{"kind":"final",
# CHECK-SAME: "pc":"0000000000000000",
# CHECK-SAME: "preds":[false,false,false,false,false,false,false,true],
# CHECK-SAME: "regs":["0000000000000000"
# The remaining 63 registers are zero.
# CHECK-SAME: {{(,"0000000000000000"){63}\][}]$}}
# CHECK-NOT: {{.}}

# RUN: %fun-as %S/program.asm -o %t.program.bin
# RUN: %fun-iss %t.program.bin -o %t.trace.jsonl > %t.stdout
# RUN: %FileCheck %s < %t.trace.jsonl
# RUN: %not test -s %t.stdout

# CHECK-NOT: {{.}}
# CHECK: {{^}}{"kind":"step",
# CHECK-SAME: "step":0,
# CHECK-SAME: "offset":0,
# CHECK-SAME: "pc":"0000000000000000",
# CHECK-SAME: "word":"0100004000000005",
# CHECK-SAME: "asm":"addi.gpr.u64 r1, r0, 0x00000005",
# CHECK-SAME: "writes":{"r1":"0000000000000005"},
# CHECK-SAME: "memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step",
# CHECK-SAME: "step":1,
# CHECK-SAME: "offset":8,
# CHECK-SAME: "pc":"0000000000000008",
# CHECK-SAME: "word":"0080008104000000",
# CHECK-SAME: "asm":"add.gpr.u64 r2, r1, r1",
# CHECK-SAME: "writes":{"r2":"000000000000000a"},
# CHECK-SAME: "memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step",
# CHECK-SAME: "step":2,
# CHECK-SAME: "offset":16,
# CHECK-SAME: "pc":"0000000000000010",
# CHECK-SAME: "word":"0100000200000000",
# CHECK-SAME: "asm":"addi.gpr.u64 r0, r2, 0x00000000",
# CHECK-SAME: "writes":{},
# CHECK-SAME: "memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"final",
# CHECK-SAME: "pc":"0000000000000018",
# CHECK-SAME: "preds":[false,false,false,false,false,false,false,true],
# CHECK-SAME: "regs":["0000000000000000",
# CHECK-SAME: "0000000000000005",
# CHECK-SAME: "000000000000000a"
# The remaining 61 registers are zero.
# CHECK-SAME: {{(,"0000000000000000"){61}\][}]$}}
# CHECK-NOT: {{.}}

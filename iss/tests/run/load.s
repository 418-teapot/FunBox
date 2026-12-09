# RUN: printf '\200\177\000\200' > %t.global_a.bin
# RUN: printf '\377\377\377\200' > %t.global_b.bin
# RUN: printf '\021\042\063\104\125\146\167\210' > %t.shared=file:1.bin
# RUN: printf 'addi.gpr.u64 r1, r0, 0x00001000\n' > %t.load.asm
# RUN: printf '@p0 load.gpr.global.u32 r2, [r1+1]\n' >> %t.load.asm
# RUN: printf 'load.gpr.global.s8.cg r2, [r1]\n' >> %t.load.asm
# RUN: printf 'load.gpr.global.u16.cs r3, [r1+2]\n' >> %t.load.asm
# RUN: printf 'load.gpr.global.s32.lu r4, [r1+4]\n' >> %t.load.asm
# RUN: printf 'load.gpr.global.u64.cv r5, [r1]\n' >> %t.load.asm
# RUN: printf 'load.gpr.shared.u64 r0, [r1+4096]\n' >> %t.load.asm
# RUN: %fun-as %t.load.asm -o %t.load.bin
# RUN: %fun-iss %t.load.bin --mem global:0x1000=%t.global_a.bin --mem global:4100=%t.global_b.bin --mem shared:0X2000=%t.shared=file:1.bin -o %t.trace.jsonl > %t.stdout
# RUN: %FileCheck %s < %t.trace.jsonl
# RUN: %not test -s %t.stdout

# CHECK-NOT: {{.}}
# CHECK: {{^}}{"kind":"step","step":0,"offset":0,"pc":"0000000000000000",{{.*}}"asm":"addi.gpr.u64 r1, r0, 0x00001000","writes":{"r1":"0000000000001000"},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":1,"offset":8,"pc":"0000000000000008",{{.*}}"asm":"@p0 load.gpr.global.u32 r2, [r1+1]","writes":{},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":2,"offset":16,"pc":"0000000000000010",{{.*}}"asm":"load.gpr.global.s8.cg r2, [r1]","writes":{"r2":"ffffffffffffff80"},"memory":[{"op":"read","space":"global","address":"0000000000001000","width":1,"value":"80","cache":"cg"}]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":3,"offset":24,"pc":"0000000000000018",{{.*}}"asm":"load.gpr.global.u16.cs r3, [r1+2]","writes":{"r3":"0000000000008000"},"memory":[{"op":"read","space":"global","address":"0000000000001002","width":2,"value":"8000","cache":"cs"}]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":4,"offset":32,"pc":"0000000000000020",{{.*}}"asm":"load.gpr.global.s32.lu r4, [r1+4]","writes":{"r4":"ffffffff80ffffff"},"memory":[{"op":"read","space":"global","address":"0000000000001004","width":4,"value":"80ffffff","cache":"lu"}]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":5,"offset":40,"pc":"0000000000000028",{{.*}}"asm":"load.gpr.global.u64.cv r5, [r1]","writes":{"r5":"80ffffff80007f80"},"memory":[{"op":"read","space":"global","address":"0000000000001000","width":8,"value":"80ffffff80007f80","cache":"cv"}]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":6,"offset":48,"pc":"0000000000000030",{{.*}}"asm":"load.gpr.shared.u64 r0, [r1+4096]","writes":{},"memory":[{"op":"read","space":"shared","address":"0000000000002000","width":8,"value":"8877665544332211","cache":"ca"}]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"final","pc":"0000000000000038","preds":[false,false,false,false,false,false,false,true],"regs":["0000000000000000","0000000000001000","ffffffffffffff80","0000000000008000","ffffffff80ffffff","80ffffff80007f80"{{(,"0000000000000000"){58}\][}]$}}
# CHECK-NOT: {{.}}

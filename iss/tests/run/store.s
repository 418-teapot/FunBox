# RUN: printf '\377\377\377\377' > %t.global_a.bin
# RUN: printf '\356\356\356\356' > %t.global_b.bin
# RUN: printf '\252\252\252\252\252\252\252\252\252' > %t.shared_init.bin
# RUN: printf '\170\377\170\126\170\126\064\022' > %t.expected_global.bin
# RUN: printf '\170\126\064\022\000\000\000\000\000' > %t.expected_shared.bin
# RUN: printf 'addi.gpr.u64 r1, r0, 0x00001000\n' > %t.store.asm
# RUN: printf 'addi.gpr.u64 r2, r0, 0x12345678\n' >> %t.store.asm
# RUN: printf '@p0 store.gpr.global.u32 [r1+1], r2\n' >> %t.store.asm
# RUN: printf 'store.gpr.global.u8.cg [r1], r2\n' >> %t.store.asm
# RUN: printf 'store.gpr.global.u16.cs [r1+2], r2\n' >> %t.store.asm
# RUN: printf 'store.gpr.global.u32.wt [r1+4], r2\n' >> %t.store.asm
# RUN: printf 'load.gpr.global.u64 r3, [r1]\n' >> %t.store.asm
# RUN: printf 'store.gpr.shared.u64 [r1+4096], r2\n' >> %t.store.asm
# RUN: printf 'store.gpr.shared.u8 [r1+4104], r0\n' >> %t.store.asm
# RUN: %fun-as %t.store.asm -o %t.store.bin
# RUN: %fun-iss %t.store.bin --mem global:0x1000=%t.global_a.bin --mem global:4100=%t.global_b.bin --mem shared:0X2000=%t.shared_init.bin --dump-mem global:0x1000:8=%t.dump_global.bin --dump-mem shared:8192:0X9=%t.dump_shared=1.bin --dump-mem global:0x9999:0=%t.dump_empty.bin -o %t.trace.jsonl > %t.stdout
# RUN: %FileCheck %s < %t.trace.jsonl
# RUN: cmp %t.dump_global.bin %t.expected_global.bin
# RUN: cmp %t.dump_shared=1.bin %t.expected_shared.bin
# RUN: test -e %t.dump_empty.bin
# RUN: %not test -s %t.dump_empty.bin
# RUN: %not test -s %t.stdout

# CHECK-NOT: {{.}}
# CHECK: {{^}}{"kind":"step","step":0,"offset":0,"pc":"0000000000000000",{{.*}}"asm":"addi.gpr.u64 r1, r0, 0x00001000","writes":{"r1":"0000000000001000"},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":1,"offset":8,"pc":"0000000000000008",{{.*}}"asm":"addi.gpr.u64 r2, r0, 0x12345678","writes":{"r2":"0000000012345678"},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":2,"offset":16,"pc":"0000000000000010",{{.*}}"asm":"@p0 store.gpr.global.u32 [r1+1], r2","writes":{},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":3,"offset":24,"pc":"0000000000000018",{{.*}}"asm":"store.gpr.global.u8.cg [r1], r2","writes":{},"memory":[{"op":"write","space":"global","address":"0000000000001000","width":1,"value":"78","cache":"cg"}]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":4,"offset":32,"pc":"0000000000000020",{{.*}}"asm":"store.gpr.global.u16.cs [r1+2], r2","writes":{},"memory":[{"op":"write","space":"global","address":"0000000000001002","width":2,"value":"5678","cache":"cs"}]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":5,"offset":40,"pc":"0000000000000028",{{.*}}"asm":"store.gpr.global.u32.wt [r1+4], r2","writes":{},"memory":[{"op":"write","space":"global","address":"0000000000001004","width":4,"value":"12345678","cache":"wt"}]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":6,"offset":48,"pc":"0000000000000030",{{.*}}"asm":"load.gpr.global.u64 r3, [r1]","writes":{"r3":"123456785678ff78"},"memory":[{"op":"read","space":"global","address":"0000000000001000","width":8,"value":"123456785678ff78","cache":"ca"}]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":7,"offset":56,"pc":"0000000000000038",{{.*}}"asm":"store.gpr.shared.u64 [r1+4096], r2","writes":{},"memory":[{"op":"write","space":"shared","address":"0000000000002000","width":8,"value":"0000000012345678","cache":"wb"}]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":8,"offset":64,"pc":"0000000000000040",{{.*}}"asm":"store.gpr.shared.u8 [r1+4104], r0","writes":{},"memory":[{"op":"write","space":"shared","address":"0000000000002008","width":1,"value":"00","cache":"wb"}]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"final","pc":"0000000000000048","preds":[false,false,false,false,false,false,false,true],"regs":["0000000000000000","0000000000001000","0000000012345678","123456785678ff78"{{(,"0000000000000000"){60}\][}]$}}
# CHECK-NOT: {{.}}

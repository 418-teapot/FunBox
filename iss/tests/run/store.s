# RUN: printf '\377\377\377\377' > %t.global_a.bin
# RUN: printf '\356\356\356\356' > %t.global_b.bin
# RUN: printf '\252\252\252\252\252\252\252\252\252' > %t.shared_init.bin
# RUN: printf '\170\377\170\126\170\126\064\022' > %t.expected_global.bin
# RUN: printf '\170\126\064\022\000\000\000\000\000' > %t.expected_shared.bin
# RUN: printf 'r1 = add r0, 0x00001000 : u64\n' > %t.store.asm
# RUN: printf 'r2 = add r0, 0x12345678 : u64\n' >> %t.store.asm
# RUN: printf '@p0 global[r1+1] = store r2 : u32\n' >> %t.store.asm
# RUN: printf 'global[r1] = store.cg r2 : u8\n' >> %t.store.asm
# RUN: printf 'global[r1+2] = store.cs r2 : u16\n' >> %t.store.asm
# RUN: printf 'global[r1+4] = store.wt r2 : u32\n' >> %t.store.asm
# RUN: printf 'r3 = load global[r1] : u64\n' >> %t.store.asm
# RUN: printf 'shared[r1+4096] = store r2 : u64\n' >> %t.store.asm
# RUN: printf 'shared[r1+4104] = store r0 : u8\n' >> %t.store.asm
# RUN: printf 'exit\n' >> %t.store.asm
# RUN: %fun-as %t.store.asm -o %t.store.bin
# RUN: %fun-iss %t.store.bin --mem global:0x1000=%t.global_a.bin --mem global:4100=%t.global_b.bin --mem shared:0X2000=%t.shared_init.bin --dump-mem global:0x1000:8=%t.dump_global.bin --dump-mem shared:8192:0X9=%t.dump_shared=1.bin --dump-mem global:0x9999:0=%t.dump_empty.bin -o %t.trace.jsonl > %t.stdout
# RUN: %FileCheck %s < %t.trace.jsonl
# RUN: cmp %t.dump_global.bin %t.expected_global.bin
# RUN: cmp %t.dump_shared=1.bin %t.expected_shared.bin
# RUN: test -e %t.dump_empty.bin
# RUN: %not test -s %t.dump_empty.bin
# RUN: %not test -s %t.stdout

# CHECK-NOT: {{.}}
# CHECK: {{^}}{"kind":"step","step":0,"offset":0,"pc":"0000000000000000",{{.*}}"asm":"r1 = add r0, 0x00001000 : u64","writes":{"r1":"0000000000001000"},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":1,"offset":8,"pc":"0000000000000008",{{.*}}"asm":"r2 = add r0, 0x12345678 : u64","writes":{"r2":"0000000012345678"},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":2,"offset":16,"pc":"0000000000000010",{{.*}}"asm":"@p0 global[r1+1] = store r2 : u32","writes":{},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":3,"offset":24,"pc":"0000000000000018",{{.*}}"asm":"global[r1] = store.cg r2 : u8","writes":{},"memory":[{"op":"write","space":"global","address":"0000000000001000","width":1,"value":"78","cache":"cg"}]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":4,"offset":32,"pc":"0000000000000020",{{.*}}"asm":"global[r1+2] = store.cs r2 : u16","writes":{},"memory":[{"op":"write","space":"global","address":"0000000000001002","width":2,"value":"5678","cache":"cs"}]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":5,"offset":40,"pc":"0000000000000028",{{.*}}"asm":"global[r1+4] = store.wt r2 : u32","writes":{},"memory":[{"op":"write","space":"global","address":"0000000000001004","width":4,"value":"12345678","cache":"wt"}]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":6,"offset":48,"pc":"0000000000000030",{{.*}}"asm":"r3 = load global[r1] : u64","writes":{"r3":"123456785678ff78"},"memory":[{"op":"read","space":"global","address":"0000000000001000","width":8,"value":"123456785678ff78","cache":"ca"}]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":7,"offset":56,"pc":"0000000000000038",{{.*}}"asm":"shared[r1+4096] = store r2 : u64","writes":{},"memory":[{"op":"write","space":"shared","address":"0000000000002000","width":8,"value":"0000000012345678","cache":"wb"}]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":8,"offset":64,"pc":"0000000000000040",{{.*}}"asm":"shared[r1+4104] = store r0 : u8","writes":{},"memory":[{"op":"write","space":"shared","address":"0000000000002008","width":1,"value":"00","cache":"wb"}]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":9,"offset":72,"pc":"0000000000000048",{{.*}}"asm":"exit","writes":{},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"final","pc":"0000000000000048","preds":[false,false,false,false,false,false,false,true],"regs":["0000000000000000","0000000000001000","0000000012345678","123456785678ff78"{{(,"0000000000000000"){60}\][}]$}}
# CHECK-NOT: {{.}}

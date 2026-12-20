# RUN: printf '\000\000\000\000\052\000\000\000' > %t.global.bin
# RUN: printf 'r1 = add r0, 0x00001000 : u64\n' > %t.cmp.asm
# RUN: printf 'r2 = add r0, 0x00000005 : u64\n' >> %t.cmp.asm
# RUN: printf 'p0 = cmp.lt r2, 0x0000000a : u64\n' >> %t.cmp.asm
# RUN: printf 'p1 = cmp.eq r2, 0x0000000a : u64\n' >> %t.cmp.asm
# RUN: printf 'pt = cmp.eq r2, 0x0000000a : u64\n' >> %t.cmp.asm
# RUN: printf 'r3 = add r0, 0x7fc00000 : u32\n' >> %t.cmp.asm
# RUN: printf 'p2 = cmp.uno r3, 0x3f800000 : f32\n' >> %t.cmp.asm
# RUN: printf '@p0 global[r1] = store r2 : u32\n' >> %t.cmp.asm
# RUN: printf '@p1 global[r1+4] = store r0 : u32\n' >> %t.cmp.asm
# RUN: printf '@p0 r4 = load global[r1] : u32\n' >> %t.cmp.asm
# RUN: printf '@p1 r5 = load global[r1+4] : u32\n' >> %t.cmp.asm
# RUN: printf 'exit\n' >> %t.cmp.asm
# RUN: %fun-as %t.cmp.asm -o %t.cmp.bin
# RUN: %fun-iss %t.cmp.bin --mem global:0x1000=%t.global.bin -o %t.trace.jsonl > %t.stdout
# RUN: %FileCheck %s < %t.trace.jsonl
# RUN: %not test -s %t.stdout

# CHECK-NOT: {{.}}
# CHECK: {{^}}{"kind":"step","step":0,"offset":0,"pc":"0000000000000000",{{.*}}"asm":"r1 = add r0, 0x00001000 : u64","writes":{"r1":"0000000000001000"},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":1,"offset":8,"pc":"0000000000000008",{{.*}}"asm":"r2 = add r0, 0x00000005 : u64","writes":{"r2":"0000000000000005"},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":2,"offset":16,"pc":"0000000000000010",{{.*}}"asm":"p0 = cmp.lt r2, 0x0000000a : u64","writes":{"p0":"true"},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":3,"offset":24,"pc":"0000000000000018",{{.*}}"asm":"p1 = cmp.eq r2, 0x0000000a : u64","writes":{"p1":"false"},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":4,"offset":32,"pc":"0000000000000020",{{.*}}"asm":"pt = cmp.eq r2, 0x0000000a : u64","writes":{},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":5,"offset":40,"pc":"0000000000000028",{{.*}}"asm":"r3 = add r0, 0x7fc00000 : u32","writes":{"r3":"000000007fc00000"},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":6,"offset":48,"pc":"0000000000000030",{{.*}}"asm":"p2 = cmp.uno r3, 0x3f800000 : f32","writes":{"p2":"true"},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":7,"offset":56,"pc":"0000000000000038",{{.*}}"asm":"@p0 global[r1] = store r2 : u32","writes":{},"memory":[{"op":"write","space":"global","address":"0000000000001000","width":4,"value":"00000005","cache":"wb"}]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":8,"offset":64,"pc":"0000000000000040",{{.*}}"asm":"@p1 global[r1+4] = store r0 : u32","writes":{},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":9,"offset":72,"pc":"0000000000000048",{{.*}}"asm":"@p0 r4 = load global[r1] : u32","writes":{"r4":"0000000000000005"},"memory":[{"op":"read","space":"global","address":"0000000000001000","width":4,"value":"00000005","cache":"ca"}]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":10,"offset":80,"pc":"0000000000000050",{{.*}}"asm":"@p1 r5 = load global[r1+4] : u32","writes":{},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":11,"offset":88,"pc":"0000000000000058",{{.*}}"asm":"exit","writes":{},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"final","pc":"0000000000000058","preds":[true,false,true,false,false,false,false,true],"regs":["0000000000000000","0000000000001000","0000000000000005","000000007fc00000","0000000000000005","0000000000000000"{{(,"0000000000000000"){58}\][}]$}}
# CHECK-NOT: {{.}}

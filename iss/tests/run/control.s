# RUN: printf '\000\000\000\000\000\000\000\000' > %t.global.bin
# RUN: %fun-as %s -o %t.bin
# RUN: %fun-iss %t.bin --mem global:0x1000=%t.global.bin -o %t.trace.jsonl > %t.stdout
# RUN: %FileCheck %s < %t.trace.jsonl
# RUN: %not test -s %t.stdout

    r1 = add r0, 0x00001000 : u64
    r2 = add r0, 0x00000001 : u64
    r3 = add r0, 0x00000000 : u64
^loop:
    r3 = add r3, r2 : u64
    r2 = add r2, 0x00000001 : u64
    p0 = cmp.le r2, 0x00000002 : u64
    @p0 br ^loop
    @!pt br ^loop
    @!p0 global[r1] = store r3 : u32
    @!pt global[r1+4] = store r3 : u32
    @!p0 r4 = load global[r1] : u32
    @!pt r4 = load global[r1+4] : u32
    @!p0 br ^done
    r4 = add r0, 0xdeadbeef : u64
^done:
    exit

# CHECK-NOT: {{.}}
# CHECK: {{^}}{"kind":"step","step":0,"offset":0,"pc":"0000000000000000",{{.*}}"asm":"r1 = add r0, 0x00001000 : u64","writes":{"r1":"0000000000001000"},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":1,"offset":8,"pc":"0000000000000008",{{.*}}"asm":"r2 = add r0, 0x00000001 : u64","writes":{"r2":"0000000000000001"},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":2,"offset":16,"pc":"0000000000000010",{{.*}}"asm":"r3 = add r0, 0x00000000 : u64","writes":{"r3":"0000000000000000"},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":3,"offset":24,"pc":"0000000000000018",{{.*}}"asm":"r3 = add r3, r2 : u64","writes":{"r3":"0000000000000001"},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":4,"offset":32,"pc":"0000000000000020",{{.*}}"asm":"r2 = add r2, 0x00000001 : u64","writes":{"r2":"0000000000000002"},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":5,"offset":40,"pc":"0000000000000028",{{.*}}"asm":"p0 = cmp.le r2, 0x00000002 : u64","writes":{"p0":"true"},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":6,"offset":48,"pc":"0000000000000030",{{.*}}"asm":"@p0 br -3","writes":{},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":7,"offset":24,"pc":"0000000000000018",{{.*}}"asm":"r3 = add r3, r2 : u64","writes":{"r3":"0000000000000003"},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":8,"offset":32,"pc":"0000000000000020",{{.*}}"asm":"r2 = add r2, 0x00000001 : u64","writes":{"r2":"0000000000000003"},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":9,"offset":40,"pc":"0000000000000028",{{.*}}"asm":"p0 = cmp.le r2, 0x00000002 : u64","writes":{"p0":"false"},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":10,"offset":48,"pc":"0000000000000030",{{.*}}"asm":"@p0 br -3","writes":{},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":11,"offset":56,"pc":"0000000000000038",{{.*}}"asm":"@!pt br -4","writes":{},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":12,"offset":64,"pc":"0000000000000040",{{.*}}"asm":"@!p0 global[r1] = store r3 : u32","writes":{},"memory":[{"op":"write","space":"global","address":"0000000000001000","width":4,"value":"00000003","cache":"wb"}]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":13,"offset":72,"pc":"0000000000000048",{{.*}}"asm":"@!pt global[r1+4] = store r3 : u32","writes":{},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":14,"offset":80,"pc":"0000000000000050",{{.*}}"asm":"@!p0 r4 = load global[r1] : u32","writes":{"r4":"0000000000000003"},"memory":[{"op":"read","space":"global","address":"0000000000001000","width":4,"value":"00000003","cache":"ca"}]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":15,"offset":88,"pc":"0000000000000058",{{.*}}"asm":"@!pt r4 = load global[r1+4] : u32","writes":{},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":16,"offset":96,"pc":"0000000000000060",{{.*}}"asm":"@!p0 br +2","writes":{},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"step","step":17,"offset":112,"pc":"0000000000000070",{{.*}}"asm":"exit","writes":{},"memory":[]}{{$}}
# CHECK-NEXT: {{^}}{"kind":"final","pc":"0000000000000070","preds":[false,false,false,false,false,false,false,true],"regs":["0000000000000000","0000000000001000","0000000000000003","0000000000000003","0000000000000003"{{(,"0000000000000000"){59}\][}]$}}
# CHECK-NOT: {{.}}

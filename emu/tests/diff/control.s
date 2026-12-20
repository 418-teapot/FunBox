# RUN: printf '\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000' > %t.zero16.bin
# RUN: %fun-as %s -o %t.bin
# RUN: %fun-iss %t.bin --mem global:0x500=%t.zero16.bin --dump-mem global:0x500:16=%t.iss.mem -o %t.iss.jsonl
# RUN: %fun-emu run %t.bin --mem global:0x500=%t.zero16.bin --dump-mem global:0x500:16=%t.emu.mem -o %t.emu.jsonl
# RUN: diff -u %t.iss.jsonl %t.emu.jsonl
# RUN: cmp %t.iss.mem %t.emu.mem
# RUN: %fun-emu diff %t.bin --mem global:0x500=%t.zero16.bin

    r1 = add r0, 0x500 : u64
    r2 = add r0, 0x1 : u64
    r3 = add r0, 0x0 : u64
^loop:
    r3 = add r3, r2 : u64
    r2 = add r2, 0x1 : u64
    p0 = cmp.le r2, 0x4 : u64
    @p0 br ^loop
    @!pt br ^loop
    @!p0 global[r1] = store.wb r3 : u64
    @!pt global[r1+8] = store.wb r3 : u64
    @!p0 r4 = load.ca global[r1] : u64
    @!pt r4 = load.ca global[r1+8] : u64
    @!p0 br ^done
    r4 = add r0, 0xdead : u64
^done:
    exit

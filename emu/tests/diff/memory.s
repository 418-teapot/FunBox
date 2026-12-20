# RUN: printf '\200\177\000\200\377\377\377\200' > %t.const.bin
# RUN: printf '\021\042\063\104\125\146\167\210' > %t.param.bin
# RUN: printf '\000\000\000\000\000\000\000\000' > %t.zero8.bin
# RUN: printf '\000' > %t.zero1.bin
# RUN: %fun-as %s -o %t.bin
# RUN: %fun-iss %t.bin \
# RUN:   --mem const:0x1000=%t.const.bin \
# RUN:   --mem param:0x1000=%t.param.bin \
# RUN:   --mem generic:0x1000=%t.zero8.bin \
# RUN:   --mem global:0x1000=%t.zero8.bin \
# RUN:   --mem shared:0x1000=%t.zero8.bin \
# RUN:   --mem local:0x1000=%t.zero8.bin \
# RUN:   --mem shared:0xff800000=%t.zero1.bin \
# RUN:   --mem shared:0x1007fffff=%t.zero1.bin \
# RUN:   --dump-mem generic:0x1000:8=%t.iss.generic.bin \
# RUN:   --dump-mem global:0x1000:8=%t.iss.global.bin \
# RUN:   --dump-mem shared:0x1000:8=%t.iss.shared.bin \
# RUN:   --dump-mem local:0x1000:8=%t.iss.local.bin \
# RUN:   --dump-mem shared:0xff800000:1=%t.iss.min_off.bin \
# RUN:   --dump-mem shared:0x1007fffff:1=%t.iss.max_off.bin \
# RUN:   -o %t.iss.jsonl
# RUN: %fun-emu diff %t.bin \
# RUN:   --mem const:0x1000=%t.const.bin \
# RUN:   --mem param:0x1000=%t.param.bin \
# RUN:   --mem generic:0x1000=%t.zero8.bin \
# RUN:   --mem global:0x1000=%t.zero8.bin \
# RUN:   --mem shared:0x1000=%t.zero8.bin \
# RUN:   --mem local:0x1000=%t.zero8.bin \
# RUN:   --mem shared:0xff800000=%t.zero1.bin \
# RUN:   --mem shared:0x1007fffff=%t.zero1.bin \
# RUN:   --dump-mem generic:0x1000:8=%t.emu.generic.bin \
# RUN:   --dump-mem global:0x1000:8=%t.emu.global.bin \
# RUN:   --dump-mem shared:0x1000:8=%t.emu.shared.bin \
# RUN:   --dump-mem local:0x1000:8=%t.emu.local.bin \
# RUN:   --dump-mem shared:0xff800000:1=%t.emu.min_off.bin \
# RUN:   --dump-mem shared:0x1007fffff:1=%t.emu.max_off.bin
# RUN: cmp %t.iss.generic.bin %t.emu.generic.bin
# RUN: cmp %t.iss.global.bin %t.emu.global.bin
# RUN: cmp %t.iss.shared.bin %t.emu.shared.bin
# RUN: cmp %t.iss.local.bin %t.emu.local.bin
# RUN: cmp %t.iss.min_off.bin %t.emu.min_off.bin
# RUN: cmp %t.iss.max_off.bin %t.emu.max_off.bin

r1  = add r0, 0x1000 : u64
r5  = add r0, 0x80000000 : u64
r6  = add r5, r5 : u64
@pt r10 = load.ca const[r1] : u8
@pt r11 = load.cg const[r1] : s8
@pt r12 = load.cs const[r1+2] : u16
@pt r13 = load.lu const[r1+2] : s16
@pt r14 = load.cv const[r1+4] : u32
@pt r15 = load.ca const[r1+4] : s32
@pt r16 = load.ca const[r1] : u64
@pt r17 = load.cg param[r1] : u64
@pt generic[r1] = store.wb r16 : u64
@pt global[r1] = store.cg r17 : u32
@pt shared[r1+2] = store.cs r17 : u16
@pt local[r1+7] = store.wt r17 : u8
@pt r18 = load.ca generic[r1] : u64
@pt r19 = load.ca global[r1] : u32
@pt r20 = load.ca shared[r1+2] : u16
@pt r21 = load.ca local[r1+7] : s8
@p0 generic[r1] = store.wb r0 : u64
@p0 r18 = load.ca generic[r1] : u64
@pt r0 = load.ca generic[r1] : u64
@pt shared[r6-8388608] = store.wb r17 : u8
@pt shared[r6+8388607] = store.wt r16 : u8
@pt r22 = load.ca shared[r6-8388608] : s8
@pt r23 = load.cg shared[r6+8388607] : s8
exit

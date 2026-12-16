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

add.gpr.u64      r1, r0, 0x1000
add.gpr.u64      r5, r0, 0x80000000
add.gpr.u64      r6, r5, r5
@pt load.gpr.const.u8.ca     r10, [r1]
@pt load.gpr.const.s8.cg     r11, [r1]
@pt load.gpr.const.u16.cs    r12, [r1+2]
@pt load.gpr.const.s16.lu    r13, [r1+2]
@pt load.gpr.const.u32.cv    r14, [r1+4]
@pt load.gpr.const.s32.ca    r15, [r1+4]
@pt load.gpr.const.u64.ca    r16, [r1]
@pt load.gpr.param.u64.cg    r17, [r1]
@pt store.gpr.generic.u64.wb [r1], r16
@pt store.gpr.global.u32.cg  [r1], r17
@pt store.gpr.shared.u16.cs  [r1+2], r17
@pt store.gpr.local.u8.wt    [r1+7], r17
@pt load.gpr.generic.u64.ca  r18, [r1]
@pt load.gpr.global.u32.ca   r19, [r1]
@pt load.gpr.shared.u16.ca   r20, [r1+2]
@pt load.gpr.local.s8.ca     r21, [r1+7]
@p0 store.gpr.generic.u64.wb [r1], r0
@p0 load.gpr.generic.u64.ca  r18, [r1]
@pt load.gpr.generic.u64.ca  r0, [r1]
@pt store.gpr.shared.u8.wb   [r6-8388608], r17
@pt store.gpr.shared.u8.wt   [r6+8388607], r16
@pt load.gpr.shared.s8.ca    r22, [r6-8388608]
@pt load.gpr.shared.s8.cg    r23, [r6+8388607]

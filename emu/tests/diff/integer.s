# RUN: %fun-as %s -o %t.bin
# RUN: %fun-emu diff %t.bin

r1  = add r0,  0x00000000 : u64
r2  = add r0,  0x7fffffff : u64
r3  = add r0,  0x80000000 : u64
r4  = add r0,  0xffffffff : u64
r5  = add r0,  0x7fffffff : s64
r6  = add r0,  0x80000000 : s64
r7  = add r0,  0xffffffff : s64
r8  = add r4,  r4 : u64
r9  = add.sat r6,  r6 : u64
r10 = add r6,  r7 : s64
r11 = add.sat r6,  r6 : s64
r12 = add r2,  0x1 : u32
r13 = add.sat r4,  0x1 : u32
r14 = add r2,  r3 : u32
r15 = add.sat r2,  r3 : u32
r16 = add r2,  0x1 : s32
r17 = add.sat r2,  0x1 : s32
r18 = add r6,  r6 : s32
r19 = add.sat r6,  r6 : s32
r20 = add r0,  0x0001ffff : u16
r21 = add.sat r20, 0x1 : u16
r22 = add r20, r20 : u16
r23 = add.sat r20, r20 : u16
r24 = add r0,  0x7fff : s16
r25 = add.sat r24, 0x1 : s16
r26 = add r24, r24 : s16
r27 = add.sat r24, r24 : s16
r28 = add r0,  0xff : u8
r29 = add.sat r28, 0x1 : u8
r30 = add r28, r28 : u8
r31 = add.sat r28, r28 : u8
r32 = add r0,  0x7f : s8
r33 = add.sat r32, 0x1 : s8
r34 = add r32, r32 : s8
r35 = add.sat r32, r32 : s8
r0  = add r32, 0x1 : s8
r36 = add r0,  r7 : u64
exit

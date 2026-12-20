# RUN: %fun-as %s -o %t.bin
# RUN: %fun-emu diff %t.bin

r59 = add r0,  0x80000000 : s64
r60 = add r59, r59 : u64
r61 = add r60, 0xdead0000 : u64
r62 = add r60, 0xdeadbe00 : u64

r1  = add r60, 0x3f800000 : u64
r2  = add r60, 0x33800000 : u64
r3  = add r0,  0xbf800000 : u64
r4  = add r0,  0x7f7fffff : u64
r5  = add r0,  0x7f800000 : u64
r6  = add r0,  0xff800000 : u64
r10 = add.rne r1,  r2 : f32
r11 = add.rtz r1,  r2 : f32
r12 = add.rdn r1,  r2 : f32
r13 = add.rup r1,  r2 : f32
r14 = add.rmm r1,  r2 : f32
r15 = add.rup r1,  0x33800000 : f32
r16 = add.rdn r1,  r3 : f32
r17 = add.rne.sat r4,  r4 : f32
r18 = add.rtz r4,  r4 : f32
r19 = add.rne.sat r5,  0x3f800000 : f32
r20 = add.rne r5,  r6 : f32
r21 = add.rne r1,  0xffc12345 : f32
r0  = add.rne r1,  r1 : f32

r1  = add r60, 0x3f801fff : u64
r2  = add r60, 0x3a001abc : u64
r3  = add r0,  0x7f7fffff : u64
r4  = add r0,  0x7f801fff : u64
r22 = add.rne r1,  r2 : tf32
r23 = add.rup r1,  0x3a001fff : tf32
r24 = add.rne.sat r3,  r3 : tf32
r25 = add.rne.sat r4,  0x3f801fff : tf32

r1  = add r61, 0x00003c00 : u64
r2  = add r61, 0x00001000 : u64
r3  = add r0,  0x03ff : u64
r4  = add r0,  0x7bff : u64
r26 = add.rne r1,  r2 : f16
r27 = add.rmm r1,  0xbeef1000 : f16
r28 = add.rne r3,  0x0001 : f16
r29 = add.rne.sat r4,  r4 : f16
r30 = add.rne r4,  r4 : f16

r1  = add r61, 0x00003f80 : u64
r2  = add r61, 0x00003b80 : u64
r3  = add r0,  0x007f : u64
r4  = add r0,  0x7f7f : u64
r31 = add.rne r1,  r2 : bf16
r32 = add.rup r1,  0xcafe3b80 : bf16
r33 = add.rne r3,  0x0001 : bf16
r34 = add.rdn r4,  r4 : bf16

r1  = add r62, 0x0000003c : u64
r2  = add r62, 0x00000030 : u64
r3  = add r0,  0x04 : u64
r4  = add r0,  0x7b : u64
r35 = add.rne r1,  r2 : f8e5m2
r36 = add.rmm r1,  0xdeadbe30 : f8e5m2
r37 = add.rne r3,  0x81 : f8e5m2
r38 = add.rne.sat r4,  r4 : f8e5m2
r39 = add.rdn r1,  0xbc : f8e5m2
r40 = add.rne r0,  0x3c : f8e5m2

r1  = add r62, 0x00000000 : u64
r2  = add r62, 0x00000001 : u64
r3  = add r0,  0xfe : u64
r41 = add.rne r1,  r2 : f8e8m0fnu
r42 = add.rtz r1,  0xdeadbe01 : f8e8m0fnu
r43 = add.rup r1,  0x02 : f8e8m0fnu
r44 = add.rne r3,  r3 : f8e8m0fnu
r45 = add.rne.sat r3, r3 : f8e8m0fnu

r1  = add r62, 0x000000c0 : u64
r2  = add r62, 0x00000040 : u64
r3  = add r0,  0x7f : u64
r46 = add.rdn r1,  r2 : f8e5m2fnuz
r47 = add.rne r3,  r3 : f8e5m2fnuz
r48 = add.rne.sat r3, r3 : f8e5m2fnuz

r1  = add r62, 0x0000007e : u64
r2  = add r62, 0x00000058 : u64
r49 = add.rne r1,  r2 : f8e4m3fn
r50 = add.rmm r1,  0xdeadbe58 : f8e4m3fn
r51 = add.rmm.sat r1, 0x58 : f8e4m3fn
r52 = add.rtz r1,  0x60 : f8e4m3fn

r1  = add r62, 0x000000c0 : u64
r2  = add r62, 0x0000007f : u64
r53 = add.rdn r1,  0x40 : f8e4m3fnuz
r54 = add.rne r2,  r2 : f8e4m3fnuz
r55 = add.rne.sat r2, r2 : f8e4m3fnuz

r1  = add r62, 0x0000001f : u64
r56 = add.rne r1,  r1 : f6e3m2fn
r1  = add r62, 0x00000001 : u64
r57 = add.rne r1,  0x07 : f6e2m3fn
r1  = add r62, 0x00000007 : u64
r58 = add.rne r1,  r1 : f4e2m1fn
exit

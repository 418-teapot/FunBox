# RUN: %fun-as %s -o %t.bin
# RUN: %fun-emu diff %t.bin

add.gpr.s64      r59, r0,  0x80000000
add.gpr.u64      r60, r59, r59
add.gpr.u64      r61, r60, 0xdead0000
add.gpr.u64      r62, r60, 0xdeadbe00

add.gpr.u64      r1,  r60, 0x3f800000
add.gpr.u64      r2,  r60, 0x33800000
add.gpr.u64      r3,  r0,  0xbf800000
add.gpr.u64      r4,  r0,  0x7f7fffff
add.gpr.u64      r5,  r0,  0x7f800000
add.gpr.u64      r6,  r0,  0xff800000
add.gpr.f32.rne      r10, r1,  r2
add.gpr.f32.rtz      r11, r1,  r2
add.gpr.f32.rdn      r12, r1,  r2
add.gpr.f32.rup      r13, r1,  r2
add.gpr.f32.rmm      r14, r1,  r2
add.gpr.f32.rup      r15, r1,  0x33800000
add.gpr.f32.rdn      r16, r1,  r3
add.gpr.f32.rne.sat  r17, r4,  r4
add.gpr.f32.rtz      r18, r4,  r4
add.gpr.f32.rne.sat  r19, r5,  0x3f800000
add.gpr.f32.rne      r20, r5,  r6
add.gpr.f32.rne      r21, r1,  0xffc12345
add.gpr.f32.rne      r0,  r1,  r1

add.gpr.u64      r1,  r60, 0x3f801fff
add.gpr.u64      r2,  r60, 0x3a001abc
add.gpr.u64      r3,  r0,  0x7f7fffff
add.gpr.u64      r4,  r0,  0x7f801fff
add.gpr.tf32.rne     r22, r1,  r2
add.gpr.tf32.rup     r23, r1,  0x3a001fff
add.gpr.tf32.rne.sat r24, r3,  r3
add.gpr.tf32.rne.sat r25, r4,  0x3f801fff

add.gpr.u64      r1,  r61, 0x00003c00
add.gpr.u64      r2,  r61, 0x00001000
add.gpr.u64      r3,  r0,  0x03ff
add.gpr.u64      r4,  r0,  0x7bff
add.gpr.f16.rne      r26, r1,  r2
add.gpr.f16.rmm      r27, r1,  0xbeef1000
add.gpr.f16.rne      r28, r3,  0x0001
add.gpr.f16.rne.sat  r29, r4,  r4
add.gpr.f16.rne      r30, r4,  r4

add.gpr.u64      r1,  r61, 0x00003f80
add.gpr.u64      r2,  r61, 0x00003b80
add.gpr.u64      r3,  r0,  0x007f
add.gpr.u64      r4,  r0,  0x7f7f
add.gpr.bf16.rne     r31, r1,  r2
add.gpr.bf16.rup     r32, r1,  0xcafe3b80
add.gpr.bf16.rne     r33, r3,  0x0001
add.gpr.bf16.rdn     r34, r4,  r4

add.gpr.u64          r1,  r62, 0x0000003c
add.gpr.u64          r2,  r62, 0x00000030
add.gpr.u64          r3,  r0,  0x04
add.gpr.u64          r4,  r0,  0x7b
add.gpr.f8e5m2.rne     r35, r1,  r2
add.gpr.f8e5m2.rmm     r36, r1,  0xdeadbe30
add.gpr.f8e5m2.rne     r37, r3,  0x81
add.gpr.f8e5m2.rne.sat r38, r4,  r4
add.gpr.f8e5m2.rdn     r39, r1,  0xbc
add.gpr.f8e5m2.rne     r40, r0,  0x3c

add.gpr.u64            r1,  r62, 0x00000000
add.gpr.u64            r2,  r62, 0x00000001
add.gpr.u64            r3,  r0,  0xfe
add.gpr.f8e8m0fnu.rne  r41, r1,  r2
add.gpr.f8e8m0fnu.rtz  r42, r1,  0xdeadbe01
add.gpr.f8e8m0fnu.rup  r43, r1,  0x02
add.gpr.f8e8m0fnu.rne  r44, r3,  r3
add.gpr.f8e8m0fnu.rne.sat r45, r3, r3

add.gpr.u64            r1,  r62, 0x000000c0
add.gpr.u64            r2,  r62, 0x00000040
add.gpr.u64            r3,  r0,  0x7f
add.gpr.f8e5m2fnuz.rdn r46, r1,  r2
add.gpr.f8e5m2fnuz.rne r47, r3,  r3
add.gpr.f8e5m2fnuz.rne.sat r48, r3, r3

add.gpr.u64            r1,  r62, 0x0000007e
add.gpr.u64            r2,  r62, 0x00000058
add.gpr.f8e4m3fn.rne   r49, r1,  r2
add.gpr.f8e4m3fn.rmm   r50, r1,  0xdeadbe58
add.gpr.f8e4m3fn.rmm.sat r51, r1, 0x58
add.gpr.f8e4m3fn.rtz   r52, r1,  0x60

add.gpr.u64            r1,  r62, 0x000000c0
add.gpr.u64            r2,  r62, 0x0000007f
add.gpr.f8e4m3fnuz.rdn r53, r1,  0x40
add.gpr.f8e4m3fnuz.rne r54, r2,  r2
add.gpr.f8e4m3fnuz.rne.sat r55, r2, r2

add.gpr.u64            r1,  r62, 0x0000001f
add.gpr.f6e3m2fn.rne   r56, r1,  r1
add.gpr.u64            r1,  r62, 0x00000001
add.gpr.f6e2m3fn.rne   r57, r1,  0x07
add.gpr.u64            r1,  r62, 0x00000007
add.gpr.f4e2m1fn.rne   r58, r1,  r1

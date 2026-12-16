# FunBox integer core self-test program (register and immediate add vertical slice).
# Exercises all 8 integer types (u64/s64/u32/s32/u16/s16/u8/s8), wrap vs sat,
# 32-bit immediate sign/zero extension, r0 hardwired-zero, and multi-reg deps.
# All intermediate results are accumulated into r31.

# 1. U64 / S64 immediate extension & arithmetic
add.gpr.u64      r1,  r0,  0x7fffffff    # r1  = 0x0000_0000_7fff_ffff
add.gpr.u64      r2,  r0,  0xffffffff    # r2  = 0x0000_0000_ffff_ffff (zero-ext)
add.gpr.s64      r3,  r0,  0xffffffff    # r3  = 0xffff_ffff_ffff_ffff (sign-ext = -1)
add.gpr.u64      r4,  r2,  r2            # r4  = 0x0000_0001_ffff_fffe
add.gpr.s64      r5,  r1,  r3            # r5  = 0x0000_0000_7fff_fffe

# 2. r0 write discard and read-as-zero
add.gpr.u64      r0,  r1,  0x1           # ignored write to r0
add.gpr.u64      r6,  r0,  r1            # r6  = 0x0000_0000_7fff_ffff

# 3. U32 / S32 wrap, saturation & 64-bit extension
add.gpr.u32.sat  r7,  r2,  0x1           # r7  = 0x0000_0000_ffff_ffff (u32 sat)
add.gpr.u32      r8,  r2,  r5            # r8  = 0x0000_0000_7fff_fffd (u32 wrap)
add.gpr.s32      r9,  r1,  0x1           # r9  = 0xffff_ffff_8000_0000 (s32 wrap + sext)
add.gpr.s32.sat  r10, r1,  0x1           # r10 = 0x0000_0000_7fff_ffff (s32 sat)

# 4. U16 / S16 wrap, saturation & 64-bit extension
add.gpr.u16      r11, r0,  0x0001ffff    # r11 = 0x0000_0000_0000_ffff (mask low 16)
add.gpr.u16.sat  r12, r11, 0x1           # r12 = 0x0000_0000_0000_ffff (u16 sat)
add.gpr.u16      r13, r11, 0x1           # r13 = 0x0000_0000_0000_0000 (u16 wrap)
add.gpr.s16      r14, r0,  0x7fff        # r14 = 0x0000_0000_0000_7fff
add.gpr.s16      r15, r14, 0x1           # r15 = 0xffff_ffff_ffff_8000 (s16 wrap + sext)
add.gpr.s16.sat  r16, r14, 0x1           # r16 = 0x0000_0000_0000_7fff (s16 sat)
add.gpr.u16      r28, r12, r14           # r28 = 0x0000_0000_0000_7ffe (u16 reg add)

# 5. U8 / S8 wrap, saturation & 64-bit extension
add.gpr.u8       r17, r0,  0xff          # r17 = 0x0000_0000_0000_00ff
add.gpr.u8.sat   r18, r17, 0x1           # r18 = 0x0000_0000_0000_00ff (u8 sat)
add.gpr.u8       r19, r17, 0x1           # r19 = 0x0000_0000_0000_0000 (u8 wrap)
add.gpr.s8       r20, r0,  0x7f          # r20 = 0x0000_0000_0000_007f
add.gpr.s8       r21, r20, 0x1           # r21 = 0xffff_ffff_ffff_ff80 (s8 wrap + sext)
add.gpr.s8.sat   r22, r20, 0x1           # r22 = 0x0000_0000_0000_007f (s8 sat)
add.gpr.s8       r27, r21, r22           # r27 = 0xffff_ffff_ffff_ffff (s8 reg add = -1)

# 6. U64 / S64 saturation & wrap
add.gpr.u64.sat  r23, r3,  r3            # r23 = 0xffff_ffff_ffff_ffff (u64 sat)
add.gpr.u64      r24, r3,  r2            # r24 = 0x0000_0000_ffff_fffe (u64 wrap)
add.gpr.s64.sat  r25, r3,  r3            # r25 = 0xffff_ffff_ffff_fffe (-1 + -1 = -2)
add.gpr.s64.sat  r26, r9,  0x80000000    # r26 = 0xffff_ffff_0000_0000 (-2^31 + -2^31)

# 7. Fold all intermediate results into r31
add.gpr.u64      r31, r0,  r1
add.gpr.u64      r31, r31, r4
add.gpr.u64      r31, r31, r5
add.gpr.u64      r31, r31, r6
add.gpr.u64      r31, r31, r7
add.gpr.u64      r31, r31, r8
add.gpr.u64      r31, r31, r9
add.gpr.u64      r31, r31, r10
add.gpr.u64      r31, r31, r12
add.gpr.u64      r31, r31, r13
add.gpr.u64      r31, r31, r15
add.gpr.u64      r31, r31, r16
add.gpr.u64      r31, r31, r18
add.gpr.u64      r31, r31, r19
add.gpr.u64      r31, r31, r21
add.gpr.u64      r31, r31, r22
add.gpr.u64      r31, r31, r23
add.gpr.u64      r31, r31, r24
add.gpr.u64      r31, r31, r25
add.gpr.u64      r31, r31, r26
add.gpr.u64      r31, r31, r27
add.gpr.u64      r31, r31, r28

# 8. Load / Store self-test (u8/s8/u16/s16/u32/s32/u64, +/- offsets, @pt/@p0, load->r0)
add.gpr.u64      r32, r0,  0x200         # base address 0x200
add.gpr.u64      r33, r0,  0x80ff807f    # 32-bit pattern (7f 80 ff 80)
add.gpr.u64      r34, r26, r33           # r34 = 0xffff_ffff_80ff_807f
@pt store.gpr.generic.u64 [r32],      r34 # 0x200..0x207 = 7f 80 ff 80 ff ff ff ff
@pt store.gpr.generic.u64 [r32+8],    r0  # clear 0x208..0x20f before sub-word writes
@pt store.gpr.generic.u64 [r32+16],   r0  # clear 0x210..0x217 before sub-word writes
@pt store.gpr.generic.u32 [r32+8],    r33 # 0x208..0x20b = 7f 80 ff 80
@pt store.gpr.generic.u16 [r32+12],   r33 # 0x20c..0x20d = 7f 80
@pt store.gpr.generic.u8  [r32+15],   r33 # 0x20f = 7f (0x20e remains 00)
@p0 store.gpr.generic.u64 [r32],      r0  # skipped by false predicate
add.gpr.u64      r35, r0,  0x220         # base2 = 0x220
@pt store.gpr.generic.u16 [r35-16],   r14 # negative offset -> 0x210..0x211 = ff 7f

@pt load.gpr.generic.u8   r36, [r32+1]   # 0x0000_0000_0000_0080
@pt load.gpr.generic.s8   r37, [r32+1]   # 0xffff_ffff_ffff_ff80
@pt load.gpr.generic.u16  r38, [r32+2]   # 0x0000_0000_0000_80ff
@pt load.gpr.generic.s16  r39, [r32+2]   # 0xffff_ffff_ffff_80ff
@pt load.gpr.generic.u32  r40, [r32+8]   # 0x0000_0000_80ff_807f
@pt load.gpr.generic.s32  r41, [r32+8]   # 0xffff_ffff_80ff_807f
@pt load.gpr.generic.u64  r42, [r32]     # 0xffff_ffff_80ff_807f
@pt load.gpr.generic.u32  r43, [r32+12]  # 0x0000_0000_7f00_807f (sub-word merge)
@pt load.gpr.generic.s16  r44, [r35-16]  # 0x0000_0000_0000_7fff (neg offset)
@p0 load.gpr.generic.u64  r36, [r32]     # skipped; r36 stays 0x80
@pt load.gpr.generic.u64  r0,  [r32]     # reads memory, keeps r0 = 0

add.gpr.u64      r31, r31, r36
add.gpr.u64      r31, r31, r37
add.gpr.u64      r31, r31, r38
add.gpr.u64      r31, r31, r39
add.gpr.u64      r31, r31, r40
add.gpr.u64      r31, r31, r41
add.gpr.u64      r31, r31, r42
add.gpr.u64      r31, r31, r43
add.gpr.u64      r31, r31, r44
add.gpr.u64      r31, r31, r0

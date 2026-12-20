# FunBox self-test program: Fibonacci sequence F(0)..F(31).
# Stores F(i) as u64 at generic[0x100 + i * 8], then loads and sums them into r31.

r1  = add r0, 0x100 : u64
r2  = add r0, 32    : u64
r3  = add r0, 0     : u64
r4  = add r0, 1     : u64
r5  = add r0, 0     : u64
r6  = add r0, r1    : u64

^fib_loop:
generic[r6] = store r3 : u64
r7  = add r3, r4    : u64
r3  = add r0, r4    : u64
r4  = add r0, r7    : u64
r6  = add r6, 8     : u64
r5  = add r5, 1     : u64
p0  = cmp.lt r5, r2 : u64
@p0 br ^fib_loop

r5  = add r0, 0     : u64
r6  = add r0, r1    : u64
r31 = add r0, 0     : u64

^sum_loop:
r8  = load generic[r6] : u64
r31 = add r31, r8   : u64
r6  = add r6, 8     : u64
r5  = add r5, 1     : u64
p0  = cmp.ge r5, r2 : u64
@!p0 br ^sum_loop

exit

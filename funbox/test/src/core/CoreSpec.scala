package funbox.core

import chisel3._
import chisel3.simulator.EphemeralSimulator._
import funbox.isa._
import org.scalatest.flatspec.AnyFlatSpec

class CoreSpec extends AnyFlatSpec {
  private case class ExpectedRetire(
      pc: Long,
      word: BigInt,
      wbValid: Boolean,
      wbAddr: Int,
      wbData: BigInt,
      memValid: Boolean = false,
      memIsWrite: Boolean = false,
      memSpace: Int = 0,
      memAddr: Long = 0L,
      memWidth: Int = 0,
      memValue: BigInt = BigInt(0),
      memCache: Int = 0
  )

  private def widthBytes(w: Int): Int = 1 << w

  private def runProgram(
      dut: Core,
      program: Seq[BigInt],
      reqReadyDelay: Int = 0,
      respDelay: Int = 0,
      dmemReadyDelay: Int = 0,
      dmemRespDelay: Int = 0,
      initialMem: Map[Long, Byte] = Map.empty
  ): (Seq[ExpectedRetire], scala.collection.mutable.Map[Long, Byte]) = {
    dut.io.imem.req.ready.poke(false.B)
    dut.io.imem.resp.valid.poke(false.B)
    dut.io.imem.resp.bits.poke(0.U)
    dut.io.dmem.req.ready.poke(false.B)
    dut.io.dmem.resp.valid.poke(false.B)
    dut.io.dmem.resp.bits.rdata.poke(0.U)
    dut.reset.poke(true.B)
    dut.clock.step()
    dut.reset.poke(false.B)

    val mem = scala.collection.mutable.Map.empty[Long, Byte] ++= initialMem
    val retired = scala.collection.mutable.ArrayBuffer.empty[ExpectedRetire]
    var cycles = 0
    val maxCycles =
      program.length * (8 + reqReadyDelay + respDelay + dmemReadyDelay + dmemRespDelay) + 90

    while (retired.length < program.length && cycles < maxCycles) {
      val reqValid = dut.io.imem.req.valid.peek().litToBoolean
      val reqAddr = dut.io.imem.req.bits.addr.peek().litValue.toLong
      val wordIdx = (reqAddr / 8).toInt

      if (reqValid && wordIdx < program.length) {
        for (_ <- 0 until reqReadyDelay) {
          dut.io.imem.req.ready.poke(false.B)
          dut.clock.step()
          cycles += 1
        }
        dut.io.imem.req.ready.poke(true.B)
        dut.clock.step()
        cycles += 1
        dut.io.imem.req.ready.poke(false.B)

        for (_ <- 0 until respDelay) {
          dut.io.imem.resp.valid.poke(false.B)
          dut.clock.step()
          cycles += 1
        }
        dut.io.imem.resp.valid.poke(true.B)
        dut.io.imem.resp.bits.poke(program(wordIdx).U(64.W))
        dut.clock.step()
        cycles += 1
        dut.io.imem.resp.valid.poke(false.B)

        // Wait through sRegRead, sExecute, optional sMemReq/sMemWait, and sRetire
        var retiredThisInst = false
        var waitSteps = 0
        val maxWaitSteps = 10 + dmemReadyDelay + dmemRespDelay
        while (!retiredThisInst && waitSteps < maxWaitSteps) {
          if (dut.io.dmem.req.valid.peek().litToBoolean) {
            val isWrite = dut.io.dmem.req.bits.isWrite.peek().litToBoolean
            val addr = dut.io.dmem.req.bits.addr.peek().litValue.toLong
            val w = dut.io.dmem.req.bits.accessWidth.peek().litValue.toInt
            val wdata = dut.io.dmem.req.bits.wdata.peek().litValue
            val nBytes = widthBytes(w)

            for (_ <- 0 until dmemReadyDelay) {
              dut.io.dmem.req.ready.poke(false.B)
              dut.clock.step()
              cycles += 1
              waitSteps += 1
            }
            dut.io.dmem.req.ready.poke(true.B)
            dut.clock.step()
            cycles += 1
            waitSteps += 1
            dut.io.dmem.req.ready.poke(false.B)

            var rdata = BigInt(0)
            if (isWrite) {
              for (i <- 0 until nBytes) {
                mem(addr + i) = ((wdata >> (8 * i)) & 0xff).toByte
              }
            } else {
              for (i <- 0 until nBytes) {
                val b = mem.getOrElse(addr + i, 0.toByte) & 0xff
                rdata |= (BigInt(b) << (8 * i))
              }
            }

            for (_ <- 0 until dmemRespDelay) {
              dut.io.dmem.resp.valid.poke(false.B)
              dut.clock.step()
              cycles += 1
              waitSteps += 1
            }
            dut.io.dmem.resp.valid.poke(true.B)
            dut.io.dmem.resp.bits.rdata.poke(rdata.U(64.W))
            dut.clock.step()
            cycles += 1
            waitSteps += 1
            dut.io.dmem.resp.valid.poke(false.B)
          }

          if (dut.io.retire.valid.peek().litToBoolean) {
            retired += ExpectedRetire(
              pc = dut.io.retire.pc.peek().litValue.toLong,
              word = dut.io.retire.word.peek().litValue,
              wbValid = dut.io.retire.wbValid.peek().litToBoolean,
              wbAddr = dut.io.retire.wbAddr.peek().litValue.toInt,
              wbData = dut.io.retire.wbData.peek().litValue,
              memValid = dut.io.retire.memValid.peek().litToBoolean,
              memIsWrite = dut.io.retire.memIsWrite.peek().litToBoolean,
              memSpace = dut.io.retire.memSpace.peek().litValue.toInt,
              memAddr = dut.io.retire.memAddr.peek().litValue.toLong,
              memWidth = dut.io.retire.memWidth.peek().litValue.toInt,
              memValue = dut.io.retire.memValue.peek().litValue,
              memCache = dut.io.retire.memCache.peek().litValue.toInt
            )
            retiredThisInst = true
          }
          dut.clock.step()
          cycles += 1
          waitSteps += 1
        }
      } else {
        dut.clock.step()
        cycles += 1
      }
    }

    (retired.toSeq, mem)
  }

  "Core" should "execute add and addi instructions in 5 cycles per instruction and retire in order" in {
    val program = Seq(
      Encoding.encodeAddi(OperandType.U64, rd = 1, rs1 = 0, imm = 10L),
      Encoding.encodeAddi(OperandType.S64, rd = 2, rs1 = 0, imm = 0xffffffffL),
      Encoding.encodeAdd(OperandType.S64, rd = 3, rs1 = 1, rs2 = 2),
      Encoding.encodeAdd(OperandType.U64, rd = 1, rs1 = 1, rs2 = 3),
      Encoding.encodeAddi(OperandType.U64, rd = 0, rs1 = 1, imm = 1L),
      Encoding.encodeAdd(OperandType.U64, rd = 4, rs1 = 0, rs2 = 1),
      Encoding
        .encodeAddi(OperandType.S8, sat = true, rd = 5, rs1 = 1, imm = 0x70L),
      Encoding.encodeAddi(
        OperandType.S8,
        sat = false,
        rd = 6,
        rs1 = 1,
        imm = 0x70L
      )
    )

    val expected = Seq(
      ExpectedRetire(0L, program(0), wbValid = true, 1, BigInt(10)),
      ExpectedRetire(
        8L,
        program(1),
        wbValid = true,
        2,
        BigInt("ffffffffffffffff", 16)
      ),
      ExpectedRetire(16L, program(2), wbValid = true, 3, BigInt(9)),
      ExpectedRetire(24L, program(3), wbValid = true, 1, BigInt(19)),
      ExpectedRetire(32L, program(4), wbValid = false, 0, BigInt(20)),
      ExpectedRetire(40L, program(5), wbValid = true, 4, BigInt(19)),
      ExpectedRetire(48L, program(6), wbValid = true, 5, BigInt(127)),
      ExpectedRetire(
        56L,
        program(7),
        wbValid = true,
        6,
        BigInt("ffffffffffffff83", 16)
      )
    )

    simulate(new Core) { dut =>
      val (actual, _) = runProgram(dut, program)
      assert(actual.length == expected.length)
      actual.zip(expected).foreach { case (a, e) =>
        assert(a.pc == e.pc)
        assert(a.word == e.word)
        assert(a.wbValid == e.wbValid)
        assert(!a.memValid)
        if (e.wbValid) {
          assert(a.wbAddr == e.wbAddr)
          assert(a.wbData == e.wbData)
        }
      }
    }
  }

  it should "respect ImemPort ready backpressure and delayed resp.valid" in {
    val program = Seq(
      Encoding.encodeAddi(OperandType.U32, rd = 7, rs1 = 0, imm = 42L),
      Encoding.encodeAddi(OperandType.U32, rd = 8, rs1 = 7, imm = 58L)
    )

    simulate(new Core) { dut =>
      val (actual, _) =
        runProgram(dut, program, reqReadyDelay = 2, respDelay = 2)
      assert(actual.length == 2)
      assert(
        actual(0).pc == 0L && actual(0).wbAddr == 7 && actual(0).wbData == 42
      )
      assert(
        actual(1).pc == 8L && actual(1).wbAddr == 8 && actual(1).wbData == 100
      )
    }
  }

  it should "assert io.retire.valid for exactly one cycle per instruction" in {
    val program = Seq(
      Encoding.encodeAddi(OperandType.U64, rd = 1, rs1 = 0, imm = 7L)
    )

    simulate(new Core) { dut =>
      dut.io.imem.req.ready.poke(true.B)
      dut.io.imem.resp.valid.poke(false.B)
      dut.io.imem.resp.bits.poke(0.U)
      dut.io.dmem.req.ready.poke(true.B)
      dut.io.dmem.resp.valid.poke(false.B)
      dut.io.dmem.resp.bits.rdata.poke(0.U)
      dut.reset.poke(true.B)
      dut.clock.step()
      dut.reset.poke(false.B)

      // Wait for RegFile reset scrub (63 cycles) before first fetch
      for (_ <- 0 until 63) {
        dut.io.imem.req.valid.expect(false.B)
        dut.io.retire.valid.expect(false.B)
        dut.clock.step()
      }

      // Cycle 0: sFetch (req.valid = true, retire.valid = false)
      dut.io.imem.req.valid.expect(true.B)
      dut.io.imem.req.bits.addr.expect(0.U)
      dut.io.retire.valid.expect(false.B)
      dut.clock.step()

      // Cycle 1: sDecodeRead (resp.valid = true)
      dut.io.imem.req.valid.expect(false.B)
      dut.io.retire.valid.expect(false.B)
      dut.io.imem.resp.valid.poke(true.B)
      dut.io.imem.resp.bits.poke(program(0).U(64.W))
      dut.clock.step()
      dut.io.imem.resp.valid.poke(false.B)

      // Cycle 2: sRegRead
      dut.io.retire.valid.expect(false.B)
      dut.io.dmem.req.valid.expect(false.B)
      dut.clock.step()

      // Cycle 3: sExecute
      dut.io.retire.valid.expect(false.B)
      dut.io.dmem.req.valid.expect(false.B)
      dut.clock.step()

      // Cycle 4: sRetire
      dut.io.retire.valid.expect(true.B)
      dut.io.retire.pc.expect(0.U)
      dut.io.retire.wbValid.expect(true.B)
      dut.io.retire.wbAddr.expect(1.U)
      dut.io.retire.wbData.expect(7.U)
      dut.io.retire.memValid.expect(false.B)
      dut.clock.step()

      // Cycle 5: back to sFetch with pc = 8, retire.valid = false
      dut.io.retire.valid.expect(false.B)
      dut.io.imem.req.valid.expect(true.B)
      dut.io.imem.req.bits.addr.expect(8.U)
    }
  }

  it should "execute store and load across widths, extensions, predicates, and r0" in {
    val program = Seq(
      // 0: r1 = 0x100
      Encoding.encodeAddi(OperandType.U64, rd = 1, rs1 = 0, imm = 0x100L),
      // 1: r2 = 0x123480ff
      Encoding.encodeAddi(OperandType.U64, rd = 2, rs1 = 0, imm = 0x123480ffL),
      // 2: @pt store.gpr.global.u16.wt [r1 + 2], r2  (value 0x80ff @ 0x102)
      Encoding.encodeStore(
        space = AddressSpace.Global,
        width = AccessWidth.W16,
        cache = CachePolicy.Wt,
        pred = IsaConstants.PredTrue,
        base = 1,
        rs = 2,
        offset = 2
      ),
      // 3: @p0 store.gpr.global.u32.wb [r1 + 0], r2  (pred false -> skipped)
      Encoding.encodeStore(
        space = AddressSpace.Global,
        width = AccessWidth.W32,
        cache = CachePolicy.Wb,
        pred = 0,
        base = 1,
        rs = 2,
        offset = 0
      ),
      // 4: @pt load.gpr.global.s8.cg r3, [r1 + 2] (raw=0xff, wbData=-1)
      Encoding.encodeLoad(
        space = AddressSpace.Global,
        width = AccessWidth.W8,
        cache = CachePolicy.Cg,
        pred = IsaConstants.PredTrue,
        rd = 3,
        base = 1,
        ext = Extension.Sign,
        offset = 2
      ),
      // 5: @pt load.gpr.global.s16.ca r4, [r1 + 2] (raw=0x80ff, wbData=0xffffffffffff80ff)
      Encoding.encodeLoad(
        space = AddressSpace.Global,
        width = AccessWidth.W16,
        cache = CachePolicy.Ca,
        pred = IsaConstants.PredTrue,
        rd = 4,
        base = 1,
        ext = Extension.Sign,
        offset = 2
      ),
      // 6: @p0 load.gpr.global.u16.ca r3, [r1 + 2] (pred false -> skipped, r3 keeps -1)
      Encoding.encodeLoad(
        space = AddressSpace.Global,
        width = AccessWidth.W16,
        cache = CachePolicy.Ca,
        pred = 0,
        rd = 3,
        base = 1,
        ext = Extension.Zero,
        offset = 2
      ),
      // 7: @pt load.gpr.global.u8.ca r0, [r1 + 3] (performs read memValue=0x80, drops wb)
      Encoding.encodeLoad(
        space = AddressSpace.Global,
        width = AccessWidth.W8,
        cache = CachePolicy.Ca,
        pred = IsaConstants.PredTrue,
        rd = 0,
        base = 1,
        ext = Extension.Zero,
        offset = 3
      ),
      // 8: r5 = r0 + r3 (verify r0 still 0 and r3 still -1)
      Encoding.encodeAdd(OperandType.U64, rd = 5, rs1 = 0, rs2 = 3),
      // 9: @pt load.gpr.shared.u8.lu r6, [r1 - 4] (negative offset -> 0xfc)
      Encoding.encodeLoad(
        space = AddressSpace.Shared,
        width = AccessWidth.W8,
        cache = CachePolicy.Lu,
        pred = IsaConstants.PredTrue,
        rd = 6,
        base = 1,
        ext = Extension.Zero,
        offset = -4
      )
    )

    val initMem = Map(0xfcL -> 0x5a.toByte)

    simulate(new Core) { dut =>
      val (actual, finalMem) = runProgram(
        dut,
        program,
        dmemReadyDelay = 1,
        dmemRespDelay = 1,
        initialMem = initMem
      )
      assert(actual.length == program.length)

      // Check store @ 0x102
      val st = actual(2)
      assert(!st.wbValid)
      assert(st.memValid && st.memIsWrite)
      assert(st.memSpace == AddressSpace.Global)
      assert(st.memAddr == 0x102L)
      assert(st.memWidth == AccessWidth.W16)
      assert(st.memValue == BigInt("80ff", 16))
      assert(st.memCache == CachePolicy.Wt)

      // Check @p0 store skipped
      assert(!actual(3).wbValid && !actual(3).memValid)
      assert(!finalMem.contains(0x100L))

      // Check s8 load: raw=0xff, wbData=-1
      val ld8 = actual(4)
      assert(ld8.wbValid && ld8.wbAddr == 3)
      assert(ld8.wbData == BigInt("ffffffffffffffff", 16))
      assert(ld8.memValid && !ld8.memIsWrite)
      assert(ld8.memAddr == 0x102L)
      assert(ld8.memWidth == AccessWidth.W8)
      assert(ld8.memValue == BigInt("ff", 16))
      assert(ld8.memCache == CachePolicy.Cg)

      // Check s16 load: raw=0x80ff, wbData=0xffffffffffff80ff
      val ld16 = actual(5)
      assert(ld16.wbValid && ld16.wbAddr == 4)
      assert(ld16.wbData == BigInt("ffffffffffff80ff", 16))
      assert(ld16.memValid && !ld16.memIsWrite)
      assert(ld16.memValue == BigInt("80ff", 16))

      // Check @p0 load skipped
      assert(!actual(6).wbValid && !actual(6).memValid)

      // Check load to r0: memValid=true, wbValid=false
      val ldR0 = actual(7)
      assert(!ldR0.wbValid)
      assert(ldR0.memValid && !ldR0.memIsWrite)
      assert(ldR0.memAddr == 0x103L)
      assert(ldR0.memValue == BigInt("80", 16))

      // Check r0 + r3 == -1
      assert(
        actual(8).wbValid && actual(8).wbData == BigInt("ffffffffffffffff", 16)
      )

      // Check negative offset load
      val ldNeg = actual(9)
      assert(ldNeg.wbValid && ldNeg.wbAddr == 6 && ldNeg.wbData == 0x5a)
      assert(ldNeg.memValid && ldNeg.memAddr == 0xfcL)
      assert(ldNeg.memSpace == AddressSpace.Shared)
      assert(ldNeg.memCache == CachePolicy.Lu)
    }
  }

  it should "take 7 cycles for active LSU instructions (sFetch -> sDecodeRead -> sRegRead -> sExecute -> sMemReq -> sMemWait -> sRetire)" in {
    val program = Seq(
      Encoding.encodeStore(
        space = AddressSpace.Generic,
        width = AccessWidth.W64,
        cache = CachePolicy.Wb,
        pred = IsaConstants.PredTrue,
        base = 0,
        rs = 0,
        offset = 16
      )
    )

    simulate(new Core) { dut =>
      dut.io.imem.req.ready.poke(true.B)
      dut.io.imem.resp.valid.poke(false.B)
      dut.io.imem.resp.bits.poke(0.U)
      dut.io.dmem.req.ready.poke(true.B)
      dut.io.dmem.resp.valid.poke(false.B)
      dut.io.dmem.resp.bits.rdata.poke(0.U)
      dut.reset.poke(true.B)
      dut.clock.step()
      dut.reset.poke(false.B)

      // Wait for RegFile reset scrub (63 cycles) before first fetch
      for (_ <- 0 until 63) {
        dut.io.imem.req.valid.expect(false.B)
        dut.io.dmem.req.valid.expect(false.B)
        dut.clock.step()
      }

      // Cycle 0: sFetch
      dut.io.imem.req.valid.expect(true.B)
      dut.io.dmem.req.valid.expect(false.B)
      dut.clock.step()

      // Cycle 1: sDecodeRead
      dut.io.imem.resp.valid.poke(true.B)
      dut.io.imem.resp.bits.poke(program(0).U(64.W))
      dut.io.dmem.req.valid.expect(false.B)
      dut.clock.step()
      dut.io.imem.resp.valid.poke(false.B)

      // Cycle 2: sRegRead (latches RegFile outputs into operand registers)
      dut.io.dmem.req.valid.expect(false.B)
      dut.io.retire.valid.expect(false.B)
      dut.clock.step()

      // Cycle 3: sExecute (computes and registers addr/wdata; dmem.req.valid low)
      dut.io.dmem.req.valid.expect(false.B)
      dut.io.retire.valid.expect(false.B)
      dut.clock.step()

      // Cycle 4: sMemReq (dmem.req.valid high, driven from registers)
      dut.io.dmem.req.valid.expect(true.B)
      dut.io.dmem.req.bits.isWrite.expect(true.B)
      dut.io.dmem.req.bits.addr.expect(16.U)
      dut.io.retire.valid.expect(false.B)
      dut.clock.step()

      // Cycle 5: sMemWait (dmem.req.valid low, resp.valid high)
      dut.io.dmem.req.valid.expect(false.B)
      dut.io.retire.valid.expect(false.B)
      dut.io.dmem.resp.valid.poke(true.B)
      dut.clock.step()
      dut.io.dmem.resp.valid.poke(false.B)

      // Cycle 6: sRetire
      dut.io.retire.valid.expect(true.B)
      dut.io.retire.memValid.expect(true.B)
      dut.io.retire.memIsWrite.expect(true.B)
      dut.io.retire.memAddr.expect(16.U)
      dut.io.retire.wbValid.expect(false.B)
      dut.clock.step()

      // Cycle 7: back to sFetch
      dut.io.retire.valid.expect(false.B)
      dut.io.imem.req.valid.expect(true.B)
      dut.io.imem.req.bits.addr.expect(8.U)
    }
  }

  it should "take 8 cycles for Fpu instructions (sFetch -> sDecodeRead -> sRegRead -> sExecute -> sFpWait[3] -> sRetire)" in {
    val program = Seq(
      Encoding.encodeAddi(
        OperandType.F32,
        rounding = RoundingMode.Rne,
        rd = 1,
        rs1 = 0,
        imm = 0x3f800000L
      )
    )

    simulate(new Core) { dut =>
      dut.io.imem.req.ready.poke(true.B)
      dut.io.imem.resp.valid.poke(false.B)
      dut.io.imem.resp.bits.poke(0.U)
      dut.io.dmem.req.ready.poke(true.B)
      dut.io.dmem.resp.valid.poke(false.B)
      dut.io.dmem.resp.bits.rdata.poke(0.U)
      dut.reset.poke(true.B)
      dut.clock.step()
      dut.reset.poke(false.B)

      for (_ <- 0 until 63) {
        dut.io.imem.req.valid.expect(false.B)
        dut.io.retire.valid.expect(false.B)
        dut.clock.step()
      }

      // Cycle 0: sFetch
      dut.io.imem.req.valid.expect(true.B)
      dut.io.imem.req.bits.addr.expect(0.U)
      dut.io.retire.valid.expect(false.B)
      dut.clock.step()

      // Cycle 1: sDecodeRead
      dut.io.imem.resp.valid.poke(true.B)
      dut.io.imem.resp.bits.poke(program(0).U(64.W))
      dut.io.retire.valid.expect(false.B)
      dut.clock.step()
      dut.io.imem.resp.valid.poke(false.B)

      // Cycle 2: sRegRead
      dut.io.retire.valid.expect(false.B)
      dut.io.dmem.req.valid.expect(false.B)
      dut.clock.step()

      // Cycle 3: sExecute (fires Fpu request)
      dut.io.retire.valid.expect(false.B)
      dut.io.dmem.req.valid.expect(false.B)
      dut.clock.step()

      // Cycle 4: sFpWait cycle 1
      dut.io.retire.valid.expect(false.B)
      dut.io.imem.req.valid.expect(false.B)
      dut.clock.step()

      // Cycle 5: sFpWait cycle 2
      dut.io.retire.valid.expect(false.B)
      dut.io.imem.req.valid.expect(false.B)
      dut.clock.step()

      // Cycle 6: sFpWait cycle 3
      dut.io.retire.valid.expect(false.B)
      dut.io.imem.req.valid.expect(false.B)
      dut.clock.step()

      // Cycle 7: sRetire
      dut.io.retire.valid.expect(true.B)
      dut.io.retire.pc.expect(0.U)
      dut.io.retire.wbValid.expect(true.B)
      dut.io.retire.wbAddr.expect(1.U)
      dut.io.retire.wbData.expect("h3f800000".U)
      dut.io.retire.memValid.expect(false.B)
      dut.clock.step()

      // Cycle 8: back to sFetch
      dut.io.retire.valid.expect(false.B)
      dut.io.imem.req.valid.expect(true.B)
      dut.io.imem.req.bits.addr.expect(8.U)
    }
  }

  it should "execute floating-point add and addi across formats, r0, and ignore invalid FP encodings" in {
    val program = Seq(
      Encoding.encodeAddi(
        OperandType.F32,
        rounding = RoundingMode.Rne,
        rd = 1,
        rs1 = 0,
        imm = 0x3f800000L
      ),
      Encoding.encodeAddi(
        OperandType.F32,
        rounding = RoundingMode.Rne,
        rd = 2,
        rs1 = 0,
        imm = 0x33800000L
      ),
      Encoding.encodeAdd(
        OperandType.F32,
        rounding = RoundingMode.Rup,
        rd = 3,
        rs1 = 1,
        rs2 = 2
      ),
      Encoding.encodeAddi(
        OperandType.Tf32,
        rounding = RoundingMode.Rne,
        rd = 4,
        rs1 = 1,
        imm = 0x3fc01fffL
      ),
      Encoding.encodeAddi(
        OperandType.F16,
        rounding = RoundingMode.Rne,
        rd = 5,
        rs1 = 0,
        imm = 0x7bffL
      ),
      Encoding.encodeAdd(
        OperandType.F16,
        rounding = RoundingMode.Rne,
        sat = true,
        rd = 6,
        rs1 = 5,
        rs2 = 5
      ),
      Encoding.encodeAddi(
        OperandType.Bf16,
        rounding = RoundingMode.Rne,
        rd = 7,
        rs1 = 0,
        imm = 0x3f80L
      ),
      Encoding.encodeAddi(
        OperandType.F8e5m2,
        rounding = RoundingMode.Rne,
        rd = 8,
        rs1 = 0,
        imm = 0x3cL
      ),
      Encoding.encodeAddi(
        OperandType.F8e5m2,
        rounding = RoundingMode.Rdn,
        rd = 8,
        rs1 = 8,
        imm = 0xbcL
      ),
      Encoding.encodeAdd(
        OperandType.F32,
        rounding = RoundingMode.Rne,
        rd = 0,
        rs1 = 1,
        rs2 = 1
      ),
      Encoding.encodeAdd(
        OperandType.F32,
        rounding = RoundingMode.None,
        rd = 1,
        rs1 = 1,
        rs2 = 1
      ),
      Encoding.encodeAddi(
        OperandType.F8e4m3fn,
        rounding = RoundingMode.Rne,
        rd = 1,
        rs1 = 1,
        imm = 0x38L
      ),
      Encoding.encodeAdd(
        OperandType.F32,
        rounding = RoundingMode.Rne,
        rd = 9,
        rs1 = 1,
        rs2 = 0
      )
    )

    val expected = Seq(
      ExpectedRetire(0L, program(0), wbValid = true, 1, BigInt("3f800000", 16)),
      ExpectedRetire(8L, program(1), wbValid = true, 2, BigInt("33800000", 16)),
      ExpectedRetire(
        16L,
        program(2),
        wbValid = true,
        3,
        BigInt("3f800001", 16)
      ),
      ExpectedRetire(
        24L,
        program(3),
        wbValid = true,
        4,
        BigInt("40200000", 16)
      ),
      ExpectedRetire(32L, program(4), wbValid = true, 5, BigInt("7bff", 16)),
      ExpectedRetire(40L, program(5), wbValid = true, 6, BigInt("7bff", 16)),
      ExpectedRetire(48L, program(6), wbValid = true, 7, BigInt("3f80", 16)),
      ExpectedRetire(56L, program(7), wbValid = true, 8, BigInt("3c", 16)),
      ExpectedRetire(64L, program(8), wbValid = true, 8, BigInt("80", 16)),
      ExpectedRetire(72L, program(9), wbValid = false, 0, BigInt(0)),
      ExpectedRetire(80L, program(10), wbValid = false, 1, BigInt(0)),
      ExpectedRetire(88L, program(11), wbValid = false, 1, BigInt(0)),
      ExpectedRetire(
        96L,
        program(12),
        wbValid = true,
        9,
        BigInt("3f800000", 16)
      )
    )

    simulate(new Core) { dut =>
      val (actual, _) = runProgram(dut, program)
      assert(actual.length == expected.length)
      actual.zip(expected).foreach { case (a, e) =>
        assert(a.pc == e.pc)
        assert(a.word == e.word)
        assert(a.wbValid == e.wbValid)
        assert(!a.memValid)
        if (e.wbValid) {
          assert(a.wbAddr == e.wbAddr)
          assert(a.wbData == e.wbData)
        }
      }
    }
  }
}

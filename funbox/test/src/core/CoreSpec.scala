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
      wbData: BigInt
  )

  private def runProgram(
      dut: Core,
      program: Seq[BigInt],
      reqReadyDelay: Int = 0,
      respDelay: Int = 0
  ): Seq[ExpectedRetire] = {
    dut.io.imem.req.ready.poke(false.B)
    dut.io.imem.resp.valid.poke(false.B)
    dut.io.imem.resp.bits.poke(0.U)
    dut.reset.poke(true.B)
    dut.clock.step()
    dut.reset.poke(false.B)

    val retired = scala.collection.mutable.ArrayBuffer.empty[ExpectedRetire]
    var cycles = 0
    val maxCycles = program.length * (4 + reqReadyDelay + respDelay + 2) + 20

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

        // Wait through sExecute and sRetire
        var retiredThisInst = false
        var waitSteps = 0
        while (!retiredThisInst && waitSteps < 10) {
          if (dut.io.retire.valid.peek().litToBoolean) {
            retired += ExpectedRetire(
              pc = dut.io.retire.pc.peek().litValue.toLong,
              word = dut.io.retire.word.peek().litValue,
              wbValid = dut.io.retire.wbValid.peek().litToBoolean,
              wbAddr = dut.io.retire.wbAddr.peek().litValue.toInt,
              wbData = dut.io.retire.wbData.peek().litValue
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

    retired.toSeq
  }

  "Core" should "execute add and addi instructions across 4-state FSM and retire in order" in {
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
      val actual = runProgram(dut, program)
      assert(actual.length == expected.length)
      actual.zip(expected).foreach { case (a, e) =>
        assert(a.pc == e.pc)
        assert(a.word == e.word)
        assert(a.wbValid == e.wbValid)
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
      val actual = runProgram(dut, program, reqReadyDelay = 2, respDelay = 2)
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
      dut.reset.poke(true.B)
      dut.clock.step()
      dut.reset.poke(false.B)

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

      // Cycle 2: sExecute
      dut.io.retire.valid.expect(false.B)
      dut.clock.step()

      // Cycle 3: sRetire
      dut.io.retire.valid.expect(true.B)
      dut.io.retire.pc.expect(0.U)
      dut.io.retire.wbValid.expect(true.B)
      dut.io.retire.wbAddr.expect(1.U)
      dut.io.retire.wbData.expect(7.U)
      dut.clock.step()

      // Cycle 4: back to sFetch with pc = 8, retire.valid = false
      dut.io.retire.valid.expect(false.B)
      dut.io.imem.req.valid.expect(true.B)
      dut.io.imem.req.bits.addr.expect(8.U)
    }
  }
}

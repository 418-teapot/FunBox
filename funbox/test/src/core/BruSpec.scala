package funbox.core

import chisel3._
import chisel3.simulator.EphemeralSimulator._
import org.scalatest.flatspec.AnyFlatSpec

class BruSpec extends AnyFlatSpec {
  "Bru" should "advance pc by 8 for non-branch and not-taken branch instructions" in {
    val cases = Seq(
      (BigInt("0", 16), BigInt("fffffe", 16), false, true, BigInt("8", 16)),
      (BigInt("18", 16), BigInt("fffffe", 16), true, false, BigInt("20", 16)),
      (
        BigInt("fffffffffffffff8", 16),
        BigInt("000004", 16),
        false,
        false,
        BigInt("0", 16)
      )
    )

    simulate(new Bru) { dut =>
      dut.io.isExit.poke(false.B)
      cases.foreach { case (pc, offset, isBranch, predTaken, expectedPc) =>
        dut.io.pc.poke(pc.U(64.W))
        dut.io.offset.poke(offset.U(24.W))
        dut.io.isBranch.poke(isBranch.B)
        dut.io.predTaken.poke(predTaken.B)
        dut.clock.step()
        dut.io.nextPc.expect(expectedPc.U(64.W))
        dut.io.halted.expect(false.B)
      }
    }
  }

  it should "compute signed 24-bit instruction-count branch targets when taken" in {
    val cases = Seq(
      // (pc, 24-bit signed instruction offset, expected nextPc)
      (BigInt("1000", 16), BigInt("000000", 16), BigInt("1000", 16)),
      (BigInt("1000", 16), BigInt("000004", 16), BigInt("1020", 16)),
      (BigInt("1000", 16), BigInt("fffffd", 16), BigInt("0fe8", 16)),
      (
        BigInt("100000000", 16),
        BigInt("7fffff", 16),
        BigInt("103fffff8", 16)
      ),
      (
        BigInt("100000000", 16),
        BigInt("800000", 16),
        BigInt("fc000000", 16)
      ),
      (
        BigInt("fffffffffffffff8", 16),
        BigInt("000001", 16),
        BigInt("0", 16)
      )
    )

    simulate(new Bru) { dut =>
      dut.io.isBranch.poke(true.B)
      dut.io.predTaken.poke(true.B)
      dut.io.isExit.poke(false.B)
      cases.foreach { case (pc, offset, expectedPc) =>
        dut.io.pc.poke(pc.U(64.W))
        dut.io.offset.poke(offset.U(24.W))
        dut.clock.step()
        dut.io.nextPc.expect(expectedPc.U(64.W))
        dut.io.halted.expect(false.B)
      }
    }
  }

  it should "hold pc and assert halted on exit" in {
    simulate(new Bru) { dut =>
      dut.io.pc.poke("h123456789abcdef0".U(64.W))
      dut.io.offset.poke("h7fffff".U(24.W))
      dut.io.isBranch.poke(false.B)
      dut.io.predTaken.poke(true.B)
      dut.io.isExit.poke(true.B)
      dut.clock.step()
      dut.io.nextPc.expect("h123456789abcdef0".U(64.W))
      dut.io.halted.expect(true.B)
    }
  }
}

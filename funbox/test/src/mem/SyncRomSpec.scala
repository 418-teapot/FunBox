package funbox.mem

import chisel3._
import chisel3.simulator.EphemeralSimulator._
import org.scalatest.flatspec.AnyFlatSpec

class SyncRomSpec extends AnyFlatSpec {
  private def resetDut(dut: SyncRom): Unit = {
    dut.io.imem.req.valid.poke(false.B)
    dut.io.imem.req.bits.addr.poke(0.U)
    dut.reset.poke(true.B)
    dut.clock.step()
    dut.reset.poke(false.B)
  }

  "SyncRom" should "synchronously read all program words including bit63 = 1" in {
    val program = Seq(
      BigInt("8000000000000001", 16),
      BigInt("0123456789abcdef", 16),
      BigInt("ffffffffffffffff", 16)
    )

    simulate(new SyncRom(program)) { dut =>
      resetDut(dut)

      program.zipWithIndex.foreach { case (word, idx) =>
        dut.io.done.expect(false.B)
        dut.io.imem.req.valid.poke(true.B)
        dut.io.imem.req.bits.addr.poke((idx * 8).U)
        dut.io.imem.req.ready.expect(true.B)
        dut.clock.step()

        dut.io.imem.req.valid.poke(false.B)
        dut.io.imem.resp.valid.expect(true.B)
        dut.io.imem.resp.bits.expect(word.U(64.W))
      }

      // Next cycle with no request should deassert resp.valid
      dut.clock.step()
      dut.io.imem.resp.valid.expect(false.B)
    }
  }

  it should "halt and assert done on out-of-bounds or unaligned request" in {
    val program = Seq(BigInt("1122334455667788", 16))

    simulate(new SyncRom(program)) { dut =>
      resetDut(dut)

      // Single-word read works at addr 0
      dut.io.imem.req.valid.poke(true.B)
      dut.io.imem.req.bits.addr.poke(0.U)
      dut.io.imem.req.ready.expect(true.B)
      dut.clock.step()
      dut.io.imem.resp.valid.expect(true.B)
      dut.io.imem.resp.bits.expect(program.head.U(64.W))

      // Out-of-bounds request at addr 8 must deassert ready and latch done
      dut.io.imem.req.valid.poke(true.B)
      dut.io.imem.req.bits.addr.poke(8.U)
      dut.io.imem.req.ready.expect(false.B)
      dut.clock.step()

      dut.io.done.expect(true.B)
      dut.io.imem.resp.valid.expect(false.B)
      dut.io.imem.req.ready.expect(false.B)
    }

    simulate(new SyncRom(program)) { dut =>
      resetDut(dut)

      // Unaligned request at addr 4 must deassert ready and latch done
      dut.io.imem.req.valid.poke(true.B)
      dut.io.imem.req.bits.addr.poke(4.U)
      dut.io.imem.req.ready.expect(false.B)
      dut.clock.step()

      dut.io.done.expect(true.B)
      dut.io.imem.resp.valid.expect(false.B)
    }
  }

  it should "reject out-of-range program words outside [0, 2^64 - 1]" in {
    intercept[IllegalArgumentException] {
      simulate(new SyncRom(Seq(BigInt(-1)))) { _ => }
    }
    intercept[IllegalArgumentException] {
      simulate(new SyncRom(Seq(BigInt(1) << 64))) { _ => }
    }

    val boundaryProgram = Seq(BigInt(0), (BigInt(1) << 64) - 1)
    simulate(new SyncRom(boundaryProgram)) { dut =>
      resetDut(dut)

      boundaryProgram.zipWithIndex.foreach { case (word, idx) =>
        dut.io.imem.req.valid.poke(true.B)
        dut.io.imem.req.bits.addr.poke((idx * 8).U)
        dut.clock.step()
        dut.io.imem.resp.valid.expect(true.B)
        dut.io.imem.resp.bits.expect(word.U(64.W))
      }
    }
  }

  it should "read words across >512 depth without bank splitting" in {
    val program = (0 until 515).map { idx =>
      (BigInt(idx) << 32) | BigInt(0x10000000L + idx)
    }

    simulate(new SyncRom(program)) { dut =>
      resetDut(dut)

      for (idx <- Seq(0, 1, 511, 512, 513, 514)) {
        dut.io.done.expect(false.B)
        dut.io.imem.req.valid.poke(true.B)
        dut.io.imem.req.bits.addr.poke((idx * 8).U)
        dut.io.imem.req.ready.expect(true.B)
        dut.clock.step()

        dut.io.imem.req.valid.poke(false.B)
        dut.io.imem.resp.valid.expect(true.B)
        dut.io.imem.resp.bits.expect(program(idx).U(64.W))
      }

      // Address at program.length * 8 must assert done
      dut.io.imem.req.valid.poke(true.B)
      dut.io.imem.req.bits.addr.poke((program.length * 8).U)
      dut.io.imem.req.ready.expect(false.B)
      dut.clock.step()
      dut.io.done.expect(true.B)
      dut.io.imem.resp.valid.expect(false.B)
    }
  }
}

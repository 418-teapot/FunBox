package funbox.core

import chisel3._
import chisel3.simulator.EphemeralSimulator._
import org.scalatest.flatspec.AnyFlatSpec

class RegFileSpec extends AnyFlatSpec {
  private def resetDut(dut: RegFile): Unit = {
    dut.io.ren.poke(false.B)
    dut.io.wen.poke(false.B)
    dut.io.raddr1.poke(0.U)
    dut.io.raddr2.poke(0.U)
    dut.io.waddr.poke(0.U)
    dut.io.wdata.poke(0.U)
    dut.io.predRaddr.poke(0.U)
    dut.io.predWen.poke(false.B)
    dut.io.predWaddr.poke(0.U)
    dut.io.predWdata.poke(false.B)
    dut.reset.poke(true.B)
    dut.clock.step()
    dut.reset.poke(false.B)
    waitUntilReady(dut)
  }

  private def waitUntilReady(dut: RegFile): Int = {
    var cycles = 0
    while (!dut.io.ready.peek().litToBoolean && cycles < 100) {
      dut.clock.step()
      cycles += 1
    }
    assert(
      dut.io.ready.peek().litToBoolean,
      "Timed out waiting for RegFile reset clear"
    )
    cycles
  }

  "RegFile" should "write and synchronously read GPRs on two read ports" in {
    simulate(new RegFile) { dut =>
      resetDut(dut)

      // Write r1 and r63
      dut.io.wen.poke(true.B)
      dut.io.waddr.poke(1.U)
      dut.io.wdata.poke("h0123456789abcdef".U(64.W))
      dut.clock.step()

      dut.io.waddr.poke(63.U)
      dut.io.wdata.poke("hfedcba9876543210".U(64.W))
      dut.clock.step()
      dut.io.wen.poke(false.B)

      // Synchronous read r1 on port 1 and r63 on port 2
      dut.io.ren.poke(true.B)
      dut.io.raddr1.poke(1.U)
      dut.io.raddr2.poke(63.U)
      dut.clock.step()

      dut.io.rdata1.expect("h0123456789abcdef".U(64.W))
      dut.io.rdata2.expect("hfedcba9876543210".U(64.W))
    }
  }

  it should "ignore writes to r0 and always read r0 as zero" in {
    simulate(new RegFile) { dut =>
      resetDut(dut)

      dut.io.wen.poke(true.B)
      dut.io.waddr.poke(0.U)
      dut.io.wdata.poke("hffffffffffffffff".U(64.W))
      dut.clock.step()
      dut.io.wen.poke(false.B)

      dut.io.ren.poke(true.B)
      dut.io.raddr1.poke(0.U)
      dut.io.raddr2.poke(0.U)
      dut.clock.step()

      dut.io.rdata1.expect(0.U)
      dut.io.rdata2.expect(0.U)
    }
  }

  it should "reset p0..p6 to false, keep p7/pt true, and discard writes to p7" in {
    simulate(new RegFile) { dut =>
      resetDut(dut)

      for (p <- 0 until 7) {
        dut.io.predRaddr.poke(p.U)
        dut.io.predRdata.expect(false.B)
      }
      dut.io.predRaddr.poke(7.U)
      dut.io.predRdata.expect(true.B)

      // Write p3 = true
      dut.io.predWen.poke(true.B)
      dut.io.predWaddr.poke(3.U)
      dut.io.predWdata.poke(true.B)
      dut.clock.step()

      // Attempt to clear p7 = false (must be ignored)
      dut.io.predWaddr.poke(7.U)
      dut.io.predWdata.poke(false.B)
      dut.clock.step()
      dut.io.predWen.poke(false.B)

      dut.io.predRaddr.poke(3.U)
      dut.io.predRdata.expect(true.B)
      dut.io.predRaddr.poke(7.U)
      dut.io.predRdata.expect(true.B)
    }
  }

  it should "read zero from previously written GPRs after reset" in {
    simulate(new RegFile) { dut =>
      resetDut(dut)

      dut.io.wen.poke(true.B)
      dut.io.waddr.poke(1.U)
      dut.io.wdata.poke("h0123456789abcdef".U(64.W))
      dut.clock.step()

      dut.io.waddr.poke(63.U)
      dut.io.wdata.poke("hfedcba9876543210".U(64.W))
      dut.clock.step()
      dut.io.wen.poke(false.B)

      dut.io.ren.poke(true.B)
      dut.io.raddr1.poke(1.U)
      dut.io.raddr2.poke(63.U)
      dut.clock.step()
      dut.io.rdata1.expect("h0123456789abcdef".U(64.W))
      dut.io.rdata2.expect("hfedcba9876543210".U(64.W))

      dut.io.ren.poke(false.B)
      dut.reset.poke(true.B)
      dut.clock.step()
      dut.reset.poke(false.B)
      assert(waitUntilReady(dut) == 63)

      dut.io.ren.poke(true.B)
      dut.io.raddr1.poke(1.U)
      dut.io.raddr2.poke(63.U)
      dut.clock.step()
      dut.io.rdata1.expect(0.U)
      dut.io.rdata2.expect(0.U)
    }
  }
}

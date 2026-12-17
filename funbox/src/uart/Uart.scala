package funbox.uart

import chisel3._
import chisel3.util._

/** UART receiver port. */
class UartRxIO extends Bundle {
  val baudCycles = Input(UInt(16.W))
  val rx = Input(Bool())
  val out = Valid(UInt(8.W))
}

/** UART receiver with 2-stage synchronizer, falling-edge start detect, and
  * mid-bit sampling.
  */
class UartRx extends Module {
  val io = IO(new UartRxIO)

  private object State extends ChiselEnum {
    val sIdle, sStart, sData, sStop = Value
  }

  private val rxSync1 = RegNext(io.rx, true.B)
  private val rxSync2 = RegNext(rxSync1, true.B)
  private val rxPrev = RegNext(rxSync2, true.B)
  private val rxFall = rxPrev && !rxSync2

  private val state = RegInit(State.sIdle)
  private val cycleCnt = RegInit(0.U(16.W))
  private val bitIdx = RegInit(0.U(3.W))
  private val shiftReg = RegInit(0.U(8.W))
  private val outValid = RegInit(false.B)

  private val halfBaud = io.baudCycles >> 1

  outValid := false.B
  io.out.valid := outValid
  io.out.bits := shiftReg

  switch(state) {
    is(State.sIdle) {
      when(rxFall) {
        state := State.sStart
        cycleCnt := 1.U
      }
    }
    is(State.sStart) {
      when(cycleCnt >= halfBaud) {
        when(!rxSync2) {
          state := State.sData
          cycleCnt := 1.U
          bitIdx := 0.U
        }.otherwise {
          state := State.sIdle
        }
      }.otherwise {
        cycleCnt := cycleCnt + 1.U
      }
    }
    is(State.sData) {
      when(cycleCnt >= io.baudCycles) {
        cycleCnt := 1.U
        shiftReg := Cat(rxSync2, shiftReg(7, 1))
        when(bitIdx === 7.U) {
          state := State.sStop
        }.otherwise {
          bitIdx := bitIdx + 1.U
        }
      }.otherwise {
        cycleCnt := cycleCnt + 1.U
      }
    }
    is(State.sStop) {
      when(cycleCnt >= io.baudCycles) {
        when(rxSync2) {
          outValid := true.B
        }
        state := State.sIdle
      }.otherwise {
        cycleCnt := cycleCnt + 1.U
      }
    }
  }
}

/** UART transmitter port. */
class UartTxIO extends Bundle {
  val baudCycles = Input(UInt(16.W))
  val in = Flipped(Decoupled(UInt(8.W)))
  val tx = Output(Bool())
}

/** UART transmitter emitting 8N1 LSB-first frames. */
class UartTx extends Module {
  val io = IO(new UartTxIO)

  private object State extends ChiselEnum {
    val sIdle, sStart, sData, sStop = Value
  }

  private val state = RegInit(State.sIdle)
  private val cycleCnt = RegInit(0.U(16.W))
  private val bitIdx = RegInit(0.U(3.W))
  private val shiftReg = RegInit(0.U(8.W))
  private val txReg = RegInit(true.B)

  io.in.ready := state === State.sIdle
  io.tx := txReg

  switch(state) {
    is(State.sIdle) {
      when(io.in.fire) {
        shiftReg := io.in.bits
        cycleCnt := 1.U
        txReg := false.B
        state := State.sStart
      }
    }
    is(State.sStart) {
      when(cycleCnt >= io.baudCycles) {
        cycleCnt := 1.U
        bitIdx := 0.U
        txReg := shiftReg(0)
        state := State.sData
      }.otherwise {
        cycleCnt := cycleCnt + 1.U
      }
    }
    is(State.sData) {
      when(cycleCnt >= io.baudCycles) {
        cycleCnt := 1.U
        shiftReg := shiftReg >> 1
        when(bitIdx === 7.U) {
          txReg := true.B
          state := State.sStop
        }.otherwise {
          bitIdx := bitIdx + 1.U
          txReg := shiftReg(1)
        }
      }.otherwise {
        cycleCnt := cycleCnt + 1.U
      }
    }
    is(State.sStop) {
      when(cycleCnt >= io.baudCycles) {
        txReg := true.B
        state := State.sIdle
      }.otherwise {
        cycleCnt := cycleCnt + 1.U
      }
    }
  }
}

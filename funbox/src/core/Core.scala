package funbox.core

import chisel3._
import chisel3.util._
import funbox.isa._

/** Top-level core instruction fetch port and single-cycle retire trace. */
class CoreIO extends Bundle {
  val imem = new ImemPort
  val retire = Output(new RetireTrace)
}

/** Non-pipelined 4-state FSM (`sFetch -> sDecodeRead -> sExecute -> sRetire`).
  */
class Core extends Module {
  val io = IO(new CoreIO)

  private object State extends ChiselEnum {
    val sFetch, sDecodeRead, sExecute, sRetire = Value
  }

  private val state = RegInit(State.sFetch)
  private val pc = RegInit(IsaConstants.PcReset.U(IsaConstants.PcWidth.W))

  private val wordReg = RegInit(0.U(IsaConstants.InstrWidth.W))
  private val decReg = RegInit(0.U.asTypeOf(new DecodedInst))
  private val wbDataReg = RegInit(0.U(IsaConstants.Xlen.W))

  private val decoder = Module(new Decoder)
  private val regFile = Module(new RegFile)
  private val intAlu = Module(new IntAlu)

  // Decode and synchronous RegFile read overlap in `sDecodeRead`.
  decoder.io.word := io.imem.resp.bits

  regFile.io.raddr1 := decoder.io.out.rs1
  regFile.io.raddr2 := decoder.io.out.rs2
  regFile.io.ren := (state === State.sDecodeRead) && io.imem.resp.valid
  regFile.io.wen := (state === State.sRetire) && decReg.wbEn
  regFile.io.waddr := decReg.rd
  regFile.io.wdata := wbDataReg
  regFile.io.predRaddr := 0.U
  regFile.io.predWen := false.B
  regFile.io.predWaddr := 0.U
  regFile.io.predWdata := false.B

  intAlu.io.opType := decReg.opType
  intAlu.io.sat := decReg.sat
  intAlu.io.isAddi := decReg.useImm
  intAlu.io.rs1Data := regFile.io.rdata1
  intAlu.io.rs2Data := regFile.io.rdata2
  intAlu.io.imm := decReg.imm

  io.imem.req.valid := state === State.sFetch
  io.imem.req.bits.addr := pc

  io.retire.valid := state === State.sRetire
  io.retire.pc := pc
  io.retire.word := wordReg
  io.retire.wbValid := decReg.wbEn
  io.retire.wbAddr := decReg.rd
  io.retire.wbData := wbDataReg

  switch(state) {
    is(State.sFetch) {
      when(io.imem.req.fire) {
        state := State.sDecodeRead
      }
    }
    is(State.sDecodeRead) {
      when(io.imem.resp.valid) {
        wordReg := io.imem.resp.bits
        decReg := decoder.io.out
        state := State.sExecute
      }
    }
    is(State.sExecute) {
      wbDataReg := Mux(decReg.func === FuncType.IntAlu, intAlu.io.result, 0.U)
      state := State.sRetire
    }
    is(State.sRetire) {
      pc := pc + IsaConstants.InstrBytes.U
      state := State.sFetch
    }
  }
}

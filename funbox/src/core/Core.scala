package funbox.core

import chisel3._
import chisel3.util._
import funbox.isa._

/** Top-level core memory ports and single-cycle retire trace. */
class CoreIO extends Bundle {
  val imem = new ImemPort
  val dmem = new DmemPort
  val retire = Output(new RetireTrace)
}

/** Non-pipelined 7-state FSM (`sFetch -> sDecodeRead -> sRegRead -> sExecute ->
  * [sMemReq -> sMemWait] -> sRetire`).
  */
class Core extends Module {
  val io = IO(new CoreIO)

  private object State extends ChiselEnum {
    val sFetch, sDecodeRead, sRegRead, sExecute, sMemReq, sMemWait, sRetire =
      Value
  }

  private val state = RegInit(State.sFetch)
  private val pc = RegInit(IsaConstants.PcReset.U(IsaConstants.PcWidth.W))

  private val wordReg = RegInit(0.U(IsaConstants.InstrWidth.W))
  private val decReg = RegInit(0.U.asTypeOf(new DecodedInst))
  private val rs1DataReg = RegInit(0.U(IsaConstants.Xlen.W))
  private val rs2DataReg = RegInit(0.U(IsaConstants.Xlen.W))
  private val wbValidReg = RegInit(false.B)
  private val wbDataReg = RegInit(0.U(IsaConstants.Xlen.W))
  private val memValidReg = RegInit(false.B)
  private val memAddrReg = RegInit(0.U(IsaConstants.Xlen.W))
  private val memValueReg = RegInit(0.U(IsaConstants.Xlen.W))

  private val decoder = Module(new Decoder)
  private val regFile = Module(new RegFile)
  private val intAlu = Module(new IntAlu)
  private val lsu = Module(new Lsu)

  // Decode and synchronous RegFile read overlap in `sDecodeRead`.
  decoder.io.word := io.imem.resp.bits

  regFile.io.raddr1 := decoder.io.out.rs1
  regFile.io.raddr2 := decoder.io.out.rs2
  regFile.io.ren := (state === State.sDecodeRead) && io.imem.resp.valid
  regFile.io.wen := (state === State.sRetire) && wbValidReg
  regFile.io.waddr := decReg.rd
  regFile.io.wdata := wbDataReg
  regFile.io.predRaddr := decReg.mem.pred
  regFile.io.predWen := false.B
  regFile.io.predWaddr := 0.U
  regFile.io.predWdata := false.B

  intAlu.io.opType := decReg.opType
  intAlu.io.sat := decReg.sat
  intAlu.io.isAddi := decReg.useImm
  intAlu.io.rs1Data := rs1DataReg
  intAlu.io.rs2Data := rs2DataReg
  intAlu.io.imm := decReg.imm

  lsu.io.baseData := rs1DataReg
  lsu.io.rs2Data := rs2DataReg
  lsu.io.offset := decReg.mem.offset
  lsu.io.accessWidth := decReg.mem.accessWidth
  lsu.io.ext := decReg.mem.ext
  lsu.io.rdata := io.dmem.resp.bits.rdata

  private val doLsu = (decReg.func === FuncType.Lsu) && regFile.io.predRdata

  io.imem.req.valid := (state === State.sFetch) && regFile.io.ready
  io.imem.req.bits.addr := pc

  io.dmem.req.valid := state === State.sMemReq
  io.dmem.req.bits.isWrite := decReg.mem.isStore
  io.dmem.req.bits.space := decReg.mem.space
  io.dmem.req.bits.addr := memAddrReg
  io.dmem.req.bits.accessWidth := decReg.mem.accessWidth
  io.dmem.req.bits.cache := decReg.mem.cache
  io.dmem.req.bits.wdata := memValueReg

  io.retire.valid := state === State.sRetire
  io.retire.pc := pc
  io.retire.word := wordReg
  io.retire.wbValid := wbValidReg
  io.retire.wbAddr := decReg.rd
  io.retire.wbData := wbDataReg
  io.retire.memValid := memValidReg
  io.retire.memIsWrite := decReg.mem.isStore
  io.retire.memSpace := decReg.mem.space
  io.retire.memAddr := memAddrReg
  io.retire.memWidth := decReg.mem.accessWidth
  io.retire.memValue := memValueReg
  io.retire.memCache := decReg.mem.cache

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
        state := State.sRegRead
      }
    }
    is(State.sRegRead) {
      rs1DataReg := regFile.io.rdata1
      rs2DataReg := regFile.io.rdata2
      state := State.sExecute
    }
    is(State.sExecute) {
      when(doLsu) {
        memValidReg := true.B
        memAddrReg := lsu.io.effAddr
        memValueReg := lsu.io.storeData
        state := State.sMemReq
      }.otherwise {
        memValidReg := false.B
        wbValidReg := (decReg.func === FuncType.IntAlu) && decReg.wbEn
        wbDataReg := Mux(decReg.func === FuncType.IntAlu, intAlu.io.result, 0.U)
        state := State.sRetire
      }
    }
    is(State.sMemReq) {
      when(io.dmem.req.fire) {
        state := State.sMemWait
      }
    }
    is(State.sMemWait) {
      when(io.dmem.resp.valid) {
        when(!decReg.mem.isStore) {
          memValueReg := lsu.io.loadRaw
          wbDataReg := lsu.io.loadData
          wbValidReg := decReg.wbEn
        }.otherwise {
          wbValidReg := false.B
        }
        state := State.sRetire
      }
    }
    is(State.sRetire) {
      pc := pc + IsaConstants.InstrBytes.U
      state := State.sFetch
    }
  }
}

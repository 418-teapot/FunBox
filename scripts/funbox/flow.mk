FUNBOX_MILL ?= mill

# A real file target: phony would rebuild the FPGA on every run.
FUNBOX_ISA_INPUTS := Cargo.toml Cargo.lock isa/Cargo.toml \
	$(shell find isa/src -name '*.rs')

FUNBOX_RTL := out/funbox/verilog.dest/FunBox.sv
FUNBOX_RTL_INPUTS := build.mill .mill-jvm-version \
	$(FUNBOX_ISA_INPUTS) \
	$(shell find funbox/src -name '*.scala')

FUNBOX_CORE_RTL := out/funbox/coreVerilog.dest/Core.sv
FUNBOX_CORE_RTL_INPUTS := build.mill .mill-jvm-version \
	$(FUNBOX_ISA_INPUTS) \
	funbox/src/FunBox.scala \
	$(shell find funbox/src/isa funbox/src/core -name '*.scala')

.PHONY: funbox funbox-core funbox-test funbox-format funbox-check funbox-clean

funbox: $(FUNBOX_RTL) $(FUNBOX_CORE_RTL)

funbox-core: $(FUNBOX_CORE_RTL)

$(FUNBOX_RTL): $(FUNBOX_RTL_INPUTS)
	$(FUNBOX_MILL) funbox.verilog

$(FUNBOX_CORE_RTL): $(FUNBOX_CORE_RTL_INPUTS)
	$(FUNBOX_MILL) funbox.coreVerilog

funbox-test:
	$(FUNBOX_MILL) funbox.test

funbox-format:
	$(FUNBOX_MILL) funbox.reformat
	$(FUNBOX_MILL) funbox.test.reformat

funbox-check:
	$(FUNBOX_MILL) funbox.checkFormat
	$(FUNBOX_MILL) funbox.test.checkFormat

funbox-clean:
	$(FUNBOX_MILL) clean

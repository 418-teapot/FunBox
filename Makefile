ifeq ($(shell uname -s),Darwin)
COURSIER_ROOT ?= $(HOME)/Library/Caches/Coursier
PDK_ROOT ?= $(HOME)/Library/Caches/FunBox/pdk
else
COURSIER_ROOT ?= $(or $(XDG_CACHE_HOME),$(HOME)/.cache)/coursier
PDK_ROOT ?= $(or $(XDG_CACHE_HOME),$(HOME)/.cache)/funbox/pdk
endif

FLOWS := funbox rust fpga asic tools lit

FPGA_TOOL_TARGETS := fpga fpga-synth fpga-pnr fpga-bitstream \
	fpga-program fpga-check
ASIC_TOOL_TARGETS := asic asic-pdk asic-synth asic-sta asic-pnr asic-check

AVAILABLE_BOARDS := $(notdir $(wildcard boards/*))
AVAILABLE_PDKS := $(notdir $(wildcard pdks/*))

.DEFAULT_GOAL := all

.PHONY: all build test check format clean expunge docs docs-clean

all: check build test
build: funbox rust $(if $(BOARD),fpga) $(if $(PDK),asic)
test: funbox-test rust-test tools-test lit-test
check: funbox-check rust-check tools-check $(if $(BOARD),fpga-check) $(if $(PDK),asic-check)
format: funbox-format rust-format tools-format
clean: funbox-clean rust-clean fpga-clean asic-clean lit-clean docs-clean

docs:
	$(RUST_CARGO) run -p isa --bin fun-isa-doc -- -o out/docs/isa-reference.md

docs-clean:
	rm -rf -- out/docs

expunge: clean
	rm -rf -- "$(COURSIER_ROOT)" "$(PDK_ROOT)"

ifneq ($(filter $(FPGA_TOOL_TARGETS),$(MAKECMDGOALS)),)
ifeq ($(strip $(BOARD)),)
$(error BOARD required, e.g. make fpga-bitstream BOARD=tang-primer-25k)
endif
endif

ifneq ($(strip $(BOARD)),)
ifeq ($(wildcard boards/$(BOARD)/board.mk),)
$(error unknown BOARD '$(BOARD)', available: $(AVAILABLE_BOARDS))
endif
endif

ifneq ($(filter $(ASIC_TOOL_TARGETS),$(MAKECMDGOALS)),)
ifeq ($(strip $(PDK)),)
$(error PDK required, e.g. make asic-sta PDK=ics55-9t-svt)
endif
endif

ifneq ($(strip $(PDK)),)
ifeq ($(wildcard pdks/$(PDK)/pdk.mk),)
$(error unknown PDK '$(PDK)', available: $(AVAILABLE_PDKS))
endif
endif

include $(addsuffix /flow.mk,$(addprefix scripts/,$(FLOWS)))

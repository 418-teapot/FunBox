ASIC_PYTHON ?= uv run python

.PHONY: asic-clean

asic-clean:
	rm -rf -- out/asic

ifneq ($(strip $(PDK)),)

include pdks/$(PDK)/pdk.mk

ASIC_PDK_DIR := pdks/$(PDK)
ASIC_OUT_DIR := out/asic/$(PDK)

.PHONY: asic-check

asic-check: asic-sta

include scripts/asic/$(ASIC_FLOW).mk

endif

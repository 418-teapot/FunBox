EMU_CARGO ?= cargo
EMU_MANIFEST := emu/Cargo.toml
EMU_TARGET_DIR := out/cargo
EMU_BIN := $(EMU_TARGET_DIR)/debug/fun-emu

.PHONY: emu emu-test emu-check emu-format emu-clean

emu: $(FUNBOX_CORE_RTL)
	$(EMU_CARGO) build --manifest-path $(EMU_MANIFEST) --target-dir $(EMU_TARGET_DIR)

emu-test: $(FUNBOX_CORE_RTL)
	$(EMU_CARGO) test --manifest-path $(EMU_MANIFEST) --target-dir $(EMU_TARGET_DIR)

emu-check: $(FUNBOX_CORE_RTL)
	$(EMU_CARGO) fmt --manifest-path $(EMU_MANIFEST) --check
	$(EMU_CARGO) clippy --manifest-path $(EMU_MANIFEST) --target-dir $(EMU_TARGET_DIR) --all-targets --all-features

emu-format:
	$(EMU_CARGO) fmt --manifest-path $(EMU_MANIFEST)

emu-clean:
	$(EMU_CARGO) clean --manifest-path $(EMU_MANIFEST) --target-dir $(EMU_TARGET_DIR) -p emu
	rm -rf -- out/emu $(EMU_BIN)

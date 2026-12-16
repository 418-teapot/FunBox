RUST_CARGO ?= cargo

.PHONY: rust rust-test rust-format rust-check rust-clean

rust: $(FUNBOX_CORE_RTL)
	$(RUST_CARGO) build --workspace

rust-test: $(FUNBOX_CORE_RTL)
	$(RUST_CARGO) test --workspace

rust-format:
	$(RUST_CARGO) fmt --all

rust-check: $(FUNBOX_CORE_RTL)
	$(RUST_CARGO) fmt --all --check
	$(RUST_CARGO) clippy --workspace --all-targets --all-features

rust-clean:
	$(RUST_CARGO) clean
	rm -rf -- out/emu

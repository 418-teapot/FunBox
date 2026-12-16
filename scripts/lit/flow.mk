# Paths to the LLVM toolchain used by the lit corpora.
LIT ?= lit
FILECHECK ?= FileCheck
NOT ?= not

LIT_SUITES := isa/tests iss/tests emu/tests

.PHONY: lit-test lit-check lit-clean

lit-test: rust emu lit-check
	FILECHECK='$(FILECHECK)' NOT='$(NOT)' $(LIT) $(LIT_SUITES)

lit-check:
	@command -v '$(LIT)' >/dev/null 2>&1 || \
		{ echo >&2 "missing lit: '$(LIT)' (set LIT)"; exit 1; }
	@command -v '$(FILECHECK)' >/dev/null 2>&1 || \
		{ echo >&2 "missing FileCheck: '$(FILECHECK)' (set FILECHECK)"; \
		exit 1; }
	@command -v '$(NOT)' >/dev/null 2>&1 || \
		{ echo >&2 "missing not: '$(NOT)' (set NOT)"; exit 1; }

lit-clean:
	rm -rf -- out/lit

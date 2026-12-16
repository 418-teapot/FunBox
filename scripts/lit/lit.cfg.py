"""Shared lit configuration for the assembler and simulator suites."""

import os

import lit.formats

_here = os.path.dirname(os.path.abspath(__file__))
_root = os.path.dirname(os.path.dirname(_here))

# Cargo resolves a relative CARGO_TARGET_DIR against the invoking directory,
# so it is resolved against the workspace root here.
_target = os.environ.get("CARGO_TARGET_DIR") or os.path.join(
    _root, "out", "cargo"
)
if not os.path.isabs(_target):
    _target = os.path.join(_root, _target)
_bin = os.path.join(_target, "debug")

_filecheck = os.environ.get("FILECHECK", "FileCheck")
_not = os.environ.get("NOT", "not")

config.test_format = lit.formats.ShTest(execute_external=False)
# `.s` files are tests; `.asm` files are inputs handed to the tools.
config.suffixes = [".s"]

config.test_exec_root = os.path.join(_root, "out", "lit", config.name)

config.substitutions.extend(
    [
        ("%fun-as", os.path.join(_bin, "fun-as")),
        ("%fun-disasm", os.path.join(_bin, "fun-disasm")),
        ("%fun-iss", os.path.join(_bin, "fun-iss")),
        ("%fun-emu", os.path.join(_bin, "fun-emu")),
        ("%FileCheck", _filecheck),
        ("%not", _not),
    ]
)

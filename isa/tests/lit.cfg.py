import os

_here = os.path.dirname(os.path.abspath(__file__))
_root = os.path.dirname(os.path.dirname(_here))

config.name = "isa"

lit_config.load_config(
    config, os.path.join(_root, "scripts", "lit", "lit.cfg.py")
)

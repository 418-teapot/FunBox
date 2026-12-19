"""Unit tests for the Yosys + OpenSTA terminal report."""

import contextlib
import io
import json
import tempfile
import unittest
from pathlib import Path

from rich.console import Console
from sta_report import build_snapshot, main, render_report

SAMPLE_STAT = {
    "design": {
        "num_cells": 102,
        "area": 288.0,
        "sequential_area": 72.0,
        "num_cells_by_type": {
            "NAND2X1_9TSVT": 60,
            "AOI21X1_9TSVT": 20,
            "EDFFQX0P5_9TSVT": 18,
            "DFFQX0P5_9TSVT": 2,
            "mem_64x64": 2,
        },
    }
}

SAMPLE_SS_MET = """\
OpenSTA 3.1.0
=== CORNER: ss_v1p08_125c ===
Warning 198: synth.v line 10, module mem_64x64 not found.
=== CLOCK_MIN_PERIOD_REG2REG ===
clock period_min = 4.50 fmax = 222.22
=== CLOCK_MIN_PERIOD_ALL ===
clock period_min = 4.50 fmax = 222.22
=== SETUP_SUMMARY ===
wns max 0.0000
tns max 0.0000
worst slack max 0.5000
=== HOLD_SUMMARY ===
wns min 0.0000
tns min 0.0000
worst slack min 0.2447
=== CRITICAL_PATH_MAX ===
Startpoint: _100_ (rising edge-triggered flip-flop clocked by clock)
Endpoint: _200_ (rising edge-triggered flip-flop clocked by clock)
Fanout       Cap      Slew     Delay      Time   Description
---------------------------------------------------------------------
     6    0.0088    0.1700    0.2744    0.2744 ^ _100_/Q (EDFFQX0P5_9TSVT)
    12    0.0103    0.0232   -0.0399    0.3493 ^ _101_/Y (BUFX4_9TSVT)
     2    0.0020    0.0400    0.1000    0.4493 ^ _102_/Y (AOI21X1_9TSVT)
                                        4.2168   data arrival time
                                        4.7168   data required time
---------------------------------------------------------------------
                                        4.7168   data required time
                                       -4.2168   data arrival time
---------------------------------------------------------------------
                                        0.5000   slack (MET)
"""

SAMPLE_FF_MET = """\
OpenSTA 3.1.0
=== CORNER: ff_v1p32_-40c ===
=== CLOCK_MIN_PERIOD_REG2REG ===
clock period_min = 2.00 fmax = 500.00
=== CLOCK_MIN_PERIOD_ALL ===
clock period_min = 2.10 fmax = 476.19
=== SETUP_SUMMARY ===
wns max 0.0000
tns max 0.0000
worst slack max 2.9000
=== HOLD_SUMMARY ===
wns min 0.0000
tns min 0.0000
worst slack min 0.0867
=== CRITICAL_PATH_MAX ===
Startpoint: io_in (input port clocked by clock)
Endpoint: _200_ (rising edge-triggered flip-flop clocked by clock)
                                        2.0000   data arrival time
                                        4.9000   data required time
                                        2.9000   slack (MET)
"""

SAMPLE_SS_VIOLATED = SAMPLE_SS_MET.replace(
    "worst slack max 0.5000", "worst slack max -0.9763"
).replace("0.5000   slack (MET)", "-0.9763   slack (VIOLATED)")

SAMPLE_HOLD_VIOLATED = SAMPLE_FF_MET.replace(
    "worst slack min 0.0867", "worst slack min -0.0200"
)


def render(snapshot, *, width=100) -> str:
    output = io.StringIO()
    console = Console(
        file=output,
        width=width,
        height=200,
        color_system=None,
        force_terminal=False,
        legacy_windows=False,
    )
    render_report(console, snapshot)
    return output.getvalue()


class SnapshotTests(unittest.TestCase):
    def test_area_counts_exclude_blackboxes_and_compute_ge(self):
        snapshot = build_snapshot(
            SAMPLE_STAT,
            [("ss_v1p08_125c", SAMPLE_SS_MET)],
            nand2_area_um2=1.44,
            signoff_corner="ss_v1p08_125c",
            blackbox_modules=("mem_64x64",),
        )

        self.assertIsNotNone(snapshot.area)
        area = snapshot.area
        self.assertEqual(area.total_cells, 100)
        self.assertEqual(area.sequential_cells, 20)
        self.assertEqual(area.combinational_cells, 80)
        self.assertEqual(area.blackboxes, (("mem_64x64", 2),))
        self.assertAlmostEqual(area.combinational_area_um2, 216.0)
        self.assertAlmostEqual(area.equivalent_gates, 200.0)

    def test_passing_multicorner_snapshot_extracts_path_and_warnings(self):
        snapshot = build_snapshot(
            SAMPLE_STAT,
            [
                ("ss_v1p08_125c", SAMPLE_SS_MET),
                ("ff_v1p32_-40c", SAMPLE_FF_MET),
            ],
            clock_hz=200_000_000,
            signoff_corner="ss_v1p08_125c",
        )

        self.assertEqual(snapshot.sta_status, "SUCCESS")
        self.assertEqual(snapshot.timing_status, "PASS")
        self.assertEqual(snapshot.warning_count, 1)
        self.assertEqual(snapshot.error_count, 0)
        self.assertAlmostEqual(snapshot.target_mhz, 200.0)

        ss = snapshot.corners[0]
        self.assertTrue(ss.is_signoff)
        self.assertAlmostEqual(ss.reg2reg_fmax_mhz, 222.22)
        self.assertAlmostEqual(ss.setup_worst_slack_ns, 0.5)
        self.assertAlmostEqual(ss.hold_worst_slack_ns, 0.2447)
        self.assertIsNotNone(ss.critical_path)
        self.assertAlmostEqual(ss.critical_path.arrival_ns, 4.2168)
        self.assertAlmostEqual(ss.critical_path.required_ns, 4.7168)
        self.assertEqual(ss.critical_path.stage_count, 3)
        self.assertEqual(ss.critical_path.max_fanout, 12)

    def test_setup_or_hold_violation_fails_timing_gate(self):
        setup_fail = build_snapshot(
            SAMPLE_STAT,
            [("ss_v1p08_125c", SAMPLE_SS_VIOLATED)],
            signoff_corner="ss_v1p08_125c",
        )
        hold_fail = build_snapshot(
            SAMPLE_STAT,
            [
                ("ss_v1p08_125c", SAMPLE_SS_MET),
                ("ff_v1p32_-40c", SAMPLE_HOLD_VIOLATED),
            ],
            signoff_corner="ss_v1p08_125c",
        )

        self.assertEqual(setup_fail.timing_status, "FAIL")
        self.assertEqual(hold_fail.timing_status, "FAIL")

    def test_sta_error_marks_sta_failed(self):
        snapshot = build_snapshot(
            SAMPLE_STAT,
            [("ss_v1p08_125c", "Error: constraints.sdc, 8 invalid command\n")],
            signoff_corner="ss_v1p08_125c",
        )

        self.assertEqual(snapshot.sta_status, "FAILED")
        self.assertEqual(snapshot.timing_status, "FAIL")
        self.assertEqual(snapshot.error_count, 1)

    def test_gated_latch_is_sequential_and_nonfinite_nand2_is_none(self):
        stat = {
            "design": {
                "num_cells": 3,
                "area": 10.0,
                "sequential_area": 5.4,
                "num_cells_by_type": {
                    "GLATQX0P5_9TSVT": 1,
                    "NAND2X1_9TSVT": 2,
                },
            }
        }
        snapshot = build_snapshot(
            stat,
            [("ss_v1p08_125c", SAMPLE_SS_MET)],
            nand2_area_um2=float("nan"),
        )
        self.assertEqual(snapshot.area.sequential_cells, 1)
        self.assertEqual(snapshot.area.combinational_cells, 2)
        self.assertIsNone(snapshot.area.equivalent_gates)


class RenderingAndCliTests(unittest.TestCase):
    def run_cli(self, *args: str) -> tuple[int, str, str]:
        stdout, stderr = io.StringIO(), io.StringIO()
        with (
            contextlib.redirect_stdout(stdout),
            contextlib.redirect_stderr(stderr),
        ):
            code = main([*args, "--width", "100"])
        return code, stdout.getvalue(), stderr.getvalue()

    def test_render_includes_all_sections(self):
        snapshot = build_snapshot(
            SAMPLE_STAT,
            [
                ("ss_v1p08_125c", SAMPLE_SS_MET),
                ("ff_v1p32_-40c", SAMPLE_FF_MET),
            ],
            pdk="ics55-9t-svt",
            library="ICS55 9T SVT",
            top="Core",
            clock_hz=100_000_000,
            nand2_area_um2=1.44,
            signoff_corner="ss_v1p08_125c",
            blackbox_modules=("mem_64x64",),
            stat_path="out/asic/ics55-9t-svt/stat.json",
            sta_paths=[("ss_v1p08_125c", "out/asic/ics55-9t-svt/sta_ss.rpt")],
        )

        output = render(snapshot)
        for expected in (
            "ASIC Pre-Layout Synthesis & STA",
            "ICS55 9T SVT",
            "ss_v1p08_125c *",
            "222.22 MHz",
            "200 GE",
            "mem_64x64 x 2",
            "Critical Path (ss_v1p08_125c)",
            "Warnings (1)",
        ):
            self.assertIn(expected, output)

    def test_cli_exits_zero_on_pass_and_one_on_timing_fail(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            stat = root / "stat.json"
            ss_met = root / "ss_met.rpt"
            ss_violated = root / "ss_violated.rpt"
            stat.write_text(json.dumps(SAMPLE_STAT), encoding="utf-8")
            ss_met.write_text(SAMPLE_SS_MET, encoding="utf-8")
            ss_violated.write_text(SAMPLE_SS_VIOLATED, encoding="utf-8")

            code, stdout, stderr = self.run_cli(
                "--stat",
                str(stat),
                "--sta",
                f"ss_v1p08_125c={ss_met}",
                "--signoff-corner",
                "ss_v1p08_125c",
                "--nand2-area",
                "1.44",
            )
            self.assertEqual(code, 0, stderr)
            self.assertIn("PASS", stdout)

            code, stdout, stderr = self.run_cli(
                "--stat",
                str(stat),
                "--sta",
                f"ss_v1p08_125c={ss_violated}",
                "--signoff-corner",
                "ss_v1p08_125c",
            )
            self.assertEqual(code, 1)
            self.assertIn("FAIL", stdout)
            self.assertIn("error:", stderr)

    def test_cli_exits_two_on_missing_or_invalid_stat(self):
        code, stdout, stderr = self.run_cli("--stat", "/nonexistent/stat.json")
        self.assertEqual(code, 2)
        self.assertEqual(stdout, "")
        self.assertIn("cannot read", stderr)

        with tempfile.TemporaryDirectory() as directory:
            bad = Path(directory) / "bad.json"
            bad.write_text("{bad", encoding="utf-8")
            code, stdout, stderr = self.run_cli("--stat", str(bad))
            self.assertEqual(code, 2)
            self.assertEqual(stdout, "")
            self.assertIn("not valid JSON", stderr)

    def test_cli_gates_missing_sta_empty_sta_and_unmapped_memories(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            stat = root / "stat.json"
            stat.write_text(json.dumps(SAMPLE_STAT), encoding="utf-8")

            code, stdout, stderr = self.run_cli("--stat", str(stat))
            self.assertEqual(code, 1)
            self.assertIn("UNKNOWN", stdout)
            self.assertIn("STA UNKNOWN", stderr)

            code, stdout, stderr = self.run_cli(
                "--stat",
                str(stat),
                "--sta",
                f"ss={root / 'missing.rpt'}",
            )
            self.assertEqual(code, 2)
            self.assertEqual(stdout, "")
            self.assertIn("cannot read", stderr)

            unmapped = {
                "design": {
                    **SAMPLE_STAT["design"],
                    "num_memories": 1,
                }
            }
            unmapped_stat = root / "unmapped.json"
            ss_met = root / "ss_met.rpt"
            unmapped_stat.write_text(json.dumps(unmapped), encoding="utf-8")
            ss_met.write_text(SAMPLE_SS_MET, encoding="utf-8")
            code, stdout, stderr = self.run_cli(
                "--stat",
                str(unmapped_stat),
                "--sta",
                f"ss_v1p08_125c={ss_met}",
            )
            self.assertEqual(code, 1)
            self.assertIn("Unmapped memories", stdout)
            self.assertIn("1 unmapped memory(ies)", stderr)


if __name__ == "__main__":
    unittest.main()

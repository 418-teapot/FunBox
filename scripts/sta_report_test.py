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

    def test_multi_path_group_picks_worst_slack_without_mixing_fields(self):
        report = """\
=== CORNER: ss_v1p08_125c ===
=== CLOCK_MIN_PERIOD_REG2REG ===
clock period_min = 4.95 fmax = 201.90
=== CLOCK_MIN_PERIOD_ALL ===
clock period_min = 4.95 fmax = 201.90
=== SETUP_SUMMARY ===
wns max 0.0000
tns max 0.0000
worst slack max 0.0470
=== HOLD_SUMMARY ===
wns min 0.0000
tns min 0.0000
worst slack min 0.2600
=== CRITICAL_PATH_MAX ===
Startpoint: regFile.mem_ext.gen_entry[51].u_cg_lat
            (negative level-sensitive latch clocked by clock)
Endpoint: regFile.mem_ext.gen_entry[51].gen_grp[2].u_cg_and
          (rising clock gating-check end-point clocked by clock)
Path Group: gated clock
Path Type: max

Fanout       Cap      Slew     Delay      Time   Description
---------------------------------------------------------------------
     4    0.0657    0.6602    0.6557    3.8162 ^ u_cg_lat/Q (LATNQX1_9TSVT)
                                        3.8255   data arrival time
                                        5.4479   data required time
                                        1.6224   slack (MET)


Startpoint: _27096_ (rising edge-triggered flip-flop clocked by clock)
Endpoint: _26814_ (rising edge-triggered flip-flop clocked by clock)
Path Group: clock
Path Type: max

Fanout       Cap      Slew     Delay      Time   Description
---------------------------------------------------------------------
     5    0.0280    0.3845    0.4860    1.1520 v _27096_/Q (EDFFQX0P5_9TSVT)
    10    0.0279    0.3480    0.4212    1.5747 ^ _19743_/Y (CLKNAND2X1_9TSVT)
                                        4.9000   data arrival time
                                        4.9470   data required time
                                        0.0470   slack (MET)
=== DRV_VIOLATIONS ===
=== CLOCK_SKEW ===
Clock clock
 0.7580 source latency u_dff/CK ^
-0.6668 target latency _26819_/CK ^
 0.0000 CRPR
--------------
 0.0912 setup skew

Clock clock
 0.6640 source latency _27113_/CK ^
-0.7582 target latency u_dff/CK ^
 0.0000 CRPR
--------------
-0.0942 hold skew
=== POWER_SUMMARY ===
Group                  Internal  Switching    Leakage      Total
                          Power      Power      Power      Power (Watts)
----------------------------------------------------------------
Sequential           1.2960e-03 3.0978e-04 8.3096e-06 1.6141e-03  24.2%
Combinational        5.9175e-04 1.8904e-03 8.7617e-06 2.4909e-03  37.3%
Clock                1.3757e-03 1.1911e-03 7.6917e-06 2.5745e-03  38.5%
----------------------------------------------------------------
Total                3.2635e-03 3.3912e-03 2.4762e-05 6.6795e-03 100.0%
"""
        snapshot = build_snapshot(
            SAMPLE_STAT,
            [("ss_v1p08_125c", report)],
            signoff_corner="ss_v1p08_125c",
        )
        corner = snapshot.corners[0]
        self.assertIsNotNone(corner.critical_path)
        self.assertEqual(corner.critical_path.path_group, "clock")
        self.assertIn("_27096_", corner.critical_path.startpoint)
        self.assertAlmostEqual(corner.critical_path.arrival_ns, 4.9)
        self.assertAlmostEqual(corner.critical_path.required_ns, 4.947)
        self.assertAlmostEqual(corner.critical_path.slack_ns, 0.047)
        self.assertEqual(corner.critical_path.stage_count, 2)
        self.assertEqual(corner.critical_path.max_fanout, 10)

        self.assertIsNotNone(corner.clock_gating_path)
        self.assertEqual(corner.clock_gating_path.path_group, "gated clock")
        self.assertAlmostEqual(corner.clock_gating_path.slack_ns, 1.6224)

        self.assertIsNotNone(corner.drv)
        self.assertEqual(corner.drv.total, 0)
        self.assertEqual(snapshot.drv_status, "PASS")

        self.assertIsNotNone(corner.clock_skew)
        self.assertAlmostEqual(corner.clock_skew.setup_skew_ns, 0.0912)
        self.assertAlmostEqual(corner.clock_skew.hold_skew_ns, -0.0942)
        self.assertAlmostEqual(corner.clock_skew.worst_abs_ns, 0.0942)

        self.assertIsNotNone(corner.power)
        self.assertAlmostEqual(corner.power.total_w, 6.6795e-3)
        self.assertAlmostEqual(corner.power.leakage_w, 2.4762e-5)

        output = render(snapshot, width=80)
        for expected in (
            "DRV status",
            "PASS (0)",
            "Power Summary (estimated)",
            "6.68",
            "24.76",
            "38.5",
            "75.0%",
            "25.0%",
            "Path group",
            "Clock-gating",
            "+1.622 ns (gated clock)",
            "Clock skew",
            "setup +0.091 ns, hold -0.094 ns",
            "Hold TNS",
        ):
            self.assertIn(expected, output)

    def test_drv_violations_fail_hard_gate(self):
        report = (
            SAMPLE_SS_MET
            + """\
=== DRV_VIOLATIONS ===
max slew

Pin                                      Limit      Slew     Slack
------------------------------------------------------------------
_5000_/Y                              5.00e-01  5.20e-01 -2.00e-02 (VIOLATED)

max capacitance

Pin                                      Limit       Cap     Slack
------------------------------------------------------------------
_19222_/Y                               0.0721    0.0737   -0.0016 (VIOLATED)
_13506_/Y                               0.0198    0.0213   -0.0015 (VIOLATED)

max fanout

Pin                                      Limit    Fanout     Slack
------------------------------------------------------------------
_17586_/Y                                   16        17           (VIOLATED)
_9999_/Y                                    16        18        -2 (VIOLATED)
unusual_format_pin  extra  col  (VIOLATED)
"""
        )
        snapshot = build_snapshot(
            SAMPLE_STAT,
            [("ss_v1p08_125c", report)],
            signoff_corner="ss_v1p08_125c",
        )
        self.assertEqual(snapshot.timing_status, "PASS")
        self.assertEqual(snapshot.drv_status, "FAIL")
        self.assertEqual(snapshot.drv_violation_count, 6)
        self.assertEqual(snapshot.corners[0].result, "FAIL")
        drv = snapshot.corners[0].drv
        self.assertIsNotNone(drv)
        self.assertEqual(drv.max_slew, 1)
        self.assertEqual(drv.max_capacitance, 2)
        self.assertEqual(drv.max_fanout, 3)

        output = render(snapshot, width=120)
        self.assertIn("DRV Violations (6)", output)
        self.assertIn("max_slew=1, max_cap=2, max_fanout=3", output)
        self.assertIn("max_slew _5000_/Y: 0.5200 > 0.5000 (-0.0200)", output)
        self.assertIn("max_fanout _9999_/Y: 18 > 16 (-2)", output)
        self.assertIn("max_fanout _17586_/Y: 17 > 16 (-1)", output)
        self.assertIn("… and 1 more", output)

    def test_openroad_diagnostics_and_multi_clock_skew(self):
        report = (
            "[WARNING ORD-2001] LEF macro BENCX0P5_9TSVT pin MET1 missing.\n"
            "[WARNING STA-1212] Clock latency exceeds period.\n"
            "[ERROR STA-2141] Failed to link cell.\n"
            + SAMPLE_SS_MET
            + "=== CLOCK_SKEW ===\n"
            + " 0.0912 setup skew\n"
            + " 0.0300 setup skew\n"
            + "-0.0200 hold skew\n"
            + "-0.0942 hold skew\n"
        )
        snapshot = build_snapshot(
            SAMPLE_STAT,
            [("ss_v1p08_125c", report)],
            signoff_corner="ss_v1p08_125c",
        )
        self.assertEqual(snapshot.sta_status, "FAILED")
        self.assertEqual(snapshot.error_count, 1)
        self.assertIn(
            "STA-2141: Failed to link cell.", snapshot.corners[0].errors
        )
        # 1 Warning from SAMPLE_SS_MET + 1 STA-1212; ORD-2001 is filtered.
        self.assertEqual(snapshot.warning_count, 2)
        self.assertIn(
            "STA-1212: Clock latency exceeds period.",
            snapshot.corners[0].warnings,
        )
        skew = snapshot.corners[0].clock_skew
        self.assertIsNotNone(skew)
        self.assertAlmostEqual(skew.setup_skew_ns, 0.0912)
        self.assertAlmostEqual(skew.hold_skew_ns, -0.0942)

    def test_pnr_log_and_drc_parsing(self):
        pnr_log = """\
[INFO IFP-0102] Core area: 139501.440 um^2
=== PNR_AREA ===
Design area 81579 um^2 58% utilization.
Units:                1000
Die area:                 ( 0 0 ) ( 394408 394408 )
Total wire length = 689563 um.
Total number of vias = 176253.
Total wire length = 683716 um.
Total number of vias = 184660.
"""
        snapshot = build_snapshot(
            SAMPLE_STAT,
            [("ss_v1p08_125c", SAMPLE_SS_MET)],
            signoff_corner="ss_v1p08_125c",
            pnr_log_text=pnr_log,
            drc_text="",
        )
        self.assertIsNotNone(snapshot.physical)
        self.assertAlmostEqual(snapshot.physical.die_width_um, 394.408)
        self.assertAlmostEqual(snapshot.physical.core_area_um2, 139501.44)
        self.assertAlmostEqual(snapshot.physical.design_area_um2, 81579.0)
        self.assertAlmostEqual(snapshot.physical.utilization_pct, 58.0)
        self.assertAlmostEqual(snapshot.physical.wirelength_um, 683716.0)
        self.assertEqual(snapshot.physical.via_count, 184660)
        self.assertEqual(snapshot.physical.drc_violations, 0)
        self.assertEqual(snapshot.drc_status, "PASS")

        output = render(snapshot, width=120)
        for expected in (
            "Physical Layout Summary",
            "394.41 x 394.41 μm",
            "58.0% utilization",
            "683,716 μm",
            "184,660 vias",
            "DRC violations",
        ):
            self.assertIn(expected, output)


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

    def test_cli_gates_drv_and_drc_violations(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            stat = root / "stat.json"
            ss = root / "ss.rpt"
            pnr_log = root / "pnr.log"
            drc = root / "pnr_drc.rpt"
            stat.write_text(json.dumps(SAMPLE_STAT), encoding="utf-8")
            ss.write_text(
                SAMPLE_SS_MET
                + "=== DRV_VIOLATIONS ===\n"
                + "max capacitance\n"
                + "_1_/Y 0.02 0.03 -0.01 (VIOLATED)\n",
                encoding="utf-8",
            )
            pnr_log.write_text(
                "Design area 81579 um^2 58% utilization.\n",
                encoding="utf-8",
            )
            drc.write_text(
                "  violation type: Metal Spacing\n  violation type: Short\n",
                encoding="utf-8",
            )

            code, stdout, stderr = self.run_cli(
                "--stat",
                str(stat),
                "--sta",
                f"ss_v1p08_125c={ss}",
                "--pnr-log",
                str(pnr_log),
                "--drc",
                str(drc),
                "--signoff-corner",
                "ss_v1p08_125c",
            )
            self.assertEqual(code, 1)
            self.assertIn("Physical Layout Summary", stdout)
            self.assertIn("1 DRV violation(s)", stderr)
            self.assertIn("2 DRC violation(s)", stderr)


if __name__ == "__main__":
    unittest.main()

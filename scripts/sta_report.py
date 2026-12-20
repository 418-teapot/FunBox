"""Render Yosys + OpenSTA timing/area reports; exit 1 on gate failure."""

from __future__ import annotations

import argparse
import json
import math
import re
import sys
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from rich import box
from rich.console import Console
from rich.panel import Panel
from rich.table import Table
from rich.text import Text

MISSING = "—"
SEQ_CELL_RE = re.compile(r"^[A-Z]*(?:DFF|LAT)")
SECTION_RE = re.compile(r"^===\s*([A-Z0-9_]+)(?::\s*(.+?))?\s*===\s*$")
PERIOD_FMAX_RE = re.compile(
    r"^\s*\S+\s+period_min\s*=\s*([+-]?\d+(?:\.\d+)?)\s+"
    r"fmax\s*=\s*([+-]?\d+(?:\.\d+)?)\s*$"
)
METRIC_RE = re.compile(
    r"^\s*(wns|tns|worst slack)\s+(max|min)\s+([+-]?\d+(?:\.\d+)?)\s*$"
)
STARTPOINT_RE = re.compile(r"^\s*Startpoint:\s*(.+?)\s*$")
ENDPOINT_RE = re.compile(r"^\s*Endpoint:\s*(.+?)\s*$")
PATH_GROUP_RE = re.compile(r"^\s*Path Group:\s*(.+?)\s*$")
ARRIVAL_RE = re.compile(r"^\s*([+-]?\d+(?:\.\d+)?)\s+data arrival time\s*$")
REQUIRED_RE = re.compile(r"^\s*([+-]?\d+(?:\.\d+)?)\s+data required time\s*$")
SLACK_RE = re.compile(
    r"^\s*([+-]?\d+(?:\.\d+)?)\s+slack\s+\((?:MET|VIOLATED)\)\s*$"
)
STAGE_LINE_RE = re.compile(
    r"^\s*(\d+)\s+[+-]?\d+(?:\.\d+)?\s+[+-]?\d+(?:\.\d+)?\s+"
    r"[+-]?\d+(?:\.\d+)?\s+[+-]?\d+(?:\.\d+)?\s+[\^v]\s+\S+\s+\(([^)]+)\)\s*$"
)
DRV_HEADER_RE = re.compile(
    r"^\s*max\s+(slew|transition|capacitance|fanout)\s*$", re.IGNORECASE
)
DRV_VIOLATOR_RE = re.compile(
    r"^\s*(\S+)\s+([+-]?\d+(?:\.\d+)?(?:e[+-]?\d+)?)\s+"
    r"([+-]?\d+(?:\.\d+)?(?:e[+-]?\d+)?)"
    r"(?:\s+([+-]?\d+(?:\.\d+)?(?:e[+-]?\d+)?))?\s+\(VIOLATED\)\s*$",
    re.IGNORECASE,
)
DRV_FALLBACK_RE = re.compile(r"\(VIOLATED\)", re.IGNORECASE)
DRV_CHECK_ORDER = {"max_slew": 0, "max_capacitance": 1, "max_fanout": 2}
CLOCK_SKEW_RE = re.compile(
    r"^\s*([+-]?\d+(?:\.\d+)?)\s+(setup|hold)\s+skew\s*$"
)
POWER_ROW_RE = re.compile(
    r"^\s*(Sequential|Combinational|Clock|Total)\s+"
    r"([+-]?\d+(?:\.\d+)?(?:e[+-]?\d+)?)\s+"
    r"([+-]?\d+(?:\.\d+)?(?:e[+-]?\d+)?)\s+"
    r"([+-]?\d+(?:\.\d+)?(?:e[+-]?\d+)?)\s+"
    r"([+-]?\d+(?:\.\d+)?(?:e[+-]?\d+)?)"
    r"(?:\s+\d+(?:\.\d+)?%)?\s*$",
    re.IGNORECASE,
)
PNR_UNITS_RE = re.compile(r"^\s*Units:\s*(\d+)\s*$")
PNR_DIE_AREA_RE = re.compile(
    r"^\s*Die area:\s*\(\s*(-?\d+)\s+(-?\d+)\s*\)\s*"
    r"\(\s*(-?\d+)\s+(-?\d+)\s*\)\s*$"
)
PNR_CORE_AREA_RE = re.compile(r"Core area:\s*([0-9]+(?:\.[0-9]+)?)\s*um\^2")
PNR_DESIGN_AREA_RE = re.compile(
    r"^\s*Design area\s+([0-9]+(?:\.[0-9]+)?)\s*um\^2\s+"
    r"([0-9]+(?:\.[0-9]+)?)%\s+utilization\.\s*$"
)
PNR_WIRELENGTH_RE = re.compile(
    r"^\s*Total wire length\s*=\s*([0-9]+(?:\.[0-9]+)?)\s*um\.\s*$"
)
PNR_VIAS_RE = re.compile(r"^\s*Total number of vias\s*=\s*(\d+)\.\s*$")
DRC_VIOLATION_RE = re.compile(r"^\s*violation type:", re.IGNORECASE)
WARNING_RE = re.compile(r"^\s*Warning(?:\s+\d+)?:\s*(.+?)\s*$")
ERROR_RE = re.compile(r"^\s*Error(?:\s+\d+)?:\s*(.+?)\s*$")
OPENROAD_WARNING_RE = re.compile(
    r"^\s*\[WARNING(?:\s+([^\]]+))?\]\s*(.+?)\s*$"
)
OPENROAD_ERROR_RE = re.compile(r"^\s*\[ERROR(?:\s+([^\]]+))?\]\s*(.+?)\s*$")
# Benign PDK LEF/Liberty metadata mismatch on unused BENCX* cells in OpenROAD.
IGNORED_OPENROAD_WARNINGS = frozenset({"ORD-2001"})


@dataclass(frozen=True)
class AreaSummary:
    total_cells: int
    sequential_cells: int
    combinational_cells: int
    blackboxes: tuple[tuple[str, int], ...]
    total_area_um2: float | None
    sequential_area_um2: float | None
    nand2_area_um2: float | None = None
    unmapped_memories: int = 0

    @property
    def combinational_area_um2(self) -> float | None:
        if self.total_area_um2 is None or self.sequential_area_um2 is None:
            return None
        return max(0.0, self.total_area_um2 - self.sequential_area_um2)

    @property
    def equivalent_gates(self) -> float | None:
        if (
            self.total_area_um2 is None
            or self.nand2_area_um2 is None
            or not math.isfinite(self.nand2_area_um2)
            or self.nand2_area_um2 <= 0
        ):
            return None
        return self.total_area_um2 / self.nand2_area_um2


@dataclass(frozen=True)
class PathSummary:
    startpoint: str
    endpoint: str
    arrival_ns: float | None
    required_ns: float | None
    slack_ns: float | None
    stage_count: int
    max_fanout: int | None
    path_group: str | None = None


@dataclass(frozen=True)
class DrvViolation:
    check: str
    pin: str
    limit: float | None = None
    actual: float | None = None
    slack: float | None = None


@dataclass(frozen=True)
class DrvSummary:
    max_slew: int = 0
    max_capacitance: int = 0
    max_fanout: int = 0
    violators: tuple[DrvViolation, ...] = ()

    @property
    def total(self) -> int:
        return self.max_slew + self.max_capacitance + self.max_fanout


@dataclass(frozen=True)
class ClockSkewSummary:
    setup_skew_ns: float | None = None
    hold_skew_ns: float | None = None

    @property
    def worst_abs_ns(self) -> float | None:
        values = [
            abs(v)
            for v in (self.setup_skew_ns, self.hold_skew_ns)
            if v is not None
        ]
        return max(values) if values else None


@dataclass(frozen=True)
class PowerSummary:
    total_w: float
    internal_w: float
    switching_w: float
    leakage_w: float
    sequential_w: float | None = None
    combinational_w: float | None = None
    clock_w: float | None = None


@dataclass(frozen=True)
class PhysicalSummary:
    die_width_um: float | None = None
    die_height_um: float | None = None
    core_area_um2: float | None = None
    design_area_um2: float | None = None
    utilization_pct: float | None = None
    wirelength_um: float | None = None
    via_count: int | None = None
    drc_violations: int | None = None

    @property
    def die_area_um2(self) -> float | None:
        if self.die_width_um is None or self.die_height_um is None:
            return None
        return self.die_width_um * self.die_height_um


@dataclass(frozen=True)
class CornerResult:
    name: str
    is_signoff: bool
    reg2reg_period_ns: float | None
    reg2reg_fmax_mhz: float | None
    all_period_ns: float | None
    all_fmax_mhz: float | None
    setup_wns_ns: float | None
    setup_tns_ns: float | None
    setup_worst_slack_ns: float | None
    hold_wns_ns: float | None
    hold_tns_ns: float | None
    hold_worst_slack_ns: float | None
    critical_path: PathSummary | None
    warnings: tuple[str, ...] = ()
    errors: tuple[str, ...] = ()
    clock_gating_path: PathSummary | None = None
    drv: DrvSummary | None = None
    clock_skew: ClockSkewSummary | None = None
    power: PowerSummary | None = None

    @property
    def setup_result(self) -> str:
        if self.setup_worst_slack_ns is None:
            return "UNKNOWN"
        return "PASS" if self.setup_worst_slack_ns >= 0 else "FAIL"

    @property
    def hold_result(self) -> str:
        if self.hold_worst_slack_ns is None:
            return "UNKNOWN"
        return "PASS" if self.hold_worst_slack_ns >= 0 else "FAIL"

    @property
    def drv_result(self) -> str | None:
        if self.drv is None:
            return None
        return "PASS" if self.drv.total == 0 else "FAIL"

    @property
    def timing_result(self) -> str:
        if self.errors:
            return "FAIL"
        checks = {self.setup_result, self.hold_result}
        if "FAIL" in checks:
            return "FAIL"
        if "UNKNOWN" in checks:
            return "UNKNOWN"
        return "PASS"

    @property
    def result(self) -> str:
        if self.timing_result == "FAIL" or self.drv_result == "FAIL":
            return "FAIL"
        if self.timing_result == "UNKNOWN":
            return "UNKNOWN"
        return "PASS"


DEFAULT_TITLE = "ASIC Pre-Layout Synthesis & STA"


@dataclass(frozen=True)
class StaReportSnapshot:
    """Immutable view consumed by the Rich renderer and timing gate."""

    area: AreaSummary | None
    corners: tuple[CornerResult, ...]
    title: str = DEFAULT_TITLE
    pdk: str | None = None
    library: str | None = None
    top: str | None = None
    target_mhz: float | None = None
    signoff_corner: str | None = None
    stat_path: str | None = None
    sta_paths: tuple[tuple[str, str], ...] = ()
    physical: PhysicalSummary | None = None
    pnr_log_path: str | None = None
    drc_path: str | None = None

    @property
    def warning_count(self) -> int:
        return sum(len(corner.warnings) for corner in self.corners)

    @property
    def error_count(self) -> int:
        return sum(len(corner.errors) for corner in self.corners)

    @property
    def drv_violation_count(self) -> int:
        return sum(
            corner.drv.total
            for corner in self.corners
            if corner.drv is not None
        )

    @property
    def drv_status(self) -> str | None:
        if not any(corner.drv is not None for corner in self.corners):
            return None
        return "FAIL" if self.drv_violation_count > 0 else "PASS"

    @property
    def drc_status(self) -> str | None:
        if self.physical is None or self.physical.drc_violations is None:
            return None
        return "FAIL" if self.physical.drc_violations > 0 else "PASS"

    @property
    def sta_status(self) -> str:
        if not self.corners:
            return "UNKNOWN"
        if self.error_count:
            return "FAILED"
        return "SUCCESS"

    @property
    def timing_status(self) -> str:
        if not self.corners:
            return "UNKNOWN"
        results = {corner.timing_result for corner in self.corners}
        if "FAIL" in results:
            return "FAIL"
        if "UNKNOWN" in results:
            return "UNKNOWN"
        return "PASS"


def _number(value: Any) -> float | None:
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        return None
    number = float(value)
    return number if math.isfinite(number) else None


def _integer(value: Any) -> int:
    number = _number(value)
    return int(number) if number is not None else 0


def _mapping(value: Any) -> Mapping[str, Any]:
    return value if isinstance(value, Mapping) else {}


def parse_stat(
    data: Mapping[str, Any],
    *,
    nand2_area_um2: float | None = None,
    blackbox_modules: Sequence[str] = (),
) -> AreaSummary | None:
    design = _mapping(data.get("design"))
    if not design:
        return None
    blackbox_set = set(blackbox_modules)
    by_type = _mapping(design.get("num_cells_by_type"))

    seq_cells = 0
    blackbox_counts: list[tuple[str, int]] = []
    blackbox_total = 0
    for cell_type, raw_count in by_type.items():
        count = _integer(raw_count)
        name = str(cell_type)
        if name in blackbox_set:
            blackbox_counts.append((name, count))
            blackbox_total += count
        elif SEQ_CELL_RE.match(name):
            seq_cells += count

    total_cells = _integer(design.get("num_cells"))
    std_cells = max(0, total_cells - blackbox_total)
    comb_cells = max(0, std_cells - seq_cells)
    return AreaSummary(
        total_cells=std_cells,
        sequential_cells=seq_cells,
        combinational_cells=comb_cells,
        blackboxes=tuple(sorted(blackbox_counts)),
        total_area_um2=_number(design.get("area")),
        sequential_area_um2=_number(design.get("sequential_area")),
        nand2_area_um2=nand2_area_um2,
        unmapped_memories=_integer(design.get("num_memories")),
    )


def _parse_path_stages(lines: Sequence[str]) -> tuple[int, int | None]:
    stage_count = 0
    max_fanout: int | None = None
    for line in lines:
        if match := STAGE_LINE_RE.match(line):
            stage_count += 1
            fanout = int(match.group(1))
            max_fanout = (
                fanout if max_fanout is None else max(max_fanout, fanout)
            )
    return stage_count, max_fanout


def _parse_single_path(lines: Sequence[str]) -> PathSummary | None:
    startpoint = ""
    endpoint = ""
    path_group: str | None = None
    arrival: float | None = None
    required: float | None = None
    slack: float | None = None

    for line in lines:
        if match := STARTPOINT_RE.match(line):
            startpoint = match.group(1)
        elif match := ENDPOINT_RE.match(line):
            endpoint = match.group(1)
        elif match := PATH_GROUP_RE.match(line):
            path_group = match.group(1)
        elif arrival is None and (match := ARRIVAL_RE.match(line)):
            arrival = float(match.group(1))
        elif required is None and (match := REQUIRED_RE.match(line)):
            required = float(match.group(1))
        elif match := SLACK_RE.match(line):
            slack = float(match.group(1))

    if not startpoint and not endpoint and slack is None:
        return None
    stage_count, max_fanout = _parse_path_stages(lines)
    return PathSummary(
        startpoint=startpoint or MISSING,
        endpoint=endpoint or MISSING,
        arrival_ns=arrival,
        required_ns=required,
        slack_ns=slack,
        stage_count=stage_count,
        max_fanout=max_fanout,
        path_group=path_group,
    )


def _parse_path_section(
    lines: Sequence[str],
) -> tuple[PathSummary | None, PathSummary | None]:
    blocks: list[list[str]] = []
    for line in lines:
        if STARTPOINT_RE.match(line) or not blocks:
            blocks.append([line])
        else:
            blocks[-1].append(line)

    paths = [
        path
        for block in blocks
        if (path := _parse_single_path(block)) is not None
    ]
    if not paths:
        return None, None

    def _sort_key(path: PathSummary) -> tuple[int, float]:
        if path.slack_ns is None:
            return (1, 0.0)
        return (0, path.slack_ns)

    critical = min(paths, key=_sort_key)
    gated = [
        path
        for path in paths
        if path.path_group is not None and "gated" in path.path_group.lower()
    ]
    clock_gating = min(gated, key=_sort_key) if gated else None
    return critical, clock_gating


def _parse_drv_section(lines: Sequence[str]) -> DrvSummary:
    counts = {"max_slew": 0, "max_capacitance": 0, "max_fanout": 0}
    violators: list[DrvViolation] = []
    current_check = "max_slew"

    for line in lines:
        if header := DRV_HEADER_RE.match(line):
            kind = header.group(1).lower()
            if kind in ("slew", "transition"):
                current_check = "max_slew"
            elif kind == "capacitance":
                current_check = "max_capacitance"
            else:
                current_check = "max_fanout"
            continue
        if match := DRV_VIOLATOR_RE.match(line):
            counts[current_check] += 1
            limit = float(match.group(2))
            actual = float(match.group(3))
            slack = (
                float(match.group(4))
                if match.group(4) is not None
                else limit - actual
            )
            violators.append(
                DrvViolation(
                    check=current_check,
                    pin=match.group(1),
                    limit=limit,
                    actual=actual,
                    slack=slack,
                )
            )
        elif DRV_FALLBACK_RE.search(line):
            counts[current_check] += 1
            violators.append(
                DrvViolation(check=current_check, pin=line.strip())
            )

    violators.sort(
        key=lambda item: (
            DRV_CHECK_ORDER.get(item.check, 99),
            item.slack if item.slack is not None else 0.0,
            item.pin,
        )
    )
    return DrvSummary(
        max_slew=counts["max_slew"],
        max_capacitance=counts["max_capacitance"],
        max_fanout=counts["max_fanout"],
        violators=tuple(violators),
    )


def _parse_clock_skew_section(
    lines: Sequence[str],
) -> ClockSkewSummary | None:
    setup_skew: float | None = None
    hold_skew: float | None = None
    for line in lines:
        if match := CLOCK_SKEW_RE.match(line):
            value = float(match.group(1))
            if match.group(2) == "setup":
                if setup_skew is None or abs(value) > abs(setup_skew):
                    setup_skew = value
            elif hold_skew is None or abs(value) > abs(hold_skew):
                hold_skew = value
    if setup_skew is None and hold_skew is None:
        return None
    return ClockSkewSummary(
        setup_skew_ns=setup_skew,
        hold_skew_ns=hold_skew,
    )


def _parse_power_section(lines: Sequence[str]) -> PowerSummary | None:
    rows: dict[str, tuple[float, float, float, float]] = {}
    for line in lines:
        if match := POWER_ROW_RE.match(line):
            group = match.group(1).lower()
            rows[group] = (
                float(match.group(2)),
                float(match.group(3)),
                float(match.group(4)),
                float(match.group(5)),
            )
    total = rows.get("total")
    if total is None:
        return None
    return PowerSummary(
        total_w=total[3],
        internal_w=total[0],
        switching_w=total[1],
        leakage_w=total[2],
        sequential_w=rows["sequential"][3] if "sequential" in rows else None,
        combinational_w=(
            rows["combinational"][3] if "combinational" in rows else None
        ),
        clock_w=rows["clock"][3] if "clock" in rows else None,
    )


def parse_drc_report(text: str) -> int:
    non_empty = [line for line in text.splitlines() if line.strip()]
    if not non_empty:
        return 0
    violations = sum(1 for line in non_empty if DRC_VIOLATION_RE.match(line))
    return violations if violations > 0 else len(non_empty)


def _parse_pnr_log_metrics(
    text: str,
) -> tuple[
    float | None,
    float | None,
    float | None,
    float | None,
    float | None,
    float | None,
    int | None,
]:
    dbu_per_um = 1000
    die_width_um: float | None = None
    die_height_um: float | None = None
    core_area_um2: float | None = None
    design_area_um2: float | None = None
    utilization_pct: float | None = None
    wirelength_um: float | None = None
    via_count: int | None = None

    for line in text.splitlines():
        if match := PNR_UNITS_RE.match(line):
            parsed = int(match.group(1))
            if parsed > 0:
                dbu_per_um = parsed
        elif match := PNR_DIE_AREA_RE.match(line):
            x1, y1, x2, y2 = (int(match.group(i)) for i in range(1, 5))
            die_width_um = abs(x2 - x1) / dbu_per_um
            die_height_um = abs(y2 - y1) / dbu_per_um
        elif match := PNR_CORE_AREA_RE.search(line):
            core_area_um2 = float(match.group(1))
        elif match := PNR_DESIGN_AREA_RE.match(line):
            design_area_um2 = float(match.group(1))
            utilization_pct = float(match.group(2))
        elif match := PNR_WIRELENGTH_RE.match(line):
            wirelength_um = float(match.group(1))
        elif match := PNR_VIAS_RE.match(line):
            via_count = int(match.group(1))

    return (
        die_width_um,
        die_height_um,
        core_area_um2,
        design_area_um2,
        utilization_pct,
        wirelength_um,
        via_count,
    )


def parse_pnr_log(
    text: str | None, *, drc_text: str | None = None
) -> PhysicalSummary | None:
    metrics = (
        _parse_pnr_log_metrics(text)
        if text is not None
        else (None, None, None, None, None, None, None)
    )
    drc_violations = (
        parse_drc_report(drc_text) if drc_text is not None else None
    )
    if all(value is None for value in metrics) and drc_violations is None:
        return None
    return PhysicalSummary(
        die_width_um=metrics[0],
        die_height_um=metrics[1],
        core_area_um2=metrics[2],
        design_area_um2=metrics[3],
        utilization_pct=metrics[4],
        wirelength_um=metrics[5],
        via_count=metrics[6],
        drc_violations=drc_violations,
    )


def _extract_diagnostic(line: str) -> tuple[str, str] | None:
    if match := ERROR_RE.match(line):
        return "error", match.group(1)
    if match := OPENROAD_ERROR_RE.match(line):
        code, msg = match.group(1), match.group(2)
        return "error", f"{code}: {msg}" if code else msg
    if match := WARNING_RE.match(line):
        return "warning", match.group(1)
    if match := OPENROAD_WARNING_RE.match(line):
        code, msg = match.group(1), match.group(2)
        if code in IGNORED_OPENROAD_WARNINGS:
            return None
        return "warning", f"{code}: {msg}" if code else msg
    return None


def _split_sections(
    text: str,
) -> tuple[dict[str, list[str]], list[str], list[str]]:
    sections: dict[str, list[str]] = {}
    warnings: list[str] = []
    errors: list[str] = []
    current: str | None = None

    for line in text.splitlines():
        if match := SECTION_RE.match(line):
            current = match.group(1)
            sections.setdefault(current, [])
            continue
        if diag := _extract_diagnostic(line):
            kind, message = diag
            if kind == "error":
                errors.append(message)
            else:
                warnings.append(message)
        if current is not None:
            sections[current].append(line)

    return sections, warnings, errors


def _parse_period_fmax(
    lines: Sequence[str],
) -> tuple[float | None, float | None]:
    for line in lines:
        if match := PERIOD_FMAX_RE.match(line):
            return float(match.group(1)), float(match.group(2))
    return None, None


def _parse_summary_metrics(
    lines: Sequence[str], kind: str
) -> tuple[float | None, float | None, float | None]:
    wns: float | None = None
    tns: float | None = None
    worst: float | None = None
    for line in lines:
        match = METRIC_RE.match(line)
        if not match or match.group(2) != kind:
            continue
        value = float(match.group(3))
        if match.group(1) == "wns":
            wns = value
        elif match.group(1) == "tns":
            tns = value
        elif match.group(1) == "worst slack":
            worst = value
    return wns, tns, worst


def parse_sta_report(
    corner_name: str, text: str, *, is_signoff: bool = False
) -> CornerResult:
    sections, warnings, errors = _split_sections(text)
    r2r_period, r2r_fmax = _parse_period_fmax(
        sections.get("CLOCK_MIN_PERIOD_REG2REG", ())
    )
    all_period, all_fmax = _parse_period_fmax(
        sections.get("CLOCK_MIN_PERIOD_ALL", ())
    )
    setup_wns, setup_tns, setup_worst = _parse_summary_metrics(
        sections.get("SETUP_SUMMARY", ()), "max"
    )
    hold_wns, hold_tns, hold_worst = _parse_summary_metrics(
        sections.get("HOLD_SUMMARY", ()), "min"
    )
    critical, clock_gating = _parse_path_section(
        sections.get("CRITICAL_PATH_MAX", ())
    )
    drv = (
        _parse_drv_section(sections["DRV_VIOLATIONS"])
        if "DRV_VIOLATIONS" in sections
        else None
    )
    clock_skew = (
        _parse_clock_skew_section(sections["CLOCK_SKEW"])
        if "CLOCK_SKEW" in sections
        else None
    )
    power = (
        _parse_power_section(sections["POWER_SUMMARY"])
        if "POWER_SUMMARY" in sections
        else None
    )

    return CornerResult(
        name=corner_name,
        is_signoff=is_signoff,
        reg2reg_period_ns=r2r_period,
        reg2reg_fmax_mhz=r2r_fmax,
        all_period_ns=all_period,
        all_fmax_mhz=all_fmax,
        setup_wns_ns=setup_wns,
        setup_tns_ns=setup_tns,
        setup_worst_slack_ns=setup_worst,
        hold_wns_ns=hold_wns,
        hold_tns_ns=hold_tns,
        hold_worst_slack_ns=hold_worst,
        critical_path=critical,
        warnings=tuple(warnings),
        errors=tuple(errors),
        clock_gating_path=clock_gating,
        drv=drv,
        clock_skew=clock_skew,
        power=power,
    )


def build_snapshot(
    stat_data: Mapping[str, Any] | None,
    sta_reports: Sequence[tuple[str, str]],
    *,
    pdk: str | None = None,
    library: str | None = None,
    top: str | None = None,
    clock_hz: float | None = None,
    nand2_area_um2: float | None = None,
    signoff_corner: str | None = None,
    blackbox_modules: Sequence[str] = (),
    title: str = DEFAULT_TITLE,
    stat_path: str | None = None,
    sta_paths: Sequence[tuple[str, str]] = (),
    pnr_log_text: str | None = None,
    drc_text: str | None = None,
    pnr_log_path: str | None = None,
    drc_path: str | None = None,
) -> StaReportSnapshot:
    area = (
        parse_stat(
            stat_data,
            nand2_area_um2=nand2_area_um2,
            blackbox_modules=blackbox_modules,
        )
        if stat_data is not None
        else None
    )
    corners = tuple(
        parse_sta_report(corner, text, is_signoff=(corner == signoff_corner))
        for corner, text in sta_reports
    )
    physical = parse_pnr_log(pnr_log_text, drc_text=drc_text)
    target_mhz = (
        clock_hz / 1_000_000.0
        if clock_hz is not None and math.isfinite(clock_hz) and clock_hz > 0
        else None
    )
    return StaReportSnapshot(
        area=area,
        corners=corners,
        title=title,
        pdk=pdk,
        library=library,
        top=top,
        target_mhz=target_mhz,
        signoff_corner=signoff_corner,
        stat_path=stat_path,
        sta_paths=tuple(sta_paths),
        physical=physical,
        pnr_log_path=pnr_log_path,
        drc_path=drc_path,
    )


VERDICT_STYLES = {
    "PASS": "bold green",
    "FAIL": "bold red",
    "UNKNOWN": "bold yellow",
    "SUCCESS": "bold green",
    "FAILED": "bold red",
}


def _verdict(value: str) -> Text:
    return Text(value, style=VERDICT_STYLES.get(value, "bold"))


def _count(count: int, style: str) -> Text:
    return Text(str(count), style=f"bold {style}" if count else "dim")


def _mhz(value: float | None) -> str:
    return MISSING if value is None else f"{value:.2f} MHz"


def _ns(
    value: float | None, *, signed: bool = False, decimals: int = 3
) -> str:
    if value is None:
        return MISSING
    if signed:
        return f"{value:+.{decimals}f} ns"
    return f"{value:.{decimals}f} ns"


def _um2(value: float | None) -> str:
    return MISSING if value is None else f"{value:,.2f} μm²"


def _pct(part: float | None, total: float | None) -> str:
    if part is None or total is None or total <= 0:
        return MISSING
    return f"{(part / total) * 100.0:.1f}%"


def _grid(*, wrap: bool = False) -> Table:
    grid = Table.grid(padding=(0, 2))
    grid.add_column(
        style="dim", no_wrap=True, min_width=15, overflow="ellipsis"
    )
    if wrap:
        grid.add_column()
    else:
        grid.add_column(no_wrap=True, overflow="ellipsis")
    return grid


def _panel(title: str, body: Any, *, border_style: str = "") -> Panel:
    return Panel(
        body,
        title=Text(title, style="bold"),
        title_align="center",
        box=box.ROUNDED,
        border_style=border_style,
        expand=True,
    )


def _table(title: str, *, expand: bool = False) -> Table:
    return Table(
        box=box.ROUNDED,
        title=title,
        title_justify="center",
        title_style="bold",
        header_style="bold",
        expand=expand,
    )


def _fit(value: str, max_width: int) -> Text:
    text = Text(value, no_wrap=True)
    text.truncate(max_width, overflow="ellipsis")
    return text


def _render_header(console: Console, snapshot: StaReportSnapshot) -> None:
    sta = snapshot.sta_status
    timing = snapshot.timing_status
    grid = _grid()
    if snapshot.pdk:
        grid.add_row("PDK", Text(snapshot.pdk, style="bold"))
    if snapshot.library:
        grid.add_row("Library", Text(snapshot.library, style="bold"))
    if snapshot.top:
        grid.add_row("Top module", Text(snapshot.top, style="bold"))
    if snapshot.target_mhz is not None:
        period_ns = 1000.0 / snapshot.target_mhz
        grid.add_row(
            "Target clock",
            Text(
                f"{snapshot.target_mhz:.2f} MHz ({period_ns:.2f} ns)",
                style="bold",
            ),
        )
    if snapshot.signoff_corner:
        grid.add_row("Signoff corner", Text(snapshot.signoff_corner))
    grid.add_row("STA status", _verdict(sta))
    grid.add_row("Timing status", _verdict(timing))
    if snapshot.drv_status is not None:
        drv_label = (
            "PASS (0)"
            if snapshot.drv_status == "PASS"
            else f"FAIL ({snapshot.drv_violation_count})"
        )
        grid.add_row(
            "DRV status",
            Text(
                drv_label,
                style=VERDICT_STYLES.get(snapshot.drv_status, "bold"),
            ),
        )
    if snapshot.drc_status is not None and snapshot.physical is not None:
        drc_count = snapshot.physical.drc_violations or 0
        drc_label = (
            "PASS (0)"
            if snapshot.drc_status == "PASS"
            else f"FAIL ({drc_count})"
        )
        grid.add_row(
            "DRC status",
            Text(
                drc_label,
                style=VERDICT_STYLES.get(snapshot.drc_status, "bold"),
            ),
        )
    grid.add_row("Warnings", _count(snapshot.warning_count, "yellow"))
    grid.add_row("Errors", _count(snapshot.error_count, "red"))

    failed = (
        sta == "FAILED"
        or timing == "FAIL"
        or snapshot.drv_status == "FAIL"
        or snapshot.drc_status == "FAIL"
    )
    unknown = "UNKNOWN" in (sta, timing)
    border = "red" if failed else "yellow" if unknown else "green"
    console.print(_panel(snapshot.title, grid, border_style=border))


def _timing_row(corner: CornerResult, *, has_drv: bool) -> list[str | Text]:
    label = f"{corner.name} *" if corner.is_signoff else corner.name
    row: list[str | Text] = [
        Text(label, style="bold" if corner.is_signoff else ""),
        _mhz(corner.reg2reg_fmax_mhz),
        _mhz(corner.all_fmax_mhz),
        (
            MISSING
            if corner.setup_worst_slack_ns is None
            else f"{corner.setup_worst_slack_ns:+.2f}"
        ),
        (
            MISSING
            if corner.hold_worst_slack_ns is None
            else f"{corner.hold_worst_slack_ns:+.2f}"
        ),
    ]
    if has_drv:
        row.append(
            MISSING
            if corner.drv is None
            else Text(
                str(corner.drv.total),
                style="bold red" if corner.drv.total else "green",
            )
        )
    row.append(_verdict(corner.result))
    return row


def _render_timing(
    console: Console, corners: tuple[CornerResult, ...]
) -> None:
    console.print()
    if not corners:
        console.print(Text("Multi-Corner Timing", style="bold"))
        console.print(Text("No STA corner reports provided.", style="dim"))
        return

    has_drv = any(corner.drv is not None for corner in corners)

    table = _table("Multi-Corner Timing")
    table.add_column("Corner", no_wrap=True, overflow="ellipsis")
    for name in ("Reg2Reg", "All", "Setup\n(ns)", "Hold\n(ns)"):
        table.add_column(name, justify="right", no_wrap=True)
    if has_drv:
        table.add_column("DRV", justify="right", no_wrap=True)
    table.add_column("Result", no_wrap=True)

    for corner in corners:
        table.add_row(*_timing_row(corner, has_drv=has_drv))
    console.print(table)


def _area_with_pct(part: float | None, total: float | None) -> str:
    if part is None:
        return MISSING
    pct = _pct(part, total)
    if pct == MISSING:
        return _um2(part)
    return f"{_um2(part)} ({pct})"


def _render_area(console: Console, area: AreaSummary | None) -> None:
    console.print()
    if area is None:
        console.print(Text("Area & Cell Summary", style="bold"))
        console.print(
            Text("No synthesis statistics reported in stat JSON.", style="dim")
        )
        return

    table = _table("Area & Cell Summary")
    table.add_column("Metric", no_wrap=True)
    table.add_column("Value", justify="right", no_wrap=True)
    table.add_column("Details", no_wrap=True, overflow="ellipsis")

    mm2_note = (
        f"{area.total_area_um2 / 1_000_000.0:.5f} mm²"
        if area.total_area_um2 is not None
        else MISSING
    )
    table.add_row("Total stdcell area", _um2(area.total_area_um2), mm2_note)
    if area.equivalent_gates is not None and area.nand2_area_um2 is not None:
        ge = area.equivalent_gates
        table.add_row(
            "Equivalent gates",
            f"{ge:,.0f} GE",
            f"{ge / 1000.0:.2f} kGE (NAND2 = {area.nand2_area_um2:.2f} μm²)",
        )
    table.add_row(
        "Combinational",
        f"{area.combinational_cells:,} cells",
        _area_with_pct(area.combinational_area_um2, area.total_area_um2),
    )
    table.add_row(
        "Sequential",
        f"{area.sequential_cells:,} cells",
        _area_with_pct(area.sequential_area_um2, area.total_area_um2),
    )
    table.add_row("Total stdcells", f"{area.total_cells:,} cells", "")
    if area.blackboxes:
        summary = ", ".join(
            f"{name} x {count}" for name, count in area.blackboxes
        )
        table.add_row("Blackbox macros", summary, "area & timing excluded")
    if area.unmapped_memories:
        table.add_row(
            "Unmapped memories",
            str(area.unmapped_memories),
            "unexpected in netlist",
        )
    console.print(table)


def _render_physical(
    console: Console,
    physical: PhysicalSummary | None,
    corners: tuple[CornerResult, ...],
) -> None:
    if physical is None:
        return
    console.print()
    table = _table("Physical Layout Summary")
    table.add_column("Metric", no_wrap=True)
    table.add_column("Value", justify="right", no_wrap=True)
    table.add_column("Details", no_wrap=True, overflow="ellipsis")

    if physical.die_area_um2 is not None:
        dims = (
            f"{physical.die_width_um:.2f} x {physical.die_height_um:.2f} μm "
            f"({physical.die_area_um2 / 1_000_000.0:.5f} mm²)"
        )
        table.add_row("Die area", _um2(physical.die_area_um2), dims)
    if physical.core_area_um2 is not None:
        table.add_row(
            "Core area",
            _um2(physical.core_area_um2),
            f"{physical.core_area_um2 / 1_000_000.0:.5f} mm²",
        )
    if physical.design_area_um2 is not None:
        util_detail = (
            f"{physical.utilization_pct:.1f}% utilization"
            if physical.utilization_pct is not None
            else MISSING
        )
        table.add_row(
            "Design area (PnR)",
            _um2(physical.design_area_um2),
            util_detail,
        )
    if physical.wirelength_um is not None:
        via_detail = (
            f"{physical.via_count:,} vias"
            if physical.via_count is not None
            else MISSING
        )
        table.add_row(
            "Wirelength",
            f"{physical.wirelength_um:,.0f} μm",
            via_detail,
        )
    skew_corner = next(
        (c for c in corners if c.is_signoff and c.clock_skew is not None),
        next((c for c in corners if c.clock_skew is not None), None),
    )
    if skew_corner is not None and skew_corner.clock_skew is not None:
        skew = skew_corner.clock_skew
        table.add_row(
            "Clock skew",
            _ns(skew.worst_abs_ns, decimals=3),
            f"setup {_ns(skew.setup_skew_ns, signed=True)}, "
            f"hold {_ns(skew.hold_skew_ns, signed=True)}",
        )
    if physical.drc_violations is not None:
        drc_text = Text(
            str(physical.drc_violations),
            style="bold red" if physical.drc_violations else "bold green",
        )
        table.add_row(
            "DRC violations",
            drc_text,
            "clean" if physical.drc_violations == 0 else "see pnr_drc.rpt",
        )
    console.print(table)


def _mw(value: float) -> str:
    return f"{value * 1e3:.2f}"


def _uw(value: float) -> str:
    return f"{value * 1e6:.2f}"


def _pct_num(part: float | None, total: float | None) -> str:
    if part is None or total is None or total <= 0:
        return MISSING
    return f"{(part / total) * 100.0:.1f}"


def _render_power(console: Console, corners: tuple[CornerResult, ...]) -> None:
    powered = [
        (corner, corner.power)
        for corner in corners
        if corner.power is not None
    ]
    if not powered:
        return
    console.print()
    table = _table("Power Summary (estimated)")
    table.add_column("Corner", no_wrap=True, overflow="ellipsis")
    for name in (
        "Total\n(mW)",
        "Int\n(mW)",
        "Sw\n(mW)",
        "Leak\n(μW)",
        "Clk\n(%)",
        "Seq\n(%)",
        "Comb\n(%)",
    ):
        table.add_column(name, justify="right", no_wrap=True)

    for corner, power in powered:
        label = f"{corner.name} *" if corner.is_signoff else corner.name
        table.add_row(
            Text(label, style="bold" if corner.is_signoff else ""),
            _mw(power.total_w),
            _mw(power.internal_w),
            _mw(power.switching_w),
            _uw(power.leakage_w),
            _pct_num(power.clock_w, power.total_w),
            _pct_num(power.sequential_w, power.total_w),
            _pct_num(power.combinational_w, power.total_w),
        )
    console.print(table)


def _pick_path_corner(
    corners: tuple[CornerResult, ...],
) -> CornerResult | None:
    for corner in corners:
        if corner.is_signoff and corner.critical_path is not None:
            return corner
    for corner in corners:
        if corner.critical_path is not None:
            return corner
    return None


def _render_critical_path(
    console: Console,
    corners: tuple[CornerResult, ...],
    *,
    has_physical: bool = False,
) -> None:
    corner = _pick_path_corner(corners)
    if corner is None or corner.critical_path is None:
        console.print()
        console.print(Text("Critical Path", style="bold"))
        console.print(Text("No critical path reported.", style="dim"))
        return

    path = corner.critical_path
    width = max(16, console.width - 25)
    grid = _grid()
    if path.path_group:
        grid.add_row("Path group", Text(path.path_group))
    grid.add_row("Startpoint", _fit(path.startpoint, width))
    grid.add_row("Endpoint", _fit(path.endpoint, width))
    grid.add_row("Arrival time", Text(_ns(path.arrival_ns), style="bold"))
    grid.add_row("Required time", Text(_ns(path.required_ns)))
    slack_style = (
        "dim"
        if path.slack_ns is None
        else "bold green"
        if path.slack_ns >= 0
        else "bold red"
    )
    grid.add_row(
        "Slack",
        Text(_ns(path.slack_ns, signed=True), style=slack_style),
    )
    if (
        corner.clock_gating_path is not None
        and corner.clock_gating_path != path
    ):
        cg_slack = corner.clock_gating_path.slack_ns
        cg_style = (
            "dim"
            if cg_slack is None
            else "green"
            if cg_slack >= 0
            else "bold red"
        )
        grid.add_row(
            "Clock-gating",
            Text(
                f"{_ns(cg_slack, signed=True)} "
                f"({corner.clock_gating_path.path_group})",
                style=cg_style,
            ),
        )
    grid.add_row("Setup TNS", Text(_ns(corner.setup_tns_ns)))
    if corner.hold_tns_ns is not None:
        grid.add_row("Hold TNS", Text(_ns(corner.hold_tns_ns)))
    if not has_physical and corner.clock_skew is not None:
        skew = corner.clock_skew
        grid.add_row(
            "Clock skew",
            Text(
                f"setup {_ns(skew.setup_skew_ns, signed=True)}, "
                f"hold {_ns(skew.hold_skew_ns, signed=True)}"
            ),
        )
    grid.add_row("Logic stages", Text(str(path.stage_count)))
    grid.add_row(
        "Max fanout",
        Text(MISSING if path.max_fanout is None else str(path.max_fanout)),
    )
    console.print()
    console.print(_panel(f"Critical Path ({corner.name})", grid))


def _format_drv_violation(item: DrvViolation) -> str:
    if item.limit is None or item.actual is None or item.slack is None:
        return f"  • {item.check} {item.pin}"
    if item.check == "max_fanout":
        return (
            f"  • {item.check} {item.pin}: "
            f"{item.actual:.0f} > {item.limit:.0f} ({item.slack:+.0f})"
        )
    return (
        f"  • {item.check} {item.pin}: "
        f"{item.actual:.4f} > {item.limit:.4f} ({item.slack:+.4f})"
    )


def _render_drv_violations(
    console: Console, corners: tuple[CornerResult, ...]
) -> None:
    lines: list[str] = []
    for corner in corners:
        drv = corner.drv
        if drv is None or drv.total == 0:
            continue
        parts = []
        if drv.max_slew:
            parts.append(f"max_slew={drv.max_slew}")
        if drv.max_capacitance:
            parts.append(f"max_cap={drv.max_capacitance}")
        if drv.max_fanout:
            parts.append(f"max_fanout={drv.max_fanout}")
        lines.append(f"[{corner.name}] {', '.join(parts)}")
        lines.extend(_format_drv_violation(item) for item in drv.violators[:5])
        remaining = len(drv.violators) - 5
        if remaining > 0:
            lines.append(f"  … and {remaining} more")
    if not lines:
        return
    total = sum(c.drv.total for c in corners if c.drv is not None)
    console.print()
    console.print(
        _panel(
            f"DRV Violations ({total})",
            Text("\n".join(lines), style="bold red"),
            border_style="bold red",
        )
    )


def _render_messages(
    console: Console, corners: tuple[CornerResult, ...]
) -> None:
    warnings = [
        f"[{corner.name}] {msg}"
        for corner in corners
        for msg in corner.warnings
    ]
    errors = [
        f"[{corner.name}] {msg}" for corner in corners for msg in corner.errors
    ]
    console.print()
    if not warnings and not errors:
        console.print(
            _panel(
                "Warnings & errors",
                Text("No warnings or errors.", style="dim"),
            )
        )
        return
    if warnings:
        console.print(
            _panel(
                f"Warnings ({len(warnings)})",
                Text(
                    "\n".join(f"• {msg}" for msg in warnings),
                    style="yellow",
                ),
                border_style="yellow",
            )
        )
    if errors:
        console.print(
            _panel(
                f"Errors ({len(errors)})",
                Text(
                    "\n".join(f"• {msg}" for msg in errors),
                    style="bold red",
                ),
                border_style="bold red",
            )
        )


def render_report(console: Console, snapshot: StaReportSnapshot) -> None:
    """Render an immutable STA snapshot without file I/O."""
    _render_header(console, snapshot)
    _render_timing(console, snapshot.corners)
    _render_area(console, snapshot.area)
    _render_physical(console, snapshot.physical, snapshot.corners)
    _render_power(console, snapshot.corners)
    _render_critical_path(
        console, snapshot.corners, has_physical=(snapshot.physical is not None)
    )
    _render_drv_violations(console, snapshot.corners)
    _render_messages(console, snapshot.corners)
    console.print()
    footer = _grid()
    footer.add_row(
        "stat.json", Text(snapshot.stat_path or MISSING, style="dim")
    )
    if snapshot.pnr_log_path:
        footer.add_row("pnr.log", Text(snapshot.pnr_log_path, style="dim"))
    if snapshot.drc_path:
        footer.add_row("pnr_drc.rpt", Text(snapshot.drc_path, style="dim"))
    for corner, path in snapshot.sta_paths:
        footer.add_row(f"sta ({corner})", Text(path, style="dim"))
    console.print(footer)


def _corner_spec(value: str) -> tuple[str, str]:
    if "=" not in value:
        raise argparse.ArgumentTypeError("expected CORNER=PATH")
    corner, path = value.split("=", 1)
    if not corner or not path:
        raise argparse.ArgumentTypeError("expected non-empty CORNER=PATH")
    return corner, path


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="sta_report.py",
        description=(
            "Render Yosys stat.json + OpenSTA reports as a Rich summary."
        ),
    )
    parser.add_argument("--stat", required=True, help="path to stat.json")
    parser.add_argument(
        "--sta",
        action="append",
        type=_corner_spec,
        default=[],
        metavar="CORNER=PATH",
        help="OpenSTA report for a corner (repeatable)",
    )
    parser.add_argument("--pdk", help="PDK name shown in the report header")
    parser.add_argument(
        "--library", help="standard-cell library label shown in header"
    )
    parser.add_argument("--top", help="top module name")
    parser.add_argument(
        "--clock-hz", type=float, help="target clock frequency in Hz"
    )
    parser.add_argument(
        "--nand2-area",
        type=float,
        help="NAND2X1 cell area in um^2 for gate-equivalent calculation",
    )
    parser.add_argument(
        "--signoff-corner", help="corner highlighted as the primary signoff"
    )
    parser.add_argument(
        "--blackbox",
        action="append",
        default=[],
        help="blackbox module name excluded from stdcell counts (repeatable)",
    )
    parser.add_argument(
        "--title",
        default=DEFAULT_TITLE,
        help="report header title",
    )
    parser.add_argument(
        "--pnr-log", help="path to OpenROAD pnr.log for layout metrics"
    )
    parser.add_argument(
        "--drc", help="path to detailed route DRC report (pnr_drc.rpt)"
    )
    parser.add_argument("--width", type=int, help="render width in columns")
    return parser


def _read_json(path: Path) -> Mapping[str, Any]:
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except OSError as error:
        raise ValueError(f"cannot read {path}: {error}") from error
    except json.JSONDecodeError as error:
        raise ValueError(f"{path} is not valid JSON: {error}") from error
    if not isinstance(data, Mapping):
        raise ValueError(f"{path} must contain a JSON object")
    return data


def gate_error(snapshot: StaReportSnapshot) -> str | None:
    problems = []
    if snapshot.area is not None and snapshot.area.unmapped_memories > 0:
        problems.append(
            f"{snapshot.area.unmapped_memories} unmapped memory(ies)"
        )
    if snapshot.sta_status != "SUCCESS":
        problems.append(f"STA {snapshot.sta_status}")
    if snapshot.timing_status != "PASS":
        problems.append(f"timing {snapshot.timing_status}")
    if snapshot.drv_status == "FAIL":
        problems.append(f"{snapshot.drv_violation_count} DRV violation(s)")
    if (
        snapshot.drc_status == "FAIL"
        and snapshot.physical is not None
        and snapshot.physical.drc_violations is not None
    ):
        problems.append(f"{snapshot.physical.drc_violations} DRC violation(s)")
    return ", ".join(problems) or None


def main(argv: Sequence[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    stat_path = Path(args.stat)
    pnr_log_text: str | None = None
    drc_text: str | None = None
    try:
        stat_data = _read_json(stat_path)
        sta_reports: list[tuple[str, str]] = []
        for corner, raw_path in args.sta:
            path = Path(raw_path)
            sta_reports.append((corner, path.read_text(encoding="utf-8")))
        if args.pnr_log:
            pnr_log_text = Path(args.pnr_log).read_text(encoding="utf-8")
        if args.drc:
            drc_text = Path(args.drc).read_text(encoding="utf-8")
    except OSError as error:
        print(f"error: cannot read {error.filename}: {error}", file=sys.stderr)
        return 2
    except ValueError as error:
        print(f"error: {error}", file=sys.stderr)
        return 2

    snapshot = build_snapshot(
        stat_data,
        sta_reports,
        pdk=args.pdk,
        library=args.library,
        top=args.top,
        clock_hz=args.clock_hz,
        nand2_area_um2=args.nand2_area,
        signoff_corner=args.signoff_corner,
        blackbox_modules=args.blackbox,
        title=args.title,
        stat_path=str(stat_path),
        sta_paths=args.sta,
        pnr_log_text=pnr_log_text,
        drc_text=drc_text,
        pnr_log_path=args.pnr_log,
        drc_path=args.drc,
    )
    console = Console(width=args.width) if args.width else Console()
    render_report(console, snapshot)
    error = gate_error(snapshot)
    if error:
        print(f"error: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())

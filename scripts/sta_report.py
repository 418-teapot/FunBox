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
ARRIVAL_RE = re.compile(r"^\s*([+-]?\d+(?:\.\d+)?)\s+data arrival time\s*$")
REQUIRED_RE = re.compile(r"^\s*([+-]?\d+(?:\.\d+)?)\s+data required time\s*$")
SLACK_RE = re.compile(
    r"^\s*([+-]?\d+(?:\.\d+)?)\s+slack\s+\((?:MET|VIOLATED)\)\s*$"
)
STAGE_LINE_RE = re.compile(
    r"^\s*(\d+)\s+[+-]?\d+(?:\.\d+)?\s+[+-]?\d+(?:\.\d+)?\s+"
    r"[+-]?\d+(?:\.\d+)?\s+[+-]?\d+(?:\.\d+)?\s+[\^v]\s+\S+\s+\(([^)]+)\)\s*$"
)
WARNING_RE = re.compile(r"^\s*Warning(?:\s+\d+)?:\s*(.+?)\s*$")
ERROR_RE = re.compile(r"^\s*Error(?:\s+\d+)?:\s*(.+?)\s*$")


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
    def result(self) -> str:
        if self.errors:
            return "FAIL"
        checks = {self.setup_result, self.hold_result}
        if "FAIL" in checks:
            return "FAIL"
        if "UNKNOWN" in checks:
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

    @property
    def warning_count(self) -> int:
        return sum(len(corner.warnings) for corner in self.corners)

    @property
    def error_count(self) -> int:
        return sum(len(corner.errors) for corner in self.corners)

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
        results = {corner.result for corner in self.corners}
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


def _parse_path_section(lines: Sequence[str]) -> PathSummary | None:
    startpoint = ""
    endpoint = ""
    arrival: float | None = None
    required: float | None = None
    slack: float | None = None

    for line in lines:
        if match := STARTPOINT_RE.match(line):
            startpoint = match.group(1)
        elif match := ENDPOINT_RE.match(line):
            endpoint = match.group(1)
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
    )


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
        if match := ERROR_RE.match(line):
            errors.append(match.group(1))
        elif match := WARNING_RE.match(line):
            warnings.append(match.group(1))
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
    critical = _parse_path_section(sections.get("CRITICAL_PATH_MAX", ()))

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
    grid.add_row("Warnings", _count(snapshot.warning_count, "yellow"))
    grid.add_row("Errors", _count(snapshot.error_count, "red"))

    failed = sta == "FAILED" or timing == "FAIL"
    unknown = "UNKNOWN" in (sta, timing)
    border = "red" if failed else "yellow" if unknown else "green"
    console.print(_panel(snapshot.title, grid, border_style=border))


def _render_timing(
    console: Console, corners: tuple[CornerResult, ...]
) -> None:
    console.print()
    if not corners:
        console.print(Text("Multi-Corner Timing", style="bold"))
        console.print(Text("No STA corner reports provided.", style="dim"))
        return

    table = _table("Multi-Corner Timing")
    table.add_column("Corner", no_wrap=True, overflow="ellipsis")
    for name in ("Reg2Reg", "All", "Setup", "Hold"):
        table.add_column(name, justify="right", no_wrap=True)
    table.add_column("Result", no_wrap=True)
    for corner in corners:
        label = f"{corner.name} *" if corner.is_signoff else corner.name
        table.add_row(
            Text(label, style="bold" if corner.is_signoff else ""),
            _mhz(corner.reg2reg_fmax_mhz),
            _mhz(corner.all_fmax_mhz),
            _ns(corner.setup_worst_slack_ns, signed=True, decimals=2),
            _ns(corner.hold_worst_slack_ns, signed=True, decimals=2),
            _verdict(corner.result),
        )
    console.print(table)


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
        _um2(area.combinational_area_um2),
    )
    table.add_row(
        "Sequential",
        f"{area.sequential_cells:,} cells",
        _um2(area.sequential_area_um2),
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
    console: Console, corners: tuple[CornerResult, ...]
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
    grid.add_row("Setup TNS", Text(_ns(corner.setup_tns_ns)))
    grid.add_row("Logic stages", Text(str(path.stage_count)))
    grid.add_row(
        "Max fanout",
        Text(MISSING if path.max_fanout is None else str(path.max_fanout)),
    )
    console.print()
    console.print(_panel(f"Critical Path ({corner.name})", grid))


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
    _render_critical_path(console, snapshot.corners)
    _render_messages(console, snapshot.corners)
    console.print()
    footer = _grid()
    footer.add_row(
        "stat.json", Text(snapshot.stat_path or MISSING, style="dim")
    )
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
    return ", ".join(problems) or None


def main(argv: Sequence[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    stat_path = Path(args.stat)
    try:
        stat_data = _read_json(stat_path)
        sta_reports: list[tuple[str, str]] = []
        for corner, raw_path in args.sta:
            path = Path(raw_path)
            sta_reports.append((corner, path.read_text(encoding="utf-8")))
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

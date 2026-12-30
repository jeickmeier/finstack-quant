"""Offline Census X-13 comparison. See x13.md for provenance and scope.

The capture process uses only the external executable. The comparison
process uses only stored reference files and the installed production API.
"""

from __future__ import annotations

import argparse
from collections.abc import Mapping
import hashlib
import json
import math
from pathlib import Path
import re
import subprocess
import sys
import textwrap
from typing import TYPE_CHECKING, Any

if TYPE_CHECKING:
    from finstack_quant._wire.econ import SeasonalSpec

# Explicit quarterly observations used in the independent R worksheet.
QUARTERS: list[float] = [12, 15, 17, 14, 14, 17, 20, 16, 15, 19, 22, 18, 17, 20, 24, 19, 18, 23, 26, 21, 20, 25, 28, 23]
# Synthetic monthly flow, Jan 2019 through Dec 2024.
MONTHS: list[float] = [
    value
    for year in [
        [99, 91, 109, 105, 111, 104, 91, 102, 100, 96, 107, 114],
        [102, 94, 111, 109, 112, 108, 96, 108, 102, 96, 110, 118],
        [104, 98, 115, 114, 115, 110, 99, 112, 106, 102, 112, 122],
        [108, 97, 120, 116, 117, 112, 102, 115, 111, 104, 116, 124],
        [109, 101, 124, 118, 120, 115, 105, 117, 112, 107, 119, 126],
        [113, 102, 126, 120, 124, 117, 108, 120, 115, 109, 122, 130],
    ]
    for value in year
]

PROFILES = ("quarterly", "prefix", "logarithmic", "easter", "airline", "logmonthly")
LOG_PROFILES = ("logarithmic", "logmonthly")
X11 = {"d10": "seasonal", "d11": "adjusted", "d12": "trend", "d13": "irregular"}
SEATS = {"s10": "seasonal", "s11": "adjusted", "s12": "trend", "s13": "irregular"}
INPUTS = {
    "quarterly": (QUARTERS, 2018, 4),
    "prefix": (QUARTERS[:20], 2018, 4),
    "logarithmic": (QUARTERS, 2018, 4),
    "easter": (MONTHS, 2019, 12),
    "airline": (QUARTERS, 2018, 4),
    "logmonthly": (MONTHS, 2019, 12),
}
# Tolerances declared before any executable comparison. No rounding of
# production values or offsets, conversion of scales or re-estimation.
DIRECT = 1e-8
SIGNALS = 2e-6
PUBLISHED = 1e-12


def _census(name: str) -> str:
    values, start, period = INPUTS[name]
    lines = [
        "series {",
        f"  start={start}.1 period={period}",
        "  data=(",
        textwrap.fill(" ".join(map(str, values)), width=66, initial_indent="    ", subsequent_indent="    "),
        "  )",
        "}",
    ]
    if name == "airline":
        lines += [
            "transform { function=none }",
            "arima { model=(0 1 1)(0 1 1) ma=(0.5f 0.6f) }",
            "estimate { }",
            "forecast { maxlead=12 save=fct }",
            "seats { noadmiss=no appendfcst=no save=(s10 s11 s12 s13) }",
        ]
    else:
        log = name in LOG_PROFILES
        lines.append("transform { function=log }" if log else "transform { function=none }")
        if name == "easter":
            lines.append("regression { variables=(easter[8]) eastermeans=yes b=(1f) save=hol }")
        lines += [
            "arima { model=(0 0 0)(0 1 0) }",
            "estimate { }",
            "forecast {",
            "  maxlead=96 maxback=96" if period == 12 else "  maxlead=32 maxback=32",
            "  lognormal=no save=(fct bct)",
            "}",
            "x11 {",
            "  appendfcst=no appendbcst=no",
            "  mode=logadd" if log else "  mode=add",
            "  trendma=13" if period == 12 else "  trendma=5",
            # Census manual Table 7.56. Production uses 3x3 initially, then 3x5.
            "  seasonalma=x11default sigmalim=(20 30) save=(d10 d11 d12 d13)",
            "}",
        ]
    return "\n".join(lines) + "\n"


def _production(name: str, window: int = 8) -> SeasonalSpec:
    values, start, period = INPUTS[name]
    series: SeasonalSpec = {
        "y": values,
        "period": period,
        "start_year": start,
        "start_period": 1,
        "method": "x11",
        "transform": "log" if name in LOG_PROFILES else "additive",
        "orders": [{"p": 0, "d": 0, "q": 0, "seasonal_p": 0, "seasonal_d": 1, "seasonal_q": 0}],
        "estimation": "exact",
        "term": "none",
        "search": "grid",
        "criterion": "aic",
        "interventions": [],
        "horizon": 96 if period == 12 else 32,
        "revise": name == "quarterly",
    }
    if name == "airline":
        series["method"] = "seats"
        series["horizon"] = 12
        series["orders"] = [{"p": 0, "d": 1, "q": 1, "seasonal_p": 0, "seasonal_d": 1, "seasonal_q": 1}]
        series["fixed"] = {
            "ar": [],
            "ma": [-0.5],
            "seasonal_ar": [],
            "seasonal_ma": [-0.6],
            "regression": [],
            "constant": 0.0,
            "variance": 1.0,
        }
    if name == "easter":
        series["calendar"] = {"trading_days": False, "leap_year": False, "easter_days": window}
        series["fixed"] = {
            "ar": [],
            "ma": [],
            "seasonal_ar": [],
            "seasonal_ma": [],
            "regression": [1.0],
            "constant": 0.0,
            "variance": 1.0,
        }
    return series


def _fit(name: str, window: int = 8) -> Mapping[str, Any]:
    from finstack_quant import econ

    spec = _production(name, window)
    fit = econ.seasonal_adjustment(spec)
    if fit["method"] != spec["method"] or fit["diagnostic"] is not None:
        raise ValueError(f"{name} failed decomposition: {fit['diagnostic']}")
    return fit


def _compare(label: str, actual: list[float], expected: list[float], tolerance: float) -> bool:
    if not expected or len(actual) != len(expected):
        raise ValueError(f"{label} lengths: {len(actual)} vs {len(expected)}")
    deviations = [abs(a - b) for a, b in zip(actual, expected, strict=True)]
    if not all(map(math.isfinite, deviations)):
        raise ValueError(f"{label} contains nonfinite deviations")
    largest = max(deviations)
    row = deviations.index(largest)
    status = "PASS" if largest <= tolerance else "FAIL"
    sys.stdout.write(
        f"{status} {label} n={len(actual)} max_abs={largest:.11g} row={row} "
        f"actual={actual[row]:.15g} reference={expected[row]:.15g} tol={tolerance:g}\n"
    )
    return largest <= tolerance


def _published() -> bool:
    # Easter 2024 was March 31. Each of these windows is wholly in March.
    # Frozen Feb, Mar, Apr centered effects for a unit slope per Table 7.30.
    checks = []
    for window, effects in [
        (1, [0.0, 0.734, -0.734]),
        (8, [0.0, 0.618, -0.618]),
        (16, [0.0, 0.485375, -0.485375]),
        (20, [0.0, 0.417, -0.417]),
        (25, [-0.00368, 0.3424, -0.33872]),
    ]:
        fit = _fit("easter", window)
        checks.append(_compare(f"Census Easter[{window}]", fit["components"]["calendar"][61:64], effects, PUBLISHED))
    return all(checks)


def _controls() -> bool:
    # Independent R controls from seasonal.R and the two annual-repeat
    # predictions. These numbers are separate from the Census capture.
    quarter = _fit("quarterly")
    prefix = _fit("prefix")
    log = _fit("logarithmic")
    seats = _fit("airline")
    previous = [21.23778742958430, 22.26625170980640, 22.22911709239834, 22.12759258247539]
    return all([
        _compare("Forecast", quarter["forecasts"][:2], [20.0, 25.0], 2e-12),
        _compare("Backcast", quarter["backcasts"][-2:], [17.0, 14.0], 2e-12),
        _compare("R X-11", quarter["components"]["adjusted"][-1:], [24.21404479490417], 2e-12),
        _compare("R prefix", prefix["components"]["adjusted"][-4:], previous, 2e-12),
        _compare("R previous", quarter["revision"]["previous"], previous, 2e-12),
        _compare("R log", log["components"]["adjusted"][-1:], [24.17729296390681], 2e-12),
        _compare("R airline", seats["components"]["adjusted"][-1:], [24.62388808167478], 2e-9),
    ])


def _tables(name: str) -> list[str]:
    if name == "airline":
        return ["fct", *SEATS]
    extras = ["hol"] if name == "easter" else []
    return [*extras, "bct", "fct", *X11]


def _read_table(path: Path, period: int) -> dict[tuple[int, int], float]:
    # Census SAVE files have a heading, separator, and numeric date plus
    # one or more values. Forecast limits follow the point estimate.
    rows = {}
    for line in path.read_text(encoding="ascii").splitlines():
        fields = line.split()
        if not fields or fields[0].lower() == "date" or fields[0].startswith("---"):
            continue
        date = re.fullmatch(r"(\d{4})\.?[Qq]?(\d{1,2})", fields[0])
        if date is None or len(fields) < 2:
            raise ValueError(f"{path}: unexpected row {line!r}")
        year, index = map(int, date.groups())
        if not 1 <= index <= period or (year, index) in rows:
            raise ValueError(f"{path}: invalid or repeated date {fields[0]}")
        value = float(fields[1].replace("D", "E"))
        if not math.isfinite(value):
            raise ValueError(f"{path}: nonfinite value at {fields[0]}")
        rows[year, index] = value
    if not rows:
        raise ValueError(f"{path}: missing observations")
    return rows


def _reference(directory: Path, name: str, table: str) -> list[float]:
    y, start, period = INPUTS[name]
    rows = _read_table(directory / f"{name}.{table}", period)
    horizon = _production(name)["horizon"]
    span = range(len(y))
    if table == "fct":
        span = range(len(y), len(y) + horizon)
    elif table == "bct":
        span = range(-horizon, 0)
    dates = [(start + t // period, t % period + 1) for t in span]
    if rows.keys() != set(dates):
        raise ValueError(f"{name}.{table}: expected exactly {dates[0]} through {dates[-1]}")
    return [rows[key] for key in dates]


def _fingerprint(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def _capture(directory: Path, binary: Path) -> None:
    if not binary.is_absolute():
        raise ValueError("--binary must name a trusted, absolute Census X-13 executable path")
    executable = binary.resolve(strict=True)
    manifest = {"executable": executable.name, "sha256": _fingerprint(executable), "files": {}}
    directory.mkdir(parents=True, exist_ok=False)
    for name in PROFILES:
        spec = directory / f"{name}.spc"
        spec.write_text(_census(name), encoding="ascii")
        completed = subprocess.run(  # noqa: S603 -- trusted absolute executable and fixed profile, no shell
            [str(executable), name],
            cwd=directory,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            check=False,
            timeout=180,
        )
        (directory / f"{name}.console.txt").write_bytes(completed.stdout)
        completed.check_returncode()
        for table in _tables(name):
            _reference(directory, name, table)
        for path in sorted(directory.glob(f"{name}.*")):
            manifest["files"][path.name] = _fingerprint(path)
    (directory / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="ascii")


def _verify(directory: Path) -> bool:
    manifest = json.loads((directory / "manifest.json").read_text(encoding="ascii"))
    sys.stdout.write(f"Reference {manifest['executable']} SHA256 {manifest['sha256']}\n")
    for name in PROFILES:
        if (directory / f"{name}.spc").read_text(encoding="ascii") != _census(name):
            raise ValueError(f"{name}: specification differs from the frozen profile")
        for extension in ("spc", *_tables(name)):
            key = f"{name}.{extension}"
            if _fingerprint(directory / key) != manifest["files"][key]:
                raise ValueError(f"reference digest mismatch: {key}")
    checks = []
    for name in PROFILES:
        fit = _fit(name)
        components = fit["components"]
        for table in _tables(name):
            target = _reference(directory, name, table)
            if table == "hol":
                values = components["calendar"]
            elif table == "fct":
                values = fit["forecasts"]
            elif table == "bct":
                values = fit["backcasts"]
            else:
                values = components[(SEATS if name == "airline" else X11)[table]]
            tol = DIRECT if table in ("hol", "fct", "bct") else SIGNALS
            checks.append(_compare(f"{name}.{table}", values, target, tol))
        if name == "quarterly":
            checks.append(
                _compare(
                    "previous vintage",
                    fit["revision"]["previous"],
                    _reference(directory, "prefix", "d11")[-4:],
                    SIGNALS,
                )
            )
    return all(checks)


def _main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_subparsers(dest="action", required=True)
    actions.add_parser("published", help="verify Census Table 7.30 against the production API")
    actions.add_parser(
        "controls", help="check the paired quarterly production inputs against analytical and R controls"
    )
    actions.add_parser("profiles", help="print paired inputs without running either engine")
    capture = actions.add_parser("capture", help="save external reference tables in a fresh directory")
    capture.add_argument("directory", type=Path)
    capture.add_argument("--binary", type=Path, required=True, help="Census x13as or x13as_html executable")
    verify = actions.add_parser("verify", help="compare installed production API to a frozen capture")
    verify.add_argument("directory", type=Path)
    args = parser.parse_args()
    if args.action == "capture":
        _capture(args.directory, args.binary)
    elif args.action == "profiles":
        for name in PROFILES:
            sys.stdout.write(f"{name}\n{json.dumps(_production(name))}\n{_census(name)}\n")
    elif args.action == "published":
        return 0 if _published() else 1
    elif args.action == "controls":
        return 0 if _controls() else 1
    elif args.action == "verify":
        return 0 if _verify(args.directory) else 1
    return 0


if __name__ == "__main__":
    sys.exit(_main())

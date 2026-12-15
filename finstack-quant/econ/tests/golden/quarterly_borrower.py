"""Generate the synthetic quarterly forecast case with standard-library Python.

Run `uv run --no-sync python finstack-quant/econ/tests/golden/quarterly_borrower.py`.
Append `--check` to verify the source data, hand calculations and committed bytes.
Dates are whole days from 1970-01-01. Values are USD or decimal rates. Each
stream uses a separate Python Random seed, with no external data or Rust calls.
"""

import argparse
from datetime import date, timedelta
import json
from pathlib import Path
from random import Random

OUTPUT = Path(__file__).resolve().parents[2] / "examples" / "quarterly_borrower.json"
EPOCH = date(1970, 1, 1)
PERIODS = range(2010 * 4, 2027 * 4)
Q4 = 2025 * 4 + 3
JUNIPER = "Juniper Packaging"
SEED = 20261214
M = 1_000_000
DRIVERS = ("output", "cost", "rate")
# Firms file on different days. Spruce is the out-of-name holdout.
ISSUERS = (
    (JUNIPER, "Packaging", 36),
    ("Alder", "Packaging", 28),
    ("BoxCo", "Packaging", 34),
    ("Spruce", "Packaging", 38),
    ("Late", "Packaging", 56),
    ("Ore", "Materials", 30),
    ("Mill", "Materials", 42),
    ("Pulp", "Materials", 47),
    ("Quarry", "Materials", 29),
    ("Axis", "Industrial", 33),
    ("Forge", "Industrial", 37),
    ("Lathe", "Industrial", 44),
)
# Q1 through Q4 of 2025 plus the Q4 restatement. Cash use equals the
# quarterly increase in receivables plus inventory less accounts payable.
# Date, revenue, EBITDA, gross profit, cash interest, working capital use, FCF.
ACCOUNTS = (
    ("2025-05-01", 90, 20, 36, 5, 4, 12),
    ("2025-08-07", 105, 24, 42, 5, 0, 14),
    ("2025-11-03", 115, 26, 46, 5, 4, 14),
    ("2026-02-10", 132, 30, 52.8, 5, 17, 4),
    ("2026-03-06", 132, 28, 52.8, 5, 17, 3),
)
# Measure, higher is better, macro predictors and the last disclosed balance.
TARGETS = (
    ("growth", True, ["output", "cost"]),
    ("gross_margin", True, ["cost", "output"]),
    ("ebitda_margin", True, ["cost", "output"]),
    ("cash_interest", False, ["rate", "debt"]),
    ("working_capital_change", False, ["output", "cost"]),
    ("fcf", True, ["output", "cost", "rate"]),
)


def _day(iso: str) -> int:
    return (date.fromisoformat(iso) - EPOCH).days


def _end(period: int, month: int = 3) -> int:
    year, month0 = divmod(period * 3 + month, 12)
    return (date(year, month0 + 1, 1) - EPOCH).days - 1


def _decisions() -> list[dict]:
    decisions = []
    for period in range(2018 * 4, Q4 + 1):
        slots = [("close", _end(period))]
        if period == Q4:
            slots = [
                ("early", _day("2025-10-03")),
                ("filing", _day("2025-11-04")),
                ("close", _day("2025-12-30")),
                ("post_close", _day("2026-01-16")),
            ]
        for slot, decision in slots:
            record = {
                "id": (EPOCH + timedelta(days=decision)).isoformat(),
                "origin": period,
                "period_end": _end(period),
                "decision": decision,
                "cutoff": decision - 1,
                "slot": slot,
                "horizons": [0, 1, 2, 4] if slot == "close" else [0],
            }
            if decisions and decisions[-1]["origin"] == period:
                record["previous_cutoff"] = decisions[-1]["cutoff"]
            decisions.append(record)
    return decisions


def _members() -> list[dict]:
    def entry(i: int, day: str, sector: str, active: bool = True) -> dict:
        return {
            "id": f"peer-{i}-{day}",
            "entity": ISSUERS[i][0],
            "available": _day(day),
            "sector": sector,
            "comparable": "large" if i in (4, 8, 11) else "middle",
            "active": active,
            "holdout": i == 3,
        }

    members = [entry(i, "2010-01-01", sector) for i, (_, sector, _) in enumerate(ISSUERS)]
    members.extend([entry(7, "2024-07-10", "Packaging"), entry(7, "2025-11-02", "Packaging", False)])
    return members


def _release(entity: str, name: str, period: int, day: int, value: float, key: str) -> dict:
    return {
        "id": key,
        "entity": entity,
        "name": name,
        "period": period,
        "period_end": _end(period),
        "available": day,
        "value": value,
    }


def _economy(releases: list[dict]) -> tuple[dict, dict]:
    """Generate three quarterly series and the underlying monthly indicators."""
    rng = Random(SEED)
    benchmark = Random(SEED + 101)
    indicators = ["orders", "inputs", "fixing"]
    rules = [
        {"target": target, "indicator": indicator, "aggregation": aggregation, "growth": i < 2}
        for i, (target, indicator, aggregation) in enumerate(
            zip(DRIVERS, indicators, ["sum", "average", "average"], strict=True)
        )
    ]
    rules[1]["weights"] = [0.25, 0.5, 0.25]
    monthly = []
    history = {}
    output, cost, rate = 0.005, 0.007, 0.04
    orders, inputs = 300.0, 100.0
    for t, period in enumerate(PERIODS):
        output = 0.004 + 0.24 * output + rng.uniform(-0.026, 0.026)
        cost = 0.005 + 0.19 * cost + 0.16 * output + rng.uniform(-0.02, 0.02)
        rate = 0.014 + 0.63 * rate + 0.08 * cost + rng.uniform(-0.009, 0.009)
        prior_orders, prior_inputs = orders, inputs
        orders *= 1 + output
        inputs *= 1 + cost
        history[period] = []
        for i, level in enumerate((orders / 3, inputs, rate)):
            shock = (0.008, 0.005, 0.001)[i] * (1 if i == 2 else level)
            x, y = [rng.uniform(-shock, shock) for _ in range(2)]
            values = [round(level + z, 8) for z in (x, y, -x - (2 if i == 1 else 1) * y)]
            for month, value in enumerate(values, 1):
                # A first-day fixing is known even at the Oct 3 decision.
                day = _end(period - 1) + 1 if (i, month) == (2, 1) else _end(period, month) + 12
                record = {
                    "id": f"m{t}.{i}{month}",
                    "name": indicators[i],
                    "period": period,
                    "month": month,
                    "available": day,
                    "value": value,
                }
                if i == 2 and month == 1 and period == Q4:
                    monthly.append({**record, "id": record["id"] + "p", "value": round(value - 0.001, 8)})
                    record["available"] = _day("2025-10-24")
                monthly.append(record)
            if i == 0:
                orders = sum(values)
                result = orders / prior_orders - 1
            elif i == 1:
                inputs = (sum(values) + values[1]) / 4
                result = inputs / prior_inputs - 1
            else:
                result = sum(values) / 3
            # The monthly survey is a proxy. Even when all three readings
            # are known, the benchmark release still contains new information.
            result = round(result + benchmark.uniform(-1, 1) * (0.002 if i < 2 else 0.0005), 10)
            history[period].append(result)
            key = f"q{t}.{i}"
            if i == 0 and period == Q4 - 1:
                releases.append(_release("macro", DRIVERS[i], period, _end(period) + 23, result + 0.002, key + "p"))
                day = _day("2025-11-02")
            else:
                day = _end(period) + 23
            releases.append(_release("macro", DRIVERS[i], period, day, result, key))
    return {"monthly": monthly, "rules": rules, "min_history": 12, "min_errors": 6}, history


def _accounts(i: int, history: dict, releases: list[dict]) -> None:
    """Generate issuer histories independently, preserving the dated Juniper anchors."""
    issuer, sector, delay = ISSUERS[i]
    rng = Random(SEED + i + 1)
    size = 2 if i in (4, 8, 11) else 1
    sensitivity = {"Packaging": 1.0, "Materials": 1.4, "Industrial": 0.7}[sector]
    revenue, fcf, debt = size * (75 + i) * M, size * 7 * M, size * 350 * M
    for t, period in enumerate(PERIODS):
        output, cost, rate = history[period]
        prior_revenue = revenue
        growth = 0.003 + sensitivity * output + rng.uniform(-0.05, 0.05) + (-0.09, 0.04, 0.01, 0.04)[period % 4]
        revenue = round(prior_revenue * (1 + growth))
        gross = round(revenue * (0.4 - 0.6 * cost + rng.uniform(-0.025, 0.025)))
        ebitda = round(gross - revenue * (0.18 + rng.uniform(-0.025, 0.025)))
        interest = round(debt * (rate + 0.022 + rng.uniform(-0.003, 0.003)) / 4)
        debt = round(size * M * (350 + 3 * i + rng.uniform(-25, 25)))
        use = round(revenue * (output + rng.uniform(-0.06, 0.06)))
        cash = 6 + 145 * sensitivity * output - 75 * cost - 65 * (rate - 0.04) + rng.uniform(-6, 6)
        fcf = round(0.22 * fcf + size * M * cash)
        when = _end(period) + delay
        if i == 0 and period == Q4 - 4:
            fcf, revenue = 12 * M, 96 * M
        if period == Q4 and 1 <= i <= 4:
            revenue, ebitda = 100 * M, (15 + 3 * i) * M
            when = _day("2026-02-25" if i == 4 else "2026-02-05")
        revisions = 2 if i == 0 and period == Q4 else 1
        for rev in range(revisions):
            if i == 0 and Q4 - 3 <= period <= Q4:
                day, *data = ACCOUNTS[period - Q4 + 3 + rev]
                when = _day(day)
                revenue, ebitda, gross, interest, use, fcf = [round(v * M) for v in data]
                debt = 400 * M
            values = {
                "fcf": fcf,
                "growth": round(revenue / prior_revenue - 1, 10),
                "gross_margin": round(gross / revenue, 10),
                "ebitda_margin": round(ebitda / revenue, 10),
                "cash_interest": interest,
                "working_capital_change": use,
                "debt": debt,
                "revenue": revenue,
                "ebitda": ebitda,
            }
            for j, (name, value) in enumerate(values.items()):
                # One anchor per sector reports all metrics before the first
                # decision. Other peers phase in from 2023. Dollar EBITDA is
                # also recorded for the four external reconciliation cases.
                start = 26 if i in (1, 5, 9) else 53 + i % 3
                if (
                    issuer != JUNIPER
                    and name != "fcf"
                    and (t < start or (name == "ebitda" and (i > 4 or period != Q4)))
                ):
                    continue
                releases.append(_release(issuer, name, period, when, value, f"r{i}.{t}.{j}{rev}"))


def _guidance() -> list[dict]:
    # Ex-ante seasonal budgets use only a fixed schedule and an independent
    # stream. The one external challenger is supplied for the Q4 review.
    rng = Random(SEED + 100)
    records = []
    for period in range(2018 * 4, PERIODS.stop):
        year = period // 4
        day = _day(f"{year - 1}-12-01")
        season = period % 4
        levels = [(-0.06, 0.05, 0.03, 0.06)[season], 0.40, 0.225, 5 * M, 2 * M, (6 + season) * M]
        for j, (name, _, _) in enumerate(TARGETS):
            value = levels[j] * rng.uniform(0.9, 1.1)
            records.append({
                "id": f"g{period}.{j}",
                "entity": JUNIPER,
                "period": period,
                "name": name,
                "available": day,
                "model": "management",
                "value": round(value, 6) if j < 3 else round(value),
            })
    for iso, model, name, value in [
        ("2025-01-10", "management", "fcf", 10 * M),
        ("2025-01-10", "management", "ebitda_margin", 28 / 100),
        ("2025-09-26", "supplied", "fcf", 6 * M),
        ("2025-10-02", "management", "fcf", 8 * M),
        ("2025-10-02", "management", "ebitda_margin", 29 / 125),
    ]:
        records.append({
            "id": f"{model}-{iso}" if name == "fcf" else f"{model}-{iso}-margin",
            "entity": JUNIPER,
            "period": Q4,
            "name": name,
            "available": _day(iso),
            "model": model,
            "value": value,
        })
    return records


def _spec() -> dict:
    releases = []
    nowcast, history = _economy(releases)
    for i in range(len(ISSUERS)):
        _accounts(i, history, releases)
    targets = []
    for name, direction, columns in TARGETS:
        targets.append({
            "name": name,
            "unit": "decimal" if name == "growth" or name.endswith("margin") else "USD",
            "higher_better": direction,
            "dynamics": {
                "names": columns,
                "orders": [{"p": 1, "q": 0}, {"p": 1, "q": 1}],
                "seasonal": name in ("growth", "fcf"),
            },
            "interactions": [columns[0]],
            "growth_of": "revenue" if name == "growth" else None,
        })
    restrictions = [
        {"driver": name, "unit": "decimal", "horizon": h, "value": delta, "relative": True, "variance": 0.0}
        for name, h, delta in [("output", 1, -0.02), ("output", 2, -0.02), ("cost", 1, 0.01), ("rate", 1, 0.02)]
    ]
    combinations = [
        {
            "name": method,
            "spec": {
                "models": ["management", "seasonal", "dynamic"],
                "method": method,
                "window": 8,
                "distribution": False,
            },
        }
        for method in ("equal", "inverse_mse")
    ]
    combinations.append({
        "name": "mixture",
        "spec": {"models": ["dynamic", "pooled"], "method": "equal", "window": 8, "distribution": True},
    })
    return {
        "calendar": [{"period": p, "period_end": _end(p)} for p in PERIODS],
        "decisions": _decisions(),
        "issuers": [JUNIPER],
        "targets": targets,
        "drivers": [{"name": name, "unit": "decimal"} for name in DRIVERS],
        "models": ["management", "seasonal", "supplied", "dynamic", "arima", "pooled", "within", "quantile"],
        "combinations": combinations,
        "scenarios": [{"name": "downside", "restrictions": restrictions}],
        "simulation": {"seed": SEED, "replications": 199, "retain_draws": False},
        "max_lags": 2,
        "membership": _members(),
        "guidance": _guidance(),
        "nowcast": nowcast,
        "releases": releases,
    }


def _verify(spec: dict) -> None:
    """Pin the September and October decisions without importing the forecast engine."""
    ids = set()
    for table in [spec["membership"], spec["guidance"], spec["nowcast"]["monthly"], spec["releases"]]:
        for row in table:
            if row["id"] in ids:
                raise ValueError(f"Duplicate release {row['id']}")
            ids.add(row["id"])
    expected = {(issuer, p) for issuer, _, _ in ISSUERS for p in PERIODS}
    if {(r["entity"], r["period"]) for r in spec["releases"] if r["name"] == "fcf"} != expected:
        raise ValueError("Every issuer must have a continuous quarterly cash-flow archive")
    for decision in spec["decisions"]:
        if decision["cutoff"] >= decision["decision"] or decision["origin"] + max(decision["horizons"]) not in PERIODS:
            raise ValueError("A cutoff or horizon is outside the replay calendar")
    september = next(row["cutoff"] for row in spec["decisions"] if row["id"] == "2025-09-30")
    cash = [r for r in spec["releases"] if r["entity"] == JUNIPER and r["name"] == "fcf"]
    if max(r["period"] for r in cash if r["available"] <= september) != Q4 - 2:
        raise ValueError("September must recurse from Juniper's June accounts")
    seasonal = next(r["value"] for r in cash if r["period"] == Q4 - 4)
    actuals = sorted((r["available"], r["value"]) for r in cash if r["period"] == Q4)
    if actuals != [(20494, 4 * M), (20518, 3 * M)]:
        raise ValueError("Juniper first and revised outcomes differ from the credit case")
    for day, expected in [("2025-09-30", [6, 8, 2]), ("2025-10-03", [4, 8, 2])]:
        cutoff = next(row["cutoff"] for row in spec["decisions"] if row["id"] == day)
        visible = [r for r in spec["guidance"] if r["name"] == "fcf" and r["period"] == Q4 and r["available"] <= cutoff]
        latest = {r["model"]: r["value"] for r in sorted(visible, key=lambda row: row["available"])}
        forecasts = [latest["management"], seasonal, latest["supplied"]]
        for revision, (_, actual) in enumerate(actuals):
            if [value - actual for value in forecasts] != [(error + revision) * M for error in expected]:
                raise ValueError(f"Incorrect dated forecast errors on {day}")


def _main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Verify the fixture without writing any files")
    args = parser.parse_args()
    spec = _spec()
    _verify(spec)
    # Keep each observation on one line to allow direct inspection of revisions.
    text = json.dumps(spec, separators=(",", ":"), allow_nan=False).replace("},{", "},\n{") + "\n"
    if args.check:
        if text.encode() != OUTPUT.read_bytes():
            raise SystemExit("The borrower fixture differs from its generator")
    else:
        OUTPUT.write_text(text, encoding="utf-8")


if __name__ == "__main__":
    _main()

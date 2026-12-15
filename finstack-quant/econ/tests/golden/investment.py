"""Add synthetic loan, macro and market histories to the Juniper quarterly archive.

Run with uv run --no-sync python finstack-quant/econ/tests/golden/investment.py.
The compact replay has 12 listed peers and four historical defaults. --full
builds a 240-name research sample under target/. --check compares the chosen
file with a fresh generation. No fit or forecast is taken from the Rust engine.
"""

import argparse
from datetime import timedelta
import json
import math
from pathlib import Path
from random import Random
from statistics import NormalDist
import sys

from quarterly_borrower import EPOCH, ISSUERS, OUTPUT, PERIODS, SEED, M, _end

FIRST = 2018 * 4
LAST = 2028 * 4 + 3
Q4 = 2025 * 4 + 3
MARKET = 2023 * 12 + 1  # First characteristics available for the March decision.
SECTORS = ["Packaging", "Materials", "Industrial"]


def _market(output: dict[int, float], rate: dict[int, float]) -> list[dict]:
    """Broad index total returns, decimal surprises and lagged monthly statistics."""
    macro, returns = Random(SEED + 501), Random(SEED + 502)
    months = []
    for month in range(2010 * 12, 2027 * 12):
        period = month // 3
        growth = output[period]
        shock = macro.uniform(-0.004, 0.004)
        cash = rate[period - 1 if period > PERIODS.start else period] / 12
        # Deliberate shift in the equity factor's variance. Growth is a
        # latent driver of returns. The series is only published later.
        scale = 0.055 if month // 9 % 4 == 1 else 0.012
        equity = cash + growth - 3 * shock + returns.gauss(0, scale)
        treasury = cash - 6 * shock + returns.gauss(0, 0.004)
        ig = cash + 0.25 * equity - 4 * shock + returns.gauss(0, 0.006)
        hy = cash + 0.6 * equity - 2 * shock + returns.gauss(0, 0.012)
        months.append({
            "period": month,
            "end": _end(period, month % 3 + 1),
            "available": _end(period, month % 3 + 1),
            "returns": [round(x, 8) for x in (treasury, ig, hy, equity, cash)],
            "shock": round(shock, 8),
            "employment": round(0.4 * growth + macro.uniform(-0.006, 0.006), 7),
            "credit": round(-0.5 * growth + macro.uniform(-0.009, 0.009), 7),
            "inflation": round(0.002 + 0.1 * growth + macro.uniform(-0.005, 0.005), 7),
        })
    return months


def _accounts(i: int, output: dict[int, float]) -> list[int]:
    """Incremental FCF releases in USD, available 35 days after fiscal close."""
    rng = Random(SEED + 1000 + i)
    return [round(M * (5 + i % 8 + (125 if q < 2020 * 4 else 90) * output[q] + rng.uniform(-7, 7))) for q in PERIODS]


def _credit(i: int, fcf: dict[int, int]) -> tuple[list[int], list[dict]]:
    """Grades as of each close since 2017 Q4, and first exits of successive loans."""
    grades, loans = [i % 3], []
    ratings, funding = Random(SEED + 2000 + i), Random(SEED + 3000 + i)
    # Include refinancings before a later default and an early censoring.
    defaults = {12: FIRST + 9, 13: FIRST + 11, 14: FIRST + 14, 15: FIRST + 18, 2: 2026 * 4 + 1}
    start = FIRST
    for q in range(FIRST, LAST + 1):
        # The last known FCF is from q-2. After the archive ends we
        # continue outcome observation only, with its last released value.
        cash = fcf[min(q - 2, PERIODS.stop - 1)] / M
        downgrade = ratings.random() + (8 - cash) / 140
        grade = max(0, min(2, grades[-1] + int(downgrade > 0.85) - int(downgrade < 0.15)))
        if q == defaults.get(i) or (i >= 16 and ratings.random() < 0.002 + 0.002 * grade):
            grade = 3
        grades.append(grade)
        event = None
        if grade == 3:
            event = "default"
        elif q - start == 15:
            event = "maturity"
        elif (i == 12 and q == FIRST + 4) or funding.random() < 0.04:
            event = "refinancing"
        elif funding.random() < 0.025:
            event = "prepayment"
        if event or q == LAST or (i == 7 and q == Q4):
            loans.append({
                "start": start,
                "opened": _end(start - 1) + 1,
                "end": q,
                "reported": _end(q),
                "event": event,
            })
            start = q + 1
        if grade == 3 or (i == 7 and q == Q4):
            break
    return grades, loans


def _listing(i: int, market: list[dict], grades: list[int]) -> list[dict]:
    """Characteristics at close and total returns for the month just ended."""
    rng, noise = Random(SEED + 4000 + i), Random(SEED + 5000 + i)
    end = 3 * (FIRST + len(grades) - 2) + 2
    if i == 7:
        end -= 1  # Pulp leaves the peer universe during November 2025.
    observations = []
    value = 0.0
    beta = 0.6 + rng.random()
    for month in market:
        t = month["period"]
        if not MARKET <= t <= end:
            continue
        # Plant predictability in the prior value signal only. Null signals
        # have their own stream and never enter the return simulation.
        _, ig, _, equity, _ = month["returns"]
        bond = ig + 0.003 * value + rng.gauss(0, 0.006)
        stock = beta * equity + 0.009 * value + rng.gauss(0, 0.02)
        if t == end and grades[-1] == 3:
            bond, stock = -0.6, -1.0
        value = 0.64 * value + rng.uniform(-1, 1)
        observations.append({
            "period": t,
            "available": month["end"],
            "bond": round(bond, 7),
            "stock": round(stock, 7),
            "spread_bp": round(150 + 30 * value + 3 * (i % 9), 2),
            "value": round(value, 5),
            "null_signal": round(noise.uniform(-1, 1), 5),
        })
    return observations


def _announcement_study(archive: dict, market: list[dict], companies: list[dict]) -> dict:
    """Synthetic weekday exchange, monthly total returns split over daily sessions."""
    sessions, index = [], []
    rng = Random(SEED + 9000)

    def daily(total: float, count: int) -> list[float]:
        shocks = [rng.gauss(0, 0.007) for _ in range(count)]
        drift = (math.log1p(total) - sum(shocks)) / count
        return [round(math.expm1(shock + drift), 9) for shock in shocks]

    assets = [{"issuer": firm["name"], "returns": [], "announcements": []} for firm in companies[:3]]
    for m in market:
        month = m["period"]
        if not 2025 * 12 <= month < 2025 * 12 + 9:
            continue
        start = _end(month // 3, month % 3) + 1
        days = [d for d in range(start, m["end"] + 1) if (EPOCH + timedelta(days=d)).weekday() < 5]
        sessions.extend(days)
        index.extend(daily(m["returns"][3], len(days)))
        for firm, asset in zip(companies[:3], assets, strict=True):
            asset["returns"].extend(daily(firm["listed"][month - MARKET]["stock"], len(days)))
    for asset in assets:
        dates = [
            r["available"]
            for r in archive["releases"]
            if r["entity"] == asset["issuer"] and r["name"] == "fcf" and r["period"] in (2025 * 4, 2025 * 4 + 1)
        ]
        asset["announcements"] = [next(s for s in sessions if s > day) for day in dates]
    return {
        "sessions": sessions,
        "market": index,
        "assets": assets,
        "estimation": 50,
        "gap": 3,
        "before": 1,
        "after": 1,
        "level": 0.95,
    }


def _study(full: bool) -> dict:
    archive = json.loads(OUTPUT.read_bytes())
    output, rate, cash = {}, {}, {}
    for r in archive["releases"]:
        if r["name"] == "output":
            output[r["period"]] = r["value"]
        if r["name"] == "rate":
            rate[r["period"]] = r["value"]
        if r["name"] == "fcf":
            cash.setdefault(r["entity"], {}).setdefault(r["period"], r["value"])
    market = _market(output, rate)
    companies = []
    for i in range(240 if full else 16):
        name = ISSUERS[i][0] if i < len(ISSUERS) else f"Firm-{i:03}"
        extra = [] if name in cash else _accounts(i, output)
        series = cash[name] if name in cash else dict(zip(PERIODS, extra, strict=True))
        grades, loans = _credit(i, series)
        # New names cease filing after their default.
        extra = extra[: FIRST + len(grades) - 1 - PERIODS.start]
        # Keep opening exposure separate from the grade and observation
        # confirmations at close. A replacement has its own opening record.
        history = [
            {
                "period": q,
                "grade": grades[q - FIRST + 1],
                "available": _end(q),
                "observed": _end(q),
                "facility": loan["start"],
                "confirmed": _end(q - 1) + 1,
            }
            for loan in loans
            for q in range(loan["start"], loan["end"] + 1)
        ]
        sector = ISSUERS[i][1] if i < len(ISSUERS) else SECTORS[i % len(SECTORS)]
        membership = []
        exit_event = None
        if loans[-1]["end"] >= MARKET // 3:
            membership.append({"available": _end(MARKET // 3, MARKET % 3 + 1), "sector": sector})
            if i == 7:
                membership.append({"available": _end(2024 * 4 + 1) + 10, "sector": "Packaging"})
            if i == 7 or grades[-1] == 3:
                terminal = loans[-1]["end"] * 3 + (1 if i == 7 else 2)
                exit_event = {
                    "period": terminal,
                    "available": _end(terminal // 3, terminal % 3 + 1),
                    "kind": "delisting" if i == 7 else "default",
                }
        companies.append({
            "name": name,
            "extra_fcf": [
                {
                    "id": f"{name}-{q}",
                    "entity": name,
                    "name": "fcf",
                    "period": q,
                    "period_end": _end(q),
                    "available": _end(q) + 35,
                    "value": value,
                }
                for q, value in enumerate(extra, PERIODS.start)
            ],
            "membership": membership,
            "exit": exit_event,
            "initial_grade": grades[0],
            "grades": history,
            "loans": loans,
            "duration": round(Random(SEED + 6000 + i).uniform(1, 7), 4),
            "beta": round(0.6 + Random(SEED + 4000 + i).random(), 5),
            "log_size": round(Random(SEED + 7000 + i).uniform(8, 14), 3),
            "listed": _listing(i, market, grades),
        })
    return {
        "calendar": [{"period": q, "period_end": _end(q)} for q in range(PERIODS.stop, LAST + 1)],
        "market": market,
        "issuers": companies,
        "announcements": _announcement_study(archive, market, companies),
    }


def _check(study: dict) -> None:
    if len({r["name"] for r in study["issuers"]}) != len(study["issuers"]):
        raise ValueError("Expected unique borrowers")
    for firm in study["issuers"]:
        left = FIRST
        for loan in firm["loans"]:
            if loan["start"] != left or loan["end"] < left:
                raise ValueError("Synthetic facilities must be contiguous and cannot overlap")
            left = loan["end"] + 1
        if left - FIRST != len(firm["grades"]):
            raise ValueError("Grade and hazard risk intervals do not match")
        if any(g["grade"] == 3 for g in firm["grades"][:-1]):
            raise ValueError("Borrower observed after default")
        if firm["grades"][-1]["grade"] == 3 and firm["loans"][-1]["event"] != "default":
            raise ValueError("Open loan must terminate at issuer default")
    if len(study["issuers"][0]["grades"]) != LAST - FIRST + 1:
        raise ValueError("Juniper must cover every 12-quarter outcome")
    episodes = [r["event"] for r in study["issuers"][12]["loans"]]
    if "refinancing" not in episodes or episodes[-1] != "default":
        raise ValueError("Missing borrower default after refinancing")


def _hazards(spec: dict, step: int) -> list[float]:
    """Rebuild conditional logits from raw coefficients, age and FCF."""
    age = spec["entry"] + step
    weights = [math.exp(a + b * spec["x"][step][0] + c * math.log(age)) for a, b, c in spec["fit"]["coefficients"]]
    return [weight / (1 + sum(weights)) for weight in weights]


def _verify_trace(path: Path, study: dict) -> None:
    """Independent products of transition probabilities, conditional on fitted coefficients."""
    calls = {call["id"].split("/", 1)[1]: call for call in json.loads(path.read_bytes())}
    normal = NormalDist()
    origin = Q4 - 2
    checked = 0

    def compare(actual: list[float], expected: list[float]) -> None:
        if any(not math.isclose(a, b, rel_tol=0, abs_tol=1e-11) for a, b in zip(actual, expected, strict=True)):
            raise ValueError(f"Independent credit path differs: {actual} vs {expected}")

    for firm in study["issuers"]:
        history = firm["grades"]
        if len(history) <= origin - FIRST or history[origin - FIRST]["grade"] == 3:
            continue
        start = history[origin + 1 - FIRST]["facility"]
        for scenario in ("base", "downside"):
            prefix = f"{firm['name']}/{scenario}"
            key = f"{prefix}/loan-{start}"
            borrower = calls[f"predict_survival/{prefix}/borrower"]
            conditional = calls[f"predict_survival/{key}"]
            joint = calls[f"facility_path/{key}"]["expected"]["curve"]
            grades = calls[f"predict_migration/{prefix}/grades"]
            ordered = grades["args"][0]["fit"]
            transitions = grades["expected"]["transitions"]
            beta, slope = ordered["coefficients"]
            matrix = [[float(i == j) for j in range(4)] for i in range(4)]
            alive = outstanding = 1.0
            incidence = [0.0] * 4
            for t, (fcf, row, migration) in enumerate(zip(borrower["args"][0]["x"], joint, transitions, strict=True)):
                (default,) = _hazards(borrower["args"][0], t)
                refinance, prepay = _hazards(conditional["args"][0], t)
                alive *= 1 - default
                compare(borrower["expected"]["curve"][t]["incidence"], [1 - alive])
                # Default takes priority over scheduled payoff. A paid loan
                # remains closed however the issuer subsequently migrates.
                incidence[0] += outstanding * default
                outstanding *= 1 - default
                if origin + 2 - start + t == 16:
                    incidence[1] += outstanding
                    outstanding = 0.0
                else:
                    incidence[2] += outstanding * refinance
                    incidence[3] += outstanding * prepay
                    outstanding *= 1 - refinance - prepay
                compare(row["incidence"] + [row["survival"]], [*incidence, outstanding])
                step = []
                for grade in range(3):
                    mean = beta * grade + slope * fcf[0]
                    a, b = (normal.cdf(c - mean) for c in ordered["cutpoints"])
                    step.append([(1 - default) * p for p in (a, b - a, 1 - b)] + [default])
                step.append([0.0, 0.0, 0.0, 1.0])
                matrix = [
                    [sum(p * q for p, q in zip(prev, col, strict=True)) for col in zip(*step, strict=True)]
                    for prev in matrix
                ]
                for actual, expected in zip(migration, matrix, strict=True):
                    compare(actual, expected)
                checked += 1
    expected_count = 112 if len(study["issuers"]) == 16 else 1656
    if checked != expected_count:
        raise ValueError(f"Expected {expected_count} issuer, scenario and horizon combinations, got {checked}")
    sys.stdout.write(f"Verified {checked} issuer, scenario and horizon combinations\n")


def _main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--full", action="store_true", help="Use 240 issuers and write to target/investment.json")
    parser.add_argument("--check", action="store_true", help="Verify inputs and bytes without writing")
    parser.add_argument("--verify-trace", type=Path, help="Check a Rust replay using independent probability products")
    args = parser.parse_args()
    study = _study(args.full)
    _check(study)
    text = json.dumps(study, separators=(",", ":"), allow_nan=False).replace("},{", "},\n{") + "\n"
    destination = Path("target/investment.json") if args.full else OUTPUT.with_name("investment.json")
    if args.verify_trace:
        _verify_trace(args.verify_trace, study)
    if args.check or args.verify_trace:
        if text.encode() != destination.read_bytes():
            raise SystemExit(f"{destination} differs from the generated study")
    else:
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_text(text, encoding="utf-8")


if __name__ == "__main__":
    _main()

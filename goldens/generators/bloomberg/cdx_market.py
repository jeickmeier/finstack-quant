"""Replay the Bloomberg CDX IG 46 trade and all 19 IG and HY 47 observations.

Run `uv run --no-sync python goldens/generators/bloomberg/cdx_market.py --csv results.csv`.
The command exits with status 1 if any market comparison misses its active
fixture tolerance. The dated controls give price context only. The market uses
underlying quotes and ticket volatilities. Each option's market value,
forward and Greeks are comparison data only.
"""

import argparse
from copy import deepcopy
import csv
from datetime import date
from decimal import Decimal
import json
from math import isfinite
from pathlib import Path
from statistics import mean

from finstack_quant.calibration import calibrate
from finstack_quant.valuations.instruments import price_instrument

IG46 = (
    Path(__file__).resolve().parents[3]
    / "finstack-quant/valuations/tests/golden/data/pricing/bloomberg/cds_option/cdx_ig_46_payer_atm_jun26.json"
)


def _ig46_dated(fixture):
    """Restore the previous IG 46 dated control including its original market conventions."""
    control = deepcopy(fixture)
    control["instrument"]["instrument"]["spec"]["spread_model"] = "dated"
    envelope = control["market"]["envelope"]
    discount, _ = envelope["plan"]["steps"]
    discount["overnight_projection"]["index_id"] = "USD-SOFR-OIS"
    discount["interpolation"] = "linear"
    discount["conventions"]["curve_day_count"] = None
    for quote in envelope["market_data"]:
        if quote["kind"] == "rate_quote":
            quote["index"] = "USD-SOFR-OIS"
        elif quote["kind"] == "cds_quote":
            quote["type"] = "cds_par_spread"
            del quote["coupon_bp"]
    return control


def _series47_fixtures(index, count):
    """Require one common market per index, keeping repeated observations separate."""
    fixtures = [json.loads(path.read_text()) for path in sorted(IG46.parent.glob(f"cdx_{index.lower()}_47_*.json"))]
    if len(fixtures) != count or any(f["market"] != fixtures[0]["market"] for f in fixtures):
        raise ValueError(f"Expected {count} {index} 47 observations on the same market")
    return fixtures


def _calibrate(envelope):
    result = calibrate(envelope)
    if not result.success:
        raise ValueError(f"Calibration failed for {envelope['plan']['id']}")
    return result.market


def _comparison(actual, expected, tol):
    """Match valuations/tests/golden/tolerance.rs, including the denominator floor."""
    if not (isfinite(actual) and isfinite(expected)):
        raise ValueError("Non-finite CDX comparison")
    error = actual - expected
    rel = abs(error) / max(abs(expected), 1e-12)
    passed = ("abs" in tol and abs(error) <= tol["abs"]) or ("rel" in tol and rel <= tol["rel"])
    return {
        "expected": expected,
        "actual": actual,
        "error": error,
        "abs_error": abs(error),
        "relative_error": rel,
        "abs_tol": tol.get("abs"),
        "rel_tol": tol.get("rel"),
        "passed": passed,
    }


def _rows(fixture, series, market, original_npv=None):
    """Compare archived outputs and isolate the price impact of the model choice."""
    as_of = fixture["metadata"]["valuation_date"]
    instrument = fixture["instrument"]
    today = date.fromisoformat(as_of)
    model = fixture["model"]
    dated = deepcopy(instrument)
    dated["instrument"]["spec"]["spread_model"] = "dated"
    dated_npv = price_instrument(dated, market, today, model=model).price
    spec = instrument["instrument"]["spec"]
    strike = spec["strike"]
    metrics = [name for name in fixture["expected"] if name != "npv"]
    result = price_instrument(instrument, market, today, model=model, metrics=metrics)
    for name, expected in fixture["expected"].items():
        actual = result.price if name == "npv" else result.metrics[name]
        yield {
            "series": series,
            "screen": spec["attributes"]["meta"].get("screen_number", "main"),
            "fixture": fixture["metadata"]["name"],
            "as_of": as_of,
            "expiry": spec["expiry"],
            "exercise_settle": spec["exercise_settlement_date"],
            "side": {"call": "payer", "put": "receiver"}[spec["option_type"]],
            "strike_bp": Decimal(strike["spread"]) * 10_000 if "spread" in strike else None,
            "strike_price_pct": strike.get("clean_price_pct"),
            "vol_pct": Decimal(str(spec["instrument_pricing_overrides"]["market_quotes"]["implied_volatility"])) * 100,
            "metric": name,
            "unit": {"par_spread": "bp", "delta": "ratio", "gamma": "ratio"}.get(name, "USD"),
            **_comparison(actual, expected, fixture["tolerances"][name]),
            "dated_npv_usd": dated_npv if name == "npv" else None,
            "original_dated_npv_usd": original_npv if name == "npv" else None,
        }


def _replay():
    """Calibrate once per market and retain the repeated March receiver separately."""
    fixture = json.loads(IG46.read_text())
    control = _ig46_dated(fixture)
    original = price_instrument(
        control["instrument"],
        _calibrate(control["market"]["envelope"]),
        date.fromisoformat(control["metadata"]["valuation_date"]),
        model=control["model"],
    )
    yield from _rows(fixture, "IG46", _calibrate(fixture["market"]["envelope"]), original.price)
    for index, count in (("IG", 12), ("HY", 7)):
        december = _series47_fixtures(index, count)
        market = _calibrate(december[0]["market"]["envelope"])
        for ticket in december:
            yield from _rows(ticket, f"{index}47", market)


def _main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--csv", type=Path, help="write all metric-level comparisons, including misses")
    args = parser.parse_args()
    rows = list(_replay())
    if args.csv:
        with args.csv.open("w", newline="") as output:
            writer = csv.DictWriter(output, fieldnames=rows[0], lineterminator="\n")
            writer.writeheader()
            writer.writerows(rows)
    prior = next(row["original_dated_npv_usd"] for row in rows if row["original_dated_npv_usd"] is not None)
    print(f"IG 46 dated control with the original market USD {prior:,.2f}")
    print("Series  Screen   Bloomberg USD      Dated USD     Market USD      Error USD    Failed metrics")
    for row in rows:
        if row["metric"] != "npv":
            continue
        misses = [
            r["metric"]
            for r in rows
            if r["series"] == row["series"] and r["screen"] == row["screen"] and not r["passed"]
        ]
        print(
            f"{row['series']:6} {row['screen']:>7} {row['expected']:15,.2f} {row['dated_npv_usd']:14,.2f}"
            f" {row['actual']:14,.2f} {row['error']:+14,.2f}    {', '.join(misses) or 'none'}"
        )
    for index in ("IG", "HY"):
        dec = [r for r in rows if r["series"] == f"{index}47" and r["metric"] == "npv"]
        print(f"{index} 47 mean absolute premium error USD {mean(r['abs_error'] for r in dec):,.2f}")
    passed = sum(row["passed"] for row in rows)
    print(f"Within active fixture tolerances {passed}/{len(rows)}")
    return int(passed != len(rows))


if __name__ == "__main__":
    raise SystemExit(_main())

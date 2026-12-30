"""QuantLib verification for ``finstack-quant/models/tests/fixtures/quantlib_implied_vol.json``.

Run from the repository root with
``uv run --no-sync python -m goldens.generators.quantlib.implied_vol_reference``.

Verifies every Black-76 and Bachelier premium in ``quantlib_implied_vol.json``
against QuantLib's ``blackFormula`` and ``bachelierBlackFormula`` (unit
discount factor). Imports nothing from ``finstack_quant`` and writes no files.
"""

from __future__ import annotations

import json
import math
from pathlib import Path
import sys

import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

REPO_ROOT = Path(__file__).resolve().parents[3]
FIXTURE = REPO_ROOT / "finstack-quant/models/tests/fixtures/quantlib_implied_vol.json"


def _ql_premium(model: dict[str, object], vol: float) -> float:
    opt_type = ql.Option.Call if bool(model["is_call"]) else ql.Option.Put
    forward = float(model["forward"])  # type: ignore[arg-type]
    strike = float(model["strike"])  # type: ignore[arg-type]
    expiry = float(model["expiry"])  # type: ignore[arg-type]
    stddev = vol * math.sqrt(expiry)
    kind = model["kind"]
    if kind == "black76":
        return float(ql.blackFormula(opt_type, strike, forward, stddev, 1.0))
    if kind == "bachelier":
        return float(ql.bachelierBlackFormula(opt_type, strike, forward, stddev, 1.0))
    msg = f"Unsupported implied-vol model kind: {kind!r}"
    raise ValueError(msg)


def main() -> int:
    """Verify every case in ``quantlib_implied_vol.json`` against QuantLib."""
    rows: list[dict[str, object]] = json.loads(FIXTURE.read_text(encoding="utf-8"))
    checked = 0
    failures = 0
    for row in rows:
        expected = row["expected"]
        if not isinstance(expected, dict) or "volatility" not in expected:
            continue
        model = row["model"]
        if not isinstance(model, dict):
            msg = f"Expected model dict for {row.get('id')!r}"
            raise TypeError(msg)
        vol = float(expected["volatility"])
        recorded = float(row["premium"])  # type: ignore[arg-type]
        ql_val = _ql_premium(model, vol)
        err = abs(ql_val - recorded)
        bound = max(1e-12, 1e-10 * abs(recorded))
        checked += 1
        if err > bound:
            print(f"FAIL {row['id']}: ql={ql_val!r} recorded={recorded!r} err={err:.3e}")
            failures += 1
    if failures:
        print(f"FAILED: {failures}/{checked} cases exceeded tolerance", file=sys.stderr)
        return 1
    print(f"PASS: verified {checked} QuantLib Black-76/Bachelier implied-vol cases")
    return 0


if __name__ == "__main__":
    sys.exit(main())

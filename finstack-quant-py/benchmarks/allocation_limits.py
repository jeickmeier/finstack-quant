"""Single-process allocation capacity probe. Run separately from timing samples."""

import json
import resource
import sys
from time import perf_counter_ns

from finstack_quant import portfolio


def _peak_bytes() -> int:
    rss = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss
    return rss if sys.platform == "darwin" else rss * 1024


def _check(result, request) -> None:
    if json.loads(result.source.to_json()) != request:
        raise AssertionError("wrong allocation source")
    # Equal shares of 120,000 whole units. Each sleeve receives one unit.
    for row, strategy in zip(result.allocations, request["strategies"], strict=True):
        if row["id"] != strategy["id"] or row["weight"] != 8.333333333333334e-6 or row["capital"] != "1":
            raise AssertionError(row)


def _run() -> None:
    request = {
        "scheme": "equal",
        "total_capital": "120000",
        "capital_decimal_places": 0,
        "strategies": [{"id": f"s{i}"} for i in range(120000)],
    }
    readings = []
    restored_input = ""
    for stage in ("solve", "restore", "reject"):
        if stage == "reject":
            request["strategies"].extend({"id": f"s{i}"} for i in range(120000, 125001))
        wire = restored_input if stage == "restore" else json.dumps(request, separators=(",", ":"))
        start = perf_counter_ns()
        try:
            result = (
                portfolio.WeightAllocationResult.from_json(wire)
                if stage == "restore"
                else portfolio.allocate_weights(portfolio.WeightAllocationSpec.from_json(wire))
            )
        except ValueError as exc:
            if stage != "reject" or "allocation workspace bytes" not in str(exc):
                raise
        else:
            if stage == "reject":
                raise AssertionError("oversized allocation accepted")
        elapsed = perf_counter_ns() - start
        readings.append({
            "stage": stage,
            "input_bytes": len(wire.encode()),
            "ns": elapsed,
            "peak_rss_bytes": _peak_bytes(),
        })
        if stage != "reject":
            _check(result, request)
            if stage == "solve":
                restored_input = result.to_json()
            del result
    json.dump(readings, sys.stdout)


if __name__ == "__main__":
    _run()

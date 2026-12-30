"""Reproduce the 512-panel seed-7 audit and compare candidate methods.

Run uv run --no-sync python finstack-quant/econ/tests/reference/signal_audit.py
with the Python package installed. The separate R script holds the locked
qualification sample. This smaller audit is diagnostic and uses its own seed.
"""

import json
import math
import random
from statistics import NormalDist
import sys

import numpy as np

from finstack_quant import econ


def bartlett(x: np.ndarray, width: int) -> bool:
    """Check the two-sided 5% Bartlett test against zero on dense dates."""
    centered = x - x.mean()
    var = centered @ centered
    for k in range(1, width):
        var += 2 * (1 - k / width) * (centered[:-k] @ centered[k:])
    return bool(abs(x.sum()) > NormalDist().inv_cdf(0.975) * math.sqrt(var))


def block_test(x: np.ndarray, length: int, rng: np.random.Generator) -> bool:
    """Resample common calendar blocks of already-formed spread observations."""
    # All dates are complete here. Use the same row for every asset by
    # resampling the paired high-minus-low score. Studentize with block SD.
    windows = np.lib.stride_tricks.sliding_window_view(x, length).mean(axis=1)
    blocks = x.reshape(-1, length).mean(axis=1)
    draws = rng.choice(windows - windows.mean(), (399, len(blocks)))
    simulated = draws.mean(axis=1) / draws.std(axis=1, ddof=1)
    observed = blocks.mean() / blocks.std(ddof=1)
    return bool((1 + (np.abs(simulated) >= abs(observed)).sum()) / 400 < 0.05)


def main() -> None:
    """Compare spread rejection counts. Fail if coverage drops silently."""
    rng = random.Random(7)
    bootstrap = np.random.default_rng(5512)
    spec = json.loads(econ.schema.get("evaluate_signals_spec.schema.json"))["examples"][0]
    spec.update(
        as_of=251,
        horizons=[1, 12],
        exits=[],
        signals=[
            {"entity": f"A{i}", "period": t, "available": t, "member": True, "values": [i + 1.0]}
            for t in range(240)
            for i in range(4)
        ],
    )
    counts = np.zeros((2, 4), dtype=int)
    for _ in range(512):
        spec["returns"] = [
            {"entity": a, "period": t, "available": t, "value": 0.0 if a == spec["benchmark"] else rng.gauss(0, 0.01)}
            for t in range(1, 252)
            for a in ["A0", "A1", "A2", "A3", spec["benchmark"]]
        ]
        for j, result in enumerate(econ.evaluate_signals(spec)["horizons"]):
            summary = result["study"]["delays"][0]
            x = np.array([d["spread"] for d in summary["dates"]])
            if len(x) != 240 or summary["spread"]["p_value"] is None:
                raise ValueError("All 240 valid windows must contribute to supported spread inference")
            h = result["horizon"]
            rho = np.corrcoef(x[1:], x[:-1])[0, 1]
            # Andrews AR(1) plug-in bandwidth for the Bartlett kernel.
            alpha = 4 * rho**2 / (1 - rho**2) ** 2
            bandwidth = min(len(x) - 1, math.floor(1.1447 * (alpha * len(x)) ** (1 / 3)))
            counts[j] += [
                bartlett(x, h),
                bartlett(x, bandwidth + 1),
                block_test(x, max(12, 4 * h), bootstrap),
                summary["spread"]["p_value"] < 0.05,
            ]
    sys.stdout.write(f"1 and 12 months. Bartlett h-1, AR(1) plug-in, moving blocks, evaluate_signals\n{counts}\n")
    if counts[:, 0].tolist() != [26, 76]:
        raise ValueError("The original two reference calculations no longer match the audit")


if __name__ == "__main__":
    main()

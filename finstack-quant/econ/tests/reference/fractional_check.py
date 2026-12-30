"""Emit direct Quant results for the paired offline fracdiff check in fractional_check.R."""

import json
import sys

from finstack_quant import __version__, econ

levels = [2.0, -1.0, 4.0, 3.0, 1.0, -2.0, 3.0, 1.0, 0.0, 2.0, -3.0, -1.0]
gph = econ.memory_test({"y": levels, "method": "gph", "bandwidth": 5, "trim": 0, "null": 0.0})
series = []
for order in (0.25, -0.3):
    fit = econ.arfima({
        "y": levels,
        "p": 0,
        "q": 0,
        "d": order,
        "mean": True,
        "method": "conditional",
        "truncation": 11,
        "horizon": 1,
        "fixed": {"ar": [], "ma": [], "mean": 0.75, "variance": 1.0},
    })
    series.append(fit["innovations"])

json.dump(
    {
        "python": sys.version.split()[0],
        "quant": __version__,
        "levels": levels,
        "d": gph["d"],
        "std_error": gph["std_error"],
        "series": series,
    },
    sys.stdout,
    allow_nan=False,
)
sys.stdout.write("\n")

"""Check Quant's complete-calendar projections against the offline R controls in series.md."""

from math import isclose

from finstack_quant import econ


def _check_projections() -> None:
    x = [-1, 2, 0, 1, -2, 3, -1, 2, 1, -3, 0, 1, -1, 2, 0, -2, 3, -1, 1, 2]
    y = [2, 7, 3, 7, -1, 6, 2, 8, 4, -1, 3, 4, 1, 6, 2, -2, 10, 2, 5, 8]
    fit = econ.projections({
        "rows": [
            {"period": period, "shock": shock, "outcome": outcome}
            for period, (shock, outcome) in enumerate(zip(x, y, strict=True), start=1)
        ],
        "horizons": [0, 1, 2],
        "lags": 1,
        "cumulative": False,
        "level": 0.95,
        "inference": "white",
        "method": "linear",
    })
    targets = [
        (0, 19, 1.8530384147772123, 0.038020405529936074),
        (1, 18, -1.1475261668319849, 0.24436552140748047),
        (2, 17, 0.5231108725472652, 0.12935066117756946),
    ]
    for response, (horizon, dates, slope, variance) in zip(fit["responses"], targets, strict=True):
        if response["horizon"] != horizon or response["dates"] != dates:
            raise AssertionError(f"Unexpected support at horizon {horizon}: {response}")
        if not isclose(response["effects"][0], slope, abs_tol=2e-9, rel_tol=0):
            raise AssertionError(f"Unexpected slope at horizon {horizon}: {response}")
        if not isclose(fit["covariance"][horizon][horizon], variance, abs_tol=2e-9, rel_tol=0):
            raise AssertionError(f"Unexpected variance at horizon {horizon}: {fit['covariance']}")


if __name__ == "__main__":
    _check_projections()

"""Offline 60-digit Decimal reference values for ``core/tests/golden/data/realized_variance.json``.

Run from the repository root with
``uv run --no-sync python -m goldens.generators.academic.realized_variance_reference``.
The script reads no file, writes no file, and does not import the engine; every
OHLC input is a hard-coded constant below. Arithmetic uses 60-digit Python
``decimal.Decimal`` logarithms and rounds once to IEEE binary64.

Reproduces ``finstack-quant/core/tests/golden/data/realized_variance.json``:

- ``parkinson_two_day``: 1.923463329931228
- ``garman_klass_two_day``: 2.363437356527533
- ``rogers_satchell_two_day``: 2.300948566921339
- ``yang_zhang_four_day``: 3.226893321551188

References:
- Parkinson, M. (1980), *Journal of Business* 53(1), 61-65.
- Garman, M. B., & Klass, M. J. (1980), *Journal of Business* 53(1), 67-78.
- Rogers, L. C. G., & Satchell, S. E. (1991), *Annals of Applied Probability* 1(4), 504-512.
- Yang, D., & Zhang, Q. (2000), *Journal of Business* 73(3), 477-491.
"""

from decimal import Decimal, localcontext

PRECISION = 60
ANNUALIZATION = Decimal("252")

PARKINSON_BARS = [
    (Decimal("100"), Decimal("110"), Decimal("100"), Decimal("105")),
    (Decimal("100"), Decimal("120"), Decimal("100"), Decimal("110")),
]

GK_RS_BARS = [
    (Decimal("100"), Decimal("110"), Decimal("95"), Decimal("105")),
    (Decimal("105"), Decimal("115"), Decimal("100"), Decimal("110")),
]

YZ_PREV_CLOSE = Decimal("101")
YZ_BARS = [
    (Decimal("105"), Decimal("108"), Decimal("103"), Decimal("104")),
    (Decimal("95"), Decimal("98"), Decimal("93"), Decimal("97")),
    (Decimal("110"), Decimal("112"), Decimal("108"), Decimal("111")),
]

EXPECTED = {
    "parkinson_two_day": 1.923463329931228,
    "garman_klass_two_day": 2.363437356527533,
    "rogers_satchell_two_day": 2.300948566921339,
    "yang_zhang_four_day": 3.226893321551188,
}


def parkinson() -> Decimal:
    """Parkinson (1980) annualized high-low variance."""
    with localcontext() as ctx:
        ctx.prec = PRECISION
        ln2 = Decimal("2").ln()
        n = Decimal(len(PARKINSON_BARS))
        sum_sq = sum((high / low).ln() ** 2 for _, high, low, _ in PARKINSON_BARS)
        return ANNUALIZATION * sum_sq / (Decimal("4") * ln2 * n)


def garman_klass() -> Decimal:
    """Garman-Klass (1980) annualized OHLC variance."""
    with localcontext() as ctx:
        ctx.prec = PRECISION
        ln2 = Decimal("2").ln()
        coeff = Decimal("2") * ln2 - Decimal("1")
        n = Decimal(len(GK_RS_BARS))
        total = sum(
            Decimal("0.5") * (high / low).ln() ** 2 - coeff * (close / open_).ln() ** 2
            for open_, high, low, close in GK_RS_BARS
        )
        return ANNUALIZATION * total / n


def rogers_satchell_mean(bars: list[tuple[Decimal, Decimal, Decimal, Decimal]]) -> Decimal:
    """Rogers-Satchell (1991) daily variance mean across ``bars``."""
    with localcontext() as ctx:
        ctx.prec = PRECISION
        n = Decimal(len(bars))
        total = sum(
            (high / close).ln() * (high / open_).ln() + (low / close).ln() * (low / open_).ln()
            for open_, high, low, close in bars
        )
        return total / n


def rogers_satchell() -> Decimal:
    """Rogers-Satchell (1991) annualized variance."""
    with localcontext() as ctx:
        ctx.prec = PRECISION
        return ANNUALIZATION * rogers_satchell_mean(GK_RS_BARS)


def sample_variance(values: list[Decimal]) -> Decimal:
    """Unbiased sample variance (denominator n - 1)."""
    with localcontext() as ctx:
        ctx.prec = PRECISION
        n = Decimal(len(values))
        mean = sum(values) / n
        return sum((x - mean) ** 2 for x in values) / (n - Decimal("1"))


def yang_zhang() -> Decimal:
    """Yang-Zhang (2000) annualized variance with previous close."""
    with localcontext() as ctx:
        ctx.prec = PRECISION
        n = Decimal(len(YZ_BARS))
        prev_closes = [YZ_PREV_CLOSE, *[c for _, _, _, c in YZ_BARS[:-1]]]
        overnight = [(bar[0] / prev).ln() for bar, prev in zip(YZ_BARS, prev_closes, strict=True)]
        open_close = [(c / o).ln() for o, _, _, c in YZ_BARS]
        sigma_o2 = sample_variance(overnight)
        sigma_c2 = sample_variance(open_close)
        sigma_rs2 = rogers_satchell_mean(YZ_BARS)
        k = Decimal("0.34") / (Decimal("1.34") + (n + Decimal("1")) / (n - Decimal("1")))
        return ANNUALIZATION * (sigma_o2 + k * sigma_c2 + (Decimal("1") - k) * sigma_rs2)


def main() -> None:
    """Compute, verify, and print all four realized variance references."""
    results = {
        "parkinson_two_day": parkinson(),
        "garman_klass_two_day": garman_klass(),
        "rogers_satchell_two_day": rogers_satchell(),
        "yang_zhang_four_day": yang_zhang(),
    }
    for case_id, val in results.items():
        rounded = float(val)
        if rounded != EXPECTED[case_id]:
            msg = f"{case_id}: {rounded!r} != {EXPECTED[case_id]!r}"
            raise ValueError(msg)
        print(f"{case_id}: f64={rounded!r} decimal={str(val)[:32]}")


if __name__ == "__main__":
    main()

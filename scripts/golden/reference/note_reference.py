"""Hull-White path worksheet for the Snowball and TARN notes on the pricer's own seeded draws.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.note_reference``.
The script reads no file, imports nothing from the engine and writes nothing.
Monetary values are USD on a notional of USD 1,000,000.

Reproduces (both checked to 1e-7 USD by ``PvReference::check``):

- finstack-quant/valuations/tests/instruments/coupon_strike_inflation_wire_keys.rs:90  ``snowball``
  (1_007_316.101_310_712) = SNOWBALL-USD-3Y seeded mean, 32 quadrature nodes
- finstack-quant/valuations/tests/instruments/coupon_strike_inflation_wire_keys.rs:91  ``tarn``
  (886_894.811_790_615_6) = TARN-USD-5Y seeded mean, 32 quadrature nodes

What the pins do and do not check. This script re-implements the Philox4x32-10
generator, the FNV-1a seed, the uniform map and the Box-Muller transform so
that it reuses the pricer's own 32 seeded antithetic pairs. The two pins
therefore check the path arithmetic at the declared seed. They are not an
independent sample and say nothing about sampling accuracy: with 32 pairs the
standard error printed beside each seeded mean is about USD 4,092 (Snowball)
and USD 872 (TARN). The separate large-sample run (PCG64, 2,097,152 antithetic
pairs) is printed with its mean and standard error only as that
sampling-accuracy context; it is not pinned by any test.

Hard-coded here to mirror production choices, not derived:

- the seed: FNV-1a 64-bit over the instrument id, the byte 0xff and the
  scenario ``registry-pr020`` (``mc_seed_scenario`` in
  ``finstack-quant/valuations/tests/instruments/pricing-cases.json``);
- the Philox counter layout (block, 0, path, 0), the key taken from the low
  and high halves of the seed, the 52-bit midpoint uniform map and the
  ``log1p``-based Box-Muller pair;
- the draw order: block ``i`` of a path supplies the two normals of event date
  ``i``, and the antithetic twin negates every normal;
- 32 antithetic pairs (``mc_paths`` 32 in the same file).

The Gauss-Legendre order of the covariance integral is this script's own
choice. Each note is printed at 16 nodes and then at 32; the pins are the
32-node lines. The 16-node lines agree to about 1e-9 USD (TARN mean ends
``...6139`` against ``...6156``); neither is claimed to be converged.

Model, as written in this file:

- Valuation date 2023-12-28. Discounting on ``USD-OIS`` of
  ``finstack-quant/valuations/tests/instruments/pricing-market.json``: knots
  (0, 1), (1, 0.97), (40, 0.3), log-linear, ACT/365F time (``numpy.interp``
  holds the last value flat beyond 40 years; no date here is beyond it).
- Six-month index forwards from ``USD-SOFR-6M`` of the same file, one
  log-linear segment from (0, 1) to (40.5, 0.2010879687908384); the knot value
  is copied here as a literal. Curve time is ACT/365, the simple rate ACT/360,
  and the index period runs from the coupon start to the 30th of the month six
  months later.
- One-factor Hull-White with mean reversion 0.03 and volatility 0.01
  (``hw1f_mean_reversion`` and ``hw1f_sigma`` in pricing-cases.json). For
  every event date the centred short rate and its time integral are jointly
  Gaussian; their covariance is integrated by Gauss-Legendre on each interval
  between event dates and factored by ``numpy.linalg.cholesky``. The path
  discount factor to a payment date is the curve factor times
  ``exp(-J - var(J) / 2)``, with ``J`` the integrated centred rate. The path
  index forward at a fixing date is the curve forward plus
  ``P(t) / P(t + 0.5) / 0.5 * expm1(B * (x + cov(x, J)) + B * B * var(x) / 2)``
  with ``x`` the centred short rate, ``B = (1 - exp(-0.03 * 0.5)) / 0.03`` and
  a fixed 0.5-year tenor. These adjustment terms are coded as stated; this
  script does not test that they reprice the input curves.
- Snowball (``json_examples/snowball.json``): start 2026-06-30, five
  semiannual ACT/360 coupons to 2028-12-31, coupon = max(0, previous + 5% -
  index), initial coupon 3%, redemption at par with the last coupon.
- TARN (``json_examples/tarn.json``): start 2026-06-30, nine semiannual
  ACT/360 coupons to 2030-12-31, coupon = max(6% - index, 0), cumulative
  coupon capped at the 15% target, redemption at par on the date the target is
  reached, otherwise with the last coupon.

Produced with Python 3.14.8 and numpy 2.5.1 (float64 throughout; the seeded
means depend on numpy's summation order and BLAS, so another build may differ
in the last digits).
"""

from dataclasses import dataclass
from datetime import date
from itertools import pairwise
import math

import numpy as np

MASK = (1 << 32) - 1
SEED_SCENARIO = b"\xffregistry-pr020"
PHILOX_KNOWN_ANSWER = (0x6627E8D5, 0xE169C58D, 0xBC57AC4C, 0x9B00DBD8)
SEEDED_PAIRS = 32
QUADRATURE_NODES = 32
QUADRATURE_NODES_RECHECK = 16
VALUATION_DATE = date(2023, 12, 28)
MEAN_REVERSION = 0.03
VOLATILITY = 0.01
INDEX_TENOR_YEARS = 0.5
NOTIONAL = 1.0e6
SNOWBALL_DATES = 6
TARN_DATES = 10
SNOWBALL_INITIAL_COUPON = 0.03
SNOWBALL_FIXED_RATE = 0.05
TARN_FIXED_RATE = 0.06
TARN_TARGET = 0.15
LARGE_SAMPLE_SEED = 20261217
LARGE_SAMPLE_BATCH = 16384
LARGE_SAMPLE_BATCHES = 128
JUNE = 6


@dataclass(frozen=True)
class NoteModel:
    """Schedule, curve and Hull-White quantities of one note, ready to map normals to path values."""

    snowball: bool
    accruals: np.ndarray
    index_forwards: np.ndarray
    times: np.ndarray
    factor: np.ndarray
    var_rate: np.ndarray
    var_integral: np.ndarray
    cov_rate_integral: np.ndarray
    rate_loading: float
    roll: np.ndarray


def seed(note: str) -> int:
    """FNV-1a 64-bit hash of the instrument id followed by 0xff and the seed scenario."""
    state = 0xCBF29CE484222325
    for byte in note.encode() + SEED_SCENARIO:
        state = ((state ^ byte) * 0x100000001B3) % 2**64
    return state


def philox(seed_value: int, path: int, block: int) -> tuple[int, int, int, int]:
    """Random123 Philox4x32-10 output for counter (block, 0, path, 0), little-endian lane pairs."""
    a, b, c, d = block, 0, path, 0
    for round_index in range(10):
        key_low = (seed_value + 0x9E3779B9 * round_index) & MASK
        key_high = ((seed_value >> 32) + 0xBB67AE85 * round_index) & MASK
        high_0, low_0 = divmod(a * 0xD2511F53, 1 << 32)
        high_1, low_1 = divmod(c * 0xCD9E8D57, 1 << 32)
        a, b, c, d = high_1 ^ b ^ key_low, low_1, high_0 ^ d ^ key_high, low_0
    return a, b, c, d


def check_philox_known_answer() -> None:
    """Raise unless the zero key and counter give the Random123 known-answer vector."""
    if philox(0, 0, 0) != PHILOX_KNOWN_ANSWER:
        raise RuntimeError("Philox4x32-10 does not reproduce the Random123 known answer for a zero key and counter")


def two_normals(seed_value: int, path: int, block: int) -> list[float]:
    """Box-Muller pair from one Philox block, each uniform the midpoint of a 52-bit bucket."""
    a, b, c, d = philox(seed_value, path, block)
    u = (((a + (b << 32)) >> 12) + 0.5) * 2.0**-52
    v = (((c + (d << 32)) >> 12) + 0.5) * 2.0**-52
    z = math.sqrt(-2 * math.log1p(-u))
    return [z * math.cos(math.tau * v), z * math.sin(math.tau * v)]


def common_shocks(note: str, n_dates: int) -> np.ndarray:
    """Seeded normals, one row per pair and two columns per event date, in the pricer's draw order."""
    seed_value = seed(note)
    return np.array([
        [value for block in range(n_dates) for value in two_normals(seed_value, path, block)]
        for path in range(SEEDED_PAIRS)
    ])


def kernels(times: np.ndarray, nodes: int) -> np.ndarray:
    """Covariance of (short rate, integrated rate) at every event time by Gauss-Legendre with ``nodes`` per interval."""
    x, w = np.polynomial.legendre.leggauss(nodes)
    dt = np.diff(times, prepend=0.0)[:, None]
    t = np.ravel(times[:, None] + 0.5 * dt * (x - 1))
    dw = np.ravel(dt * w / 2)
    delay = np.maximum(times[:, None] - t[None, :], 0)
    gv = np.exp(-MEAN_REVERSION * delay)
    loading = VOLATILITY * np.stack((gv * (delay > 0), (1 - gv) / MEAN_REVERSION), axis=1)
    k = loading.reshape((2 * len(times), len(t))) * np.sqrt(dw)
    return k @ k.T


def discount_factor(t: np.ndarray) -> np.ndarray:
    """USD-OIS discount factor at ACT/365F time ``t``: log-linear through (0, 1), (1, 0.97), (40, 0.3)."""
    return np.exp(np.interp(t, [0, 1, 40], np.log([1.0, 0.97, 0.3])))


def build_model(snowball: bool, nodes: int) -> NoteModel:
    """Build the schedule, index forwards and Hull-White covariance of the Snowball or the TARN."""
    n_dates = SNOWBALL_DATES if snowball else TARN_DATES
    dates = [date(2026 + i // 2, 12 if i % 2 else 6, 31 if i % 2 else 30) for i in range(n_dates)]
    index_ends = [date(d.year, 12, 30) if d.month == JUNE else date(d.year + 1, 6, 30) for d in dates[:-1]]
    accruals = np.array([(end - start).days / 360 for start, end in pairwise(dates)])
    index_days = np.array([(end - start).days for end, start in zip(index_ends, dates[:-1], strict=True)])
    index_forwards = np.expm1(-np.log(0.2010879687908384) * index_days / (365 * 40.5)) * 360 / index_days
    times = np.array([(d - VALUATION_DATE).days / 365 for d in dates])
    covariance = kernels(times, nodes)
    return NoteModel(
        snowball=snowball,
        accruals=accruals,
        index_forwards=index_forwards,
        times=times,
        factor=np.linalg.cholesky(covariance),
        var_rate=np.diag(covariance)[0::2],
        var_integral=np.diag(covariance)[1::2],
        cov_rate_integral=np.diag(covariance[::2, 1::2]),
        rate_loading=-np.expm1(-MEAN_REVERSION * INDEX_TENOR_YEARS) / MEAN_REVERSION,
        roll=discount_factor(times[:-1]) / discount_factor(times[:-1] + INDEX_TENOR_YEARS),
    )


def value(model: NoteModel, z: np.ndarray) -> np.ndarray:
    """Discounted note value in USD on each row of standard normals ``z``."""
    g = z @ model.factor.T
    x = g[:, 0:-2:2]
    b = model.rate_loading
    discounts = discount_factor(model.times[1:]) * np.exp(-g[:, 3::2] - 0.5 * model.var_integral[1:])
    forward = model.index_forwards + model.roll / INDEX_TENOR_YEARS * np.expm1(
        b * (x + model.cov_rate_integral[:-1]) + 0.5 * b * b * model.var_rate[:-1]
    )
    cf = np.zeros_like(forward)
    if model.snowball:
        previous = SNOWBALL_INITIAL_COUPON
        for i in range(len(model.accruals)):
            previous = np.maximum(0.0, previous + SNOWBALL_FIXED_RATE - forward[:, i])
            cf[:, i] = previous * model.accruals[i]
        cf[:, -1] += 1
    else:
        cumulative = np.minimum(
            TARN_TARGET, np.cumsum(model.accruals * np.maximum(TARN_FIXED_RATE - forward, 0.0), axis=1)
        )
        cumulative[:, -1] += 1
        # Redeem on first crossing, otherwise at final coupon
        cumulative[:, :-1] += cumulative[:, :-1] >= TARN_TARGET
        cf = np.diff(cumulative, prepend=0.0, axis=1)
    return np.sum(discounts * cf, axis=1) * NOTIONAL


def pair(model: NoteModel, z: np.ndarray) -> np.ndarray:
    """Average of the value on ``z`` and on its antithetic twin ``-z``, in USD."""
    return (value(model, z) + value(model, -z)) * 0.5


def report(snowball: bool, large_sample: bool, nodes: int) -> None:
    """Print the seeded 32-pair mean and standard error and, if asked, the large-sample context run."""
    note = "SNOWBALL-USD-3Y" if snowball else "TARN-USD-5Y"
    n_dates = SNOWBALL_DATES if snowball else TARN_DATES
    model = build_model(snowball, nodes)
    raw = pair(model, common_shocks(note, n_dates))
    mean = float(raw.mean())
    standard_error = float(raw.std(ddof=1) / math.sqrt(len(raw)))
    print(
        f"{note} [seed {seed(note)}, {nodes}-node quadrature] Philox seeded antithetic pairs = {len(raw)}, "
        f"mean (USD) = {mean!r}, standard error of that mean (USD) = {standard_error!r}"
    )
    if large_sample:
        rng = np.random.Generator(np.random.PCG64(LARGE_SAMPLE_SEED))
        sample = np.concatenate([
            pair(model, rng.standard_normal((LARGE_SAMPLE_BATCH, 2 * n_dates))) for _ in range(LARGE_SAMPLE_BATCHES)
        ])
        sample_mean = float(sample.mean())
        sample_error = float(sample.std(ddof=1) / math.sqrt(len(sample)))
        error_at_seeded_size = float(sample.std(ddof=1) / math.sqrt(SEEDED_PAIRS))
        print(
            f"{note} [{nodes}-node quadrature] sampling-accuracy context, not pinned: PCG64 antithetic pairs = "
            f"{len(sample)}, mean (USD) = {sample_mean!r}, standard error of that mean (USD) = {sample_error!r}, "
            f"implied standard error of a {SEEDED_PAIRS}-pair mean (USD) = {error_at_seeded_size!r}"
        )


def main() -> None:
    """Check the generator, then print each note at 16 nodes and at 32 nodes with the large-sample run."""
    check_philox_known_answer()
    for snowball in [True, False]:
        report(snowball, large_sample=False, nodes=QUADRATURE_NODES_RECHECK)
        report(snowball, large_sample=True, nodes=QUADRATURE_NODES)


if __name__ == "__main__":
    main()

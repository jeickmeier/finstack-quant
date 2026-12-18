"""Closed-form Black-Scholes worksheet for the derivative plot tests.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.option_profile``.
The script reads no file, imports nothing from the engine and writes nothing.

Reproduces (all in finstack-quant-py/tests/test_plots_derivatives.py):

- :38   call ``price`` at spots 90, 100, 115
- :41   call ``delta`` at spots 90, 100, 115
- :42   call ``gamma``
- :43   call ``vega`` (per volatility point)
- :44   call ``theta`` (per calendar day, ACT/365)
- :45   call ``rho_r`` (per percentage point of the rate)
- :46   call ``rho_q`` (per percentage point of the dividend yield)
- :90   put ``price`` at spots 95, 100, 115
- :103  ``bucketed_vega`` at strike weights 0.6 and 0.4
- :124  ``bucketed_vega`` at weight 1 (single bucket)
- :130  ``single_bucket_residual``
- :138  ``analytic_vega``
- :155  ``fx_forward`` for 2025-02-15 and 2025-11-15

Every printed value has a pin in that file.

Conventions, all written into this file:

- Call: strike 100, one year, rate 5% and volatility 20% continuously compounded, no
  dividend. ``d1`` is coded as ``log(spot / 100) / 0.2 + 0.35``; the 0.35 is
  ``(0.05 + 0.2**2 / 2) / 0.2`` written out by hand. Theta is the calendar-time
  derivative divided by 365; vega and both rhos are divided by 100.
- Put: strike 120, one year, rate 5%, dividend yield 2%, so the drift term is
  ``0.05 - 0.02 = 0.03``. Bucketed vega is half the price difference for a
  volatility move of plus and minus ``0.01 * weight`` around 20%. The weights 0.6 and
  0.4 are hard-coded; this script does not derive them from a surface.
- Analytic vega is ``exp(-0.02) * pdf(d1)`` at spot 100 (per volatility point for
  spot 100). The residual is that less the 19%/21% central difference.
- FX forward: spot 1.10 and a 2% continuous rate differential on ACT/365F from
  2025-01-15.

Produced with Python 3.14.8 (standard library only).
"""

from datetime import date
from math import exp, log
from statistics import NormalDist

NORMAL = NormalDist()
CALL_SPOTS = (90, 100, 115)
PUT_SPOTS = (95, 100, 115)
VEGA_WEIGHTS = [0.6, 0.4, 1]
FX_AS_OF = date(2025, 1, 15)
FX_MATURITIES = [(2, 15), (11, 15)]


def call_profile(spot: float) -> list[float]:
    """Price, delta, gamma, vega, theta, rate rho and dividend rho of the one-year 100 call."""
    d1 = log(spot / 100) / 0.2 + 0.35
    asset_leg = spot * NORMAL.cdf(d1)
    strike_leg = 100 * exp(-0.05) * NORMAL.cdf(d1 - 0.2)
    return [
        asset_leg - strike_leg,
        NORMAL.cdf(d1),
        NORMAL.pdf(d1) / (0.2 * spot),
        spot * NORMAL.pdf(d1) / 100,
        (-0.1 * spot * NORMAL.pdf(d1) - 0.05 * strike_leg) / 365,
        strike_leg / 100,
        -asset_leg / 100,
    ]


def put_price(spot: float, volatility: float) -> float:
    """One-year 120 put with a 5% rate and a 2% dividend yield, both continuous."""
    d1 = (log(spot / 120) + 0.03) / volatility + volatility / 2
    return 120 * exp(-0.05) * NORMAL.cdf(volatility - d1) - spot * exp(-0.02) * NORMAL.cdf(-d1)


def analytic_vega() -> float:
    """Closed-form vega of the 120 put at spot 100 and 20% volatility, per volatility point."""
    return exp(-0.02) * NORMAL.pdf((log(100 / 120) + 0.03) / 0.2 + 0.1)


def main() -> None:
    """Print the call profile, the put prices and vegas, and the two FX forwards."""
    names = ["price", "delta", "gamma", "vega", "theta", "rho_r", "rho_q"]
    for spot in CALL_SPOTS:
        for name, value in zip(names, call_profile(spot), strict=True):
            print(f"call spot={spot} {name} = {value!r}")
    for spot in PUT_SPOTS:
        print(f"put spot={spot} price (USD) = {put_price(spot, 0.2)!r}")
    for weight in VEGA_WEIGHTS:
        bucket = (put_price(100, 0.2 + 0.01 * weight) - put_price(100, 0.2 - 0.01 * weight)) / 2
        print(f"put spot=100 bucketed_vega weight={weight} (USD per volatility point) = {bucket!r}")
    print(f"put spot=100 analytic_vega (USD per volatility point) = {analytic_vega()!r}")
    for end in FX_MATURITIES:
        forward = 1.1 * exp(0.02 * (date(2025, *end) - FX_AS_OF).days / 365)
        print(f"fx_forward maturity={date(2025, *end)} (USD per EUR) = {forward!r}")
    residual = analytic_vega() - (put_price(100, 0.21) - put_price(100, 0.19)) / 2
    print(f"put spot=100 single_bucket_residual (USD per volatility point) = {residual!r}")


if __name__ == "__main__":
    main()

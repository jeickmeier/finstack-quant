"""SABR closed-form smile runner.

Each fixture lists SABR parameters (alpha, beta, nu, rho), quote type, forward, expiry,
and a list of strikes with output keys; expected outputs are SABR implied
volatilities at those strikes. The runner instantiates `SabrSmile` and
returns the implied vol per strike key.
"""

from __future__ import annotations

from finstack_quant.models.volatility import SabrParameters, SabrSmile

from .schema import GoldenFixture


def run(fixture: GoldenFixture) -> dict[str, float]:
    body = fixture.body
    shift = body.get("shift")
    params = SabrParameters(
        float(body["alpha"]),
        float(body["beta"]),
        float(body["nu"]),
        float(body["rho"]),
        shift=float(shift) if shift is not None else None,
    )
    quote_type = {
        "black_lognormal": "lognormal",
        "shifted_black_lognormal": {"shifted_lognormal": {"shift": shift}},
        "normal": "normal",
    }[body["quote_type"]]
    smile = SabrSmile(params, float(body["forward"]), float(body["time_to_expiry"]), quote_type)
    strikes = body["strikes"]
    keys = [entry["key"] for entry in strikes]
    strike_values = [float(entry["strike"]) for entry in strikes]
    vols = smile.generate_smile(strike_values)
    return dict(zip(keys, (float(v) for v in vols), strict=True))

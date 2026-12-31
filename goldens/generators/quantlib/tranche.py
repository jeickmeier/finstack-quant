"""CDS tranche golden builders backed by the QuantLib C++ library.

QuantLib's Python package exposes no synthetic CDO, so the reference comes
from ``cpp/tranche_reference.cpp``, compiled on demand against the C++
library by ``cpp_reference`` (``brew install quantlib``).
This module owns every input and passes it to the program on the command
line.

The fixture's primary check is the loss distribution: the expected tranche
loss at maturity on a homogeneous pool under a one-factor Gaussian copula at
flat correlation. It is the quantity both libraries derive their legs from.
Leg values compare conventions as well as models: QuantLib's CDO engines time
premium and protection differently from Finstack, and QuantLib's
``MidPointCDOEngine`` pays no premium accrued on default, which Finstack pays on
the defaulted slice (ISDA accrual-on-default). The golden suites still require a credit fixture to pin
DV01, so the fixture carries QuantLib ``MidPointCDOEngine``'s DV01 with a band
for that convention gap (see ``DV01_REL_TOLERANCE``).

The reference is QuantLib's ``RecursiveLossModel``: the exact conditional loss
distribution integrated over the common factor by 25-point Gauss-Hermite
quadrature. On 2026-12-05 it sat 9.3e-7 (4.8e-6 relative) below a converged
value from 200-point Gauss-Hermite and 2000-point Gauss-Legendre rules that
agree to 1e-13, so the tolerance is set at 1e-5 relative, about twice that
error. QuantLib's bucketed ``HomogeneousPoolLossModel`` is reported in
``source_detail`` as a cross-check; its bucketing leaves it 7e-5 off.
"""

from __future__ import annotations

from collections.abc import Callable
import math
from typing import Any

from . import cpp_reference
from .common import SCHEMA, VALUATION_DATE, metadata

CAPTURED_ON = "2026-12-05"

MATURITY = "2031-04-30"
# Original unadjusted accrual boundaries and Following coupon payments.
# Final accrual includes maturity through close.
COUPONS = (
    ("2026-04-30", "2026-07-30", "2026-07-30"),
    ("2026-07-30", "2026-10-30", "2026-10-30"),
    ("2026-10-30", "2027-01-30", "2027-02-01"),
    ("2027-01-30", "2027-04-30", "2027-04-30"),
    ("2027-04-30", "2027-07-30", "2027-07-30"),
    ("2027-07-30", "2027-10-30", "2027-11-01"),
    ("2027-10-30", "2028-01-30", "2028-01-31"),
    ("2028-01-30", "2028-04-30", "2028-05-01"),
    ("2028-04-30", "2028-07-30", "2028-07-31"),
    ("2028-07-30", "2028-10-30", "2028-10-30"),
    ("2028-10-30", "2029-01-30", "2029-01-30"),
    ("2029-01-30", "2029-04-30", "2029-04-30"),
    ("2029-04-30", "2029-07-30", "2029-07-30"),
    ("2029-07-30", "2029-10-30", "2029-10-30"),
    ("2029-10-30", "2030-01-30", "2030-01-30"),
    ("2030-01-30", "2030-04-30", "2030-04-30"),
    ("2030-04-30", "2030-07-30", "2030-07-30"),
    ("2030-07-30", "2030-10-30", "2030-10-30"),
    ("2030-10-30", "2031-01-30", "2031-01-30"),
    ("2031-01-30", "2031-05-01", "2031-04-30"),
)
NAMES = 100
HAZARD = 0.01
RECOVERY = 0.40
CORRELATION = 0.30
DISCOUNT_RATE = 0.04
COUPON = 0.01
# On 2026-12-05 Finstack's DV01 sat 0.17% from MidPointCDOEngine's (-374.06 against -374.70 on 10M),
# while QuantLib's own IntegralCDOEngine gave -394.15, 5% from both: the engines differ in when
# protection and premium are discounted. The band leaves room for that convention gap.
DV01_REL_TOLERANCE = 0.01


def _reference(attach: float, detach: float) -> dict[str, Any]:
    args = [VALUATION_DATE, MATURITY, NAMES, HAZARD, RECOVERY, CORRELATION, attach, detach, DISCOUNT_RATE, COUPON]
    return cpp_reference.run("tranche_reference", args)


def _market(plan_id: str) -> dict[str, Any]:
    return {
        "kind": "envelope",
        "envelope": {
            "schema": "finstack_quant.calibration/1",
            "plan": {
                "id": plan_id,
                "description": (
                    "Static homogeneous-pool market: flat 4% continuous Act/365F discounting, flat 1% "
                    "Act/365F hazard, flat base-correlation curve. No calibration steps."
                ),
                "quote_sets": {},
                "steps": [],
                "settings": {"fx": {"pivot_currency": "USD", "cache_capacity": 256}},
            },
            "market_data": [
                {
                    "kind": "credit_index",
                    "id": "QL.POOL",
                    "composition": {"mode": "homogeneous", "num_constituents": NAMES, "recovery_rate": RECOVERY},
                    "index_credit_curve_id": "QL-HAZ",
                    "base_correlation_curve_id": "QL-BC",
                    "correlation_bindings": [
                        {
                            "series": 1,
                            "index_version": 1,
                            "maturity": "2031-04-30",
                            "market_origin": "2026-04-30",
                            "quote_ids": [],
                            "copula_fingerprint": "sha256:6f738c110539bf59e97053345fcb0c241ab4a8213c4144ea52bd9477c065014f",
                            "curve_id": "QL-BC",
                        }
                    ],
                }
            ],
            "prior_market": [
                {
                    "kind": "discount_curve",
                    "id": "USD-OIS",
                    "base": VALUATION_DATE,
                    "day_count": "act_365f",
                    "knot_points": [[0.0, 1.0], [30.0, math.exp(-DISCOUNT_RATE * 30.0)]],
                    "interp_style": "log_linear",
                    "extrapolation": "extend",
                    "rate_calibration": None,
                    "fx_policy": None,
                },
                {
                    "kind": "hazard_curve",
                    "id": "QL-HAZ",
                    "base": VALUATION_DATE,
                    "knot_points": [[30.0, HAZARD]],
                    "recovery_rate": RECOVERY,
                    "issuer": None,
                    "seniority": None,
                    "currency": None,
                    "day_count": "act_365f",
                },
                {
                    "kind": "base_correlation_curve",
                    "id": "QL-BC",
                    "detachment_points": [3.0, 100.0],
                    "correlations": [CORRELATION, CORRELATION],
                },
            ],
        },
    }


def _tranche_fixture(*, product: str, name: str, attach: float, detach: float) -> dict[str, Any]:
    reference = _reference(attach, detach)
    notional = 10_000_000.0
    expected_loss = reference["recursive_el_fraction"] * notional
    dv01 = reference["midpoint_dv01_per_unit"] * notional
    meta = metadata(
        name=name,
        domain="credit.cds_tranche",
        description=(
            f"[{attach:.0%}, {detach:.0%}] tranche of a {NAMES}-name homogeneous pool: expected tranche loss "
            "at maturity under a flat-correlation Gaussian copula."
        ),
        product=product,
        source_detail=(
            f"QuantLib C++ {reference['quantlib_version']} RecursiveLossModel<GaussianCopulaPolicy> on a "
            f"Basket of {NAMES} unit names, flat hazard {HAZARD} (Act/365F), recovery {RECOVERY}, "
            f"correlation {CORRELATION}; expected tranche loss at {MATURITY} as a fraction of tranche notional "
            f"{reference['recursive_el_fraction']!r}. Cross-check: HomogeneousPoolLossModel "
            f"{reference['homogeneous_el_fraction']!r}. DV01: protection buyer, MidPointCDOEngine, central "
            "+/-1bp parallel move of the discount rate. Built by goldens/generators/quantlib/cpp/tranche_reference.cpp."
        ),
    )
    meta["captured_on"] = meta["last_reviewed_on"] = CAPTURED_ON
    return {
        "schema": SCHEMA,
        "metadata": meta,
        "kind": "pricing",
        "model": "hazard_rate",
        "market": _market(f"{name}_market"),
        "instrument": {
            "schema": "finstack_quant.instrument/1",
            "instrument": {
                "type": "cds_tranche",
                "spec": {
                    "id": name.upper().replace("_", "-"),
                    "index_name": "QL100",
                    "series": 1,
                    "index_version": 1,
                    "attach_pct": attach * 100.0,
                    "detach_pct": detach * 100.0,
                    "notional": {"amount": "10000000", "currency": "USD"},
                    "maturity": MATURITY,
                    "coupon_bp": COUPON * 10_000.0,
                    "schedule": {
                        "type": "bespoke",
                        "slices": [
                            {"start": start, "end": end, "payment": payment, "day_count": "act_360", "context": {}}
                            for start, end, payment in COUPONS
                        ],
                    },
                    "first_covered_day": VALUATION_DATE,
                    "settlement": {
                        "protection": {"type": "civil_day"},
                        "include_today": True,
                        "quote": {"type": "dirty"},
                        "claims": {"type": "scheduled"},
                        "limits": {
                            "normalized_tolerance": 1e-08,
                            "max_depth": 20,
                            "max_factor_evaluations": 100000000,
                            "max_state_visits": 20000000000,
                            "grid_step": 0.001,
                        },
                    },
                    "discount_curve_id": "USD-OIS",
                    "credit_index_id": "QL.POOL",
                    "side": "pay",
                    "credit_events": [],
                    "copula": {"type": "explicit", "spec": {"type": "gaussian"}},
                    "attributes": {"tags": ["golden", "quantlib"], "meta": {}},
                },
            },
        },
        "expected": {"dv01": dv01, "expected_loss": expected_loss},
        "tolerances": {
            "dv01": {
                "rel": DV01_REL_TOLERANCE,
                "tolerance_reason": (
                    "Convention gap, not model error: MidPointCDOEngine discounts protection at mid-period and "
                    "pays no premium accrued on default; Finstack differs on both. Measured 0.17% on 2026-12-05; "
                    "QuantLib's IntegralCDOEngine sits 5% away."
                ),
            },
            "expected_loss": {
                "rel": 1e-5,
                "tolerance_reason": (
                    "QuantLib's 25-point Gauss-Hermite factor quadrature sits 4.8e-6 relative from the converged "
                    "value on this pool; the band is about twice that."
                ),
            },
        },
    }


def build_gaussian_mezzanine_tranche() -> dict[str, Any]:
    """Build the 3-7% tranche expected-loss fixture on a 100-name homogeneous Gaussian pool."""
    return _tranche_fixture(
        product="gaussian_mezzanine_tranche",
        name="homogeneous_gaussian_3_7_quantlib",
        attach=0.03,
        detach=0.07,
    )


TRANCHE_BUILDERS: dict[str, tuple[str, Callable[[], dict[str, Any]]]] = {
    "gaussian_mezzanine_tranche": (
        "cds_tranche/homogeneous_gaussian_3_7_quantlib.json",
        build_gaussian_mezzanine_tranche,
    ),
}

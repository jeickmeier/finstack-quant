"""Generate native QuantLib fixtures (pricing goldens or attribution parity)."""

from __future__ import annotations

import argparse
from collections.abc import Callable
from pathlib import Path
from typing import Any

from .attribution import build_bond_fixture, build_fx_forward_fixture, build_irs_fixture
from .basis import build_basis_swap, build_xccy_swap
from .bond_analytics import BOND_ANALYTICS_BUILDERS
from .bond_future import BOND_FUTURE_BUILDERS
from .bonds import (
    build_fixed_callable_oas_bond,
    build_fixed_hazard_bond,
    build_fixed_risk_free_bond,
    build_floating_hazard_bond,
    build_floating_risk_free_bond,
)
from .carry import build_equity_future, build_fx_swap
from .cds_option import build_single_name_front_end_protection
from .cms import CMS_BUILDERS
from .cms_spread import CMS_SPREAD_BUILDERS
from .commodity import (
    build_commodity_asian_option,
    build_commodity_spot_option,
    build_commodity_spread_call,
    build_commodity_spread_put,
)
from .commodity_swaption import build_commodity_swaption_call, build_commodity_swaption_put
from .common import configure_quantlib, write_or_check
from .convertible import (
    build_tf_convertible_at_the_money,
    build_tf_convertible_call,
    build_tf_convertible_coupon,
    build_tf_convertible_in_the_money,
    build_tf_convertible_out_of_the_money,
    build_tf_convertible_put,
    build_zero_coupon_convertible,
)
from .credit import build_forward_single_name_cds, build_single_name_cds
from .credit_index import build_cds_index
from .deposits import build_deposit
from .early_exercise import EARLY_EXERCISE_BUILDERS
from .future_options import FUTURE_OPTION_BUILDERS
from .fx import build_fx_forward
from .fx_exotics import (
    build_fx_barrier_option,
    build_fx_barrier_option_rebate_at_expiry,
    build_fx_barrier_option_rebate_at_hit,
    build_fx_digital_option,
    build_quanto_option,
)
from .fx_touch import build_fx_no_touch, build_fx_one_touch_at_expiry, build_fx_one_touch_at_hit
from .heston_monte_carlo import HESTON_MONTE_CARLO_BUILDERS
from .inflation import (
    build_inflation_linked_bond,
    build_yoy_inflation_cap_black,
    build_yoy_inflation_floor_normal,
    build_yoy_inflation_swap,
    build_zero_coupon_inflation_swap,
)
from .linear import LINEAR_BUILDERS
from .loans import LOAN_BUILDERS
from .monte_carlo import MONTE_CARLO_BUILDERS
from .ndf import build_ndf
from .options import (
    build_arithmetic_asian_option,
    build_barrier_option,
    build_dividend_european_equity_option,
    build_european_equity_option,
    build_european_fx_option,
    build_fixed_lookback_option,
    build_floating_lookback_option,
    build_geometric_asian_option,
)
from .pde import PDE_BUILDERS
from .range_accrual import RANGE_ACCRUAL_BUILDERS
from .rate_options import (
    build_bachelier_floorlet,
    build_bachelier_swaption,
    build_black_cap,
    build_black_caplet,
    build_black_swaption,
)
from .rates import build_fra, build_irs, build_ois, build_sofr_future
from .short_rate import build_hull_white_bermudan_swaption, build_hull_white_cap, build_hull_white_swaption
from .short_rate_monte_carlo import SHORT_RATE_MONTE_CARLO_BUILDERS
from .stochastic_vol import build_heston_equity_call, build_heston_equity_put
from .tranche import TRANCHE_BUILDERS
from .variance import VARIANCE_BUILDERS

WORKSPACE_ROOT = Path(__file__).resolve().parents[3]
DEFAULT_PRICING_ROOT = WORKSPACE_ROOT / "finstack-quant/valuations/tests/golden/data/pricing/quantlib"
DEFAULT_ATTRIBUTION_ROOT = WORKSPACE_ROOT / "finstack-quant/valuations/tests/data/quantlib_parity"

PRODUCTS: dict[str, tuple[str, Callable[[], dict[str, Any]]]] = {
    "deposit": ("deposit/usd_deposit_3m.json", build_deposit),
    "single_name_cds": (
        "cds/cds_quantlib_flat_hazard_decomposition.json",
        build_single_name_cds,
    ),
    "forward_single_name_cds": (
        "cds/cds_quantlib_flat_hazard_forward_start.json",
        build_forward_single_name_cds,
    ),
    "cds_option_front_end_protection": (
        "cds_option/cds_option_quantlib_single_name_front_end_protection.json",
        build_single_name_front_end_protection,
    ),
    "fra": ("fra/usd_fra_3x6_quantlib.json", build_fra),
    "irs": ("irs/usd_term_sofr_5y_quantlib.json", build_irs),
    "ois": ("irs/usd_sofr_ois_5y_quantlib.json", build_ois),
    "sofr_future": (
        "ir_future/sofr_3m_quarterly_quantlib.json",
        build_sofr_future,
    ),
    "fixed_risk_free_bond": (
        "bond/usd_fixed_10y_risk_free_quantlib.json",
        build_fixed_risk_free_bond,
    ),
    "fixed_hazard_bond": (
        "bond/usd_fixed_5y_hazard_quantlib.json",
        build_fixed_hazard_bond,
    ),
    "fixed_callable_oas_bond": (
        "bond/usd_fixed_callable_8y_oas_quantlib.json",
        build_fixed_callable_oas_bond,
    ),
    "floating_risk_free_bond": (
        "bond/usd_floating_5y_risk_free_quantlib.json",
        build_floating_risk_free_bond,
    ),
    "floating_hazard_bond": (
        "bond/usd_floating_5y_hazard_quantlib.json",
        build_floating_hazard_bond,
    ),
    "european_equity_option": (
        "equity_option/spx_atm_call_1y_quantlib.json",
        build_european_equity_option,
    ),
    "dividend_european_equity_option": (
        "equity_option/spx_atm_call_two_cash_dividends_1y_quantlib.json",
        build_dividend_european_equity_option,
    ),
    "european_fx_option": (
        "fx_option/eurusd_atm_call_3m_quantlib.json",
        build_european_fx_option,
    ),
    "black_caplet": (
        "cap_floor/usd_black_caplet_quantlib.json",
        build_black_caplet,
    ),
    "black_cap": (
        "cap_floor/usd_black_cap_1y_quantlib.json",
        build_black_cap,
    ),
    "bachelier_floorlet": (
        "cap_floor/usd_bachelier_floorlet_quantlib.json",
        build_bachelier_floorlet,
    ),
    "black_swaption": (
        "swaption/usd_black_1y1y_payer_swaption_quantlib.json",
        build_black_swaption,
    ),
    "bachelier_swaption": (
        "swaption/usd_bachelier_1y1y_payer_swaption_quantlib.json",
        build_bachelier_swaption,
    ),
    "fx_forward": (
        "fx_forward/eurusd_1y_forward_quantlib.json",
        build_fx_forward,
    ),
    "fx_digital_option": (
        "fx_digital_option/eurusd_cash_digital_call_3m_quantlib.json",
        build_fx_digital_option,
    ),
    "fx_barrier_option": (
        "fx_barrier_option/eurusd_up_out_call_3m_quantlib.json",
        build_fx_barrier_option,
    ),
    "fx_barrier_option_rebate_at_hit": (
        "fx_barrier_option/eurusd_up_out_call_rebate_at_hit_3m_quantlib.json",
        build_fx_barrier_option_rebate_at_hit,
    ),
    "fx_barrier_option_rebate_at_expiry": (
        "fx_barrier_option/eurusd_up_in_call_rebate_at_expiry_3m_quantlib.json",
        build_fx_barrier_option_rebate_at_expiry,
    ),
    "fx_one_touch_at_expiry": (
        "fx_touch_option/eurusd_down_one_touch_at_expiry_6m_quantlib.json",
        build_fx_one_touch_at_expiry,
    ),
    "fx_one_touch_at_hit": (
        "fx_touch_option/eurusd_up_one_touch_at_hit_6m_quantlib.json",
        build_fx_one_touch_at_hit,
    ),
    "fx_no_touch": (
        "fx_touch_option/eurusd_up_no_touch_6m_quantlib.json",
        build_fx_no_touch,
    ),
    "commodity_spot_option": (
        "commodity_spot_option/wti_black76_call_1y_quantlib.json",
        build_commodity_spot_option,
    ),
    "commodity_asian_option": (
        "commodity_asian_option/wti_arithmetic_asian_call_1y_quantlib.json",
        build_commodity_asian_option,
    ),
    "commodity_spread_call": (
        "commodity_spread_option/crack_spread_kirk_call_1y_quantlib.json",
        build_commodity_spread_call,
    ),
    "commodity_spread_put": (
        "commodity_spread_option/crack_spread_kirk_put_1y_quantlib.json",
        build_commodity_spread_put,
    ),
    "heston_equity_call": (
        "equity_option/spx_heston_atm_call_1y_quantlib.json",
        build_heston_equity_call,
    ),
    "heston_equity_put": (
        "equity_option/spx_heston_otm_put_1y_quantlib.json",
        build_heston_equity_put,
    ),
    "hull_white_swaption": (
        "swaption/usd_hull_white_1y5y_payer_swaption_quantlib.json",
        build_hull_white_swaption,
    ),
    "hull_white_bermudan_swaption": (
        "bermudan_swaption/usd_hull_white_5nc1_bermudan_payer_swaption_quantlib.json",
        build_hull_white_bermudan_swaption,
    ),
    "hull_white_cap": (
        "cap_floor/usd_hull_white_cap_2y_quantlib.json",
        build_hull_white_cap,
    ),
    "fx_swap": (
        "fx_swap/eurusd_fx_swap_3m_quantlib.json",
        build_fx_swap,
    ),
    "equity_future": (
        "equity_future/spx_future_3m_quantlib.json",
        build_equity_future,
    ),
    "basis_swap": (
        "basis_swap/usd_basis_swap_1m3m_5y_quantlib.json",
        build_basis_swap,
    ),
    "xccy_swap": (
        "xccy_swap/usdeur_xccy_swap_5y_quantlib.json",
        build_xccy_swap,
    ),
    "cds_index": (
        "cds_index/cds_index_quantlib_flat_hazard_single_curve.json",
        build_cds_index,
    ),
    "commodity_swaption_call": (
        "commodity_swaption/wti_swaption_black76_call_6m_quantlib.json",
        build_commodity_swaption_call,
    ),
    "commodity_swaption_put": (
        "commodity_swaption/wti_swaption_black76_put_6m_quantlib.json",
        build_commodity_swaption_put,
    ),
    "ndf": (
        "ndf/usdcny_ndf_6m_quantlib.json",
        build_ndf,
    ),
    "convertible_zero_coupon": (
        "convertible/usd_convertible_zero_coupon_3y_quantlib.json",
        build_zero_coupon_convertible,
    ),
    "zero_coupon_inflation_swap": (
        "inflation_swap/usd_zc_inflation_swap_5y_quantlib.json",
        build_zero_coupon_inflation_swap,
    ),
    "yoy_inflation_swap": (
        "yoy_inflation_swap/usd_yoy_inflation_swap_3y_quantlib.json",
        build_yoy_inflation_swap,
    ),
    "yoy_inflation_cap_black": (
        "inflation_cap_floor/usd_yoy_inflation_cap_black_quantlib.json",
        build_yoy_inflation_cap_black,
    ),
    "yoy_inflation_floor_normal": (
        "inflation_cap_floor/usd_yoy_inflation_floor_normal_quantlib.json",
        build_yoy_inflation_floor_normal,
    ),
    "tf_convertible_at_the_money": (
        "../regression_goldens/convertible/usd_convertible_tf_atm_3y.json",
        build_tf_convertible_at_the_money,
    ),
    "tf_convertible_out_of_the_money": (
        "../regression_goldens/convertible/usd_convertible_tf_otm_3y.json",
        build_tf_convertible_out_of_the_money,
    ),
    "tf_convertible_in_the_money": (
        "../regression_goldens/convertible/usd_convertible_tf_itm_3y.json",
        build_tf_convertible_in_the_money,
    ),
    "tf_convertible_coupon": (
        "../regression_goldens/convertible/usd_convertible_tf_coupon_3y.json",
        build_tf_convertible_coupon,
    ),
    "tf_convertible_call": (
        "../regression_goldens/convertible/usd_convertible_tf_call_3y.json",
        build_tf_convertible_call,
    ),
    "tf_convertible_put": (
        "../regression_goldens/convertible/usd_convertible_tf_put_3y.json",
        build_tf_convertible_put,
    ),
    "quanto_option": (
        "quanto_option/nky_usd_quanto_call_1y_quantlib.json",
        build_quanto_option,
    ),
    "barrier_option": (
        "barrier_option/spx_down_out_call_1y_quantlib.json",
        build_barrier_option,
    ),
    "geometric_asian_option": (
        "asian_option/spx_geometric_asian_call_1y_quantlib.json",
        build_geometric_asian_option,
    ),
    "arithmetic_asian_option": (
        "asian_option/spx_arithmetic_asian_call_1y_quantlib.json",
        build_arithmetic_asian_option,
    ),
    "fixed_lookback_option": (
        "lookback_option/spx_fixed_lookback_call_1y_quantlib.json",
        build_fixed_lookback_option,
    ),
    "floating_lookback_option": (
        "lookback_option/spx_floating_lookback_call_1y_quantlib.json",
        build_floating_lookback_option,
    ),
    **LINEAR_BUILDERS,
    **FUTURE_OPTION_BUILDERS,
    **MONTE_CARLO_BUILDERS,
    **PDE_BUILDERS,
    **EARLY_EXERCISE_BUILDERS,
    **BOND_ANALYTICS_BUILDERS,
    **TRANCHE_BUILDERS,
    **CMS_BUILDERS,
    **CMS_SPREAD_BUILDERS,
    **VARIANCE_BUILDERS,
    **RANGE_ACCRUAL_BUILDERS,
    **BOND_FUTURE_BUILDERS,
    "inflation_linked_bond": (
        "inflation_linked_bond/usd_inflation_linked_bond_5y_quantlib.json",
        build_inflation_linked_bond,
    ),
    **LOAN_BUILDERS,
    **HESTON_MONTE_CARLO_BUILDERS,
    **SHORT_RATE_MONTE_CARLO_BUILDERS,
}
ATTRIBUTION_PRODUCTS: dict[str, tuple[str, Callable[[], dict[str, Any]]]] = {
    "bond": ("bond_5pct_10y_usd.json", build_bond_fixture),
    "irs": ("irs_5y_usd.json", build_irs_fixture),
    "fx_forward": ("fx_forward_1y_eurusd.json", build_fx_forward_fixture),
}

FamilyConfig = tuple[Path, dict[str, tuple[str, Callable[[], dict[str, Any]]]]]
FAMILIES: dict[str, FamilyConfig] = {
    "pricing": (DEFAULT_PRICING_ROOT, PRODUCTS),
    "attribution": (DEFAULT_ATTRIBUTION_ROOT, ATTRIBUTION_PRODUCTS),
}


def generate(
    product: str,
    output_root: Path,
    *,
    family: str = "pricing",
    check: bool = False,
) -> list[Path]:
    """Generate one product or every registered product for a fixture family.

    # Arguments
    - `product`: Product key, or ``all`` for every product in the family.
    - `output_root`: Directory that receives relative fixture paths.
    - `family`: ``pricing`` (golden schema) or ``attribution`` (T0/T1 parity JSON).
    - `check`: When true, fail if committed content differs instead of writing.
    """
    configure_quantlib()
    if family not in FAMILIES:
        msg = f"Unknown QuantLib fixture family: {family}"
        raise ValueError(msg)
    _, products = FAMILIES[family]
    if product == "all":
        selected = products.items()
    elif product in products:
        selected = [(product, products[product])]
    else:
        known = ", ".join(["all", *sorted(products)])
        msg = f"Unknown {family} product {product!r}; expected one of: {known}"
        raise ValueError(msg)
    paths = []
    for _, (relative_path, builder) in selected:
        path = output_root / relative_path
        write_or_check(path, builder(), check=check)
        paths.append(path)
    return paths


def main() -> None:
    """Run the QuantLib fixture generator CLI."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--family",
        choices=sorted(FAMILIES),
        default="pricing",
        help="pricing goldens (default) or attribution T0/T1 parity fixtures",
    )
    parser.add_argument(
        "--product",
        default="all",
        help="product key within the selected family, or 'all'",
    )
    parser.add_argument(
        "--output-root",
        type=Path,
        default=None,
        help="override the family's default output directory",
    )
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    default_root, _ = FAMILIES[args.family]
    output_root = args.output_root if args.output_root is not None else default_root
    for path in generate(args.product, output_root, family=args.family, check=args.check):
        print(f"checked {path}" if args.check else f"wrote {path}")


if __name__ == "__main__":
    main()

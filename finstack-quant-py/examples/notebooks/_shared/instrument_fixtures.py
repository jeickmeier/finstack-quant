"""Example-only multi-asset instrument factories."""

from __future__ import annotations

import copy
from datetime import date
import json

AS_OF = date(2025, 1, 15)
AS_OF_STR = AS_OF.isoformat()
INSTRUMENT_SCHEMA = "finstack_quant.instrument/1"


def instrument_envelope(instrument: dict) -> dict:
    """Wrap an ``InstrumentJson`` payload in the canonical v1 envelope."""
    return {
        "schema": INSTRUMENT_SCHEMA,
        "instrument": copy.deepcopy(instrument),
    }


def instrument_envelope_json(instrument: dict) -> str:
    """Serialize an ``InstrumentJson`` payload as a canonical v1 envelope."""
    return json.dumps(instrument_envelope(instrument))


def fixed_bond(idx: int) -> tuple[str, dict]:
    iid = f"BOND-FIXED-{idx}"
    coupon = 0.04 + 0.005 * (idx % 5)
    mat_year = 2028 + (idx % 8)
    return iid, {
        "type": "bond",
        "spec": {
            "id": iid,
            "notional": {"amount": "1000000", "currency": "USD"},
            "issue_date": "2024-01-15",
            "maturity": f"{mat_year}-01-15",
            "discount_curve_id": "USD-OIS",
            "accrual_method": "linear",
            "settlement_days": 1,
            "ex_coupon_days": 0,
            "cashflow_spec": {
                "fixed": {
                    "coupon_type": "cash",
                    "frequency": {"count": 6, "unit": "months"},
                    "day_count": "30_360",
                    "business_day_convention": "following",
                    "calendar_id": "weekends_only",
                    "end_of_month": False,
                    "payment_lag_days": 0,
                    "rate": str(coupon),
                    "stub": "none",
                }
            },
            "quote_compounding": {"periodic": 2},
            "call_put": None,
            "credit_curve_id": None,
            "attributes": {"tags": ["fixed-income"], "meta": {"sector": "IG"}},
        },
    }


def floating_bond(idx: int) -> tuple[str, dict]:
    iid = f"BOND-FRN-{idx}"
    spread = 100 + 25 * (idx % 6)
    mat_year = 2027 + (idx % 5)
    return iid, {
        "type": "bond",
        "spec": {
            "id": iid,
            "notional": {"amount": "1000000", "currency": "USD"},
            "issue_date": "2024-01-15",
            "maturity": f"{mat_year}-01-15",
            "discount_curve_id": "USD-OIS",
            "accrual_method": "linear",
            "settlement_days": 2,
            "ex_coupon_days": 0,
            "cashflow_spec": {
                "floating": {
                    "coupon_type": "cash",
                    "frequency": {"count": 3, "unit": "months"},
                    "stub": "short_front",
                    "day_count": "act_360",
                    "business_day_convention": "modified_following",
                    "calendar_id": "weekends_only",
                    "payment_lag_days": 0,
                    "end_of_month": False,
                    "rate_spec": {
                        "index_id": "USD-SOFR-3M",
                        "forward_curve_id": "USD-SOFR-3M",
                        "spread_bp": str(spread),
                        "gearing": "1",
                        "gearing_includes_spread": True,
                        "index_floor_bp": "0",
                        "all_in_floor_bp": None,
                        "all_in_cap_bp": None,
                        "index_cap_bp": None,
                        "fixing_calendar_id": None,
                        "reset_frequency": {"count": 3, "unit": "months"},
                        "reset_lag_days": 2,
                    },
                }
            },
            "quote_compounding": {"periodic": 4},
            "call_put": None,
            "credit_curve_id": None,
            "attributes": {"tags": ["fixed-income", "frn"], "meta": {}},
        },
    }


def term_loan(idx: int) -> tuple[str, dict]:
    iid = f"TL-{idx}"
    # Institutional term loans are floating: SOFR + margin, often with a SOFR
    # (index) floor of 0 or 50bp. Vary both across the portfolio.
    spread = 250 + 50 * (idx % 4)  # SOFR + 250/300/350/400 bp
    index_floor_bp = "0" if idx % 2 == 0 else "50"
    mat_year = 2028 + (idx % 4)
    return iid, {
        "type": "term_loan",
        "spec": {
            "id": iid,
            "notional_limit": {"amount": "10000000", "currency": "USD"},
            "currency": "USD",
            "issue_date": "2024-01-01",
            "maturity": f"{mat_year}-01-01",
            "discount_curve_id": "USD-OIS",
            "rate": {
                "floating": {
                    "index_id": "USD-SOFR-3M",
                    "forward_curve_id": "USD-SOFR-3M",
                    "spread_bp": str(spread),
                    "gearing": "1",
                    "gearing_includes_spread": True,
                    "index_floor_bp": index_floor_bp,
                    "all_in_floor_bp": None,
                    "all_in_cap_bp": None,
                    "index_cap_bp": None,
                    "fixing_calendar_id": None,
                    "reset_frequency": {"count": 3, "unit": "months"},
                    "reset_lag_days": 2,
                }
            },
            "day_count": "act_360",
            "yield_basis": "act_360",
            "frequency": {"count": 3, "unit": "months"},
            "quote_compounding": {"periodic": 4},
            "business_day_convention": "modified_following",
            "calendar_id": None,
            "stub": "none",
            "amortization": {"percent_of_remaining_per_period": {"pct": 0.025}},
            "coupon_type": "cash",
            "settlement_days": 2,
            "attributes": {"tags": ["leveraged-loan"], "meta": {}},
        },
    }


def revolver(idx: int) -> tuple[str, dict]:
    iid = f"RCF-{idx}"
    spread = 200 + 50 * (idx % 4)
    mat_year = 2027 + (idx % 3)
    return iid, {
        "type": "revolving_credit",
        "spec": {
            "id": iid,
            "commitment": {"amount": "50000000", "currency": "USD"},
            "drawn": {"amount": "10000000", "currency": "USD"},
            "issue_date": "2024-01-01",
            "maturity": f"{mat_year}-01-01",
            "discount_curve_id": "USD-OIS",
            "day_count": "act_360",
            "yield_basis": "act_360",
            "frequency": {"count": 3, "unit": "months"},
            "quote_compounding": {"periodic": 4},
            "stub": "short_front",
            "calendar_id": "usny",
            "recovery_rate": 0.70,
            "rate": {
                "floating": {
                    "index_id": "USD-SOFR-3M",
                    "forward_curve_id": "USD-SOFR-3M",
                    "spread_bp": str(spread),
                    "gearing": "1",
                    "gearing_includes_spread": True,
                    "index_floor_bp": "0",
                    "all_in_floor_bp": None,
                    "all_in_cap_bp": None,
                    "index_cap_bp": None,
                    "fixing_calendar_id": None,
                    "reset_frequency": {"count": 3, "unit": "months"},
                    "reset_lag_days": 2,
                }
            },
            # `drawn` is the balance at the simulation anchor (the later of the
            # issue and valuation dates), so only future events belong here.
            "draw_repay_spec": {
                "deterministic": [
                    {
                        "date": "2025-06-01",
                        "amount": {"amount": "3000000", "currency": "USD"},
                        "is_draw": False,
                    },
                ]
            },
            "fees": {
                "commitment_fee_tiers": [{"threshold": "0", "bp": "25"}],
                "usage_fee_tiers": [{"threshold": "0", "bp": "10"}],
                "facility_fee_bp": 5.0,
            },
            "attributes": {"tags": ["revolving"], "meta": {}},
        },
    }


def cds(idx: int) -> tuple[str, dict]:
    iid = f"CDS-{idx}"
    spread = 80 + 20 * (idx % 5)
    side = "pay" if idx % 2 == 0 else "receive"
    mat_year = 2028 + (idx % 5)
    return iid, {
        "type": "credit_default_swap",
        "spec": {
            "id": iid,
            "include_valuation_date_cashflows": False,
            "notional": {"amount": "10000000", "currency": "USD"},
            "side": side,
            "convention": "isda_na",
            "premium_leg": {
                "date_regime": "standard",
                "start": "2025-03-20",
                "end": f"{mat_year}-03-20",
                "frequency": {"count": 3, "unit": "months"},
                "stub": "short_front",
                "business_day_convention": "following",
                "calendar_id": "usny",
                "day_count": "act_360",
                "coupon_bp": str(spread),
                "discount_curve_id": "USD-OIS",
            },
            "protection_leg": {
                "credit_curve_id": "CORP-HAZARD",
                "recovery_rate": 0.4,
                "settlement_delay": 3,
            },
            "attributes": {"tags": ["credit"], "meta": {}},
        },
    }


def cds_index(idx: int) -> tuple[str, dict]:
    iid = f"CDX-IDX-{idx}"
    spread = 50 + 10 * (idx % 5)
    side = "pay" if idx % 2 == 0 else "receive"
    mat_year = 2029 + (idx % 3)
    return iid, {
        "type": "cds_index",
        "spec": {
            "id": iid,
            "include_valuation_date_cashflows": False,
            "index_name": "CDX.NA.IG",
            "series": 42,
            "version": 1,
            "num_constituents": 125,
            "notional": {"amount": "10000000", "currency": "USD"},
            "index_factor": 1.0,
            "side": side,
            "convention": "isda_na",
            "premium_leg": {
                "date_regime": "standard",
                "start": "2025-03-20",
                "end": f"{mat_year}-12-20",
                "frequency": {"count": 3, "unit": "months"},
                "stub": "short_front",
                "business_day_convention": "following",
                "calendar_id": None,
                "day_count": "act_360",
                "coupon_bp": str(spread),
                "discount_curve_id": "USD-OIS",
            },
            "protection_leg": {
                "credit_curve_id": "CDX-HAZ",
                "recovery_rate": 0.4,
                "settlement_delay": 3,
            },
            "pricing": "single_curve",
            "constituents": [],
            "attributes": {"tags": ["credit-index"], "meta": {}},
        },
    }


def cds_tranche(idx: int) -> tuple[str, dict]:
    iid = f"CDX-TR-{idx}"
    attach_detach = [(0.0, 3.0), (3.0, 7.0), (7.0, 10.0)]
    a, d = attach_detach[idx % 3]
    coupon = 500.0 if idx % 3 == 0 else 100.0
    return iid, {
        "type": "cds_tranche",
        "spec": {
            "id": iid,
            "index_name": "CDX.NA.IG",
            "series": 42,
            "attach_pct": a,
            "detach_pct": d,
            "notional": {"amount": "10000000", "currency": "USD"},
            "maturity": "2029-12-20",
            "coupon_bp": coupon,
            "frequency": {"count": 3, "unit": "months"},
            "day_count": "act_360",
            "business_day_convention": "following",
            "calendar_id": "weekends_only",
            "discount_curve_id": "USD-OIS",
            "credit_index_id": "CDX.NA.IG.HAZARD",
            "side": "pay",
            "index_version": 1,
            "copula": {"type": "explicit", "spec": {"type": "gaussian"}},
            "credit_events": [],
            "date_regime": "bespoke",
            # Off the CDS roll grid the tranche states its accrual start.
            "start_date": AS_OF_STR,
            "attributes": {"tags": ["structured-credit"], "meta": {}},
        },
    }


def cds_option(idx: int) -> tuple[str, dict]:
    iid = f"CDSOPT-{idx}"
    strike = 0.008 + 0.002 * (idx % 4)
    opt_type = "call" if idx % 2 == 0 else "put"
    return iid, {
        "type": "cds_option",
        "spec": {
            "id": iid,
            "strike": {"spread": str(strike)},
            "option_type": opt_type,
            "expiry": "2025-06-20",
            "underlying_maturity": "2030-06-20",
            "notional": {"amount": "10000000", "currency": "USD"},
            "settlement": "cash",
            "recovery_rate": 0.4,
            "discount_curve_id": "USD-OIS",
            "credit_curve_id": "CORP-HAZARD",
            "vol_surface_id": "CDS-SPREAD-VOL",
            "underlying_is_index": False,
            "index_factor": 1.0,
            "attributes": {"tags": ["credit-vol"], "meta": {}},
        },
    }


def _pool_assets(iid: str, n: int = 5) -> list[dict]:
    return [
        {
            "id": f"{iid}-LOAN-{j}",
            "asset_type": {"type": "first_lien_loan"},
            "balance": {"amount": "2000000", "currency": "USD"},
            "rate": 0.055 + 0.005 * (j % 3),
            "spread_bp": 300.0 + 50.0 * (j % 4),
            "forward_curve_id": None,
            "maturity": f"{2029 + (j % 3)}-01-01",
            "rating": "BB",
            "industry": "Technology",
            "obligor_id": f"OBL-{j}",
            "defaulted": False,
            "recovery_amount": None,
            "purchase_price": None,
            "acquisition_date": None,
            "day_count": "act_360",
            "smm_override": None,
            "mdr_override": None,
        }
        for j in range(n)
    ]


def _structured_credit_spec(iid: str, deal_type: str, idx: int) -> dict:
    return {
        "type": "structured_credit",
        "spec": {
            "id": iid,
            "deal_type": deal_type,
            "pool": {
                "id": f"{iid}-POOL",
                "deal_type": deal_type,
                "currency": "USD",
                "assets": _pool_assets(iid),
                "cumulative_defaults": {"amount": "0", "currency": "USD"},
                "cumulative_recoveries": {"amount": "0", "currency": "USD"},
                "cumulative_prepayments": {"amount": "0", "currency": "USD"},
                "cumulative_scheduled_amortization": {"amount": "0", "currency": "USD"},
                "reinvestment_period": None,
                "collection_account": {"amount": "0", "currency": "USD"},
                "reserve_account": {"amount": "0", "currency": "USD"},
                "excess_spread_account": {"amount": "0", "currency": "USD"},
            },
            "tranches": {
                "tranches": [
                    {
                        "id": f"{iid}-A",
                        "attach_pct": 0.0,
                        "detach_pct": 100.0,
                        "seniority": "senior",
                        "rating": None,
                        "original_balance": {"amount": "10000000", "currency": "USD"},
                        "current_balance": {"amount": "10000000", "currency": "USD"},
                        "coupon": {"fixed": {"rate": 0.05 + 0.005 * (idx % 4)}},
                        "oc_trigger": None,
                        "ic_trigger": None,
                        "frequency": {"count": 3, "unit": "months"},
                        "day_count": "act_360",
                        "deferred_interest": {"amount": "0", "currency": "USD"},
                        "maturity": "2034-01-01",
                        "attributes": {"tags": [], "meta": {}},
                    }
                ],
            },
            "closing_date": "2024-01-01",
            "first_payment_date": "2024-04-01",
            "maturity": "2034-01-01",
            "frequency": {"count": 3, "unit": "months"},
            "discount_curve_id": "USD-OIS",
            "instrument_pricing_overrides": {"market_quotes": {"quoted_clean_price_pct": 98.5}},
            "calendar_id": "nyse",
            "attributes": {"tags": [deal_type.lower()], "meta": {}},
            "prepayment_spec": {"cpr": 0.15, "curve": "constant"},
            "default_spec": {"cdr": 0.025, "curve": "constant"},
            "recovery_spec": {"rate": 0.4, "recovery_lag": 18},
            "market_conditions": {
                "refi_rate": 0.04,
            },
            "deal_metadata": {
                "manager_id": None,
                "servicer_id": None,
                "master_servicer_id": None,
                "special_servicer_id": None,
                "trustee_id": None,
            },
        },
    }


def clo_deal(idx: int) -> tuple[str, dict]:
    iid = f"CLO-{idx}"
    return iid, _structured_credit_spec(iid, "clo", idx)


def abs_deal(idx: int) -> tuple[str, dict]:
    iid = f"ABS-{idx}"
    return iid, _structured_credit_spec(iid, "abs", idx)


def irs(idx: int) -> tuple[str, dict]:
    iid = f"IRS-{idx}"
    rate = 0.040 + 0.005 * (idx % 4)
    side = "pay" if idx % 2 == 0 else "receive"
    mat_year = 2028 + (idx % 7)
    return iid, {
        "type": "interest_rate_swap",
        "spec": {
            "id": iid,
            "notional": {"amount": "10000000", "currency": "USD"},
            "side": side,
            "fixed_leg": {
                "discount_curve_id": "USD-OIS",
                "rate": str(rate),
                "frequency": {"count": 6, "unit": "months"},
                "day_count": "30_360",
                "business_day_convention": "modified_following",
                "calendar_id": None,
                "stub": "none",
                "start": "2025-04-15",
                "end": f"{mat_year}-04-15",
            },
            "float_leg": {
                "discount_curve_id": "USD-OIS",
                "index_id": "USD-SOFR-3M",
                "forward_curve_id": "USD-SOFR-3M",
                "spread_bp": "0",
                "frequency": {"count": 3, "unit": "months"},
                "day_count": "act_360",
                "business_day_convention": "modified_following",
                "calendar_id": None,
                "stub": "none",
                "reset_lag_days": 2,
                "start": "2025-04-15",
                "end": f"{mat_year}-04-15",
                "compounding": "simple",
            },
            "attributes": {"tags": ["rates"], "meta": {}},
        },
    }


def swaption(idx: int) -> tuple[str, dict]:
    iid = f"SWPN-{idx}"
    strike = 0.035 + 0.005 * (idx % 4)
    opt_type = "call" if idx % 2 == 0 else "put"
    swap_end_year = 2030 + (idx % 5)
    return iid, {
        "type": "swaption",
        "spec": {
            "id": iid,
            "option_type": opt_type,
            "notional": {"amount": "10000000", "currency": "USD"},
            "expiry": "2025-07-15",
            "settlement": "cash",
            "cash_settlement_method": "collateralized_cash_price",
            "vol_model": "black",
            "vol_surface_id": "USD-SWPNVOL",
            "underlying_fixed_leg": {
                "discount_curve_id": "USD-OIS",
                "rate": str(strike),
                "frequency": {"count": 6, "unit": "months"},
                "day_count": "30_360",
                "business_day_convention": "modified_following",
                "calendar_id": None,
                "stub": "none",
                "start": "2025-07-17",
                "end": f"{swap_end_year}-07-17",
                "end_of_month": False,
                "payment_lag_days": 0,
            },
            "underlying_float_leg": {
                "discount_curve_id": "USD-OIS",
                "index_id": "USD-SOFR-3M",
                "forward_curve_id": "USD-SOFR-3M",
                "spread_bp": "0",
                "frequency": {"count": 3, "unit": "months"},
                "day_count": "act_360",
                "business_day_convention": "modified_following",
                "calendar_id": None,
                "fixing_calendar_id": None,
                "stub": "none",
                "reset_lag_days": 2,
                "start": "2025-07-17",
                "end": f"{swap_end_year}-07-17",
                "compounding": "simple",
                "end_of_month": False,
                "payment_lag_days": 0,
            },
            "sabr_params": None,
            "attributes": {"tags": ["rates-vol"], "meta": {}},
        },
    }


def ir_future(idx: int) -> tuple[str, dict]:
    iid = f"IRF-{idx}"
    expiry_offsets = [
        (2025, "06"),
        (2025, "09"),
        (2025, "12"),
        (2026, "03"),
        (2026, "06"),
        (2026, "09"),
        (2026, "12"),
        (2027, "03"),
    ]
    end_offsets = [
        (2025, "09"),
        (2025, "12"),
        (2026, "03"),
        (2026, "06"),
        (2026, "09"),
        (2026, "12"),
        (2027, "03"),
        (2027, "06"),
    ]
    y, m = expiry_offsets[idx % len(expiry_offsets)]
    ey, em = end_offsets[idx % len(end_offsets)]
    price = 95.0 + 0.25 * (idx % 8)
    return iid, {
        "type": "interest_rate_future",
        "spec": {
            "id": iid,
            # One CME SR3 contract: $2,500 per price point ($6.25 per 0.0025 tick).
            "terms": {
                "contracts": 1.0,
                "multiplier": 2500.0,
                "currency": "USD",
                "entry_price": price,
                "last_trading_date": f"{y}-{m}-17",
                "settlement_date": f"{y}-{m}-17",
                "position": "long" if idx % 2 == 0 else "short",
            },
            "fixing_date": f"{y}-{m}-17",
            "period_start": f"{y}-{m}-19",
            "period_end": f"{ey}-{em}-18",
            "day_count": "act_360",
            "compounding": "simple",
            "contract_specs": {
                "face_value": 1000000.0,
                "tick_size": 0.0025,
                "delivery_months": 3,
                "convexity_adjustment": 0.0002,
            },
            "discount_curve_id": "USD-OIS",
            "forward_curve_id": "USD-SOFR-3M",
            "vol_surface_id": None,
            "attributes": {"tags": ["rates-futures"], "meta": {}},
        },
    }


def spot_equity(idx: int) -> tuple[str, dict]:
    iid = f"EQ-{idx}"
    return iid, {
        "type": "equity",
        "spec": {
            "id": iid,
            "ticker": "AAPL",
            "currency": "USD",
            "quantity": 100.0,
            "quoted_spot": None,
            "spot_id": "AAPL-SPOT",
            "div_yield_id": "AAPL-DIV",
            "discount_curve_id": "USD-OIS",
            "attributes": {"tags": ["equity"], "meta": {}},
        },
    }


def variance_swap(idx: int) -> tuple[str, dict]:
    iid = f"VARSWAP-{idx}"
    strike_var = 0.04 + 0.005 * (idx % 4)
    side = "receive" if idx % 2 == 0 else "pay"
    mat_year = 2026 + (idx % 3)
    return iid, {
        "type": "variance_swap",
        "spec": {
            "id": iid,
            "underlying_ticker": "SPX",
            "spot_id": "SPX",
            "vol_surface_id": "SPX-VOL",
            "notional": {"amount": "100000", "currency": "USD"},
            "strike_variance": strike_var,
            "start_date": AS_OF_STR,
            "maturity": f"{mat_year}-01-15",
            "observation_frequency": {"count": 1, "unit": "days"},
            "observation_calendar_id": "USNY",
            "realized_var_method": "close_to_close",
            "price_series_policy": "adjusted",
            "instrument_pricing_overrides": {"market_quotes": {"implied_volatility": 0.20}},
            "side": side,
            "discount_curve_id": "USD-OIS",
            "day_count": "act_365f",
            "attributes": {"tags": ["equity-vol"], "meta": {}},
        },
    }


def fx_swap(idx: int) -> tuple[str, dict]:
    iid = f"FXSWAP-{idx}"
    far_year = 2025 + (idx % 2)
    far_rate = 1.085 + 0.005 * (idx % 4)
    return iid, {
        "type": "fx_swap",
        "spec": {
            "id": iid,
            "base_currency": "EUR",
            "quote_currency": "USD",
            "near_date": "2025-01-17",
            "far_date": f"{far_year}-07-17",
            "notional": {"amount": "1000000", "currency": "EUR"},
            "domestic_discount_curve_id": "USD-OIS",
            "foreign_discount_curve_id": "EUR-OIS",
            "near_rate": 1.08,
            "far_rate": far_rate,
            "attributes": {"tags": ["fx"], "meta": {}},
        },
    }


def convertible_bond(idx: int) -> tuple[str, dict]:
    iid = f"CB-{idx}"
    coupon = 0.015 + 0.005 * (idx % 4)
    ratio = 20.0 + 5.0 * (idx % 3)
    mat_year = 2028 + (idx % 4)
    return iid, {
        "type": "convertible_bond",
        "spec": {
            "id": iid,
            "notional": {"amount": "1000000", "currency": "USD"},
            "issue_date": "2024-01-15",
            "maturity": f"{mat_year}-01-15",
            "discount_curve_id": "USD-IG",
            "credit_curve_id": "USD-CREDIT-BBB",
            "recovery_rate": 0.4,
            "conversion": {
                "ratio": ratio,
                "policy": "voluntary",
                "anti_dilution": "none",
                "dividend_adjustment": "none",
            },
            "spot_id": "TECH",
            "vol_surface_id": "TECH-VOL",
            "cashflow_spec": {
                "fixed": {
                    "coupon_type": "cash",
                    "rate": str(coupon),
                    "frequency": {"count": 6, "unit": "months"},
                    "day_count": "30_360",
                    "business_day_convention": "following",
                    "calendar_id": "weekends_only",
                    "end_of_month": False,
                    "payment_lag_days": 0,
                    "stub": "none",
                }
            },
            "attributes": {"tags": ["convertible"], "meta": {}},
        },
    }


def acme_bond() -> dict:
    """The "ACME 4.25% 2034" USD fixed-rate bond wire payload used by tear sheets.

    Pairs with :func:`_shared.market.usd_ois_2026`, whose curve id this
    references. Returns a fresh dict on each call, so callers may mutate it.
    """
    return {
        "type": "bond",
        "spec": {
            "id": "ACME 4.25% 2034",
            "notional": {"amount": "10000000", "currency": "USD"},
            "issue_date": "2024-03-15",
            "maturity": "2034-03-15",
            "cashflow_spec": {
                "fixed": {
                    "coupon_type": "cash",
                    "rate": "0.0425",
                    "frequency": {"count": 6, "unit": "months"},
                    "day_count": "30_360",
                    "business_day_convention": "following",
                    "calendar_id": "weekends_only",
                    "stub": "none",
                    "end_of_month": False,
                    "payment_lag_days": 0,
                }
            },
            "quote_compounding": {"periodic": 2},
            "discount_curve_id": "USD-OIS",
            "call_put": None,
            "attributes": {"tags": [], "meta": {}},
        },
    }


def _years_to(date_text: str) -> int:
    """Whole calendar years from the fixture as-of date to an ISO date."""
    return int(date_text[:4]) - AS_OF.year


def _describe_bond(s: dict) -> str:
    tenor = _years_to(s["maturity"])
    cf = s["cashflow_spec"]
    if "fixed" in cf:
        cpn = float(cf["fixed"]["rate"]) * 100
        return f"Fixed {tenor}Y {cpn:.1f}%"
    sp = cf["floating"]["rate_spec"]["spread_bp"]
    return f"FRN {tenor}Y SOFR+{sp}bp"


def _describe_term_loan(s: dict) -> str:
    tenor = _years_to(s["maturity"])
    rate = s["rate"]
    if "fixed" in rate:
        return f"TL Fixed {tenor}Y {rate['fixed']['rate'] * 10_000:.0f}bp"
    flt = rate["floating"]
    sp = flt["spread_bp"]
    floor = flt.get("index_floor_bp", "0")
    return f"TL Flt {tenor}Y SOFR+{sp}bp (fl {floor}bp)"


def _describe_revolver(s: dict) -> str:
    drawn = float(s["drawn"]["amount"]) / 1e6
    commit = float(s["commitment"]["amount"]) / 1e6
    return f"Revolver {_years_to(s['maturity'])}Y {drawn:.0f}/{commit:.0f}M"


def _describe_cds(s: dict, label: str) -> str:
    tenor = _years_to(s["premium_leg"]["end"])
    spread = float(s["premium_leg"]["coupon_bp"])
    side = s["side"][:3].title()
    return f"{label} {side} {tenor}Y {spread:.0f}bp"


def _describe_cds_tranche(s: dict) -> str:
    a, d = float(s["attach_pct"]), float(s["detach_pct"])
    return f"CDX Tr {a:.0f}-{d:.0f}%"


def _describe_cds_option(s: dict) -> str:
    strike = s["strike"]
    opt = s["option_type"].title()
    if "clean_price_pct" in strike:
        return f"CDS Opt {opt} K={float(strike['clean_price_pct']):.1f}"
    strike_bp = float(strike["spread"]) * 10000
    return f"CDS Opt {opt} K={strike_bp:.0f}bp"


def _describe_structured_credit(s: dict) -> str:
    deal = s["deal_type"]
    cpn = s["tranches"]["tranches"][0]["coupon"]
    if "fixed" in cpn:
        rate = float(cpn["fixed"]["rate"]) * 100
        return f"{deal} Snr {rate:.1f}%"
    return f"{deal} Snr"


def _describe_irs(s: dict) -> str:
    tenor = _years_to(s["fixed_leg"]["end"])
    rate = float(s["fixed_leg"]["rate"]) * 100
    return f"IRS {s['side'].title()} {tenor}Y {rate:.1f}%"


def _describe_swaption(s: dict) -> str:
    fixed_leg = s["underlying_fixed_leg"]
    strike = float(fixed_leg["rate"]) * 100
    return f"Swpn {s['option_type'].title()} {_years_to(fixed_leg['end'])}Y K={strike:.1f}%"


def _describe_ir_future(s: dict) -> str:
    terms = s["terms"]
    price = float(terms["entry_price"])
    return f"SOFR Fut {terms['last_trading_date'][:7]} {terms['position'][:1].upper()} @{price:.2f}"


def _describe_variance_swap(s: dict) -> str:
    side = s["side"][:3].title()
    strike_vol = (float(s["strike_variance"]) ** 0.5) * 100
    return (
        f"VarSwap {s['underlying_ticker']} {side} {_years_to(s['maturity'])}Y σ={strike_vol:.0f}%"
    )


def _describe_convertible(s: dict) -> str:
    cpn = float(s["cashflow_spec"]["fixed"]["rate"]) * 100
    return f"CB {s['spot_id']} {_years_to(s['maturity'])}Y {cpn:.1f}%"


_DESCRIBERS = {
    "bond": _describe_bond,
    "term_loan": _describe_term_loan,
    "revolving_credit": _describe_revolver,
    "credit_default_swap": lambda s: _describe_cds(s, "CDS"),
    "cds_index": lambda s: _describe_cds(s, "CDX IG"),
    "cds_tranche": _describe_cds_tranche,
    "cds_option": _describe_cds_option,
    "structured_credit": _describe_structured_credit,
    "interest_rate_swap": _describe_irs,
    "swaption": _describe_swaption,
    "interest_rate_future": _describe_ir_future,
    "equity": lambda s: f"{s['ticker']} {s['quantity']:.0f}sh",
    "variance_swap": _describe_variance_swap,
    "fx_swap": lambda s: f"FX {s['base_currency']}/{s['quote_currency']} {s['far_date'][:7]}",
    "convertible_bond": _describe_convertible,
}


def instrument_description(instrument_spec: dict) -> str:
    """One-line analyst-readable label for a portfolio position."""
    itype = instrument_spec["type"]
    describe = _DESCRIBERS.get(itype)
    return itype if describe is None else describe(instrument_spec["spec"])


INSTRUMENT_FACTORIES = [
    ("fixed_bond", fixed_bond),
    ("floating_bond", floating_bond),
    ("term_loan", term_loan),
    ("revolver", revolver),
    ("cds", cds),
    ("cds_index", cds_index),
    ("cds_tranche", cds_tranche),
    ("cds_option", cds_option),
    ("clo_deal", clo_deal),
    ("abs_deal", abs_deal),
    ("irs", irs),
    ("swaption", swaption),
    ("ir_future", ir_future),
    ("spot_equity", spot_equity),
    ("variance_swap", variance_swap),
    ("fx_swap", fx_swap),
    ("convertible_bond", convertible_bond),
]

"""Example-only multi-asset instrument factories.

Seventeen factories, one per instrument type of `multi_asset_portfolio_at_scale`. Each takes an
index, which varies the terms over a small cycle (coupon, spread, side, maturity), and returns
the typed instrument with a one-line label for a position id. `suffix` is appended to the
instrument id (and to the pool, tranche and asset ids of a structured deal), so that many copies
of one template are unique in a book.

All terms are deterministic teaching inputs, not market quotes. Rates are decimals, spreads are
basis points, and tranche attachment points are percentages.
"""

from __future__ import annotations

from datetime import date
from decimal import Decimal

from finstack_quant.cashflows.builder import (
    DefaultModelSpec,
    FixedCouponSpec,
    FloatingCouponSpec,
    FloatingRateSpec,
    PrepaymentModelSpec,
    RecoveryModelSpec,
    ScheduleParams,
)
from finstack_quant.core.dates import DayCount, Tenor
from finstack_quant.core.money import Money
from finstack_quant.valuations.instruments import (
    AssetPool,
    Bond,
    CdsIndex,
    CdsOption,
    CdsTranche,
    ConversionSpec,
    ConvertibleBond,
    CreditDefaultSwap,
    Equity,
    FixedLegSpec,
    FloatLegSpec,
    FxSwap,
    InterestRateFuture,
    InterestRateSwap,
    ListedFutureTerms,
    PoolAsset,
    PremiumLegSpec,
    ProtectionLegSpec,
    RevolvingCredit,
    StructuredCredit,
    Swaption,
    TermLoan,
    Tranche,
    TrancheStructure,
    VarianceSwap,
)

AS_OF = date(2025, 1, 15)


def _years(year: int) -> int:
    """Whole calendar years from the valuation year to `year`, for a label."""
    return year - AS_OF.year


def _semiannual_30360(rate: float) -> FixedCouponSpec:
    """A cash coupon paid twice a year on 30/360, as a decimal annual rate."""
    return FixedCouponSpec(
        Decimal(str(rate)),
        ScheduleParams(
            frequency=Tenor.semi_annual(),
            day_count=DayCount.THIRTY_360,
            business_day_convention="following",
            calendar_id="weekends_only",
            stub="none",
        ),
    )


def _sofr_3m(spread_bp: int, index_floor_bp: int = 0) -> FloatingRateSpec:
    """Three-month SOFR plus a spread, reset quarterly two days ahead, with a floor on the index."""
    return FloatingRateSpec(
        index_id="USD-SOFR-3M",
        forward_curve_id="USD-SOFR-3M",
        spread_bp=Decimal(spread_bp),
        reset_frequency=Tenor.quarterly(),
        index_floor_bp=Decimal(index_floor_bp),
        reset_lag_days=2,
    )


def fixed_bond(index: int, suffix: str = "") -> tuple[Bond, str]:
    """A USD 1m bullet bond: semi-annual 30/360 coupon of 4% to 6%, maturing 2028 to 2035."""
    coupon = 0.04 + 0.005 * (index % 5)
    maturity_year = 2028 + (index % 8)
    bond = (
        Bond
        .builder()
        .id(f"BOND-FIXED-{index}{suffix}")
        .notional(Money(1_000_000, "USD"))
        .issue_date(date(2024, 1, 15))
        .maturity(date(maturity_year, 1, 15))
        .cashflow_spec({"fixed": _semiannual_30360(coupon)})
        .quote_compounding("semi_annual")
        .settlement_convention({"settlement_days": 1, "ex_coupon_days": 0})
        .discount_curve_id("USD-OIS")
        .attributes({"tags": ["fixed-income"], "meta": {"sector": "IG"}})
        .build()
    )
    return bond, f"Fixed {_years(maturity_year)}Y {coupon * 100:.1f}%"


def floating_bond(index: int, suffix: str = "") -> tuple[Bond, str]:
    """A USD 1m floating-rate note: 3M SOFR plus 100 to 225 bp, quarterly ACT/360, to 2027 to 2031."""
    spread = 100 + 25 * (index % 6)
    maturity_year = 2027 + (index % 5)
    coupons = FloatingCouponSpec(
        _sofr_3m(spread),
        ScheduleParams(
            frequency=Tenor.quarterly(),
            day_count=DayCount.ACT_360,
            business_day_convention="modified_following",
            calendar_id="weekends_only",
            stub="short_front",
        ),
    )
    bond = (
        Bond
        .builder()
        .id(f"BOND-FRN-{index}{suffix}")
        .notional(Money(1_000_000, "USD"))
        .issue_date(date(2024, 1, 15))
        .maturity(date(maturity_year, 1, 15))
        .cashflow_spec({"floating": coupons})
        .quote_compounding("quarterly")
        .settlement_convention({"settlement_days": 2, "ex_coupon_days": 0})
        .discount_curve_id("USD-OIS")
        .attributes({"tags": ["fixed-income", "frn"], "meta": {}})
        .build()
    )
    return bond, f"FRN {_years(maturity_year)}Y SOFR+{spread}bp"


def term_loan(index: int, suffix: str = "") -> tuple[TermLoan, str]:
    """A USD 10m institutional term loan: 3M SOFR plus 250 to 400 bp, with a floor of 0 or 50 bp.

    It repays 2.5% of the remaining balance each quarter and matures 2028 to 2031.
    """
    spread = 250 + 50 * (index % 4)
    floor = 0 if index % 2 == 0 else 50
    maturity_year = 2028 + (index % 4)
    loan = (
        TermLoan
        .builder()
        .id(f"TL-{index}{suffix}")
        .currency("USD")
        .notional_limit(Money(10_000_000, "USD"))
        .issue_date(date(2024, 1, 1))
        .maturity(date(maturity_year, 1, 1))
        .rate({"floating": _sofr_3m(spread, floor)})
        .frequency(Tenor.quarterly())
        .day_count("act_360")
        .yield_basis("act_360")
        .quote_compounding("quarterly")
        .business_day_convention("modified_following")
        .stub("none")
        .amortization({"percent_of_remaining_per_period": {"pct": 0.025}})
        .coupon_type("cash")
        .settlement_days(2)
        .discount_curve_id("USD-OIS")
        .attributes({"tags": ["leveraged-loan"], "meta": {}})
        .build()
    )
    return loan, f"TL Flt {_years(maturity_year)}Y SOFR+{spread}bp (fl {floor}bp)"


def revolver(index: int, suffix: str = "") -> tuple[RevolvingCredit, str]:
    """A USD 50m revolver with USD 10m drawn, at 3M SOFR plus 200 to 350 bp, to 2027 to 2029.

    USD 3m is repaid on 1 June 2025. `drawn` is the balance at the later of the issue and
    valuation dates, so only later draws and repayments are scheduled.
    """
    spread = 200 + 50 * (index % 4)
    maturity_year = 2027 + (index % 3)
    facility = (
        RevolvingCredit
        .builder()
        .id(f"RCF-{index}{suffix}")
        .commitment(Money(50_000_000, "USD"))
        .drawn(Money(10_000_000, "USD"))
        .issue_date(date(2024, 1, 1))
        .maturity(date(maturity_year, 1, 1))
        .rate({"floating": _sofr_3m(spread)})
        .day_count("act_360")
        .yield_basis("act_360")
        .frequency(Tenor.quarterly())
        .quote_compounding("quarterly")
        .stub("short_front")
        .calendar_id("usny")
        .fees({
            "commitment_fee_tiers": [{"threshold": "0", "bp": "25"}],
            "usage_fee_tiers": [{"threshold": "0", "bp": "10"}],
            "facility_fee_bp": 5.0,
        })
        .draw_repay_spec({
            "deterministic": [
                {
                    "date": "2025-06-01",
                    "amount": {"amount": "3000000", "currency": "USD"},
                    "is_draw": False,
                }
            ]
        })
        .recovery_rate(0.70)
        .discount_curve_id("USD-OIS")
        .attributes({"tags": ["revolving"], "meta": {}})
        .build()
    )
    return facility, f"Revolver {_years(maturity_year)}Y 10/50M"


def _quarterly_premium(end: date, coupon_bp: int, calendar_id: str | None) -> PremiumLegSpec:
    """A standard quarterly ACT/360 premium leg from 20 March 2025, discounted on USD-OIS."""
    return PremiumLegSpec(
        start=date(2025, 3, 20),
        end=end,
        frequency=Tenor.quarterly(),
        day_count=DayCount.ACT_360,
        coupon_bp=Decimal(coupon_bp),
        discount_curve_id="USD-OIS",
        date_regime="standard",
        stub="short_front",
        business_day_convention="following",
        calendar_id=calendar_id,
    )


def cds(index: int, suffix: str = "") -> tuple[CreditDefaultSwap, str]:
    """A USD 10m single-name CDS at 80 to 160 bp to March 2028 to 2032; even indices buy protection."""
    spread = 80 + 20 * (index % 5)
    side = "pay" if index % 2 == 0 else "receive"
    maturity_year = 2028 + (index % 5)
    swap = (
        CreditDefaultSwap
        .builder()
        .id(f"CDS-{index}{suffix}")
        .notional(Money(10_000_000, "USD"))
        .side(side)
        .convention("isda_na")
        .premium_leg(_quarterly_premium(date(maturity_year, 3, 20), spread, "usny"))
        .protection_leg(ProtectionLegSpec("CORP-HAZARD", recovery_rate=0.4, settlement_delay=3))
        .include_valuation_date_cashflows(False)
        .attributes({"tags": ["credit"], "meta": {}})
        .build()
    )
    return swap, f"CDS {side[:3].title()} {_years(maturity_year)}Y {spread}bp"


def cds_index(index: int, suffix: str = "") -> tuple[CdsIndex, str]:
    """USD 10m of a 125-name index at 50 to 90 bp to December 2029 to 2031, priced on one curve."""
    spread = 50 + 10 * (index % 5)
    side = "pay" if index % 2 == 0 else "receive"
    maturity_year = 2029 + (index % 3)
    swap = (
        CdsIndex
        .builder()
        .id(f"CDX-IDX-{index}{suffix}")
        .index_name("CDX.NA.IG")
        .series(42)
        .version(1)
        .num_constituents(125)
        .notional(Money(10_000_000, "USD"))
        .index_factor(1.0)
        .side(side)
        .convention("isda_na")
        .premium_leg(_quarterly_premium(date(maturity_year, 12, 20), spread, None))
        .protection_leg(ProtectionLegSpec("CDX-HAZ", recovery_rate=0.4, settlement_delay=3))
        .pricing("single_curve")
        .include_valuation_date_cashflows(False)
        .attributes({"tags": ["credit-index"], "meta": {}})
        .build()
    )
    return swap, f"CDX IG {side[:3].title()} {_years(maturity_year)}Y {spread}bp"


def cds_tranche(index: int, suffix: str = "") -> tuple[CdsTranche, str]:
    """Protection bought on USD 10m of the 0-3%, 3-7% or 7-10% tranche, to 20 December 2029.

    The equity tranche runs at 500 bp and the others at 100 bp. The start date is the valuation
    date, which is off the CDS roll grid, so the date regime is bespoke.
    """
    attach, detach = [(0.0, 3.0), (3.0, 7.0), (7.0, 10.0)][index % 3]
    coupon_bp = 500.0 if index % 3 == 0 else 100.0
    tranche = (
        CdsTranche
        .builder()
        .id(f"CDX-TR-{index}{suffix}")
        .index_name("CDX.NA.IG")
        .series(42)
        .index_version(1)
        .copula({"type": "explicit", "spec": {"type": "gaussian"}})
        .credit_events([])
        .attach_pct(attach)
        .detach_pct(detach)
        .notional(Money(10_000_000, "USD"))
        .start_date(AS_OF)
        .maturity(date(2029, 12, 20))
        .coupon_bp(coupon_bp)
        .frequency(Tenor.quarterly())
        .day_count("act_360")
        .business_day_convention("following")
        .calendar_id("weekends_only")
        .date_regime("bespoke")
        .discount_curve_id("USD-OIS")
        .credit_index_id("CDX.NA.IG.HAZARD")
        .side("pay")
        .attributes({"tags": ["structured-credit"], "meta": {}})
        .build()
    )
    return tranche, f"CDX Tr {attach:.0f}-{detach:.0f}%"


def cds_option(index: int, suffix: str = "") -> tuple[CdsOption, str]:
    """A cash-settled option on a USD 10m five-year CDS, expiring 20 June 2025.

    The strike is a spread of 80 to 140 bp, held as a decimal. Even indices are calls.
    """
    strike = 0.008 + 0.002 * (index % 4)
    option_type = "call" if index % 2 == 0 else "put"
    option = (
        CdsOption
        .builder()
        .id(f"CDSOPT-{index}{suffix}")
        .strike({"spread": str(strike)})
        .option_type(option_type)
        .expiry(date(2025, 6, 20))
        .underlying_maturity(date(2030, 6, 20))
        .notional(Money(10_000_000, "USD"))
        .settlement("cash")
        .recovery_rate(0.4)
        .discount_curve_id("USD-OIS")
        .credit_curve_id("CORP-HAZARD")
        .vol_surface_id("CDS-SPREAD-VOL")
        .underlying_is_index(False)
        .index_factor(1.0)
        .attributes({"tags": ["credit-vol"], "meta": {}})
        .build()
    )
    return option, f"CDS Opt {option_type.title()} K={strike * 10000:.0f}bp"


def _structured_deal(deal_id: str, deal_type: str, index: int) -> tuple[StructuredCredit, str]:
    """A ten-year deal of five USD 2m first-lien loans behind one USD 10m senior note.

    The note pays a fixed 5% to 6.5% quarterly. Assumptions are 15% CPR, 2.5% CDR and 40%
    recovery after 18 months, and the deal is quoted at 98.5.
    """
    coupon = 0.05 + 0.005 * (index % 4)
    loans = [
        PoolAsset(
            id=f"{deal_id}-A{number}",
            asset_type={"type": "first_lien_loan"},
            balance=Money(2_000_000, "USD"),
            rate=0.055 + 0.005 * (number % 3),
            spread_bp=300.0 + 50.0 * (number % 4),
            maturity=date(2029 + (number % 3), 1, 1),
            day_count=DayCount.ACT_360,
            rating="BB",
            industry="Technology",
            obligor_id=f"OBL-{number}",
        )
        for number in range(5)
    ]
    senior = (
        Tranche
        .builder()
        .id(f"{deal_id}-T0")
        .attach_pct(0.0)
        .detach_pct(100.0)
        .seniority("senior")
        .balance(Money(10_000_000, "USD"))
        .coupon({"fixed": {"rate": coupon}})
        .frequency(Tenor.quarterly())
        .day_count(DayCount.ACT_360)
        .maturity(date(2034, 1, 1))
        .build()
    )
    deal = (
        StructuredCredit
        .builder()
        .id(deal_id)
        .deal_type(deal_type)
        .pool(AssetPool(f"{deal_id}-POOL", deal_type, "USD").with_assets(loans))
        .tranches(TrancheStructure([senior]))
        .closing_date(date(2024, 1, 1))
        .first_payment_date(date(2024, 4, 1))
        .maturity(date(2034, 1, 1))
        .frequency(Tenor.quarterly())
        .calendar_id("nyse")
        .discount_curve_id("USD-OIS")
        .instrument_pricing_overrides({"market_quotes": {"quoted_clean_price_pct": 98.5}})
        .prepayment_spec(PrepaymentModelSpec.constant_cpr(0.15))
        .default_spec(DefaultModelSpec.constant_cdr(0.025))
        .recovery_spec(RecoveryModelSpec(0.4, 18))
        .market_conditions({"refi_rate": 0.04})
        .attributes({"tags": [deal_type], "meta": {}})
        .build()
    )
    return deal, f"{deal_type} Snr {coupon * 100:.1f}%"


def clo_deal(index: int, suffix: str = "") -> tuple[StructuredCredit, str]:
    """A ten-year CLO: five USD 2m first-lien loans behind one USD 10m senior note at 5% to 6.5%."""
    return _structured_deal(f"CLO-{index}{suffix}", "clo", index)


def abs_deal(index: int, suffix: str = "") -> tuple[StructuredCredit, str]:
    """A ten-year ABS deal on the same pool and note as the CLO, with the ABS deal type."""
    return _structured_deal(f"ABS-{index}{suffix}", "abs", index)


def _swap_legs(start: date, end: date, fixed_rate: float) -> tuple[FixedLegSpec, FloatLegSpec]:
    """A semi-annual 30/360 fixed leg against quarterly ACT/360 3M SOFR flat, both on USD-OIS."""
    fixed_leg = FixedLegSpec(
        discount_curve_id="USD-OIS",
        rate=Decimal(str(fixed_rate)),
        frequency=Tenor.semi_annual(),
        day_count=DayCount.THIRTY_360,
        start=start,
        end=end,
        stub="none",
    )
    float_leg = FloatLegSpec(
        discount_curve_id="USD-OIS",
        index_id="USD-SOFR-3M",
        forward_curve_id="USD-SOFR-3M",
        spread_bp=Decimal(0),
        frequency=Tenor.quarterly(),
        day_count=DayCount.ACT_360,
        start=start,
        end=end,
        stub="none",
        reset_lag_days=2,
    )
    return fixed_leg, float_leg


def irs(index: int, suffix: str = "") -> tuple[InterestRateSwap, str]:
    """A USD 10m swap from 15 April 2025 to 2028 to 2034 at 4% to 5.5%; even indices pay fixed."""
    rate = 0.040 + 0.005 * (index % 4)
    side = "pay" if index % 2 == 0 else "receive"
    maturity_year = 2028 + (index % 7)
    fixed_leg, float_leg = _swap_legs(date(2025, 4, 15), date(maturity_year, 4, 15), rate)
    swap = (
        InterestRateSwap
        .builder()
        .id(f"IRS-{index}{suffix}")
        .notional(Money(10_000_000, "USD"))
        .side(side)
        .fixed_leg(fixed_leg)
        .float_leg(float_leg)
        .attributes({"tags": ["rates"], "meta": {}})
        .build()
    )
    return swap, f"IRS {side.title()} {_years(maturity_year)}Y {rate * 100:.1f}%"


def swaption(index: int, suffix: str = "") -> tuple[Swaption, str]:
    """A cash-settled Black swaption on USD 10m, expiring 15 July 2025, struck at 3.5% to 5%.

    The underlying swap starts 17 July 2025 and ends in 2030 to 2034. Even indices are calls.
    """
    strike = 0.035 + 0.005 * (index % 4)
    option_type = "call" if index % 2 == 0 else "put"
    end_year = 2030 + (index % 5)
    fixed_leg, float_leg = _swap_legs(date(2025, 7, 17), date(end_year, 7, 17), strike)
    option = (
        Swaption
        .builder()
        .id(f"SWPN-{index}{suffix}")
        .option_type(option_type)
        .notional(Money(10_000_000, "USD"))
        .expiry(date(2025, 7, 15))
        .settlement("cash")
        .cash_settlement_method("collateralized_cash_price")
        .vol_model("black")
        .vol_surface_id("USD-SWPNVOL")
        .underlying_fixed_leg(fixed_leg)
        .underlying_float_leg(float_leg)
        .attributes({"tags": ["rates-vol"], "meta": {}})
        .build()
    )
    return option, f"Swpn {option_type.title()} {_years(end_year)}Y K={strike * 100:.1f}%"


# Quarterly contract months of the three-month SOFR future, June 2025 onwards.
_CONTRACT_MONTHS = [
    (2025, 6),
    (2025, 9),
    (2025, 12),
    (2026, 3),
    (2026, 6),
    (2026, 9),
    (2026, 12),
    (2027, 3),
    (2027, 6),
]


def ir_future(index: int, suffix: str = "") -> tuple[InterestRateFuture, str]:
    """One three-month SOFR future (USD 2,500 a price point) in one of eight quarterly months.

    The entry price is 95.00 to 96.75. Even indices are long.
    """
    year, month = _CONTRACT_MONTHS[index % 8]
    end_year, end_month = _CONTRACT_MONTHS[index % 8 + 1]
    price = 95.0 + 0.25 * (index % 8)
    position = "long" if index % 2 == 0 else "short"
    last_trade = date(year, month, 17)
    terms = ListedFutureTerms(
        contracts=1.0,
        multiplier=2500.0,
        currency="USD",
        entry_price=price,
        last_trading_date=last_trade,
        settlement_date=last_trade,
        position=position,
    )
    future = (
        InterestRateFuture
        .builder()
        .id(f"IRF-{index}{suffix}")
        .terms(terms)
        .fixing_date(last_trade)
        .period_start(date(year, month, 19))
        .period_end(date(end_year, end_month, 18))
        .day_count("act_360")
        .compounding("simple")
        .contract_specs({
            "face_value": 1_000_000.0,
            "tick_size": 0.0025,
            "delivery_months": 3,
            "convexity_adjustment": 0.0002,
        })
        .discount_curve_id("USD-OIS")
        .forward_curve_id("USD-SOFR-3M")
        .attributes({"tags": ["rates-futures"], "meta": {}})
        .build()
    )
    return future, f"SOFR Fut {year}-{month:02d} {position[0].upper()} @{price:.2f}"


def spot_equity(index: int, suffix: str = "") -> tuple[Equity, str]:
    """One hundred AAPL shares, priced from the market's spot and dividend yield."""
    shares = (
        Equity
        .builder()
        .id(f"EQ-{index}{suffix}")
        .ticker("AAPL")
        .currency("USD")
        .quantity(100.0)
        .spot_id("AAPL-SPOT")
        .div_yield_id("AAPL-DIV")
        .discount_curve_id("USD-OIS")
        .attributes({"tags": ["equity"], "meta": {}})
        .build()
    )
    return shares, "AAPL 100sh"


def variance_swap(index: int, suffix: str = "") -> tuple[VarianceSwap, str]:
    """A USD 100,000 variance swap on SPX, daily close-to-close, to January 2026 to 2028.

    The variance strike is 0.04 to 0.055 (a volatility of 20% to 23.5%), and the swap is marked
    at 20% implied volatility. Even indices receive variance.
    """
    strike_variance = 0.04 + 0.005 * (index % 4)
    side = "receive" if index % 2 == 0 else "pay"
    maturity_year = 2026 + (index % 3)
    swap = (
        VarianceSwap
        .builder()
        .id(f"VARSWAP-{index}{suffix}")
        .underlying_ticker("SPX")
        .spot_id("SPX")
        .vol_surface_id("SPX-VOL")
        .notional(Money(100_000, "USD"))
        .strike_variance(strike_variance)
        .start_date(AS_OF)
        .maturity(date(maturity_year, 1, 15))
        .observation_frequency("1D")
        .observation_calendar_id("USNY")
        .realized_var_method("close_to_close")
        .price_series_policy("adjusted")
        .instrument_pricing_overrides({"market_quotes": {"implied_volatility": 0.20}})
        .side(side)
        .discount_curve_id("USD-OIS")
        .day_count("act_365f")
        .attributes({"tags": ["equity-vol"], "meta": {}})
        .build()
    )
    strike_vol = strike_variance**0.5 * 100
    return swap, f"VarSwap SPX {side[:3].title()} {_years(maturity_year)}Y σ={strike_vol:.0f}%"


def fx_swap(index: int, suffix: str = "") -> tuple[FxSwap, str]:
    """A EUR 1m EUR/USD swap: near leg 17 January 2025 at 1.08, far leg in July 2025 or 2026."""
    far_year = 2025 + (index % 2)
    swap = (
        FxSwap
        .builder()
        .id(f"FXSWAP-{index}{suffix}")
        .base_currency("EUR")
        .quote_currency("USD")
        .near_date(date(2025, 1, 17))
        .far_date(date(far_year, 7, 17))
        .notional(Money(1_000_000, "EUR"))
        .domestic_discount_curve_id("USD-OIS")
        .foreign_discount_curve_id("EUR-OIS")
        .near_rate(1.08)
        .far_rate(1.085 + 0.005 * (index % 4))
        .attributes({"tags": ["fx"], "meta": {}})
        .build()
    )
    return swap, f"FX EUR/USD {far_year}-07"


def convertible_bond(index: int, suffix: str = "") -> tuple[ConvertibleBond, str]:
    """A USD 1m convertible paying 1.5% to 3% to 2028 to 2031, at 20 to 30 TECH shares a bond."""
    coupon = 0.015 + 0.005 * (index % 4)
    maturity_year = 2028 + (index % 4)
    conversion = ConversionSpec(
        ratio=20.0 + 5.0 * (index % 3),
        policy="voluntary",
        anti_dilution="none",
        dividend_adjustment="none",
    )
    bond = (
        ConvertibleBond
        .builder()
        .id(f"CB-{index}{suffix}")
        .notional(Money(1_000_000, "USD"))
        .issue_date(date(2024, 1, 15))
        .maturity(date(maturity_year, 1, 15))
        .discount_curve_id("USD-IG")
        .credit_curve_id("USD-CREDIT-BBB")
        .recovery_rate(0.4)
        .conversion(conversion)
        .spot_id("TECH")
        .vol_surface_id("TECH-VOL")
        .cashflow_spec({"fixed": _semiannual_30360(coupon)})
        .attributes({"tags": ["convertible"], "meta": {}})
        .build()
    )
    return bond, f"CB TECH {_years(maturity_year)}Y {coupon * 100:.1f}%"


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

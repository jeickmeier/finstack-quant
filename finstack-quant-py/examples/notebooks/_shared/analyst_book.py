"""Cumulative teaching books of typed instruments, one stage per curriculum part.

Amounts are currency units, rates are decimals, and quoted spreads are basis
points. ``USD-CASH`` and ``EUR-CASH`` are dated cash deposits, not perpetual
bank balances. Each contract is built here as the lesson that introduces it
builds it in view (1.1, 2.3, 2.4, 2.5 and 4.3); a parity cell in that lesson
fails if the two drift. Every call returns new objects. Pricing remains in the
public ``finstack_quant`` APIs, visible in the lessons.

>>> list(instruments("foundations"))
['USD-CORP', 'EUR-GOVT', 'USD-CASH', 'EUR-CASH']
>>> "BORROWER-TL" in instruments("base")
False
"""

from __future__ import annotations

from collections.abc import Mapping
from datetime import date, timedelta
from decimal import Decimal

from finstack_quant.calibration import (
    CalibrationEnvelope,
    CalibrationPlan,
    CalibrationStep,
    CdsQuote,
    DiscountCurveParams,
    HazardCurveParams,
    RateQuote,
    calibrate,
)
from finstack_quant.cashflows.builder import FixedCouponSpec, ScheduleParams
from finstack_quant.core.dates import DayCount, Tenor
from finstack_quant.core.market_data import (
    DiscountCurve,
    ForwardCurve,
    FxDeltaVolSurface,
    FxMatrix,
    MarketContext,
    ScalarTimeSeries,
    VolSurface,
)
from finstack_quant.core.money import Money
from finstack_quant.portfolio import Portfolio, Position
from finstack_quant.valuations.instruments import (
    Bond,
    CreditDefaultSwap,
    Deposit,
    EquityOption,
    FixedLegSpec,
    FloatLegSpec,
    InterestRateSwap,
    PremiumLegSpec,
    ProtectionLegSpec,
    TermLoan,
)

from .market import usd_sofr_curve, usd_sofr_fixings

Contract = Bond | Deposit | InterestRateSwap | EquityOption | CreditDefaultSwap | TermLoan

AS_OF = date(2025, 1, 15)
STAGES = ("foundations", "rates", "options", "base", "common")
RISK_METRICS = (
    "dv01",
    "bucketed_dv01",
    "cs01",
    "bucketed_cs01",
    "delta",
    "gamma",
    "vega",
    "rho",
    "theta",
    "pv01",
)
ACME_CDS_SPREADS_BP = {"1Y": 80.0, "3Y": 110.0, "5Y": 130.0, "7Y": 145.0, "10Y": 155.0}
_PLAN_NOTE = "Deterministic teaching quotes; not observed market data."


def _stage_index(stage: str) -> int:
    if stage not in STAGES:
        raise ValueError(f"stage must be one of {STAGES}; got {stage!r}")
    return STAGES.index(stage)


def _fixed_bond(bond_id: str, notional: Money, coupon: str, sector: str) -> Bond:
    """Lesson 1.1's bullet bond to January 2030: semiannual 30/360 coupons, T+1 settlement."""
    coupons = FixedCouponSpec(
        Decimal(coupon),
        ScheduleParams(
            frequency=Tenor.parse("6M"),
            day_count=DayCount.THIRTY_360,
            business_day_convention="following",
            calendar_id="weekends_only",
            stub="none",
        ),
    )
    return (
        Bond
        .builder()
        .id(bond_id)
        .notional(notional)
        .issue_date(date(2024, 1, 15))
        .maturity(date(2030, 1, 15))
        .cashflow_spec({"fixed": coupons})
        .quote_compounding("semi_annual")
        .settlement_convention({"settlement_days": 1, "ex_coupon_days": 0})
        .discount_curve_id(f"{notional.currency}-OIS")
        .attributes({"tags": ["fixed-income"], "meta": {"sector": sector}})
        .build()
    )


def _cash_deposit(deposit_id: str, notional: Money, rate: str) -> Deposit:
    """Lesson 1.1's deposit to 15 July 2025 at a simple ACT/360 rate."""
    return (
        Deposit
        .builder()
        .id(deposit_id)
        .notional(notional)
        .start_date(date(2025, 1, 14))
        .maturity(date(2025, 7, 15))
        .day_count("act_360")
        .fixed_rate(Decimal(rate))
        .discount_curve_id(f"{notional.currency}-OIS")
        .attributes({"tags": ["cash-deposit"], "meta": {"sector": "cash"}})
        .build()
    )


def _payer_swap() -> InterestRateSwap:
    """Lesson 2.3's swap: pay 4.5% semiannual 30/360 on USD 2m against 3M SOFR to April 2028."""
    schedule = {"start": "2025-04-15", "end": "2028-04-15", "stub": "none", "calendar_id": None}
    fixed_leg = FixedLegSpec(
        discount_curve_id="USD-OIS",
        rate="0.045",
        frequency=Tenor.semi_annual(),
        day_count=DayCount.THIRTY_360,
        **schedule,
    )
    float_leg = FloatLegSpec(
        discount_curve_id="USD-OIS",
        index_id="USD-SOFR-3M",
        forward_curve_id="USD-SOFR-3M",
        spread_bp="0",
        frequency=Tenor.quarterly(),
        day_count=DayCount.ACT_360,
        reset_lag_days=2,
        **schedule,
    )
    return (
        InterestRateSwap
        .builder()
        .id("USD-PAYER-IRS")
        .notional(Money(2_000_000, "USD"))
        .side("pay")
        .fixed_leg(fixed_leg)
        .float_leg(float_leg)
        .attributes({"tags": ["rates"], "meta": {}})
        .build()
    )


def _index_call() -> EquityOption:
    """Lesson 2.4's option: 100 units of a cash-settled European call struck at 5,200."""
    return (
        EquityOption
        .builder()
        .id("SPX-CALL")
        .underlying_ticker("SPX")
        .strike(5200.0)
        .option_type("call")
        .expiry(date(2025, 12, 19))
        .quantity(100.0)
        .currency("USD")
        .discount_curve_id("USD-OIS")
        .spot_id("SPX-SPOT")
        .div_yield_id("SPX-DIV")
        .vol_surface_id("SPX-VOL")
        .attributes({"tags": ["equity-option"], "meta": {"sector": "equity"}})
        .build()
    )


def _acme_cds() -> CreditDefaultSwap:
    """Lesson 2.5's CDS: protection bought on ACME, USD 1m at 100 bp to 20 March 2030."""
    premium = PremiumLegSpec(
        start=date(2025, 3, 20),
        end=date(2030, 3, 20),
        frequency=Tenor.quarterly(),
        day_count=DayCount.ACT_360,
        coupon_bp=100.0,
        discount_curve_id="USD-OIS",
        calendar_id="usny",
        business_day_convention="following",
        date_regime="standard",
    )
    protection = ProtectionLegSpec("ACME-HZD", recovery_rate=0.4, settlement_delay=3)
    return (
        CreditDefaultSwap
        .builder()
        .id("ACME-CDS")
        .notional(Money(1_000_000, "USD"))
        .side("pay")
        .convention("isda_na")
        .premium_leg(premium)
        .protection_leg(protection)
        .include_valuation_date_cashflows(False)
        .attributes({"tags": ["credit-hedge"], "meta": {"sector": "corporate"}})
        .build()
    )


def _borrower_loan() -> TermLoan:
    """Lesson 4.3's loan: USD 1m of ACME's facility, 3M SOFR plus 250 bp, five years.

    Each quarter repays 2.5% of the original amount, as the borrower's statement model does.
    """
    return (
        TermLoan
        .builder()
        .id("BORROWER-TL")
        .currency("USD")
        .notional_limit(Money(1_000_000, "USD"))
        .issue_date(date(2025, 1, 15))
        .maturity(date(2030, 1, 15))
        .rate({
            "floating": {
                "index_id": "USD-SOFR-3M",
                "forward_curve_id": "USD-SOFR-3M",
                "spread_bp": "250",
                "index_floor_bp": "0",
                "reset_frequency": {"count": 3, "unit": "months"},
            }
        })
        .frequency("3M")
        .day_count("act_360")
        .yield_basis("act_360")
        .quote_compounding("quarterly")
        .stub("none")
        .amortization({"percent_of_original_per_period": {"pct": 0.025}})
        .discount_curve_id("USD-OIS")
        .attributes({
            "tags": ["leveraged-loan"],
            "meta": {"sector": "corporate", "borrower": "ACME"},
        })
        .build()
    )


def instruments(stage: str = "base") -> dict[str, Contract]:
    """Return the typed contracts of every stage up to ``stage``, keyed by instrument id.

    Args:
        stage: One of ``STAGES``. The swap arrives in ``rates`` (2.3), the option
            in ``options`` (2.4), the CDS in ``base`` (2.5) and the loan in
            ``common`` (4.3).

    Returns:
        New typed instruments in book order; every position is one unit of its
        full contractual notional.

    Raises:
        ValueError: If ``stage`` is unknown.

    >>> list(instruments("rates"))[-1]
    'USD-PAYER-IRS'
    """
    index = _stage_index(stage)
    contracts: list[Contract] = [
        _fixed_bond("USD-CORP", Money(2_000_000, "USD"), "0.055", "corporate"),
        _fixed_bond("EUR-GOVT", Money(1_500_000, "EUR"), "0.0325", "government"),
        _cash_deposit("USD-CASH", Money(500_000, "USD"), "0.045"),
        _cash_deposit("EUR-CASH", Money(250_000, "EUR"), "0.03"),
    ]
    later = (_payer_swap, _index_call, _acme_cds, _borrower_loan)
    contracts.extend(build() for build in later[:index])
    return {contract.id: contract for contract in contracts}


def build_book(stage: str = "base") -> Portfolio:
    """Build the native portfolio for a curriculum stage.

    Args:
        stage: A value in ``STAGES``.

    Returns:
        New native ``Portfolio`` at ``AS_OF``, one unit of each contract of
        ``instruments(stage)`` held by the entity ``FUND``.

    Raises:
        ValueError: If the stage is unknown.

    >>> len(build_book("foundations"))
    4
    """
    builder = Portfolio.builder(f"ANALYST-{stage.upper()}", "USD", AS_OF).entity("FUND")
    for iid, instrument in instruments(stage).items():
        builder.position(Position(iid, instrument, 1.0, entity_id="FUND"))
    return builder.build()


def ois_quotes(rate_shift: float = 0.0) -> list[RateQuote]:
    """Return the six USD-OIS quotes lesson 1.1 builds: two deposits and four swaps.

    Args:
        rate_shift: Parallel shift added to every quoted rate, as a decimal
            (0.0001 is one basis point).

    Returns:
        New typed quotes on the ``USD-SOFR-OIS`` index, shortest tenor first.

    >>> [quote.id for quote in ois_quotes()][:2]
    ['USD-SOFR-DEP-1M', 'USD-SOFR-DEP-3M']
    """
    return [
        RateQuote.deposit("USD-SOFR-DEP-1M", "USD-SOFR-OIS", "1M", 0.0525 + rate_shift),
        RateQuote.deposit("USD-SOFR-DEP-3M", "USD-SOFR-OIS", "3M", 0.052 + rate_shift),
        RateQuote.swap("USD-OIS-SWAP-1Y", "USD-SOFR-OIS", "1Y", 0.051 + rate_shift),
        RateQuote.swap("USD-OIS-SWAP-2Y", "USD-SOFR-OIS", "2Y", 0.049 + rate_shift),
        RateQuote.swap("USD-OIS-SWAP-5Y", "USD-SOFR-OIS", "5Y", 0.045 + rate_shift),
        RateQuote.swap("USD-OIS-SWAP-10Y", "USD-SOFR-OIS", "10Y", 0.041 + rate_shift),
    ]


def _ois_step(as_of: date) -> CalibrationStep:
    discount = DiscountCurveParams(curve_id="USD-OIS", currency="USD", base_date=as_of)
    return CalibrationStep("USD-OIS", discount, quote_set="usd_rate_quotes")


def hazard_envelope(
    as_of: date,
    entity: str,
    curve_id: str,
    spreads_bp: Mapping[str, float],
    *,
    recovery_rate: float = 0.4,
    rate_shift: float = 0.0,
    credit_shift_bp: float = 0.0,
    plan_id: str = "analyst-market",
) -> CalibrationEnvelope:
    """Return the two-step calibration lesson 2.5 builds: USD-OIS, then one hazard curve.

    Args:
        as_of: Base date of both curves. Quote tenors stay fixed.
        entity: Reference entity of the CDS quotes and of the hazard curve.
        curve_id: Id of the hazard curve and of its calibration step.
        spreads_bp: CDS par spreads in basis points by tenor, such as
            ``{"5Y": 130.0}``.
        recovery_rate: Recovery the quotes and the curve assume, a fraction of
            notional.
        rate_shift: Parallel shift of the six OIS quotes, as a decimal.
        credit_shift_bp: Parallel shift of the CDS par spreads, in basis points.
        plan_id: Identifier recorded on the plan.

    Returns:
        New typed envelope. Whatever the entity, the quote sets are named
        ``usd_rate_quotes`` and ``issuer_a_cds_quotes`` and the CDS quotes
        ``ISSUER-A-CDS-<tenor>``, so one quote bump works on every envelope.

    Raises:
        ValueError: If the entity is empty or the recovery rate lies outside [0, 1).

    >>> hazard_envelope(AS_OF, "ACME", "ACME-HZD", {"5Y": 130.0}).plan.step_ids
    ['USD-OIS', 'ACME-HZD']
    """
    rates = ois_quotes(rate_shift)
    cds = [
        CdsQuote.par_spread(
            f"ISSUER-A-CDS-{tenor}",
            entity,
            "USD",
            "isda_na",
            tenor,
            spread_bp + credit_shift_bp,
            recovery_rate,
        )
        for tenor, spread_bp in spreads_bp.items()
    ]
    hazard = HazardCurveParams(
        curve_id=curve_id,
        entity=entity,
        currency="USD",
        base_date=as_of,
        discount_curve_id="USD-OIS",
        recovery_rate=recovery_rate,
    )
    plan = CalibrationPlan(
        [_ois_step(as_of), CalibrationStep(curve_id, hazard, quote_set="issuer_a_cds_quotes")],
        id=plan_id,
        description=_PLAN_NOTE,
        quote_sets={
            "usd_rate_quotes": [quote.id for quote in rates],
            "issuer_a_cds_quotes": [quote.id for quote in cds],
        },
    )
    return CalibrationEnvelope(plan, [*rates, *cds])


def calibration_envelope(stage: str = "base", as_of: date = AS_OF) -> CalibrationEnvelope:
    """Return the USD calibration quotes and plan a market stage is built from.

    Args:
        stage: Curriculum stage; ``base`` and ``common`` add the ACME CDS quotes
            and the hazard step of lesson 2.5.
        as_of: Base date for every calibrated curve. Quote tenors stay fixed.

    Returns:
        New typed envelope: the six OIS quotes of lesson 1.1 and, from ``base``
        on, ACME's five CDS par spreads.

    Raises:
        ValueError: If the stage is unknown.

    >>> calibration_envelope("base").plan.step_ids
    ['USD-OIS', 'ACME-HZD']
    """
    if _stage_index(stage) >= 3:
        return hazard_envelope(as_of, "ACME", "ACME-HZD", ACME_CDS_SPREADS_BP)
    rates = ois_quotes()
    plan = CalibrationPlan(
        [_ois_step(as_of)],
        id="analyst-market",
        description=_PLAN_NOTE,
        quote_sets={"usd_rate_quotes": [quote.id for quote in rates]},
    )
    return CalibrationEnvelope(plan, rates)


def single_name_calibration_envelope(as_of: date = AS_OF) -> CalibrationEnvelope:
    """Return the single-name hazard calibration introduced in lesson 1.5.

    Args:
        as_of: Base date for the discount and hazard calibration curves.

    Returns:
        New typed envelope with the OIS quotes and ACME's CDS par spreads. It
        adds no CDS holding to a book.

    >>> single_name_calibration_envelope().plan.step_ids[-1]
    'ACME-HZD'
    """
    return calibration_envelope("base", as_of)


def build_market(stage: str = "base", as_of: date = AS_OF) -> MarketContext:
    """Build a fresh market containing all inputs for ``stage``.

    Args:
        stage: Curriculum stage from ``STAGES``.
        as_of: Curve base date; changing it rolls constant tenor quotes.

    Returns:
        Market with discount curves, EUR/USD=1.08, and only the additional
        forward, option and calibrated hazard inputs required by the stage.

    Raises:
        ValueError: If the stage is unknown or market input validation fails.
        RuntimeError: If native calibration cannot solve the teaching quotes.

    >>> build_market("foundations").get_discount("USD-OIS").id
    'USD-OIS'
    """
    index = _stage_index(stage)
    market = calibrate(calibration_envelope(stage, as_of)).market
    market.insert(
        DiscountCurve(
            "EUR-OIS",
            as_of,
            [
                (0.0, 1.0),
                (1.0, 0.97),
                (3.0, 0.91),
                (5.0, 0.85),
                (10.0, 0.72),
            ],
            day_count="act_365f",
            interp="monotone_convex",
            extrapolation="extend",
        )
    )
    fx = FxMatrix(None)
    fx.set_quotes([("EUR", "USD", 1.08)])
    market.insert_fx(fx)
    # Overnight observations enter with the first compounding lesson, before
    # the later term-SOFR forward curve and payer swap are introduced.
    market.insert(ForwardCurve.flat("USD-SOFR", as_of, 0.05, "act_360"))
    first_fixing = date(2024, 1, 1)
    market.insert_series(
        ScalarTimeSeries(
            "FIXING:USD-SOFR",
            [
                (first_fixing + timedelta(days=offset), 0.05)
                for offset in range((as_of - first_fixing).days + 1)
            ],
            "step",
            "error",
        )
    )
    if index >= 1:
        market.insert(usd_sofr_curve(as_of))
        market.insert_series(usd_sofr_fixings(as_of))
        for surface_id in ("USD-CAP-VOL", "USD-SWPNVOL"):
            market.insert(
                VolSurface(
                    surface_id,
                    [0.25, 0.5, 1.0, 3.0, 5.0],
                    [0.01, 0.045, 0.08],
                    [0.25] * 15,
                    secondary_axis="strike",
                    quote_type="black_lognormal",
                    interpolation_mode="vol",
                )
            )
    if index >= 2:
        market.insert_price("SPX-SPOT", 5200.0, "USD")
        market.insert_price("SPX-DIV", 0.015)
        market.insert(
            FxDeltaVolSurface(
                "EURUSD-VOL",
                "EUR/USD",
                [0.5, 1.0, 2.0],
                [0.10, 0.11, 0.12],
                [0.01, 0.012, 0.012],
                [0.003, 0.004, 0.004],
                delta_convention="forward_unadjusted",
                atm_convention="delta_neutral_straddle",
                butterfly_convention="smile",
            )
        )
        market.insert(
            VolSurface(
                "SPX-VOL",
                [0.25, 0.5, 1.0, 2.0],
                [4000.0, 5200.0, 6400.0],
                [
                    [0.25, 0.20, 0.19],
                    [0.25, 0.20, 0.19],
                    [0.25, 0.20, 0.19],
                    [0.25, 0.20, 0.19],
                ],
                secondary_axis="strike",
                quote_type="black_lognormal",
                interpolation_mode="vol",
            )
        )
    return market


def expected_metrics(stage: str = "base") -> dict[str, tuple[str, ...]]:
    """Declare the requested metric families applicable to each fixture position.

    Args:
        stage: A value in ``STAGES``.

    Returns:
        Position IDs mapped to required scalar or qualified-series families.
        Inapplicable families are omitted, never represented as invented zeros.
        Straight-bond vega is applicable and correctly evaluates to zero.

    Raises:
        ValueError: If the stage is unknown.

    >>> "cs01" in expected_metrics("base")["USD-CASH"]
    False
    """
    families: dict[type, tuple[str, ...]] = {
        Bond: ("dv01", "bucketed_dv01", "cs01", "vega", "theta"),
        Deposit: ("dv01", "bucketed_dv01", "theta"),
        InterestRateSwap: ("dv01", "bucketed_dv01", "pv01", "theta"),
        EquityOption: ("dv01", "bucketed_dv01", "delta", "gamma", "vega", "rho", "theta"),
        CreditDefaultSwap: ("dv01", "bucketed_dv01", "cs01", "bucketed_cs01", "theta"),
        TermLoan: ("dv01", "bucketed_dv01", "cs01", "bucketed_cs01", "theta"),
    }
    return {iid: families[type(contract)] for iid, contract in instruments(stage).items()}

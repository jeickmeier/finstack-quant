//! CIP invariance and rebalancing sign integration tests for MtM-resetting XCCY swap pricing.
//!
//! Citation: `docs/REFERENCES.md` (`#andersen-piterbarg-xccy-mtm-reset`).
//!
//! The CIP invariance identity: with `spread = 0` and CIP-consistent curves, the
//! MtM-reset PV equals the fixed-notional PV (within numerical tolerance). This is the
//! load-bearing correctness check for Task 7's math. If the implementation has sign errors
//! or formula bugs, these tests will catch them.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::instruments::{NotionalExchange, ResettingSide};
use finstack_quant_valuations_rates::FloatLegSpec;
use finstack_quant_valuations_rates::xccy_swap::{XccySwap, XccySwapLeg};
use rust_decimal::Decimal;
use std::sync::Arc;
use time::Month;

const N_USD: f64 = 10_000_000.0;
const SPOT_USD_PER_EUR: f64 = 1.10;
const N_EUR_INITIAL: f64 = 9_090_909.09090909;
const USD_ZERO: f64 = 0.02;
const EUR_ZERO: f64 = 0.01;
// ACT/365F five-year discount factors at 2% and 1% continuous zero rates.
const DF_2_PERCENT: f64 = 0.9048374180359595;
const DF_1_PERCENT: f64 = 0.951229424500714;

fn base_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 2).expect("valid base date")
}

fn end_date() -> Date {
    Date::from_calendar_date(2030, Month::January, 2).expect("valid end date")
}

fn build_discount(id: &str, base: Date, df_end: f64) -> DiscountCurve {
    DiscountCurve::builder(CurveId::new(id))
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (5.0, df_end)])
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .build()
        .expect("build discount curve")
}

fn build_forward(id: &str, base: Date, zero: f64) -> ForwardCurve {
    ForwardCurve::flat(
        CurveId::new(id),
        base,
        zero,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("build forward curve")
}

/// Build an FxMatrix with EUR/USD spot = SPOT_USD_PER_EUR (1.10).
///
/// Uses the same `SimpleFxProvider` pattern from the existing
/// `base_value_dispatches_mtm_resetting_to_pricing_mtm` test in
/// `finstack-quant/valuations/rates/src/xccy_swap/types.rs`.
fn build_fx_matrix(spot_eur_to_usd: f64) -> FxMatrix {
    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, spot_eur_to_usd)])
        .expect("set EUR/USD FX rate");
    FxMatrix::new(provider, None)
}

fn build_market_context() -> MarketContext {
    let base = base_date();
    MarketContext::new()
        .insert(build_discount("USD-OIS", base, DF_2_PERCENT))
        .expect("insert market curve")
        .insert(build_discount("EUR-OIS", base, DF_1_PERCENT))
        .expect("insert market curve")
        .insert(build_forward("USD-SOFR-3M", base, USD_ZERO))
        .expect("insert market curve")
        .insert(build_forward("EUR-EURIBOR-3M", base, EUR_ZERO))
        .expect("insert market curve")
        .insert_fx(build_fx_matrix(SPOT_USD_PER_EUR))
}

fn build_swap(notional_exchange: NotionalExchange, spread_bp: Decimal) -> XccySwap {
    let start = base_date();
    let end = end_date();
    let eur_leg = XccySwapLeg {
        notional: Money::new(N_EUR_INITIAL, Currency::EUR).expect("valid money fixture"),
        side: PayReceive::Receive,
        leg: FloatLegSpec {
            index_id: "EUR-EURIBOR-3M".into(),
            forward_curve_id: CurveId::new("EUR-EURIBOR-3M"),
            discount_curve_id: CurveId::new("EUR-OIS"),
            start,
            end,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            stub: StubKind::ShortFront,
            spread_bp,
            payment_lag_days: 0,
            calendar_id: Some("weekends_only".into()),
            reset_lag_days: 0,
            compounding: Default::default(),
            fixing_calendar_id: None,
            end_of_month: false,
        },
    };
    let usd_leg = XccySwapLeg {
        notional: Money::new(N_USD, Currency::USD).expect("valid money fixture"),
        side: PayReceive::Pay,
        leg: FloatLegSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: CurveId::new("USD-SOFR-3M"),
            discount_curve_id: CurveId::new("USD-OIS"),
            start,
            end,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            stub: StubKind::ShortFront,
            spread_bp: Decimal::ZERO,
            payment_lag_days: 0,
            calendar_id: Some("weekends_only".into()),
            reset_lag_days: 0,
            compounding: Default::default(),
            fixing_calendar_id: None,
            end_of_month: false,
        },
    };

    let mut swap = XccySwap::new(
        "MTM-TEST",
        eur_leg,
        usd_leg,
        notional_exchange,
        Currency::USD,
    );
    if let NotionalExchange::MtmResetting { resetting_side } = notional_exchange {
        let fx_index_id = match resetting_side {
            ResettingSide::Leg1 => "FX-EUR-USD",
            ResettingSide::Leg2 => "FX-USD-EUR",
        };
        swap.mtm_reset_spec = Some(finstack_quant_valuations_rates::xccy_swap::MtMFxResetSpec {
            fx_index_id: fx_index_id.into(),
            fixing_lag_days: 0,
            fx_value_lag_days: 0,
            payment_lag_days: 0,
            spot_value_lag_days: 0,
            fixing_calendar_id: None,
        });
    }
    swap
}

/// CIP invariance with `as_of` STRICTLY AFTER the curve base date.
///
/// Regression test for the bug where `pv_mtm_reset` used absolute
/// `df_on_date(t)` instead of
/// `curve.df_between_dates(as_of, t)` — producing identical results
/// only when `as_of == curve.base_date` (i.e., the calibration date itself) and
/// silently biasing every intraday revaluation against the calibrated curves.
///
/// Using a base_date *earlier* than `as_of` (3 months earlier) tests that the relative
/// DFs from `as_of` are correctly used in both the initial / final principal exchanges
/// and the per-period coupons + rebalancing flows. If any DF lookup in `pv_mtm_reset`
/// drops back to absolute-from-curve-base, the CIP-invariance identity breaks by a
/// factor of `P_C(as_of) / P_R(as_of)` and this test catches it.
#[test]
fn cip_invariance_holds_when_as_of_after_curve_base_date() {
    use finstack_quant_core::math::interp::InterpStyle;

    // Curves start on 2024-10-01. Revalue on 2025-01-02.
    let curve_base = Date::from_calendar_date(2024, Month::October, 1).expect("curve base");
    let usd_disc = DiscountCurve::builder(CurveId::new("USD-OIS"))
        .base_date(curve_base)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (5.25, 0.9003245225862656)])
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .build()
        .expect("USD disc");
    let eur_disc = DiscountCurve::builder(CurveId::new("EUR-OIS"))
        .base_date(curve_base)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (5.25, 0.9488543210558013)])
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .build()
        .expect("EUR disc");
    let usd_fwd = build_forward("USD-SOFR-3M", curve_base, USD_ZERO);
    let eur_fwd = build_forward("EUR-EURIBOR-3M", curve_base, EUR_ZERO);

    let ctx = MarketContext::new()
        .insert(usd_disc)
        .expect("insert market curve")
        .insert(eur_disc)
        .expect("insert market curve")
        .insert(usd_fwd)
        .expect("insert market curve")
        .insert(eur_fwd)
        .expect("insert market curve")
        .insert_fx(build_fx_matrix(SPOT_USD_PER_EUR));

    // `as_of` is 90 days AFTER the curve base date. With the bug, MtM-reset PV picks up
    // a multiplicative factor of `P_C_base(as_of) / P_R_base(as_of)` ≈ exp(-(USD-EUR)·90/365)
    // ≈ 0.9975 — small but trivially observable on $10M notional ($25k+).
    let as_of = base_date(); // 2025-01-02
    let fixed = build_swap(NotionalExchange::InitialAndFinal, Decimal::ZERO);
    let mtm = build_swap(
        NotionalExchange::MtmResetting {
            resetting_side: ResettingSide::Leg1,
        },
        Decimal::ZERO,
    );

    let pv_fixed = fixed.base_value(&ctx, as_of).expect("fixed PV").amount();
    let pv_mtm = mtm.base_value(&ctx, as_of).expect("mtm PV").amount();

    let tol = 1000.0;
    assert!(
        (pv_fixed - pv_mtm).abs() < tol,
        "CIP invariance failed with as_of != curve.base_date: pv_fixed={pv_fixed:.4}, \
         pv_mtm={pv_mtm:.4}, diff={:.4e}, tol={tol:.4e}. This indicates a DF discounting \
         bug — pricing_mtm.rs must use curve.df_between_dates(as_of, t), not \
         absolute df_on_date(t).",
        pv_fixed - pv_mtm
    );
}

/// CIP invariance: with spread = 0 and CIP-consistent curves, MtM-reset and fixed-notional
/// XCCY swap PVs must agree. This is the textbook result and the load-bearing check that
/// our implementation is correct.
///
/// The swap is structured as EUR leg1 (receive) / USD leg2 (pay), with leg1 (EUR) resetting.
/// Under CIP with flat curves and spot FX = 1.10, the MtM-reset redistributes cashflows
/// in time but is PV-neutral.
#[test]
fn cip_invariance_mtm_reset_equals_fixed_notional_when_spread_zero() {
    let ctx = build_market_context();
    let as_of = base_date();

    let fixed = build_swap(NotionalExchange::InitialAndFinal, Decimal::ZERO);
    let mtm = build_swap(
        NotionalExchange::MtmResetting {
            resetting_side: ResettingSide::Leg1, // EUR leg resets
        },
        Decimal::ZERO,
    );

    let pv_fixed = fixed.base_value(&ctx, as_of).expect("fixed PV").amount();
    let pv_mtm = mtm.base_value(&ctx, as_of).expect("mtm PV").amount();

    // Tolerance: 1e-4 × N_USD = $1000 absolute = 1e-4 relative. The dominant source of
    // residual is the curve-construction interpolation mismatch (linear-in-DF discount
    // curves vs. flat-zero forward curves are not exactly CIP-consistent at every quarter),
    // which produces O($100s) of structural noise even with spread=0. A textbook-pure
    // identity would land near 1e-12 relative; the real-world tolerance reflects that.
    let tol = 1000.0;
    assert!(
        (pv_fixed - pv_mtm).abs() < tol,
        "CIP invariance violated: pv_fixed={pv_fixed:.4}, pv_mtm={pv_mtm:.4}, diff={:.4e}, tol={tol:.4e}",
        pv_fixed - pv_mtm
    );
}

/// Independent spread in bp from the quarterly EUR spread annuity and
/// zero-spread USD cashflows. The offline calculation uses three-month
/// index quotes, linear discount factors and CIP-balanced FX resets.
#[test]
fn mtm_basis_swap_prices_at_the_reference_par_spread() {
    let ctx = build_market_context();
    let as_of = base_date();

    for (spread_bp, expected_usd) in [
        (-200.0, -966_968.4774570182),
        (0.1739356849064915, 0.0),
        (200.0, 965_288.0356569007),
    ] {
        let swap = build_swap(
            NotionalExchange::MtmResetting {
                resetting_side: ResettingSide::Leg1,
            },
            Decimal::try_from(spread_bp).expect("decimal"),
        );
        let actual = swap.base_value(&ctx, as_of).expect("base value").amount();
        assert!(
            (actual - expected_usd).abs() < 1e-6,
            "spread {spread_bp} bp: {actual} vs {expected_usd}"
        );
    }
}

/// JSON roundtrip with MtmResetting. Verifies the new variant serializes/deserializes
/// cleanly via serde and that the resulting swap re-validates.
#[test]
fn schema_roundtrip_mtm_resetting() {
    let original = build_swap(
        NotionalExchange::MtmResetting {
            resetting_side: ResettingSide::Leg2,
        },
        Decimal::from(-25),
    );
    let json = serde_json::to_string(&original).expect("serialise");
    assert!(
        json.contains("mtm_resetting"),
        "json should mention the variant tag: {json}"
    );
    assert!(
        json.contains("leg2"),
        "json should mention the resetting side: {json}"
    );

    let parsed: XccySwap = serde_json::from_str(&json).expect("deserialise");
    assert_eq!(parsed.notional_exchange, original.notional_exchange);
    parsed
        .validate()
        .expect("roundtripped swap should still validate");
}

/// Native scheduled cashflows reconcile after relative discounting and valuation-date FX conversion.
#[test]
fn mtm_reset_cashflow_schedule_npv_matches_base_value() {
    use finstack_quant_valuations_core::instruments::cashflow_export::instrument_cashflows;

    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    let ctx = build_market_context()
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:EUR-EURIBOR-3M",
                vec![(base_date(), EUR_ZERO)],
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .expect("EUR fixing"),
        )
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR-3M",
                vec![(base_date(), USD_ZERO)],
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .expect("USD fixing"),
        )
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:FX-EUR-USD",
                vec![(base_date(), SPOT_USD_PER_EUR)],
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .expect("FX fixing"),
        );
    let as_of = Date::from_calendar_date(2025, Month::January, 3).unwrap();
    // Offline native coupon, rebalancing and principal PVs for a -25 bp
    // EUR spread, converted at 1.10 after relative discounting to Jan 3.
    for (eur_delay, usd_delay, expected_usd) in
        [(0, 0, -122_114.88174687403), (5, 10, -121_484.16416572194)]
    {
        let mut swap = build_swap(
            NotionalExchange::MtmResetting {
                resetting_side: ResettingSide::Leg1,
            },
            rust_decimal::Decimal::from(-25),
        );

        swap.leg1.leg.payment_lag_days = eur_delay;
        swap.leg2.leg.payment_lag_days = usd_delay;

        // PV via the dedicated MtM pricer.
        let pv_pricer = swap
            .base_value(&ctx, as_of)
            .expect("MtM PV via base_value")
            .amount();

        let report = instrument_cashflows(&swap, &ctx, "2025-01-03", "discounting")
            .expect("MtM cashflow export");
        assert!(!report.flows.is_empty());
        assert_eq!(report.currency, Currency::USD);
        assert!(report.reconciles_with_base_value);
        assert!(
            (pv_pricer - expected_usd).abs() < 0.001,
            "pricer USD {pv_pricer} vs {expected_usd}"
        );
        assert!(
            (report.total_pv - expected_usd).abs() < 0.001,
            "schedule USD {} vs {expected_usd}",
            report.total_pv
        );
        assert!((pv_pricer - report.total_pv).abs() < 0.001);
    }
}

#[test]
fn seasoned_mtm_schedule_uses_resetting_leg_fixing() {
    use finstack_quant_cashflows::CashflowProvider;
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;

    let as_of = Date::from_calendar_date(2025, Month::February, 3).expect("as of");
    let reset_date = base_date();
    let context = build_market_context()
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:EUR-EURIBOR-3M",
                vec![(reset_date, 0.08)],
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .expect("EUR fixing"),
        )
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR-3M",
                vec![(reset_date, 0.02)],
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .expect("USD fixing"),
        )
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:FX-EUR-USD",
                vec![(reset_date, SPOT_USD_PER_EUR)],
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .expect("FX reset fixing"),
        );
    let swap = build_swap(
        NotionalExchange::MtmResetting {
            resetting_side: ResettingSide::Leg1,
        },
        Decimal::from(-25),
    );

    let schedule = swap
        .cashflow_schedule(&context, as_of)
        .expect("seasoned schedule");
    let resetting_coupon = schedule
        .get_flows()
        .iter()
        .find(|flow| {
            flow.get_kind() == finstack_quant_core::cashflow::CFKind::Floating
                && flow.get_amount().currency() == Currency::EUR
        })
        .expect("EUR resetting coupon");

    assert!((resetting_coupon.get_rate().expect("coupon rate") - 0.0775).abs() < 1e-12);

    let constant_coupon = schedule
        .get_flows()
        .iter()
        .find(|flow| {
            flow.get_kind() == finstack_quant_core::cashflow::CFKind::Floating
                && flow.get_amount().currency() == Currency::USD
        })
        .expect("USD constant coupon");
    assert!((constant_coupon.get_rate().expect("coupon rate") - 0.02).abs() < 1e-12);
}

#[test]
fn seasoned_mtm_schedule_requires_constant_leg_fixing() {
    use finstack_quant_cashflows::CashflowProvider;
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;

    let as_of = Date::from_calendar_date(2025, Month::February, 3).expect("as of");
    let reset_date = base_date();
    let context = build_market_context()
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:EUR-EURIBOR-3M",
                vec![(reset_date, 0.08)],
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .expect("EUR fixing"),
        )
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:FX-EUR-USD",
                vec![(reset_date, SPOT_USD_PER_EUR)],
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .expect("FX reset fixing"),
        );
    let swap = build_swap(
        NotionalExchange::MtmResetting {
            resetting_side: ResettingSide::Leg1,
        },
        Decimal::ZERO,
    );

    let error = swap
        .cashflow_schedule(&context, as_of)
        .expect_err("seasoned constant leg needs its exact contractual fixing");
    assert!(error.to_string().contains("USD-SOFR-3M"));
}

#[test]
fn mtm_constant_leg_spread_changes_pv_and_schedule_rate() {
    use finstack_quant_cashflows::CashflowProvider;

    let context = build_market_context();
    let as_of = base_date();
    let zero_spread = build_swap(
        NotionalExchange::MtmResetting {
            resetting_side: ResettingSide::Leg2,
        },
        Decimal::ZERO,
    );
    let positive_spread = build_swap(
        NotionalExchange::MtmResetting {
            resetting_side: ResettingSide::Leg2,
        },
        Decimal::from(25),
    );

    let pv_zero = zero_spread
        .base_value(&context, as_of)
        .expect("zero-spread PV");
    let pv_positive = positive_spread
        .base_value(&context, as_of)
        .expect("positive-spread PV");
    assert!(
        pv_positive.amount() > pv_zero.amount(),
        "positive spread on the received constant leg must increase PV"
    );

    let zero_schedule = zero_spread
        .cashflow_schedule(&context, as_of)
        .expect("MtM zero-spread schedule");
    let base_rate = zero_schedule
        .get_flows()
        .iter()
        .find(|flow| {
            flow.get_kind() == finstack_quant_core::cashflow::CFKind::Floating
                && flow.get_amount().currency() == Currency::EUR
        })
        .expect("EUR base coupon")
        .get_rate()
        .expect("zero coupon rate");
    let schedule = positive_spread
        .cashflow_schedule(&context, as_of)
        .expect("MtM schedule");
    let constant_coupon = schedule
        .get_flows()
        .iter()
        .find(|flow| {
            flow.get_kind() == finstack_quant_core::cashflow::CFKind::Floating
                && flow.get_amount().currency() == Currency::EUR
        })
        .expect("EUR constant coupon");
    // Jan 6 to Apr 7 quote from the 1% ACT/365F zero curve, on ACT/360.
    assert!((base_rate - 0.00987531891243538).abs() < 1e-12);
    assert!(
        (constant_coupon.get_rate().expect("coupon rate") - 0.01237531891243538).abs() < 1e-12,
        "constant-leg all-in rate must include its contractual spread"
    );
}

#[test]
fn mtm_schedule_applies_leg_specific_coupon_frequencies() {
    use finstack_quant_cashflows::CashflowProvider;

    let context = build_market_context();
    let as_of = base_date();
    let mut swap = build_swap(
        NotionalExchange::MtmResetting {
            resetting_side: ResettingSide::Leg1,
        },
        Decimal::ZERO,
    );
    swap.leg2.leg.frequency = Tenor::semi_annual();
    swap.validate().expect("leg-specific schedules are valid");

    let schedule = swap
        .cashflow_schedule(&context, as_of)
        .expect("leg-specific MtM schedule");
    let eur_coupons = schedule
        .get_flows()
        .iter()
        .filter(|flow| {
            flow.get_kind() == finstack_quant_core::cashflow::CFKind::Floating
                && flow.get_amount().currency() == Currency::EUR
        })
        .count();
    let usd_coupons = schedule
        .get_flows()
        .iter()
        .filter(|flow| {
            flow.get_kind() == finstack_quant_core::cashflow::CFKind::Floating
                && flow.get_amount().currency() == Currency::USD
        })
        .count();
    assert_eq!(eur_coupons, 20);
    assert_eq!(usd_coupons, 10);
}

/// Direction-2 CIP invariance: swap the rate ordering (USD at 1%, EUR at 2%) so the forward FX
/// moves the other way. The CIP-invariance identity must hold regardless of which
/// currency has the higher rate.
#[test]
fn cip_invariance_holds_under_reversed_rate_ordering() {
    let base = base_date();
    // Swap the rates: USD at EUR_ZERO (1%), EUR at USD_ZERO (2%)
    let usd_disc = build_discount("USD-OIS", base, DF_1_PERCENT);
    let eur_disc = build_discount("EUR-OIS", base, DF_2_PERCENT);
    let usd_fwd = build_forward("USD-SOFR-3M", base, EUR_ZERO);
    let eur_fwd = build_forward("EUR-EURIBOR-3M", base, USD_ZERO);

    let fx = build_fx_matrix(SPOT_USD_PER_EUR);

    let ctx = MarketContext::new()
        .insert(usd_disc)
        .expect("insert market curve")
        .insert(eur_disc)
        .expect("insert market curve")
        .insert(usd_fwd)
        .expect("insert market curve")
        .insert(eur_fwd)
        .expect("insert market curve")
        .insert_fx(fx);

    let as_of = base_date();
    let fixed = build_swap(NotionalExchange::InitialAndFinal, Decimal::ZERO);
    let mtm = build_swap(
        NotionalExchange::MtmResetting {
            resetting_side: ResettingSide::Leg1,
        },
        Decimal::ZERO,
    );

    let pv_fixed = fixed.base_value(&ctx, as_of).expect("fixed PV").amount();
    let pv_mtm = mtm.base_value(&ctx, as_of).expect("mtm PV").amount();

    let tol = 1000.0;
    assert!(
        (pv_fixed - pv_mtm).abs() < tol,
        "CIP invariance failed under reversed rate ordering: pv_fixed={pv_fixed:.4}, pv_mtm={pv_mtm:.4}, diff={:.4e}, tol={tol:.4e}",
        pv_fixed - pv_mtm
    );
}

/// A fixed-notional swap with no principal exchange leaves the EUR coupon
/// stream as an open FX position. `fx01` reports the PV change for a 1%
/// spot move and must equal an independent revaluation at ±1% spot.
#[test]
fn fx01_matches_one_percent_spot_revaluation() {
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::metrics::MetricId;

    let as_of = base_date();
    let swap = build_swap(NotionalExchange::None, Decimal::ZERO);
    let market = build_market_context();

    let result = swap
        .price_with_metrics(&market, as_of, &[MetricId::Fx01], PricingOptions::default())
        .expect("FX metrics");
    let fx01 = *result.get_measures().get("fx01").expect("fx01");

    // USD change per 1% spot move, from the independently discounted
    // EUR coupon strip at 1.10 USD per EUR, without principal exchange.
    let expected = 4880.651372333658;
    assert!(
        (fx01 - expected).abs() < 1e-6 * expected.abs(),
        "fx01 {fx01} should equal the ±1% spot revaluation {expected}"
    );
}

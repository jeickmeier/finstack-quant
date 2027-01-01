//! Unit tests for risk metrics (Duration, Z-spread, CS01, YTM).
//!
//! Tests cover:
//! - Duration calculations from dated cashflows
//! - Z-spread solver convergence
//! - CS01 price sensitivity

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_structured_credit::structured_credit::{
    calculate_tranche_convexity, calculate_tranche_cs01, calculate_tranche_duration,
    calculate_tranche_z_spread,
};
use time::Month;

fn base_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).unwrap()
}

fn flat_discount_curve(rate: f64) -> DiscountCurve {
    let base = base_date();
    DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (
                1.0,
                finstack_quant_core::math::Compounding::Continuous
                    .df_from_rate(rate, 1.0)
                    .expect("continuous zero rate"),
            ),
            (
                2.0,
                finstack_quant_core::math::Compounding::Continuous
                    .df_from_rate(rate, 2.0)
                    .expect("continuous zero rate"),
            ),
            (
                5.0,
                finstack_quant_core::math::Compounding::Continuous
                    .df_from_rate(rate, 5.0)
                    .expect("continuous zero rate"),
            ),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap()
}

fn sample_cashflows() -> Vec<(Date, Money)> {
    vec![
        (
            Date::from_calendar_date(2026, Month::January, 1).unwrap(),
            Money::new(60_000.0, Currency::USD).expect("valid money fixture"),
        ),
        (
            Date::from_calendar_date(2027, Month::January, 1).unwrap(),
            Money::new(40_000.0, Currency::USD).expect("valid money fixture"),
        ),
    ]
}

#[test]
fn test_tranche_duration_is_true_modified_duration() {
    let as_of = base_date();
    let flows = sample_cashflows();

    // Offline 50-digit Decimal reference for USD 60k at 1y and 40k at 2y
    // discounted at 5% semiannual ACT/365F nominal periodic yield.
    let expected_duration = 1.354_349_440_619_239_4;
    let duration = calculate_tranche_duration(&flows, as_of, 0.05, 2, DayCount::Act365F).unwrap();

    assert!(
        (duration - expected_duration).abs() < 1e-12,
        "Duration must equal exact modified duration; got {duration}, expected {expected_duration}"
    );
}

#[test]
fn test_z_spread_zero_for_curve_pv() {
    let as_of = base_date();
    let curve = flat_discount_curve(0.05);
    let flows = sample_cashflows();

    // Same two dated receipts, present value in USD at 5% continuous.
    let pv = 93_267.262_191_481_22;

    let z_spread_bp = calculate_tranche_z_spread(
        &flows,
        &curve,
        Money::new(pv, Currency::USD).expect("valid money fixture"),
        as_of,
        Compounding::SEMI_ANNUAL,
    )
    .unwrap();

    assert!(
        z_spread_bp.abs() < 0.1,
        "Z-spread should be near 0 for curve-implied PV"
    );
}

#[test]
fn test_cs01_negative_for_long_position() {
    let as_of = base_date();
    let curve = flat_discount_curve(0.05);
    let flows = sample_cashflows();

    let cs01 =
        calculate_tranche_cs01(&flows, &curve, 0.0, as_of, Compounding::SEMI_ANNUAL).unwrap();
    assert!(
        cs01 < 0.0,
        "CS01 should be negative for a long position (wider spreads reduce PV), got {}",
        cs01
    );
}

#[test]
fn test_tranche_convexity_matches_analytic() {
    let as_of = base_date();
    let flows = sample_cashflows();

    // Offline 50-digit Decimal exact yield convexity in years squared for USD
    // 60k at 1y and 40k at 2y at 5% semiannual ACT/365F.
    let expected = 2.720_979_053_631_430_2;
    let convexity = calculate_tranche_convexity(&flows, as_of, 0.05, 2, DayCount::Act365F).unwrap();
    assert!(
        convexity > 0.0,
        "convexity should be positive, got {convexity}"
    );
    assert!(
        (convexity - expected).abs() < 1e-12,
        "convexity {convexity} should match analytic {expected}"
    );
}

/// Discount margin (DM) for floating-rate structured-credit tranches.
mod discount_margin_tests {
    use finstack_quant_cashflows::builder::FloatingRateSpec;
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use finstack_quant_core::math::Compounding;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::CurveId;
    use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
    use finstack_quant_valuations_structured_credit::structured_credit::{
        AssetPool, DealType, PoolAsset, StructuredCredit, Tranche, TrancheStructure,
        calculate_tranche_z_spread, tranche_discount_margin, tranche_metrics,
    };
    use time::Month;

    fn closing() -> Date {
        Date::from_calendar_date(2024, Month::January, 1).unwrap()
    }

    fn maturity() -> Date {
        Date::from_calendar_date(2026, Month::January, 1).unwrap()
    }

    fn market() -> MarketContext {
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(closing())
            .knots(vec![(0.0, 1.0), (5.0, 0.90)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        // Floating tranches need their index forward; flat 4% SOFR-3M.
        let sofr = ForwardCurve::builder("SOFR-3M")
            .base_date(closing())
            .day_count(DayCount::Act365F)
            .index_tenor(finstack_quant_core::dates::Tenor::quarterly())
            .knots([(0.0, 1.0), (1.0, 0.960_789_439_152_323_2)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert(sofr)
            .expect("insert market curve")
            .insert_series(
                ScalarTimeSeries::new(
                    "FIXING:SOFR-3M",
                    vec![(
                        Date::from_calendar_date(2023, Month::December, 28).unwrap(),
                        0.04,
                    )],
                    None,
                    finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                    finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
                )
                .unwrap(),
            )
    }

    fn floating_spec() -> FloatingRateSpec {
        FloatingRateSpec {
            index_id: "SOFR-3M".into(),
            forward_curve_id: Some(CurveId::new("SOFR-3M")),
            spread_bp: rust_decimal_macros::dec!(150),
            gearing: rust_decimal_macros::dec!(1),
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 2,
            fixing_calendar_id: None,
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: None,
        }
    }

    fn deal(floating_senior: bool) -> StructuredCredit {
        let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "A1",
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            0.06,
            maturity(),
            DayCount::Thirty360,
        ));
        let senior_coupon = if floating_senior {
            RateSpec::Floating(floating_spec())
        } else {
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            }
        };
        let tranches = TrancheStructure::new(vec![
            Tranche::new(
                "SR",
                0.0,
                80.0,
                TrancheSeniority::Senior,
                Money::new(800_000.0, Currency::USD).expect("valid money fixture"),
                senior_coupon,
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "EQ",
                80.0,
                100.0,
                TrancheSeniority::Equity,
                Money::new(200_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(0, 1),
                },
                maturity(),
            )
            .unwrap(),
        ])
        .unwrap();
        StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "ABS-DM".into(),
                pool,
                tranches,
                closing_date: closing(),
                maturity: maturity(),
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse")
    }

    // Independent ledger per USD 100 current face at closing. USD 800k senior
    // with 1.5% ABS, 2% CDR and 45% recovery after a year. Monthly Act/360
    // coupons use the 4% first fixing, then three-month SOFR projected from
    // the flat 4% continuous curve, plus 150 bp throughout. QuantLib SOFR
    // calendar, two business days each for reset lag and spot settlement,
    // modified-following tenor end. Discount NYSE-following receipts on the
    // 90% five-year DF curve with zero accrued interest at closing.
    const MODEL_QUOTE: f64 = 105.285_999_677_931_63;

    /// At the model PV (no extra spread), canonical discount margin is zero.
    #[test]
    fn discount_margin_is_zero_at_the_model_pv() {
        let sc = deal(true);
        let mkt = market();
        let dm = tranche_discount_margin(&sc, "SR", &mkt, closing(), MODEL_QUOTE).unwrap();
        assert!(
            dm.abs() < 1e-6,
            "at the model PV the discount margin must be zero (no spread over \
             the curve is needed to reproduce a price computed with none), \
             got {dm}"
        );
    }

    /// Discount margin falls as price rises (richer target → tighter DM).
    #[test]
    fn discount_margin_falls_as_price_rises() {
        let sc = deal(true);
        let mkt = market();
        let richer = 110.0;
        let cheaper = 100.0;
        let dm_rich = tranche_discount_margin(&sc, "SR", &mkt, closing(), richer).unwrap();
        let dm_cheap = tranche_discount_margin(&sc, "SR", &mkt, closing(), cheaper).unwrap();

        assert!(
            dm_rich < 0.0,
            "paying ABOVE the model PV must give a NEGATIVE discount margin \
             (you earn less than the curve implies), got {dm_rich}"
        );
        assert!(
            dm_cheap > 0.0,
            "paying BELOW the model PV must give a POSITIVE discount margin, \
             got {dm_cheap}"
        );
        assert!(
            dm_rich < dm_cheap,
            "discount margin must decrease in price: rich={dm_rich}, cheap={dm_cheap}"
        );
    }

    /// For a floater on its index curve, DM equals z-spread on the same target.
    #[test]
    fn discount_margin_agrees_with_z_spread_on_the_same_target() {
        let sc = deal(true);
        let mkt = market();
        // Quote of 99 on 800k current face at closing.
        let target = Money::from((792_000_i64, Currency::USD));
        let dm = tranche_discount_margin(&sc, "SR", &mkt, closing(), 99.0).unwrap();

        let flows = sc.tranche_cashflows("SR", &mkt, closing()).unwrap();
        let curve = mkt.get_discount("USD-OIS").unwrap();
        let z_bp = calculate_tranche_z_spread(
            &flows.cashflows,
            curve.as_ref(),
            target,
            closing(),
            sc.quote_compounding,
        )
        .unwrap();

        // Independent semiannual spread solve on the ledger above. The curve
        // is flat, so with r its continuous rate and c the continuous spread
        // the quote is 2(e^((r+c)/2) - e^(r/2)). Assert each public API in
        // its native units, to solver precision.
        assert!((dm - 0.041_706_729_157_684_03).abs() < 1e-9, "dm {dm}");
        assert!((z_bp - 417.067_291_576_840_3).abs() < 1e-5, "Z {z_bp}");
    }

    /// The tranche summary's discount margin is the standalone DM solve at the
    /// same clean price, without a second projection of the deal.
    #[test]
    fn summary_discount_margin_matches_standalone_solve() {
        let sc = deal(true);
        let mkt = market();
        let price = 98.0;

        let dm = tranche_discount_margin(&sc, "SR", &mkt, closing(), price).unwrap();
        let summary = tranche_metrics(&sc, "SR", &mkt, closing(), Some(price), &[]).unwrap();
        let summary_dm_bp = summary
            .dm_bp
            .expect("floating tranche has a discount margin");

        // Same independent spread solve at a clean quote of 98.
        assert!((dm - 0.048_712_985_058_128_04).abs() < 1e-9, "dm {dm}");
        assert!(
            (summary_dm_bp - 487.129_850_581_280_4).abs() < 1e-5,
            "bp {summary_dm_bp}"
        );
        assert_eq!(Some(summary.z_spread_bp), summary.dm_bp);
    }

    #[test]
    fn discount_margin_errors_on_fixed_tranche() {
        let sc = deal(false);
        let mkt = market();
        let result = tranche_discount_margin(&sc, "SR", &mkt, closing(), 100.0);
        assert!(result.is_err(), "DM on a fixed-rate tranche must error");
    }

    /// A floater's coupon resets with the curve, so re-projecting it under a
    /// ±1 bp parallel bump of every rate curve barely moves its value:
    /// effective duration is a fraction of a year while spread duration stays
    /// the note's spread-DV01 life and the discount margin at the model price
    /// is zero. A fixed-coupon note on a fixed-rate pool has cashflows that
    /// do not depend on rates, so its effective duration and convexity are
    /// its spread duration and convexity on the same flows.
    #[test]
    fn effective_duration_of_a_floater_is_short_while_spread_duration_is_not() {
        let mkt = market();
        let floater = tranche_metrics(&deal(true), "SR", &mkt, closing(), None, &[])
            .expect("floater metrics");
        let floater_eff_dur = floater
            .effective_duration
            .expect("floater effective duration");
        assert!(
            floater_eff_dur < 0.5,
            "a quarterly floater resets with the curve: {}",
            floater_eff_dur
        );
        assert!(
            floater.spread_duration > 1.0,
            "spread duration is the note's life: {}",
            floater.spread_duration
        );
        let dm = floater
            .dm_bp
            .expect("floating tranches carry a discount margin");
        assert!(dm.abs() < 1e-3, "zero margin at the model price: {dm}");

        // Effective risk shifts the continuous zero rates, so quote the spread
        // on the same basis: the two shifts are then one and the same.
        let mut fixed_deal = deal(false);
        fixed_deal.quote_compounding = Compounding::Continuous;
        let fixed =
            tranche_metrics(&fixed_deal, "SR", &mkt, closing(), None, &[]).expect("fixed metrics");
        assert!(fixed.dm_bp.is_none());
        let fixed_eff_dur = fixed.effective_duration.expect("fixed effective duration");
        let fixed_eff_conv = fixed
            .effective_convexity
            .expect("fixed effective convexity");
        assert!(
            (fixed_eff_dur - fixed.spread_duration).abs() < 0.02,
            "rate-independent flows: effective {} vs spread {}",
            fixed_eff_dur,
            fixed.spread_duration
        );
        assert!(fixed_eff_conv > 0.0 && fixed.spread_convexity > 0.0);
        assert!(
            (fixed_eff_conv - fixed.spread_convexity).abs() < 0.05 * fixed.spread_convexity,
            "effective convexity {} vs spread convexity {}",
            fixed_eff_conv,
            fixed.spread_convexity
        );
        assert!(fixed_eff_dur > floater_eff_dur + 1.0);
    }
}

/// Break-even CDR for structured-credit tranches.
mod breakeven_cdr_tests {
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_cashflows::builder::{
        DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec,
    };
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
    use finstack_quant_valuations_structured_credit::structured_credit::{
        AssetPool, BreakevenCdrConfig, DealType, PoolAsset, StructuredCredit, Tranche,
        TrancheStructure, tranche_breakeven_cdr,
    };
    use time::Month;

    fn closing() -> Date {
        Date::from_calendar_date(2024, Month::January, 1).unwrap()
    }

    fn maturity() -> Date {
        Date::from_calendar_date(2026, Month::January, 1).unwrap()
    }

    fn market() -> MarketContext {
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(closing())
            .knots(vec![(0.0, 1.0), (5.0, 0.90)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
    }

    /// 80% senior / 20% equity ABS, no prepayment, 40% recovery: the senior is
    /// loss-remote until cumulative collateral loss exceeds the 20% subordination.
    fn deal() -> StructuredCredit {
        let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "A1",
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            0.06,
            maturity(),
            DayCount::Thirty360,
        ));
        let tranches = TrancheStructure::new(vec![
            Tranche::new(
                "SR",
                0.0,
                80.0,
                TrancheSeniority::Senior,
                Money::new(800_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(5, 2),
                },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "EQ",
                80.0,
                100.0,
                TrancheSeniority::Equity,
                Money::new(200_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(0, 1),
                },
                maturity(),
            )
            .unwrap(),
        ])
        .unwrap();
        let mut sc = StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "ABS-BE".into(),
                pool,
                tranches,
                closing_date: closing(),
                maturity: maturity(),
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse");
        sc.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
        sc.credit_model.recovery_spec = RecoveryModelSpec::constant(0.40, 0).expect("valid model");
        sc
    }

    fn senior_writedown(sc: &StructuredCredit, mkt: &MarketContext, cdr: f64) -> f64 {
        let mut d = sc.clone();
        d.credit_model.default_spec = DefaultModelSpec::constant_cdr(cdr).expect("valid model");
        d.tranche_cashflows("SR", mkt, closing())
            .unwrap()
            .total_writedown
            .amount()
    }

    #[test]
    fn breakeven_cdr_brackets_first_senior_writedown() {
        // Two years of constant defaults on the bullet pool at 60% loss
        // severity give USD 186,660 and USD 216,000 of collateral losses.
        // These straddle the USD 200,000 equity cushion and the USD 80
        // senior loss threshold used by the break-even solver.
        const BELOW: f64 = 0.17;
        const ABOVE: f64 = 0.20;

        let sc = deal();
        let mkt = market();
        let be_config = BreakevenCdrConfig {
            loss_threshold: Money::from((80_i64, Currency::USD)),
            min_cdr: 0.0,
            max_cdr: 1.0,
            tolerance: 1e-5,
            max_iterations: 64,
        };
        let be = tranche_breakeven_cdr(&sc, "SR", &mkt, closing(), &be_config)
            .unwrap()
            .as_cdr()
            .expect("expected interior break-even CDR");
        assert!(
            be > BELOW && be < ABOVE,
            "break-even CDR should lie between 17% and 20%, got {be}"
        );
        assert!(
            senior_writedown(&sc, &mkt, ABOVE) > 80.0,
            "above break-even the senior must take a writedown"
        );
        assert!(
            senior_writedown(&sc, &mkt, BELOW) <= 1.0,
            "below break-even the senior must be loss-remote"
        );
    }
}

/// Scenario / yield table for structured-credit tranches.
mod scenario_table_tests {
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_cashflows::builder::{PrepaymentModelSpec, RecoveryModelSpec};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
    use finstack_quant_valuations_structured_credit::structured_credit::{
        AssetPool, DealType, PoolAsset, ScenarioGrid, StructuredCredit, Tranche, TrancheStructure,
        tranche_scenario_table,
    };
    use time::Month;

    fn closing() -> Date {
        Date::from_calendar_date(2024, Month::January, 1).unwrap()
    }

    fn maturity() -> Date {
        Date::from_calendar_date(2026, Month::January, 1).unwrap()
    }

    fn market() -> MarketContext {
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(closing())
            .knots(vec![(0.0, 1.0), (5.0, 0.90)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
    }

    fn deal() -> StructuredCredit {
        let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "A1",
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            0.06,
            maturity(),
            DayCount::Thirty360,
        ));
        let tranches = TrancheStructure::new(vec![
            Tranche::new(
                "SR",
                0.0,
                80.0,
                TrancheSeniority::Senior,
                Money::new(800_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(5, 2),
                },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "EQ",
                80.0,
                100.0,
                TrancheSeniority::Equity,
                Money::new(200_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(0, 1),
                },
                maturity(),
            )
            .unwrap(),
        ])
        .unwrap();
        let mut sc = StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "ABS-SCN".into(),
                pool,
                tranches,
                closing_date: closing(),
                maturity: maturity(),
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse");
        sc.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
        sc.credit_model.recovery_spec = RecoveryModelSpec::constant(0.40, 0).expect("valid model");
        sc
    }

    #[test]
    fn scenario_table_sweeps_grid_and_is_monotone_in_cdr() {
        let sc = deal();
        let mkt = market();
        let grid = ScenarioGrid {
            cprs: vec![0.0, 0.10],
            cdrs: vec![0.0, 0.50],
            severities: vec![0.60],
            recovery_lag: None,
        };
        let table = tranche_scenario_table(&sc, "SR", &mkt, closing(), &grid).unwrap();

        // 2 CPR x 2 CDR x 1 severity, in CPR-major then CDR order:
        // [0]=(0,0) [1]=(0,0.5) [2]=(0.1,0) [3]=(0.1,0.5).
        assert_eq!(table.cells.len(), 4);
        assert_eq!(table.tranche_id, "SR");

        // Zero-default cells (cdr = 0) are loss-remote with a positive price.
        for cell in [&table.cells[0], &table.cells[2]] {
            assert!(cell.writedown.abs() < 1.0, "no defaults -> no writedown");
            assert!(cell.price > 0.0, "price should be positive");
        }

        // Holding CPR fixed, a higher CDR cannot reduce the writedown.
        assert!(
            table.cells[1].writedown >= table.cells[0].writedown,
            "writedown must be non-decreasing in CDR at cpr=0"
        );
        assert!(
            table.cells[3].writedown >= table.cells[2].writedown,
            "writedown must be non-decreasing in CDR at cpr=0.10"
        );
    }

    #[test]
    fn scenario_table_honors_deal_recovery_lag_and_override() {
        // The deal carries a 24-month recovery lag. With no grid override the
        // scenario must inherit it; an explicit override of 0 settles recoveries
        // immediately — different recovery timing, so the SR price/WAL differ.
        let mut sc = deal();
        sc.credit_model.recovery_spec = RecoveryModelSpec::constant(0.50, 24).expect("valid model");
        let mkt = market();
        let inherited = ScenarioGrid {
            cprs: vec![0.0],
            cdrs: vec![0.30],
            severities: vec![0.50],
            recovery_lag: None,
        };
        let overridden = ScenarioGrid {
            cprs: vec![0.0],
            cdrs: vec![0.30],
            severities: vec![0.50],
            recovery_lag: Some(0),
        };
        let a = tranche_scenario_table(&sc, "SR", &mkt, closing(), &inherited).unwrap();
        let b = tranche_scenario_table(&sc, "SR", &mkt, closing(), &overridden).unwrap();
        let d_price = (a.cells[0].price - b.cells[0].price).abs();
        let d_wal = (a.cells[0].wal.expect("positive repayments")
            - b.cells[0].wal.expect("positive repayments"))
        .abs();
        assert!(
            d_price > 1e-6 || d_wal > 1e-6,
            "recovery lag must affect the scenario (Δprice={d_price}, Δwal={d_wal})"
        );
    }
}

/// Option-adjusted spread (rate/credit/both coupling).
mod oas_tests {
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_cashflows::builder::{
        DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec,
    };
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_core::metrics::MetricId;
    use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
    use finstack_quant_valuations_structured_credit::structured_credit::{
        AssetPool, DealType, OasConfig, PoolAsset, StructuredCredit, Tranche, TrancheStructure,
        tranche_metrics, tranche_oas,
    };
    use time::Month;

    fn closing() -> Date {
        Date::from_calendar_date(2024, Month::January, 1).unwrap()
    }

    fn maturity() -> Date {
        Date::from_calendar_date(2029, Month::January, 1).unwrap()
    }

    fn market() -> MarketContext {
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(closing())
            .knots(vec![(0.0, 1.0), (10.0, 0.70)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
    }

    /// A steeply curved discount curve (sharp short-end roll-down then a flat
    /// long end): a flat-rate proxy mis-prices it badly, so it cleanly separates
    /// curve-consistent discounting from a single-rate approximation.
    fn steep_market() -> MarketContext {
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(closing())
            .knots(vec![
                (0.0, 1.0),
                (0.5, 0.94),
                (1.0, 0.90),
                (2.0, 0.875),
                (5.0, 0.86),
                (10.0, 0.85),
            ])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
    }

    fn deal() -> StructuredCredit {
        let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "A1",
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            0.06,
            maturity(),
            DayCount::Thirty360,
        ));
        let tranches = TrancheStructure::new(vec![
            Tranche::new(
                "SR",
                0.0,
                80.0,
                TrancheSeniority::Senior,
                Money::new(800_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(5, 2),
                },
                maturity(),
            )
            .unwrap(),
            Tranche::new(
                "EQ",
                80.0,
                100.0,
                TrancheSeniority::Equity,
                Money::new(200_000.0, Currency::USD).expect("valid money fixture"),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(0, 1),
                },
                maturity(),
            )
            .unwrap(),
        ])
        .unwrap();
        let mut sc = StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "ABS-OAS".into(),
                pool,
                tranches,
                closing_date: closing(),
                maturity: maturity(),
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse");
        sc.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.10).expect("valid model");
        sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.02).expect("valid model");
        sc.credit_model.recovery_spec = RecoveryModelSpec::constant(0.40, 0).expect("valid model");
        sc
    }

    #[test]
    fn deterministic_oas_matches_z_spread() {
        // With neither dimension stochastic, OAS is a single curve-discounted
        // scenario over the deterministic cashflows — i.e. the z-spread.
        let sc = deal();
        let mkt = market();
        let as_of = closing();
        // Compare the two public spread routes on the same explicit clean
        // quote. The registry returns the Z-spread in decimal units.
        let market_price = 98.0;
        let z = tranche_metrics(
            &sc,
            "SR",
            &mkt,
            as_of,
            Some(market_price),
            &[MetricId::ZSpread],
        )
        .expect("quoted tranche")
        .metrics[&MetricId::ZSpread];

        let config = OasConfig {
            stochastic_rates: false,
            stochastic_credit: false,
            ..Default::default()
        };
        let oas = tranche_oas(&sc, "SR", &mkt, as_of, market_price, &config).unwrap();

        assert!(
            (oas.oas - z).abs() < 1e-4,
            "deterministic OAS {} should equal z-spread {} (decimal)",
            oas.oas,
            z
        );
    }

    #[test]
    fn zero_vol_stochastic_rates_reproduce_the_curve() {
        // Curve-consistency (no-arbitrage) anchor for the Hull-White discounting:
        // with stochastic rates enabled but zero HW volatility and zero prepay
        // sensitivity, the rate path collapses to the deterministic forward curve
        // and modulates nothing, so discounting must reproduce the curve exactly —
        // OAS equals the z-spread even for a steeply curved discount curve.
        let sc = deal();
        let mkt = steep_market();
        let as_of = closing();
        // Compare the two public spread routes on the same explicit clean
        // quote. The registry returns the Z-spread in decimal units.
        let market_price = 98.0;
        let z = tranche_metrics(
            &sc,
            "SR",
            &mkt,
            as_of,
            Some(market_price),
            &[MetricId::ZSpread],
        )
        .expect("quoted tranche")
        .metrics[&MetricId::ZSpread];

        let config = OasConfig {
            num_paths: 4,
            stochastic_rates: true,
            stochastic_credit: false,
            hw1f_sigma: 0.0,
            prepay_beta: 0.0,
            ..Default::default()
        };
        let oas = tranche_oas(&sc, "SR", &mkt, as_of, market_price, &config).unwrap();
        assert!(
            (oas.oas - z).abs() < 1e-4,
            "zero-vol stochastic-rate OAS {} should equal the z-spread {} (decimal) \
             when discounting is curve-consistent",
            oas.oas,
            z
        );
    }

    /// A pool mixing a new row (originated at closing) with a two-year
    /// seasoned row under PSA prepayment and SDA default curves, defaults
    /// charged off through a three-bucket delinquency pipeline. The
    /// deterministic engine reads both curves at each row's own age; with
    /// neither dimension stochastic the OAS scenario must run the SAME
    /// rates, so the OAS equals the z-spread of the deterministic flows to
    /// solver precision.
    #[test]
    fn deterministic_oas_matches_z_spread_for_a_dated_psa_pool_with_delinquency() {
        use finstack_quant_valuations_structured_credit::structured_credit::DelinquencyModel;
        let mut sc = deal();
        sc.pool.assets[0].origination_date = Some(closing());
        sc.pool.assets.push({
            let mut b = PoolAsset::fixed_rate_bond(
                "B1",
                Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
                0.06,
                maturity(),
                DayCount::Thirty360,
            );
            b.origination_date = Some(Date::from_calendar_date(2022, Month::January, 1).unwrap());
            b
        });
        sc.credit_model.prepayment_spec = PrepaymentModelSpec::psa(2.0).expect("valid model");
        sc.credit_model.default_spec = DefaultModelSpec::sda_age(2.0).expect("valid model");
        sc.credit_model.delinquency = Some(DelinquencyModel::new(
            vec![0.5, 0.5, 0.5],
            vec![0.5, 0.5, 0.5],
        ));
        let mkt = market();
        let as_of = closing();
        // Compare the two public spread routes on the same explicit clean
        // quote. The registry returns the Z-spread in decimal units.
        let market_price = 98.0;
        let z = tranche_metrics(
            &sc,
            "SR",
            &mkt,
            as_of,
            Some(market_price),
            &[MetricId::ZSpread],
        )
        .expect("quoted tranche")
        .metrics[&MetricId::ZSpread];

        let config = OasConfig {
            stochastic_rates: false,
            stochastic_credit: false,
            tolerance: 1e-14,
            ..Default::default()
        };
        let oas = tranche_oas(&sc, "SR", &mkt, as_of, market_price, &config).unwrap();
        assert!(
            (oas.oas - z).abs() < 1e-8,
            "deterministic OAS {} must equal the z-spread {z} (diff {:e})",
            oas.oas,
            oas.oas - z
        );
    }

    #[test]
    fn stochastic_oas_converges_to_market_price() {
        // Rate + credit coupling both on: the solver should still reprice the
        // tranche to the quoted price, with a finite OAS and non-negative MC SE.
        let sc = deal();
        let mkt = market();
        let config = OasConfig {
            num_paths: 64,
            stochastic_rates: true,
            stochastic_credit: true,
            ..Default::default()
        };
        let oas = tranche_oas(&sc, "SR", &mkt, closing(), 99.0, &config).unwrap();
        assert!(oas.oas.is_finite(), "OAS must be finite, got {}", oas.oas);
        assert!(oas.price_std_error.is_some_and(|se| se >= 0.0));
        assert!(
            (oas.model_price - 99.0).abs() < 0.5,
            "model price {} should reprice to the 99.0 quote",
            oas.model_price
        );
    }

    #[test]
    fn forward_settlement_stochastic_oas_anchors_ou_to_settlement() {
        use finstack_quant_core::dates::DateExt;

        let as_of = closing();
        let settlement = as_of.add_months(6).expect("forward settlement");
        let mut sc = deal();
        sc.quote_settlement_date = Some(settlement);
        let mkt = steep_market();

        let config = OasConfig {
            num_paths: 64,
            stochastic_rates: true,
            stochastic_credit: false,
            hw1f_sigma: 0.02,
            prepay_beta: 0.0,
            ..Default::default()
        };
        let oas = tranche_oas(&sc, "SR", &mkt, as_of, 99.0, &config).expect("forward OAS");
        assert!(oas.oas.is_finite(), "OAS must be finite, got {}", oas.oas);
        assert!(oas.price_std_error.is_some_and(|se| se > 0.0));
        assert!(
            (oas.model_price - 99.0).abs() < 1e-4,
            "relative OAS objective must reprice clean target 99.0, got {}",
            oas.model_price
        );

        let z = tranche_metrics(&sc, "SR", &mkt, as_of, Some(99.0), &[MetricId::ZSpread])
            .expect("quoted forward-settlement tranche")
            .metrics[&MetricId::ZSpread];
        let zero_vol = tranche_oas(
            &sc,
            "SR",
            &mkt,
            as_of,
            99.0,
            &OasConfig {
                hw1f_sigma: 0.0,
                ..config
            },
        )
        .expect("zero-vol forward OAS");
        assert!(
            (zero_vol.oas - z).abs() < 1e-4,
            "zero-vol forward-settlement OAS {} should equal Z-spread {} (decimal)",
            zero_vol.oas,
            z
        );
        assert_eq!(zero_vol.price_std_error, Some(0.0));
    }
}

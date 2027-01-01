//! Discount margin calculator tests.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, InputError};
use finstack_quant_valuations_core::pricer::PricingError;
use finstack_quant_valuations_fixed_income::bond::Bond;
use finstack_quant_valuations_fixed_income::bond::DiscountMarginCalculator;

use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};
use std::sync::Arc;
use time::macros::date;

#[test]
fn test_dm_fixed_bond_is_rejected_in_strict_mode() {
    let as_of = date!(2025 - 01 - 01);
    let bond = {
        let __issue = as_of;
        let __maturity = date!(2030 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("DM1".into())
                .notional(Money::new(100.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();

    let menu = [MetricId::Dv01, MetricId::DiscountMargin];
    assert_eq!(
        bond.applicable_metrics(&menu, bond.family().metrics()),
        [MetricId::Dv01]
    );

    let curve =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (5.0, 0.80)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let err = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::DiscountMargin],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect_err("discount margin should not be available for fixed-rate bonds");

    match err {
        PricingError::InvalidInput { message, context } => {
            assert!(
                message.contains("discount_margin"),
                "pricing error should mention discount_margin, got: {message}"
            );
            assert_eq!(context.instrument_id.as_deref(), Some("DM1"));
        }
        other => panic!("unexpected error type: {other}"),
    }
}

/// DM should surface a missing discount curve error instead of silently returning 0.0
/// when pricing fails inside the root-finding objective (e.g., missing discount curve).
#[test]
fn test_dm_missing_forward_curve_returns_error() {
    let as_of = date!(2025 - 01 - 01);

    // Floating-rate bond referencing a discount curve that will be missing in the market
    let bond = finstack_quant_valuations_fixed_income::bond::Bond::floating_with_convention(
        finstack_quant_valuations_fixed_income::bond::FloatingBondParams {
            id: "DM-FRN-MISSING-FWD".into(),
            notional: Money::new(100.0, Currency::USD).expect("valid money fixture"),
            forward_curve_id: "USD-SOFR-3M".into(),
            spread_bp: 200.into(),
            issue_date: as_of,
            maturity: date!(2030 - 01 - 01),
            frequency: finstack_quant_core::dates::Tenor::quarterly(),
            quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
            day_count: finstack_quant_core::dates::DayCount::Act360,
            discount_curve_id: "USD-OIS".into(),
        },
        finstack_quant_valuations_fixed_income::BondConvention::UsCorporate,
    )
    .unwrap();

    let menu = [MetricId::Dv01, MetricId::DiscountMargin];
    assert_eq!(
        bond.applicable_metrics(&menu, bond.family().metrics()),
        menu
    );

    // Market with NO discount curves – any attempt to price from DM should fail
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert_series(super::sofr_3m_fixing(date!(2024 - 12 - 30), 0.03));

    // Build a minimal metric context without relying on successful base pricing;
    // base_value is arbitrary here since we're testing failure in the DM objective.
    let base_value = Money::new(100.0, Currency::USD).expect("valid money fixture");
    let mut mctx = MetricContext::new(
        Arc::new(bond),
        Arc::new(market),
        as_of,
        base_value,
        MetricContext::default_config(),
    );

    // No need to pre-compute Accrued; DM calculator will treat missing accrued as 0.
    let calc = DiscountMarginCalculator;
    let result = calc.calculate(&mut mctx);

    // Expect a propagated input error (missing curve), never an apparent "perfect fit" DM of 0.0.
    match result {
        Err(Error::Input(InputError::MissingCurve { requested, .. })) => {
            assert!(
                requested.contains("USD-OIS") || requested.contains("USD-SOFR"),
                "expected missing curve id to mention USD-OIS or USD-SOFR, got {}",
                requested
            );
        }
        Err(Error::Input(InputError::NotFound { id })) => {
            assert!(
                id.contains("forward curve") || id.contains("USD-SOFR"),
                "expected missing forward curve error, got: {}",
                id
            );
        }
        Err(e) => panic!("expected InputError for missing curve, got {}", e),
        Ok(dm) => panic!(
            "expected DM calculation to fail for missing curve, but got DM={}",
            dm
        ),
    }
}

/// DM solver should converge robustly for IG, HY, and distressed FRNs with
/// realistic spread levels and maintain tight price residuals.
#[test]
fn test_dm_solver_convergence_across_spread_regimes() {
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;

    let as_of = date!(2025 - 01 - 01);
    let maturity_ig = date!(2027 - 01 - 01); // short IG
    let maturity_hy = date!(2030 - 01 - 01); // medium HY
    let maturity_distressed = date!(2035 - 01 - 01); // longer distressed
    let notional = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    // Simple, monotonic curves suitable for FRN pricing.
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (10.0, 0.6)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let fwd =
        ForwardCurve::flat("USD-SOFR-3M", date!(2024 - 12 - 30), 0.03, DayCount::Act360).unwrap();
    let market = MarketContext::new()
        .insert_series(super::sofr_3m_fixing(date!(2024 - 12 - 30), 0.03))
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");

    // Base FRNs for different maturities.
    let frn_ig = finstack_quant_valuations_fixed_income::bond::Bond::floating_with_convention(
        finstack_quant_valuations_fixed_income::bond::FloatingBondParams {
            id: "DM-CONV-IG".into(),
            notional,
            forward_curve_id: "USD-SOFR-3M".into(),
            spread_bp: 150.into(),
            issue_date: as_of,
            maturity: maturity_ig,
            frequency: Tenor::quarterly(),
            quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
            day_count: DayCount::Act360,
            discount_curve_id: "USD-OIS".into(),
        },
        finstack_quant_valuations_fixed_income::BondConvention::UsCorporate,
    )
    .unwrap();
    let frn_hy = finstack_quant_valuations_fixed_income::bond::Bond::floating_with_convention(
        finstack_quant_valuations_fixed_income::bond::FloatingBondParams {
            id: "DM-CONV-HY".into(),
            notional,
            forward_curve_id: "USD-SOFR-3M".into(),
            spread_bp: 300.into(),
            issue_date: as_of,
            maturity: maturity_hy,
            frequency: Tenor::quarterly(),
            quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
            day_count: DayCount::Act360,
            discount_curve_id: "USD-OIS".into(),
        },
        finstack_quant_valuations_fixed_income::BondConvention::UsCorporate,
    )
    .unwrap();
    let frn_distressed =
        finstack_quant_valuations_fixed_income::bond::Bond::floating_with_convention(
            finstack_quant_valuations_fixed_income::bond::FloatingBondParams {
                id: "DM-CONV-DIST".into(),
                notional,
                forward_curve_id: "USD-SOFR-3M".into(),
                spread_bp: 500.into(),
                issue_date: as_of,
                maturity: maturity_distressed,
                frequency: Tenor::quarterly(),
                quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
                day_count: DayCount::Act360,
                discount_curve_id: "USD-OIS".into(),
            },
            finstack_quant_valuations_fixed_income::BondConvention::UsCorporate,
        )
        .unwrap();

    // Offline QuantLib 1.43 calendar worksheet. Project quarterly ACT/360
    // SOFR (3% Dec 30 fixing, then 3% continuous) plus margin and discount
    // each adjusted payment from Jan 2 at the quarterly USD-OIS zero + DM.
    // Independent clean points and dirty USD include one day of accrual.
    for (mut bond, clean_px, dirty_target, target_dm) in [
        (frn_ig, 98.79856507593718, 988_110.6507593718, 0.01),
        (frn_hy, 79.767958729802, 797_846.2539646866, 0.07),
        (frn_distressed, 38.74869181117223, 387_709.1403339445, 0.20),
    ] {
        bond.instrument_pricing_overrides =
            InstrumentPricingOverrides::default().with_quoted_clean_price_pct(clean_px);

        // Run DM metric via the normal metrics pipeline.
        let result = bond
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::DiscountMargin],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect("DM metric should converge for realistic spreads");
        let dm = *result
            .get_measures()
            .get("discount_margin")
            .expect("discount_margin measure should be present");

        // DM should be very close to the target value.
        assert!(
            (dm - target_dm).abs() < 5e-8,
            "DM solver should recover target DM (target={}, got={})",
            target_dm,
            dm
        );

        // Independently test the price direction in USD.
        let dirty_repriced =
            finstack_quant_valuations_fixed_income::bond::pricing::quote_conversions::price_from_dm(
                &bond, &market, as_of, target_dm,
            )
            .expect("pricing with contractual DM should succeed");
        let price_error = (dirty_repriced - dirty_target).abs();

        assert!(
            price_error < 1e-6,
            "Price residual should be < USD 1e-6, got {}",
            price_error
        );
    }
}

/// Three percent quarterly discounting and a 3% continuous projection curve on ACT/360.
fn flat_frn_market(
    as_of: finstack_quant_core::dates::Date,
    rate: f64,
) -> finstack_quant_core::market_data::context::MarketContext {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use finstack_quant_core::math::interp::InterpStyle;
    let disc = DiscountCurve::from_zero_rates(
        "USD-OIS",
        as_of,
        &[(10.0, rate)],
        finstack_quant_core::math::Compounding::QUARTERLY,
        DayCount::Act360,
        InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("flat discount curve should build");
    let fwd = ForwardCurve::flat("USD-SOFR-3M", date!(2024 - 12 - 28), rate, DayCount::Act360)
        .expect("flat forward curve should build");
    MarketContext::new()
        .insert_series(super::sofr_3m_fixing(date!(2024 - 12 - 30), rate))
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve")
}

fn flat_market_frn(
    as_of: finstack_quant_core::dates::Date,
    maturity: finstack_quant_core::dates::Date,
    spread_bp: i32,
) -> Bond {
    finstack_quant_valuations_fixed_income::bond::Bond::floating_with_convention(
        finstack_quant_valuations_fixed_income::bond::FloatingBondParams {
            id: "DM-PAR-PIN".into(),
            notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            forward_curve_id: "USD-SOFR-3M".into(),
            spread_bp: spread_bp.into(),
            issue_date: as_of,
            maturity,
            frequency: finstack_quant_core::dates::Tenor::quarterly(),
            quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
            day_count: finstack_quant_core::dates::DayCount::Act360,
            discount_curve_id: "USD-OIS".into(),
        },
        finstack_quant_valuations_fixed_income::BondConvention::UsCorporate,
    )
    .expect("FRN construction should succeed")
}

fn solve_dm_at_clean_price(
    as_of: finstack_quant_core::dates::Date,
    spread_bp: i32,
    clean_px: f64,
) -> f64 {
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
    let mut bond = flat_market_frn(as_of, date!(2027 - 01 - 01), spread_bp);
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(clean_px);
    let market = flat_frn_market(as_of, 0.03);
    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::DiscountMargin],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("DM metric should converge on a flat consistent market");
    result.get_measures()["discount_margin"]
}

/// A par quote is close to the contractual margin. Quarterly discounting
/// and continuous forward projection leave a small basis difference.
#[test]
fn test_dm_at_par_equals_quoted_margin_on_flat_consistent_curve() {
    let as_of = date!(2025 - 01 - 01);
    let quoted_margin = 0.01; // 100 bp
    let dm = solve_dm_at_clean_price(as_of, 100, 100.0);
    // Offline quarterly ACT/360 IRR less the 3% discount rate. The
    // projection basis, holiday shifts and T+1 accrual make par approximate.
    assert!((dm - 0.009937674715890826).abs() < 1e-9);
    assert!(
        (dm - quoted_margin).abs() < 2e-4,
        "FRN at par on a flat consistent curve must have DM ~= quoted margin \
         (expected ~{quoted_margin}, got {dm})"
    );
}

/// Sign test: PV must be decreasing in DM. An FRN quoted below par must solve
/// to a DM strictly above its quoted margin; above par, strictly below.
#[test]
fn test_dm_sign_convention_below_and_above_par() {
    let as_of = date!(2025 - 01 - 01);
    let quoted_margin = 0.01; // 100 bp

    let dm_discount = solve_dm_at_clean_price(as_of, 100, 98.0);
    assert!((dm_discount - 0.02034772097017859).abs() < 1e-9);
    assert!(
        dm_discount > quoted_margin,
        "FRN quoted below par must carry DM strictly above its quoted margin \
         (quoted margin {quoted_margin}, got {dm_discount})"
    );

    let dm_premium = solve_dm_at_clean_price(as_of, 100, 102.0);
    assert!((dm_premium + 0.00023576925899801426).abs() < 1e-9);
    assert!(
        dm_premium < quoted_margin,
        "FRN quoted above par must carry DM strictly below its quoted margin \
         (quoted margin {quoted_margin}, got {dm_premium})"
    );

    // And the two must straddle the at-par DM with economically meaningful width.
    assert!(
        dm_discount - dm_premium > 1e-3,
        "DM spread between 98 and 102 quotes should exceed 10 bp, got {}",
        dm_discount - dm_premium
    );
}

/// A three-year quote gives the same 150 bp discount margin as the
/// independent settlement-date ACT/360 cashflow benchmark.
#[test]
fn test_dm_monotone_residual_does_not_break_valid_solve() {
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;

    let as_of = date!(2025 - 01 - 01);
    let notional = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let bond = finstack_quant_valuations_fixed_income::bond::Bond::floating_with_convention(
        finstack_quant_valuations_fixed_income::bond::FloatingBondParams {
            id: "DM-MONOTONE-HAPPY-PATH".into(),
            notional,
            forward_curve_id: "USD-SOFR-3M".into(),
            spread_bp: 150.into(),
            issue_date: as_of,
            maturity: date!(2028 - 01 - 01),
            frequency: Tenor::quarterly(),
            quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
            day_count: DayCount::Act360,
            discount_curve_id: "USD-OIS".into(),
        },
        finstack_quant_valuations_fixed_income::BondConvention::UsCorporate,
    )
    .expect("bond should build");

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (5.0, 0.85)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("disc curve");
    let fwd = ForwardCurve::flat("USD-SOFR-3M", date!(2024 - 12 - 30), 0.03, DayCount::Act360)
        .expect("fwd curve");
    let market = MarketContext::new()
        .insert_series(super::sofr_3m_fixing(date!(2024 - 12 - 30), 0.03))
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");

    // Same independent projection and T+1 settlement as the spread-regime
    // cases, with the two-point log-linear OIS factor of 0.85 at year 5.
    let target_dm = 0.015;
    let clean_px = 99.44759336379924;
    let mut priced_bond = bond;
    priced_bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(clean_px);

    let result = priced_bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::DiscountMargin],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("DM solver should converge for a valid FRN after the monotone-residual fix");

    let dm = result.get_measures()["discount_margin"];
    assert!(
        (dm - target_dm).abs() < 1e-6,
        "Discount margin mismatch: target={target_dm}, got={dm}"
    );
}

/// DM must be available for amortizing floaters, not just plain FRNs.
///
/// An `Amortizing { base: Floating }` bond has floating coupons
/// (`Bond::has_floating_coupons()`), and discount margin is the market
/// convention for quoting amortizing floaters. The calculator previously
/// rejected them with a validation error by matching only
/// `CashflowSpec::Floating`.
#[test]
fn test_dm_amortizing_frn_is_supported() {
    use finstack_quant_cashflows::builder::AmortizationSpec;
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
    use finstack_quant_valuations_fixed_income::bond::CashflowSpec;

    let as_of = date!(2025 - 01 - 01);
    let mut bond = finstack_quant_valuations_fixed_income::bond::Bond::floating_with_convention(
        finstack_quant_valuations_fixed_income::bond::FloatingBondParams {
            id: "DM-AMORT-FRN".into(),
            notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            forward_curve_id: "USD-SOFR-3M".into(),
            spread_bp: 100.into(),
            issue_date: as_of,
            maturity: date!(2027 - 01 - 01),
            frequency: finstack_quant_core::dates::Tenor::quarterly(),
            quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
            day_count: finstack_quant_core::dates::DayCount::Act360,
            discount_curve_id: "USD-OIS".into(),
        },
        finstack_quant_valuations_fixed_income::BondConvention::UsCorporate,
    )
    .expect("FRN construction should succeed");
    // Wrap the floating spec into a linear amortizer paying down to 50% of par.
    bond.cashflow_spec = CashflowSpec::Amortizing {
        base: Box::new(bond.cashflow_spec.clone()),
        schedule: AmortizationSpec::LinearTo {
            final_notional: Money::new(500_000.0, Currency::USD).expect("valid money fixture"),
        },
    };
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(99.0);

    let market = flat_frn_market(as_of, 0.03);
    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::DiscountMargin],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("DM metric must solve for an amortizing FRN");
    let dm = result.get_measures()["discount_margin"];
    assert!(
        // Offline quarterly IRR using eight USD 62,500 instalments and USD 500,000 final principal.
        (dm - 0.016590307229377627).abs() < 1e-9,
        "amortizing-FRN DM should be a finite, realistic spread, got {dm}"
    );
}

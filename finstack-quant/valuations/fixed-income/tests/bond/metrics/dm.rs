//! Discount margin calculator tests.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::BusinessDayConvention;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, InputError};
use finstack_quant_valuations_core::pricer::PricingError;
use finstack_quant_valuations_fixed_income::bond::Bond;
use finstack_quant_valuations_fixed_income::bond::CashflowSpec;
use finstack_quant_valuations_fixed_income::bond::DiscountMarginCalculator;

/// Quote-date DM round-trips assume zero accrual. Clear T+1 settlement and
/// holiday rolls so `as_of` is an unadjusted coupon date.
fn prepare_dm_roundtrip_frn(mut bond: Bond) -> Bond {
    bond.settlement_convention = None;
    if let CashflowSpec::Floating(spec) = &mut bond.cashflow_spec {
        spec.schedule.business_day_convention = BusinessDayConvention::Unadjusted;
        spec.schedule.calendar_id = "weekends_only".into();
    }
    bond
}
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};
use std::sync::Arc;
use time::macros::date;

#[test]
fn test_dm_fixed_bond_is_rejected_in_strict_mode() {
    let as_of = date!(2025 - 01 - 01);
    let bond = Bond::fixed(
        "DM1",
        Money::new(100.0, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
        as_of,
        date!(2030 - 01 - 01),
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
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
    let bond = Bond::floating(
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
    let frn_ig = prepare_dm_roundtrip_frn(
        Bond::floating(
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
        )
        .unwrap(),
    );
    let frn_hy = prepare_dm_roundtrip_frn(
        Bond::floating(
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
        )
        .unwrap(),
    );
    let frn_distressed = prepare_dm_roundtrip_frn(
        Bond::floating(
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
        )
        .unwrap(),
    );

    // (target DM, bond) pairs covering IG, HY, and distressed regimes.
    let scenarios: Vec<(f64, Bond)> = vec![
        (0.01, frn_ig),         // 100 bp IG
        (0.07, frn_hy),         // 700 bp HY
        (0.20, frn_distressed), // 2000 bp distressed
    ];

    for (target_dm, base_bond) in scenarios {
        // Price the FRN at the target DM to obtain a dirty price in currency.
        let dirty_target =
            finstack_quant_valuations_fixed_income::bond::pricing::quote_conversions::price_from_dm(
                &base_bond, &market, as_of, target_dm,
            )
            .expect("pricing with target DM should succeed");

        // Convert to a clean price quote (% of par) assuming valuation on a
        // coupon date (zero accrual).
        let clean_px = dirty_target / notional.amount() * 100.0;

        let mut bond = base_bond.clone();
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
            .measures
            .get("discount_margin")
            .expect("discount_margin measure should be present");

        // DM should be very close to the target value.
        assert!(
            (dm - target_dm).abs() < 5e-8,
            "DM solver should recover target DM (target={}, got={})",
            target_dm,
            dm
        );

        // Re-price using the solved DM and verify price residual is tiny.
        let dirty_repriced =
            finstack_quant_valuations_fixed_income::bond::pricing::quote_conversions::price_from_dm(
                &bond, &market, as_of, dm,
            )
            .expect("repricing with solved DM should succeed");
        let price_error = (dirty_repriced - dirty_target).abs() / notional.amount();

        assert!(
            price_error < 1e-6,
            "Price residual should be < 1e-6 * notional, got {}",
            price_error
        );
    }
}

/// Build a flat, self-consistent FRN market: the discount curve and the
/// projection curve both sit at `rate` (quarterly compounding, Act/360), so the
/// solved curve DM of an FRN priced at par must equal its quoted margin.
fn flat_frn_market(
    as_of: finstack_quant_core::dates::Date,
    rate: f64,
) -> finstack_quant_core::market_data::context::MarketContext {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use finstack_quant_core::math::interp::InterpStyle;
    // DF(t) = (1 + rate/4)^(-4t) on the Act/360 axis. With log-linear
    // interpolation two knots reproduce the exponential exactly, so the
    // periodically-compounded zero rate at m=4 equals `rate` at every t.
    let df_10y = (1.0 + rate / 4.0_f64).powf(-40.0);
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act360)
        .interp(InterpStyle::LogLinear)
        .knots([(0.0, 1.0), (10.0, df_10y)])
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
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
    Bond::floating(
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
    result.measures["discount_margin"]
}

/// Pinned external value (Fabozzi / Bloomberg YAS convention): an FRN quoted
/// at par on a flat curve, with the discount curve equal to the projection
/// curve, must solve to a DM equal to its quoted margin — not zero and not
/// its negative. Small residual tolerance covers day-count/period-compounding
/// effects (Act/360 quarterly periods vs the m=4 zero-rate shift).
#[test]
fn test_dm_at_par_equals_quoted_margin_on_flat_consistent_curve() {
    let as_of = date!(2025 - 01 - 01);
    let quoted_margin = 0.01; // 100 bp
    let dm = solve_dm_at_clean_price(as_of, 100, 100.0);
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
    assert!(
        dm_discount > quoted_margin,
        "FRN quoted below par must carry DM strictly above its quoted margin \
         (quoted margin {quoted_margin}, got {dm_discount})"
    );

    let dm_premium = solve_dm_at_clean_price(as_of, 100, 102.0);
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

// NOTE: The old test "test_dm_requires_accrued_when_clean_price_present" was removed
// because DM now computes accrued internally via QuoteDateContext per the fix plan.
// DM no longer requires Accrued to be pre-populated in the metric context.
// The test was also using a fixed-rate bond which is not valid for DM anyway.

/// Issue B regression (integration): the DM solver's pricing-failure residual must
/// never change sign across `dm = 0`. This end-to-end test confirms that a solved DM
/// is still meaningful after the fix — the convergence test properties are validated
/// in the unit test `dm_failure_residual_must_not_change_sign_across_zero` inside
/// `dm.rs`.
///
/// This test verifies the happy path still works after the fix: a valid FRN with a
/// healthy market converges to the correct DM and the solved DM round-trips.
#[test]
fn test_dm_monotone_residual_does_not_break_valid_solve() {
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;

    let as_of = date!(2025 - 01 - 01);
    let notional = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let bond = prepare_dm_roundtrip_frn(
        Bond::floating(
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
        )
        .expect("bond should build"),
    );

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

    // Set a clean price close to par so the DM is small and easy to solve.
    let target_dm = 0.015_f64; // 150 bp
    let dirty =
        finstack_quant_valuations_fixed_income::bond::pricing::quote_conversions::price_from_dm(
            &bond, &market, as_of, target_dm,
        )
        .expect("price_from_dm with target DM should succeed");
    let clean_px = dirty / notional.amount() * 100.0;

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

    let dm = result.measures["discount_margin"];
    assert!(
        (dm - target_dm).abs() < 1e-6,
        "DM should round-trip after monotone-residual fix: target={target_dm}, got={dm}"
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
    let mut bond = Bond::floating(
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

    // Flat, self-consistent market: discount curve == projection curve.
    let rate = 0.03;
    let df_10y = (1.0 + rate / 4.0_f64).powf(-40.0);
    let disc = finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .knots([(0.0, 1.0), (10.0, df_10y)])
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve should build");
    let fwd = finstack_quant_core::market_data::term_structures::ForwardCurve::flat(
        "USD-SOFR-3M",
        date!(2024 - 12 - 28),
        rate,
        finstack_quant_core::dates::DayCount::Act360,
    )
    .expect("forward curve should build");
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert_series(super::sofr_3m_fixing(date!(2024 - 12 - 30), rate))
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::DiscountMargin],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("DM metric must solve for an amortizing FRN");
    let dm = result.measures["discount_margin"];
    assert!(
        dm.is_finite() && dm.abs() < 0.05,
        "amortizing-FRN DM should be a finite, realistic spread, got {dm}"
    );
}

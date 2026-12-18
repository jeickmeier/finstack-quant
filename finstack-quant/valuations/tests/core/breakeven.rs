//! Breakeven spread widening over built-in instruments.

use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::{BreakevenConfig, BreakevenMode, BreakevenTarget};
use finstack_quant_valuations::metrics::sensitivities::breakeven::BreakevenCalculator;
use finstack_quant_valuations::metrics::{MetricCalculator, MetricContext, MetricId};
use std::sync::Arc;
use time::macros::date;

fn flat_discount_curve(
    id: &str,
    rate: f64,
    base_date: finstack_quant_core::dates::Date,
) -> DiscountCurve {
    DiscountCurve::flat(id, base_date, rate, DayCount::Act365F).expect("flat discount curve")
}

fn bond_context() -> MetricContext {
    let as_of = date!(2025 - 01 - 15);
    let instrument = Arc::new(plain_bond("CONTEXT"));
    let market = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", 0.04, as_of))
        .expect("insert market curve");
    let base_value = instrument.value(&market, as_of).expect("pv");
    MetricContext::new(
        instrument,
        Arc::new(market),
        as_of,
        base_value,
        Arc::new(FinstackConfig::default()),
    )
}

#[test]
fn linear_targets_require_their_signed_quote_exposure() {
    use BreakevenTarget::*;
    use finstack_quant_valuations::instruments::pricing_overrides::MetricPricingOverrides;
    let mut context = bond_context();
    for (target, id) in [
        (BaseCorrelation, "correlation01"),
        (Price, "delta"),
        (VolIndex, "delta_vol"),
        (Fx, "fx01"),
        (Wacc, "dcf::wacc01"),
        (DiscountRate, "real_estate::discount_rate01"),
        (Nav, "nav01"),
        (BasketMark, "basket_mark_shock"),
    ] {
        let options = |mode| {
            MetricPricingOverrides::default()
                .with_breakeven_config(BreakevenConfig { target, mode })
        };
        context.set_metric_pricing_overrides(Some(options(BreakevenMode::Linear)));
        let dependencies = BreakevenCalculator.dynamic_dependencies(&context);
        assert_eq!(dependencies.len(), 2);
        assert_eq!(dependencies[0], MetricId::CarryTotal);
        assert_eq!(dependencies[1].as_str(), id);
        context.set_metric_pricing_overrides(Some(options(BreakevenMode::Iterative)));
        let error = BreakevenCalculator
            .calculate(&mut context)
            .expect_err("iterative mode not supported");
        assert!(
            error.to_string().contains("Iterative is unsupported"),
            "{error}"
        );
        assert!(
            error.to_string().contains(&format!("{target:?}")),
            "{error}"
        );
    }
}

#[test]
fn linear_breakeven_preserves_positive_and_negative_carry() {
    let as_of = date!(2025 - 01 - 15);
    let bond = breakeven_bond("SIGNED", BreakevenTarget::ZSpread, BreakevenMode::Linear);
    // Same six-month DCF references as below, including a negative-rate
    // case in which the holding-period return is negative.
    for (rate, carry, cs01, shift) in [
        (0.04, 2.089433474901, -0.045975475327, 45.4466965275),
        (-0.01, -0.647167161215, -0.059962560905, -10.7928539316),
    ] {
        let market = MarketContext::new()
            .insert(flat_discount_curve("USD-OIS", rate, as_of))
            .expect("curve");
        let result = bond
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Breakeven, MetricId::CarryTotal, MetricId::Cs01],
                Default::default(),
            )
            .expect("signed breakeven");
        assert!((result.measures["carry_total"] - carry).abs() < 1e-10);
        assert!((result.measures["cs01"] - cs01).abs() < 1e-10);
        assert!((result.measures["breakeven"] - shift).abs() < 1e-8);
    }
}

#[test]
fn test_missing_sensitivity_returns_error() {
    use finstack_quant_valuations::instruments::pricing_overrides::MetricPricingOverrides;
    let mut ctx = bond_context();
    ctx.set_metric_pricing_overrides(Some(
        MetricPricingOverrides::default().with_breakeven_config(BreakevenConfig {
            target: BreakevenTarget::ZSpread,
            mode: BreakevenMode::Linear,
        }),
    ));
    finstack_quant_valuations::pricer::STANDARD
        .metrics()
        .compute(&[MetricId::CarryTotal], &mut ctx)
        .expect("carry without a spread sensitivity");
    let error = BreakevenCalculator
        .calculate(&mut ctx)
        .expect_err("missing sensitivity");
    assert!(error.to_string().contains("requires cs01"), "{error}");
}

#[test]
fn test_missing_config_returns_error() {
    let error = BreakevenCalculator
        .calculate(&mut bond_context())
        .expect_err("missing configuration");
    assert!(error.to_string().contains("breakeven_config"), "{error}");
}

/// Offline discounted-cash-flow references for USD 100 principal and ten
/// semiannual USD 2.50 coupons. The USNY payment dates in 2028 and 2029
/// are Jan 18, Jul 17, Jan 16 and Jul 16. Discounting uses continuous 4%
/// ACT/365F. DV01 uses symmetric 1 bp shifts. CS01 uses a +1 bp shift
/// of the semiannual zero rates as of Jan 16 (T+1).
fn plain_bond(id: &str) -> Bond {
    let as_of = date!(2025 - 01 - 15);
    Bond::fixed(
        id,
        Money::from((100_i64, Currency::USD)),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
        as_of,
        date!(2030 - 01 - 15),
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .expect("bond")
}

fn breakeven_bond(id: &str, target: BreakevenTarget, mode: BreakevenMode) -> Bond {
    use finstack_quant_valuations::instruments::pricing_overrides::MetricPricingOverrides;
    let mut bond = plain_bond(id);
    bond.metric_pricing_overrides = MetricPricingOverrides::default()
        .with_theta_period(Tenor::semi_annual())
        .with_breakeven_config(BreakevenConfig { target, mode });
    bond
}

/// The sensitivity metric is declared via `dynamic_dependencies`, so the
/// result must not depend on the order the caller lists metrics in.
///
/// Regression: `dependencies()` declared only `CarryTotal`, so
/// `[Cs01, Breakeven]` returned a value while `[Breakeven, Cs01]` and a
/// bare `[Breakeven]` both failed with "compute cs01 alongside Breakeven".
#[test]
fn test_breakeven_is_independent_of_request_order() {
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::instruments::PricingOptions;

    let as_of = date!(2025 - 01 - 15);
    let market = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", 0.04, as_of))
        .expect("insert market curve");
    let bond = breakeven_bond("ORDER", BreakevenTarget::ZSpread, BreakevenMode::Linear);

    let breakeven_for = |ids: &[MetricId]| -> f64 {
        bond.price_with_metrics(&market, as_of, ids, PricingOptions::default())
            .unwrap_or_else(|e| panic!("price_with_metrics failed for {ids:?}: {e}"))
            .measures
            .get(MetricId::Breakeven.as_str())
            .copied()
            .unwrap_or_else(|| panic!("breakeven missing for {ids:?}"))
    };

    let sensitivity_first = breakeven_for(&[MetricId::Cs01, MetricId::Breakeven]);
    let breakeven_first = breakeven_for(&[MetricId::Breakeven, MetricId::Cs01]);
    let breakeven_alone = breakeven_for(&[MetricId::Breakeven]);

    assert!((sensitivity_first - 45.4466965275).abs() < 1e-8);
    assert_eq!(sensitivity_first, breakeven_first);
    assert_eq!(sensitivity_first, breakeven_alone);
}

/// A `Ytm` breakeven depends on `Dv01`, not `Cs01`; the dynamic dependency
/// must follow the configured target.
#[test]
fn test_breakeven_ytm_target_resolves_dv01_dependency_alone() {
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::instruments::PricingOptions;

    let as_of = date!(2025 - 01 - 15);
    let market = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", 0.04, as_of))
        .expect("insert market curve");
    let bond = breakeven_bond("YTM-DEP", BreakevenTarget::Ytm, BreakevenMode::Linear);

    // Requesting Breakeven alone must succeed: the dynamic dependency has to
    // resolve Dv01 (not Cs01) for a Ytm target. The registry returns only
    // the metrics the caller asked for, so compare against an explicit run.
    let alone = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Breakeven],
            PricingOptions::default(),
        )
        .expect("Ytm breakeven should resolve Dv01 without being asked")
        .measures
        .get(MetricId::Breakeven.as_str())
        .copied()
        .expect("breakeven");

    let explicit = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01, MetricId::CarryTotal, MetricId::Breakeven],
            PricingOptions::default(),
        )
        .expect("explicit run");
    let breakeven = explicit
        .measures
        .get(MetricId::Breakeven.as_str())
        .copied()
        .expect("breakeven");
    let dv01 = explicit
        .measures
        .get(MetricId::Dv01.as_str())
        .copied()
        .expect("dv01");
    let carry = explicit
        .measures
        .get(MetricId::CarryTotal.as_str())
        .copied()
        .expect("carry_total");

    assert_eq!(
        alone, breakeven,
        "Breakeven must not depend on request list"
    );
    assert!((carry - 2.089433474901).abs() < 1e-10);
    assert!((dv01 - (-0.046939863574)).abs() < 1e-10);
    assert!((breakeven - 44.5129856760).abs() < 1e-8);
}

/// The independent iterative reference solves the July 15 horizon cash-flow
/// equation by bisection. The nine remaining payments must lose USD 2.089433475
/// in value from their unshifted USD 103.885631578.
#[test]
fn test_iterative_breakeven_zeroes_the_horizon_pnl() {
    use finstack_quant_valuations::instruments::PricingOptions;

    let as_of = date!(2025 - 01 - 15);
    let market = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", 0.04, as_of))
        .expect("insert market curve");

    for (mode, expected_bp) in [
        (BreakevenMode::Linear, 45.4466965275),
        (BreakevenMode::Iterative, 49.5723952557),
    ] {
        let result = breakeven_bond("BE", BreakevenTarget::ZSpread, mode)
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Cs01, MetricId::CarryTotal, MetricId::Breakeven],
                PricingOptions::default(),
            )
            .expect("breakeven");
        assert!((result.measures[&MetricId::CarryTotal] - 2.089433474901).abs() < 1e-10);
        assert!((result.measures[&MetricId::Cs01] - (-0.045975475327)).abs() < 1e-10);
        assert!((result.measures[&MetricId::Breakeven] - expected_bp).abs() < 1e-8);
    }
}

/// On a credit-curve instrument, CS01 is a hazard-curve (par spread) bump
/// while the iterative solve shifts the discount curve. Reporting that as a
/// "ZSpread breakeven" would mislabel the risk factor, so it must be
/// rejected rather than silently returned.
#[test]
fn test_iterative_zspread_rejected_for_credit_curve_instrument() {
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    use finstack_quant_core::types::CurveId;
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::instruments::PricingOptions;
    let as_of = date!(2025 - 01 - 15);
    let mut bond = breakeven_bond(
        "CREDIT-BE",
        BreakevenTarget::ZSpread,
        BreakevenMode::Iterative,
    );
    bond.credit_curve_id = Some(CurveId::new("USD-CREDIT"));

    let hazard = HazardCurve::builder("USD-CREDIT")
        .base_date(as_of)
        .recovery_rate(0.4)
        .knots([(5.0, 0.02)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("hazard curve");
    let market = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", 0.04, as_of))
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");

    let err = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Breakeven],
            PricingOptions::default(),
        )
        .expect_err("iterative ZSpread on a credit bond should be rejected");
    let msg = err.to_string();
    assert!(
        msg.contains("hazard-curve") && msg.contains("BreakevenMode::Linear"),
        "error should explain the risk-factor mismatch and the remedy: {msg}"
    );
}

/// A near-zero sensitivity must explain itself rather than emitting the
/// context-free "Invalid input data".
#[test]
fn test_zero_sensitivity_error_names_the_metric_and_value() {
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_valuations::instruments::equity::spot::Equity;
    let as_of = date!(2025 - 01 - 15);
    let mut equity = Equity::new("FLAT", "EQ", Currency::USD).with_spot_id("EQ-SPOT");
    equity.metric_pricing_overrides =
        equity
            .metric_pricing_overrides
            .with_breakeven_config(BreakevenConfig {
                target: BreakevenTarget::Ytm,
                mode: BreakevenMode::Linear,
            });
    let market = MarketContext::new()
        .insert(flat_discount_curve("USD", 0.04, as_of))
        .expect("curve")
        .insert_price("EQ-SPOT", MarketScalar::unitless(100.0).expect("spot"));
    // A spot equity's price has no exposure to the discount curve.
    let err = equity
        .price_with_metrics(&market, as_of, &[MetricId::Breakeven], Default::default())
        .expect_err("zero sensitivity should error");
    let msg = err.to_string();
    assert!(
        msg.contains("Ytm") && msg.contains("dv01 is 0") && msg.contains("undefined"),
        "{msg}"
    );
}

#[test]
fn test_breakeven_horizon_matches_carry_horizon() {
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::instruments::PricingOptions;

    let as_of = date!(2025 - 01 - 15);

    let market = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", 0.04, as_of))
        .expect("insert market curve");

    // Feb 15 and Jul 15 are 31 and 181 calendar days from issue.
    // The July holding period includes the first USD 2.50 coupon.
    for (period, expected_carry, expected_bp) in [
        (Tenor::monthly(), 0.354923873571, 7.7198521831),
        (Tenor::semi_annual(), 2.089433474901, 45.4466965275),
    ] {
        let mut bond = breakeven_bond("HORIZON", BreakevenTarget::ZSpread, BreakevenMode::Linear);
        bond.metric_pricing_overrides = bond.metric_pricing_overrides.with_theta_period(period);
        let result = bond
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::CarryTotal, MetricId::Cs01, MetricId::Breakeven],
                PricingOptions::default(),
            )
            .expect("breakeven with explicit horizon");
        assert!((result.measures[&MetricId::CarryTotal] - expected_carry).abs() < 1e-10);
        assert!((result.measures[&MetricId::Cs01] - (-0.045975475327)).abs() < 1e-10);
        assert!((result.measures[&MetricId::Breakeven] - expected_bp).abs() < 1e-8);
    }
}

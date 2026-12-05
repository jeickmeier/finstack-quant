//! Independent convertible exercise, source-resolution and metric contracts.

use super::fixtures::{create_floating_convertible, create_standard_convertible, with_tree_steps};
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve, HazardCurve};
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::ConversionPolicy;
use finstack_quant_valuations_fixed_income::bond::{CallPut, CallPutSchedule};
use finstack_quant_valuations_fixed_income::convertible::price_convertible_bond;
use time::macros::date;

fn market(as_of: Date, rate: f64, spot: f64, vol: f64) -> MarketContext {
    MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                // Flat continuous rate; three pillars let theta roll one day.
                .knots([
                    (0.0, 1.0),
                    (5.0, (-rate * 5.0).exp()),
                    (10.0, (-rate * 10.0).exp()),
                ])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount"),
        )
        .expect("insert market curve")
        .insert_price("AAPL", MarketScalar::unitless(spot).expect("valid scalar"))
        .insert_price(
            "AAPL-VOL",
            MarketScalar::unitless(vol).expect("valid scalar"),
        )
        .insert_price(
            "AAPL-DIVYIELD",
            MarketScalar::unitless(0.0).expect("valid scalar"),
        )
}

#[test]
fn production_convertible_clean_call_includes_accrued() {
    let as_of = date!(2025 - 04 - 01);
    let mut bond = create_standard_convertible();
    bond.maturity = date!(2026 - 01 - 01);
    bond.conversion.ratio = Some(0.001);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: as_of,
            end: as_of + time::Duration::days(1),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(100);
    let expected = 1000.0 + 50.0 * 90.0 / 365.0;
    let actual = price_convertible_bond(&bond, &market(as_of, 0.0, 1.0, 0.2), as_of)
        .expect("callable value")
        .amount();
    assert!((actual - expected).abs() < 1e-8, "{actual} vs {expected}");
}

#[test]
fn production_convertible_clean_put_includes_accrued() {
    let as_of = date!(2025 - 04 - 01);
    let mut bond = create_standard_convertible();
    bond.maturity = date!(2026 - 01 - 01);
    bond.conversion.ratio = Some(0.001);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![],
        puts: vec![CallPut {
            start: as_of,
            end: as_of + time::Duration::days(1),
            price_pct_of_par: 120.0,
            make_whole: None,
        }],
    });
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(100);
    let expected = 1200.0 + 50.0 * 90.0 / 365.0;
    let actual = price_convertible_bond(&bond, &market(as_of, 0.0, 1.0, 0.2), as_of)
        .expect("puttable value")
        .amount();
    assert!((actual - expected).abs() < 1e-8, "{actual} vs {expected}");
}

#[test]
fn production_convertible_discrete_call_on_valuation_date_is_exercisable() {
    let as_of = date!(2025 - 04 - 01);
    let mut bond = create_standard_convertible();
    bond.maturity = date!(2026 - 01 - 01);
    bond.conversion.ratio = Some(0.001);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: as_of,
            end: as_of,
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    let actual = bond
        .value(&market(as_of, 0.0, 1.0, 0.2), as_of)
        .expect("discrete exercise")
        .amount();
    assert!((actual - (1000.0 + 50.0 * 90.0 / 365.0)).abs() < 1e-8);
}

#[test]
fn production_convertible_coupon_date_call_does_not_duplicate_coupon() {
    let as_of = date!(2025 - 01 - 01);
    let mut bond = create_standard_convertible();
    bond.maturity = date!(2026 - 01 - 01);
    bond.conversion.ratio = Some(0.001);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2025 - 07 - 01),
            end: date!(2025 - 07 - 01),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    for (day_count, coupon_fraction) in [
        (DayCount::Act365F, 181.0 / 365.0),
        (DayCount::Thirty360, 0.5),
    ] {
        let finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(coupon) =
            &mut bond.cashflow_spec
        else {
            panic!("fixed coupon");
        };
        coupon.schedule.day_count = day_count;
        let actual = price_convertible_bond(
            &with_tree_steps(&bond, 365),
            &market(as_of, 0.0, 1.0, 0.2),
            as_of,
        )
        .expect("coupon-date exercise")
        .amount();
        assert!(
            (actual - (1000.0 + 50.0 * coupon_fraction)).abs() < 1e-8,
            "{day_count:?}: {actual}"
        );
    }
}

#[test]
fn production_convertible_make_whole_reference_and_floor_pay_accrued_once() {
    use finstack_quant_valuations_fixed_income::bond::MakeWholeSpec;
    let as_of = date!(2025 - 04 - 01);
    let mut bond = create_standard_convertible();
    bond.maturity = date!(2026 - 01 - 01);
    bond.conversion.ratio = Some(0.001);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: as_of,
            end: as_of,
            price_pct_of_par: 100.0,
            make_whole: Some(MakeWholeSpec {
                reference_curve_id: "REFERENCE".into(),
                spread_bp: 0.0,
            }),
        }],
        puts: vec![],
    });
    for (reference_rate, expected) in [(0.0_f64, 1050.0), (0.3, 1000.0 + 50.0 * 90.0 / 365.0)] {
        let ctx = market(as_of, 0.0, 1.0, 0.2)
            .insert(
                DiscountCurve::builder("REFERENCE")
                    .base_date(as_of)
                    .knots([(0.0, 1.0), (2.0, (-reference_rate * 2.0).exp())])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("reference discount"),
            )
            .expect("insert market curve");
        let actual = bond.value(&ctx, as_of).expect("make-whole call").amount();
        assert!(
            (actual - expected).abs() < 1e-8,
            "{reference_rate}: {actual} vs {expected}"
        );
    }
}

#[test]
fn production_convertible_volatility_override_drives_price_and_greeks() {
    let as_of = date!(2025 - 01 - 01);
    let bond = create_standard_convertible();
    let mut overridden = bond.clone();
    overridden
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.4);
    let reference_market = market(as_of, 0.03, 90.0, 0.4);
    let inactive_market = market(as_of, 0.03, 90.0, 0.1);
    let reference = bond
        .greeks(&reference_market, as_of)
        .expect("reference Greeks");
    let actual = overridden
        .greeks(&inactive_market, as_of)
        .expect("override Greeks");
    assert!((actual.price - reference.price).abs() < 1e-9);
    assert!((actual.vega - reference.vega).abs() < 1e-9);
    assert!(actual.vega > 0.0);
}

#[test]
fn production_convertible_cross_gamma_follows_scalar_and_override_volatility() {
    let as_of = date!(2025 - 01 - 01);
    let bond = create_standard_convertible();
    let corner = |spot_sign: f64, vol_sign: f64| {
        bond.value(
            &market(
                as_of,
                0.03,
                90.0 * (1.0 + spot_sign * 0.01),
                0.4 + vol_sign * 0.01,
            ),
            as_of,
        )
        .expect("independent cross corner")
        .amount()
    };
    // Both moves are one percentage point, so the mixed stencil divides by 4.
    let expected =
        (corner(1.0, 1.0) - corner(1.0, -1.0) - corner(-1.0, 1.0) + corner(-1.0, -1.0)) / 4.0;
    assert!(expected.abs() > 1e-8);
    for use_override in [false, true] {
        let mut trial = bond.clone();
        if use_override {
            trial
                .instrument_pricing_overrides
                .market_quotes
                .implied_volatility = Some(0.4);
        }
        let ctx = market(as_of, 0.03, 90.0, if use_override { 0.1 } else { 0.4 });
        let result = trial
            .price_with_metrics(
                &ctx,
                as_of,
                &[MetricId::CrossGammaSpotVol],
                PricingOptions::default(),
            )
            .expect("cross gamma");
        let actual = result.measures["cross_gamma_spot_vol"];
        assert!(
            (actual - expected).abs() < 1e-8,
            "override={use_override}: {actual} vs {expected}"
        );
    }
}

#[test]
fn production_convertible_cross_credit_requires_replayable_issuer_curve() {
    let as_of = date!(2025 - 01 - 01);
    let mut bond = create_standard_convertible();
    bond.credit_curve_id = Some("CREDIT".into());
    bond.recovery_rate = Some(0.4);
    let market = market(as_of, 0.03, 90.0, 0.4)
        .insert(
            HazardCurve::flat(
                "CREDIT",
                as_of,
                0.05,
                0.4,
                finstack_quant_core::dates::DayCount::Act365F,
            )
            .unwrap(),
        )
        .expect("insert market curve");
    let error = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::CrossGammaCreditVol],
            PricingOptions::default(),
        )
        .unwrap_err();
    assert!(error.to_string().contains("lossless calibration recipe"));
}

#[test]
fn production_convertible_surface_uses_conversion_strike() {
    let as_of = date!(2025 - 01 - 01);
    let bond = create_standard_convertible();
    let reference = market(as_of, 0.03, 80.0, 0.4);
    let surface = MarketContext::new()
        .insert(
            reference
                .get_discount("USD-OIS")
                .expect("discount")
                .as_ref()
                .clone(),
        )
        .expect("insert market curve")
        .insert_price("AAPL", MarketScalar::unitless(80.0).expect("valid scalar"))
        .insert_price(
            "AAPL-DIVYIELD",
            MarketScalar::unitless(0.0).expect("valid scalar"),
        )
        .insert_surface(
            VolSurface::builder("AAPL-VOL")
                .secondary_axis(VolSurfaceAxis::Strike)
                .quote_type(VolQuoteType::BlackLognormal)
                .interpolation_mode(VolInterpolationMode::Vol)
                .expiries(&[1.0, 6.0])
                .secondary_values(&[80.0, 100.0])
                .row(&[0.1, 0.4])
                .row(&[0.1, 0.4])
                .build()
                .expect("smile"),
        );
    let expected = bond
        .value(&reference, as_of)
        .expect("scalar price")
        .amount();
    let actual = bond.value(&surface, as_of).expect("surface price").amount();
    assert!((actual - expected).abs() < 1e-9, "{actual} vs {expected}");
}

fn simple_quarterly_forward_curve(
    id: &str,
    base: Date,
    pillar_dates: &[Date],
    simple_rate: f64,
) -> ForwardCurve {
    use finstack_quant_core::dates::{DayCountContext, Tenor};
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    let mut knots = vec![(0.0, 1.0)];
    let mut factor = 1.0;
    let mut prev = base;
    for &next in pillar_dates {
        let accrual = DayCount::Act360
            .year_fraction(prev, next, DayCountContext::default())
            .expect("accrual");
        factor /= 1.0 + simple_rate * accrual;
        let t = DayCount::Act360
            .year_fraction(base, next, DayCountContext::default())
            .expect("pillar time");
        knots.push((t, factor));
        prev = next;
    }
    ForwardCurve::builder(id)
        .base_date(base)
        .day_count(DayCount::Act360)
        .index_tenor(Tenor::quarterly())
        .knots(knots)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("forward")
}

#[test]
fn production_convertible_floating_coupons_use_the_forward_curve() {
    let as_of = date!(2025 - 01 - 01);
    let mut bond = create_floating_convertible();
    let finstack_quant_valuations_fixed_income::bond::CashflowSpec::Floating(floating) =
        &mut bond.cashflow_spec
    else {
        panic!("floating coupon");
    };
    floating.rate_spec.reset_lag_days = 0;
    let ctx = market(as_of, 0.0, 0.001, 0.2)
        .insert(simple_quarterly_forward_curve(
            "USD-SOFR-3M",
            as_of,
            &[
                date!(2025 - 04 - 01),
                date!(2025 - 07 - 01),
                date!(2025 - 10 - 01),
                date!(2026 - 01 - 01),
            ],
            0.04,
        ))
        .expect("insert market curve");
    // Log-linear projection across quarter-length pillars. The Jan 2 and Apr 1
    // fixings cover Jan 6–Apr 7 and Apr 3–Jul 3 respectively. The last deposit
    // runs Oct 3–Jan 5, two days longer than the coupon it sets.
    let growth =
        |pillar_days: f64, days: f64| (1.0 + 0.04 * pillar_days / 360.0).powf(days / pillar_days);
    let first = (growth(90.0, 85.0) * growth(91.0, 6.0) - 1.0) * 90.0 / 91.0;
    let second = growth(91.0, 89.0) * growth(92.0, 2.0) - 1.0;
    let third = 0.04 * 92.0 / 360.0;
    let fourth = (growth(92.0, 94.0) - 1.0) * 92.0 / 94.0;
    let expected = 1000.0 * (1.0 + first + second + third + fourth);
    let actual = bond
        .value(&ctx, as_of)
        .expect("project floating coupons")
        .amount();
    assert!((actual - expected).abs() < 1e-8, "{actual} vs {expected}");
}

#[test]
fn production_convertible_seasoned_floater_uses_fixings_and_current_accrual() {
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    let as_of = date!(2025 - 04 - 02);
    let mut bond = create_floating_convertible();
    let finstack_quant_valuations_fixed_income::bond::CashflowSpec::Floating(floating) =
        &mut bond.cashflow_spec
    else {
        panic!("floating coupon");
    };
    floating.rate_spec.reset_lag_days = 0;
    let ctx = market(as_of, 0.0, 0.001, 0.2)
        .insert(simple_quarterly_forward_curve(
            "USD-SOFR-3M",
            as_of,
            &[
                date!(2025 - 07 - 01),
                date!(2025 - 10 - 01),
                date!(2026 - 01 - 01),
            ],
            0.07,
        ))
        .expect("insert market curve");
    assert!(
        bond.value(&ctx, as_of).is_err(),
        "past fixings must be supplied"
    );
    let ctx = ctx.insert_series(
        ScalarTimeSeries::new(
            "FIXING:USD-SOFR-3M",
            vec![(date!(2025 - 01 - 02), 0.03), (date!(2025 - 04 - 01), 0.05)],
            None,
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .expect("fixings"),
    );
    let result = bond
        .price_with_metrics(&ctx, as_of, &[MetricId::Accrued], PricingOptions::default())
        .expect("seasoned floater");
    // The July deposit and coupon both cover 92 days. The October fixing quotes
    // a 94-day deposit projected from the 92-day terminal pillar.
    let fourth = ((1.0_f64 + 0.07 * 92.0 / 360.0).powf(94.0 / 92.0) - 1.0) * 92.0 / 94.0;
    let expected = 1000.0 * (1.0 + 0.05 * 91.0 / 360.0 + 0.07 * 92.0 / 360.0 + fourth);
    assert!(
        (result.value.amount() - expected).abs() < 1e-8,
        "{} vs {expected}",
        result.value.amount()
    );
    assert!((result.measures["accrued"] - 1000.0 * 0.05 / 360.0).abs() < 1e-10);
}

#[test]
fn production_convertible_bond_floor_uses_fractional_recovery_of_principal() {
    let as_of = date!(2025 - 01 - 01);
    let mut bond = create_standard_convertible();
    bond.cashflow_spec = finstack_quant_valuations_fixed_income::bond::CashflowSpec::default();
    bond.maturity = as_of + time::Duration::days(198);
    bond.credit_curve_id = Some("CREDIT".into());
    bond.recovery_rate = Some(0.4);
    bond.metric_pricing_overrides = bond.metric_pricing_overrides.with_rate_bump_bp(1.0);
    // 5% hazard over the 3% risk-free curve: the zero-recovery risky rate is 8%.
    let ctx = market(as_of, 0.03, 0.001, 0.2)
        .insert(
            HazardCurve::flat(
                "CREDIT",
                as_of,
                0.05,
                0.0,
                finstack_quant_core::dates::DayCount::Act365F,
            )
            .expect("issuer hazard"),
        )
        .expect("insert market curve");
    let result = bond
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::BondFloor, MetricId::Dv01],
            PricingOptions::default(),
        )
        .expect("floor metric");
    let years = (bond.maturity - as_of).whole_days() as f64 / 365.0;
    let analytic = |rate: f64| {
        let combined = rate + 0.05;
        1000.0
            * ((-combined * years).exp()
                + 0.4 * 0.05 / combined * (1.0 - (-combined * years).exp()))
    };
    let expected = analytic(0.03);
    assert!((result.value.amount() - expected).abs() < 1e-8);
    assert!((result.measures["bond_floor"] - expected).abs() < 1e-8);
    let expected_dv01 = 0.5 * (analytic(0.0301) - analytic(0.0299));
    assert!(
        (result.measures["dv01"] - expected_dv01).abs() < 1e-8,
        "full parallel rate risk {} vs {expected_dv01}",
        result.measures["dv01"]
    );
}

#[test]
fn production_convertible_credit_curve_is_a_hazard_dependency() {
    let mut bond = create_standard_convertible();
    bond.credit_curve_id = Some("CREDIT".into());
    bond.recovery_rate = Some(0.4);
    let deps = bond.market_dependencies().expect("dependencies");
    assert!(
        deps.curves
            .credit_curves
            .iter()
            .any(|id| id.as_str() == "CREDIT")
    );
    assert!(
        !deps
            .curves
            .discount_curves
            .iter()
            .any(|id| id.as_str() == "CREDIT")
    );
}

#[test]
fn production_convertible_mandatory_parity_uses_variable_delivery() {
    let mut bond = create_standard_convertible();
    bond.conversion.policy = ConversionPolicy::MandatoryVariable {
        conversion_date: bond.maturity,
        lower_conversion_price: 80.0,
        upper_conversion_price: 120.0,
    };
    for (spot, expected) in [(40.0, 0.5), (90.0, 1.0), (180.0, 1.5)] {
        let actual = bond
            .parity(&market(date!(2025 - 01 - 01), 0.03, spot, 0.2))
            .expect("parity");
        assert!(
            (actual - expected).abs() < 1e-12,
            "{spot}: {actual} vs {expected}"
        );
    }
}

#[test]
fn production_convertible_implied_vol_uses_a_valid_lattice_bracket() {
    let as_of = date!(2025 - 01 - 01);
    for volatility in [0.1, 0.8] {
        let mut bond = create_standard_convertible();
        bond.cashflow_spec = finstack_quant_valuations_fixed_income::bond::CashflowSpec::default();
        let ctx = market(as_of, 0.05, 90.0, volatility);
        let target = bond.value(&ctx, as_of).expect("target PV").amount();
        bond.instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = Some(target / 10.0);
        let result = bond
            .price_with_metrics(
                &ctx,
                as_of,
                &[MetricId::ImpliedVol],
                PricingOptions::default(),
            )
            .expect("implied volatility with nonzero drift");
        assert!((result.measures["implied_vol"] - volatility).abs() < 1e-6);
    }
}

#[test]
fn production_convertible_implied_vol_preserves_selected_engine() {
    use finstack_quant_valuations_core::pricer::{
        InstrumentType, ModelKey, Pricer, PricerKey, PricerRegistry, PricingError,
        PricingErrorContext, expect_inst,
    };
    use finstack_quant_valuations_core::results::ValuationResult;
    struct SelectedTree;
    impl Pricer for SelectedTree {
        fn key(&self) -> PricerKey {
            PricerKey::new(InstrumentType::Convertible, ModelKey::Tree)
        }
        fn price_dyn(
            &self,
            instrument: &dyn Instrument,
            market: &MarketContext,
            as_of: Date,
        ) -> Result<ValuationResult, PricingError> {
            let bond = expect_inst::<
                finstack_quant_valuations_fixed_income::convertible::ConvertibleBond,
            >(instrument, InstrumentType::Convertible)?;
            let value = price_convertible_bond(&with_tree_steps(bond, 17), market, as_of).map_err(
                |error| {
                    PricingError::model_failure_with_context(
                        error.to_string(),
                        PricingErrorContext::default(),
                    )
                },
            )?;
            Ok(ValuationResult::stamped(bond.id(), as_of, value))
        }
    }
    let as_of = date!(2025 - 01 - 01);
    let mut bond = create_standard_convertible();
    bond.cashflow_spec = finstack_quant_valuations_fixed_income::bond::CashflowSpec::default();
    let ctx = market(as_of, 0.0, 90.0, 0.4);
    let target = price_convertible_bond(&with_tree_steps(&bond, 17), &ctx, as_of)
        .expect("selected target")
        .amount();
    bond.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(target / 10.0);
    let mut registry = PricerRegistry::new();
    registry
        .register(SelectedTree)
        .expect("register selected engine");
    let result = registry
        .price_with_metrics(
            &bond,
            ModelKey::Tree,
            &ctx,
            as_of,
            &[MetricId::ImpliedVol],
            PricingOptions::default(),
        )
        .expect("selected engine inversion");
    assert!(
        (result.measures["implied_vol"] - 0.4).abs() < 1e-6,
        "inversion switched engines: {}",
        result.measures["implied_vol"]
    );
}

#[test]
fn production_convertible_implied_vol_is_independent_of_trade_scale() {
    let as_of = date!(2025 - 01 - 01);
    for notional in [1_000.0, 1_000_000.0, 1_000_000_000.0] {
        let mut bond = create_standard_convertible();
        bond.cashflow_spec = finstack_quant_valuations_fixed_income::bond::CashflowSpec::default();
        bond.notional = finstack_quant_core::money::Money::new(notional, bond.notional.currency())
            .expect("notional");
        bond.conversion.ratio = Some(notional / 100.0);
        let ctx = market(as_of, 0.05, 90.0, 0.4);
        let target = bond.value(&ctx, as_of).expect("scaled PV").amount();
        bond.instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = Some(100.0 * target / notional);
        let result = bond
            .price_with_metrics(
                &ctx,
                as_of,
                &[MetricId::ImpliedVol],
                PricingOptions::default(),
            )
            .expect("scaled implied volatility");
        assert!((result.measures["implied_vol"] - 0.4).abs() < 1e-6);
    }
}

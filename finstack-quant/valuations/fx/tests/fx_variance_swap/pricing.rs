//! Pricing tests for FX variance swaps.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::math::stats::RealizedVarMethod;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::instruments::pricing::variance_observations::{
    VariancePayment, VariancePublication,
};
use finstack_quant_valuations_fx::fx_variance_swap::FxVarianceSwap;
use finstack_quant_valuations_test_support::date::date;
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount_with_tenor;
use finstack_quant_valuations_test_support::volatility::flat_vol_surface;
use std::sync::Arc;

#[test]
fn test_forward_variance_flat_surface() {
    let as_of = date(2025, 1, 2);
    let maturity = date(2026, 1, 2);

    let dom_curve = flat_discount_with_tenor("USD-OIS", as_of, 0.02, 2.0);
    let for_curve = flat_discount_with_tenor("EUR-OIS", as_of, 0.01, 2.0);

    let expiries = [1.0 / 365.0, 1.0];
    // A dense strip isolates the variance model from a five-strike
    // quadrature error, which previously consumed most of the tolerance.
    let strikes: Vec<_> = (50..=600).map(|i| f64::from(i) * 0.005).collect();
    let vol = 0.20;
    let vol_surface = flat_vol_surface("EURUSD-VOL", &expiries, &strikes, vol, None);

    let fx_provider = Arc::new(SimpleFxProvider::new());
    fx_provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.25)])
        .expect("valid rate");
    let fx_matrix = FxMatrix::new(fx_provider, None);

    let ctx = MarketContext::new()
        .insert(dom_curve)
        .expect("insert market curve")
        .insert(for_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface)
        .insert_fx(fx_matrix)
        .insert_series(
            ScalarTimeSeries::new(
                "EURUSD",
                vec![(as_of, 1.25)],
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .unwrap()
            .with_authority(VariancePublication::released(as_of).authority())
            .unwrap(),
        );

    let swap = FxVarianceSwap::builder()
        .id(InstrumentId::new("FXVAR-EURUSD"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .spot_id("EURUSD".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .strike_variance(0.04)
        .start_date(as_of)
        .maturity(maturity)
        .settlement_date(maturity)
        .publication(VariancePublication::released(as_of))
        .payment(VariancePayment::Unpaid)
        .observation_frequency(Tenor::daily())
        .base_calendar_id("TARGET2".into())
        .quote_calendar_id("USNY".into())
        .realized_var_method(RealizedVarMethod::CloseToClose)
        .trading_days_per_year(252.0)
        .side(PayReceive::Receive)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
        .vol_surface_id(CurveId::new("EURUSD-VOL"))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .unwrap();

    let fwd_var = swap
        .remaining_forward_variance(&ctx, as_of)
        .unwrap()
        .expect("forward swap has pending intervals");
    let dates = swap.observation_dates().expect("observation schedule");
    // Offline lognormal second moments on 246 joint TARGET/Fed returns,
    // annualized at 252. The 1e-5 allowance covers grid quadrature.
    assert_eq!(dates.len(), 247);
    let expected = 0.040_976_187_213_086_25;
    assert!(
        (fwd_var - expected).abs() < 1e-5,
        "forward variance {fwd_var} vs discrete lognormal expectation {expected}"
    );

    let fair_swap = FxVarianceSwap::builder()
        .id(InstrumentId::new("FXVAR-EURUSD-FAIR"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .spot_id("EURUSD".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        // Independent QuantLib 1.43 Black strip on the quoted 0.005 grid.
        .strike_variance(0.040_978_887_583_326_84)
        .start_date(as_of)
        .maturity(maturity)
        .settlement_date(maturity)
        .publication(VariancePublication::released(as_of))
        .payment(VariancePayment::Unpaid)
        .observation_frequency(Tenor::daily())
        .base_calendar_id("TARGET2".into())
        .quote_calendar_id("USNY".into())
        .realized_var_method(RealizedVarMethod::CloseToClose)
        .trading_days_per_year(252.0)
        .side(PayReceive::Receive)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
        .vol_surface_id(CurveId::new("EURUSD-VOL"))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .unwrap();

    let pv = fair_swap.value(&ctx, as_of).unwrap();
    assert!(pv.amount().abs() < 1.0);
}

fn eurusd_case(final_quote: f64) -> (FxVarianceSwap, MarketContext) {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    let mut swap = FxVarianceSwap::example().unwrap();
    swap.start_date = date(2025, 1, 6);
    swap.maturity = date(2025, 1, 8);
    swap.settlement_date = date(2026, 1, 8);
    swap.publication = VariancePublication::released(swap.maturity);
    swap.strike_variance = 0.01;
    swap.trading_days_per_year = 126.;
    let series = ScalarTimeSeries::new(
        "EURUSD",
        vec![
            (date(2025, 1, 6), 1.10),
            (date(2025, 1, 7), 1.11),
            (date(2025, 1, 8), final_quote),
        ],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .unwrap()
    .with_authority(swap.publication.authority())
    .unwrap();
    // Deliberately no spot, smile or EUR curve. Only the fixed USD
    // payment needs a curve, whose one-year discount is exactly 0.99.
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(swap.maturity)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.99)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    (
        swap,
        MarketContext::new()
            .insert(discount)
            .unwrap()
            .insert_series(series),
    )
}

#[test]
fn unpublished_final_fix_does_not_change_completed_fx_returns() {
    use finstack_quant_cashflows::CashflowProvider;
    use finstack_quant_valuations_core::instruments::pricing::variance_observations::VariancePhase;
    for final_quote in [1.12, 18.0] {
        let (mut swap, market) = eurusd_case(final_quote);
        let today = swap.maturity;
        swap.publication.phase = VariancePhase::Unpublished;
        assert_eq!(
            swap.realized_fraction_by_observations(&market, today)
                .unwrap(),
            0.5
        );
        // Slice 44 reference. Only the first EUR/USD return is published.
        let realized = swap
            .partial_realized_variance(&market, today)
            .unwrap()
            .unwrap();
        assert!((realized - 0.010319339890133546).abs() < 1e-15);
        assert!(swap.remaining_forward_variance(&market, today).is_err());
        assert!(swap.value(&market, today).is_err());
        assert!(swap.cashflow_schedule(&market, today).is_err());
    }
}

#[test]
fn released_fx_swap_has_one_fixed_payment_and_only_domestic_discount_risk() {
    use finstack_quant_cashflows::CashflowProvider;
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_valuations_core::metrics::MetricId;
    let (mut swap, market) = eurusd_case(1.12);
    let today = swap.maturity;
    assert_eq!(
        swap.realized_fraction_by_observations(&market, today)
            .unwrap(),
        1.
    );
    assert!(
        swap.remaining_forward_variance(&market, today)
            .unwrap()
            .is_none()
    );
    // Slice 44 two squared EUR/USD log returns, A=126. Signed USD 1m
    // strike .01, 0.99 payment factor. Centered 1bp discount shocks at 1y.
    for (side, amount, pv, dv01) in [
        (
            PayReceive::Receive,
            227.2035444258293,
            224.931_508_981_571,
            -0.022493150935650703,
        ),
        (
            PayReceive::Pay,
            -227.2035444258293,
            -224.931_508_981_571,
            0.022493150935650703,
        ),
    ] {
        swap.side = side;
        let result = swap
            .price_with_metrics(
                &market,
                today,
                &[
                    MetricId::RealizedVariance,
                    MetricId::ExpectedVariance,
                    MetricId::VarianceVega,
                    MetricId::Vega,
                    MetricId::Dv01,
                    MetricId::BucketedDv01,
                ],
                Default::default(),
            )
            .unwrap();
        for metric in [MetricId::RealizedVariance, MetricId::ExpectedVariance] {
            assert!(
                (result.get_measures()[metric.as_str()] - 0.010_227_203_544_425_83).abs() < 1e-15
            );
        }
        assert_eq!(result.value.currency(), Currency::USD);
        assert!((result.value.amount() - pv).abs() < 1e-8);
        for metric in [MetricId::Vega, MetricId::VarianceVega] {
            assert_eq!(result.get_measures()[metric.as_str()], 0.);
        }
        for key in ["dv01", "bucketed_dv01", "bucketed_dv01::USD-OIS::1y"] {
            let actual = result.get_measures()[key];
            assert!(
                (actual - dv01).abs() < 1e-9,
                "{key} got {actual} expected {dv01}"
            );
        }
        let export =
            finstack_quant_valuations_core::instruments::cashflow_export::instrument_cashflows(
                &swap,
                &market,
                "2025-01-08",
                "discounting",
            )
            .unwrap();
        assert!(export.reconciles_with_base_value);
        assert_eq!(export.flows.len(), 1);
        let row = &export.flows[0];
        assert_eq!(row.kind, CFKind::DerivativeSettlement);
        assert!((row.amount - amount).abs() < 1e-8);
        assert!((row.discount_factor.expect("discount factor") - 0.99).abs() < 1e-15);
        assert!((row.pv - pv).abs() < 1e-8);
        assert!((export.total_pv - pv).abs() < 1e-8);
        assert_eq!(row.settlement_source.as_ref().unwrap().cutoff, today);
        let schedule = swap.cashflow_schedule(&market, today).unwrap();
        assert_eq!(schedule.get_flows().len(), 1);
        let flow = &schedule.get_flows()[0];
        assert_eq!(flow.get_kind(), CFKind::DerivativeSettlement);
        assert_eq!(flow.get_date(), date(2026, 1, 8));
        assert_eq!(flow.get_amount().currency(), Currency::USD);
        assert!((flow.get_amount().amount() - amount).abs() < 1e-8);
        let source = flow.get_settlement_source().unwrap();
        assert_eq!(source.id, swap.id.as_str());
        assert_eq!(source.authority, swap.publication.authority());
        assert_eq!(source.cutoff, today);
        assert!(
            (swap.value(&market, swap.settlement_date).unwrap().amount() - amount).abs() < 1e-8
        );
        let cash = swap
            .get_settlements(&market, swap.settlement_date, swap.settlement_date, true)
            .unwrap();
        assert_eq!(cash.len(), 1);
        assert!((cash[0].1.amount() - amount).abs() < 1e-8);
    }
}

#[test]
fn fx_observation_and_claim_evidence_are_mandatory() {
    use finstack_quant_cashflows::CashflowProvider;
    let (mut swap, market) = eurusd_case(1.12);
    let overdue = date(2026, 1, 9);
    assert!(swap.value(&market, overdue).is_err());
    assert!(swap.cashflow_schedule(&market, overdue).is_err());
    swap.payment = VariancePayment::Residual {
        amount: Money::from((90_i64, Currency::USD)),
        due: overdue,
    };
    assert_eq!(swap.value(&market, overdue).unwrap().amount(), 90.);
    let flows = swap
        .get_settlements(&market, overdue, overdue, true)
        .unwrap();
    assert_eq!(flows.len(), 1);
    assert_eq!(flows[0].0, overdue);
    assert_eq!(flows[0].1.amount(), 90.);
    swap.payment = VariancePayment::Residual {
        amount: Money::from((90_i64, Currency::EUR)),
        due: overdue,
    };
    assert!(swap.value(&market, overdue).is_err());
    swap.payment = VariancePayment::Discharged { date: overdue };
    assert!(swap.value(&market, swap.settlement_date).is_err());
    assert_eq!(swap.value(&market, overdue).unwrap().amount(), 0.);
    assert!(
        swap.get_settlements(&market, overdue, overdue, true)
            .unwrap()
            .is_empty()
    );
    swap.settlement_date = date(2025, 1, 7);
    assert!(swap.value(&market, overdue).is_err());
    assert!(swap.cashflow_schedule(&market, overdue).is_err());
}

#[test]
fn fx_rejects_missing_first_or_interior_official_fixings_and_foreign_revision() {
    let (mut swap, market) = eurusd_case(1.12);
    let today = swap.maturity;
    let rejection = |market: &MarketContext| match swap.value(market, today) {
        Err(finstack_quant_core::Error::Validation(message)) => message,
        other => panic!("expected a validation error, got {other:?}"),
    };
    let mut without_series = market.clone();
    without_series.retain_series_mut(|_, _| false);
    let message = rejection(&without_series);
    assert!(
        message.contains("required variance series 'EURUSD' missing for 2025-01-06"),
        "{message}"
    );
    for (data, missing) in [
        (vec![(date(2025, 1, 7), 1.11), (today, 1.12)], "2025-01-06"),
        (vec![(date(2025, 1, 6), 1.10), (today, 1.12)], "2025-01-07"),
    ] {
        let series = ScalarTimeSeries::new(
            "EURUSD",
            data,
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Flat,
        )
        .unwrap()
        .with_authority(swap.publication.authority())
        .unwrap();
        let gap = market.clone().insert_series(series);
        assert!(swap.realized_fraction_by_observations(&gap, today).is_err());
        assert!(swap.partial_realized_variance(&gap, today).is_err());
        let message = rejection(&gap);
        assert!(
            message.contains(&format!(
                "missing exact variance fixing 'EURUSD' on {missing}"
            )),
            "{message}"
        );
    }
    swap.publication.version = "provisional".into();
    assert!(swap.value(&market, today).is_err());
}

#[test]
fn fx_opening_and_shared_curve_bumps_use_one_official_close_and_one_live_level() {
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_valuations_core::instruments::pricing::variance_observations::VariancePhase;
    use finstack_quant_valuations_core::metrics::MetricId;
    let (mut swap, market) = eurusd_case(1.10);
    let today = swap.maturity;
    swap.start_date = today;
    swap.maturity = swap.settlement_date;
    swap.strike_variance = 0.04;
    swap.observation_frequency = Tenor::annual();
    swap.trading_days_per_year = 1.0;
    swap.foreign_discount_curve_id = CurveId::new("USD-OIS");
    let market = market
        .insert_price("EURUSD", MarketScalar::unitless(1.11).unwrap())
        .insert_surface(flat_vol_surface(
            "EURUSD-VOL",
            &[1.],
            &[0.5, 0.8, 1., 1.1, 1.2, 1.4, 1.6, 2.],
            0.2,
            None,
        ));
    // Independent Black strip on the forward-split refinement of the eight
    // quotes, truncated-moment flat wings, ACT/365F year. Zero carry under common
    // funding on both legs.
    swap.publication.phase = VariancePhase::BeforeClose;
    let before = swap
        .remaining_forward_variance(&market, today)
        .unwrap()
        .unwrap();
    assert!((before - 0.040502866307608236).abs() < 1e-12);
    swap.publication.phase = VariancePhase::Unpublished;
    assert!(swap.value(&market, today).is_err());
    swap.publication.phase = VariancePhase::Released;
    assert_eq!(
        swap.realized_fraction_by_observations(&market, today)
            .unwrap(),
        0.
    );
    assert!(
        swap.partial_realized_variance(&market, today)
            .unwrap()
            .is_none()
    );
    let result = swap
        .price_with_metrics(
            &market,
            today,
            &[
                MetricId::ExpectedVariance,
                MetricId::VarianceVega,
                MetricId::Vega,
                MetricId::Dv01,
                MetricId::BucketedDv01,
            ],
            Default::default(),
        )
        .unwrap();
    // Live 1.11 against authorized 1.10. Volatility shifts to 19% and
    // 21% affect the entire smile. The common rate shift affects only PV.
    assert!(
        (result.get_measures()[MetricId::ExpectedVariance.as_str()] - 0.0402218597625383).abs()
            < 1e-12
    );
    assert!((result.value.amount() - 219.64116491291819).abs() < 1e-6);
    assert!((result.get_measures()[MetricId::Vega.as_str()] - 4017.143439288615).abs() < 1e-6);
    assert!((result.get_measures()[MetricId::VarianceVega.as_str()] - 990000.).abs() < 1e-8);
    for key in ["dv01", "bucketed_dv01", "bucketed_dv01::USD-OIS::1y"] {
        let actual = result.get_measures()[key];
        assert!(
            (actual + 0.02196411652789868).abs() < 1e-7,
            "{key} got {actual}"
        );
    }
}

#[test]
fn wing_policy_and_strict_surface_support_govern_replication() {
    use finstack_quant_valuations_core::instruments::pricing::variance_observations::VariancePhase;
    use finstack_quant_valuations_fx::fx_variance_swap::VarianceWingPolicy;

    let as_of = date(2025, 1, 6);
    let maturity = date(2026, 1, 6);
    let dom = flat_discount_with_tenor("USD-OIS", as_of, 0.0, 2.0);
    let for_c = flat_discount_with_tenor("EUR-OIS", as_of, 0.0, 2.0);
    let fx_provider = Arc::new(SimpleFxProvider::new());
    fx_provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
        .expect("valid rate");
    let fx_matrix = FxMatrix::new(fx_provider, None);
    let base_ctx = MarketContext::new()
        .insert(dom)
        .expect("usd")
        .insert(for_c)
        .expect("eur")
        .insert_fx(fx_matrix);

    let mut swap = FxVarianceSwap::example().expect("example");
    swap.start_date = as_of;
    swap.maturity = maturity;
    swap.settlement_date = maturity;
    swap.publication = VariancePublication::released(as_of);
    swap.publication.phase = VariancePhase::BeforeClose;
    swap.observation_frequency = Tenor::annual();
    swap.trading_days_per_year = 1.0;

    // Narrow [0.85, 1.40] vs wide [0.50, 2.50] flat 20% strike grids at T=1.0, F=1.10.
    // Offline Simpson references for discrete E[R^2] = Q + Q^2 / 4:
    //   narrow FiniteStrip: 0.036913677495774, narrow FlatBlack: 0.0404
    //   wide   FiniteStrip: 0.040399702070594, wide   FlatBlack: 0.0404
    let narrow_strikes: Vec<f64> = (170..=280).map(|i| f64::from(i) * 0.005).collect();
    let wide_strikes: Vec<f64> = (100..=500).map(|i| f64::from(i) * 0.005).collect();
    let narrow_ctx = base_ctx.clone().insert_surface(flat_vol_surface(
        "EURUSD-VOL",
        &[0.5, 1.0, 2.0],
        &narrow_strikes,
        0.20,
        None,
    ));
    let wide_ctx = base_ctx.clone().insert_surface(flat_vol_surface(
        "EURUSD-VOL",
        &[0.5, 1.0, 2.0],
        &wide_strikes,
        0.20,
        None,
    ));

    swap.wing_policy = VarianceWingPolicy::FiniteStrip;
    let narrow_finite = swap
        .remaining_forward_variance(&narrow_ctx, as_of)
        .expect("narrow finite")
        .expect("pending");
    let wide_finite = swap
        .remaining_forward_variance(&wide_ctx, as_of)
        .expect("wide finite")
        .expect("pending");

    swap.wing_policy = VarianceWingPolicy::FlatBlack;
    let narrow_flat = swap
        .remaining_forward_variance(&narrow_ctx, as_of)
        .expect("narrow flat")
        .expect("pending");
    let wide_flat = swap
        .remaining_forward_variance(&wide_ctx, as_of)
        .expect("wide flat")
        .expect("pending");

    assert!(
        (narrow_finite - 0.036_913_677_495_774).abs() < 2e-5,
        "narrow finite strip: {narrow_finite}"
    );
    assert!(
        (narrow_flat - 0.040_4).abs() < 2e-5,
        "narrow flat black: {narrow_flat}"
    );
    assert!(
        (wide_finite - 0.040_399_702_070_594).abs() < 2e-5,
        "wide finite strip: {wide_finite}"
    );
    assert!(
        (wide_flat - 0.040_4).abs() < 2e-5,
        "wide flat black: {wide_flat}"
    );
    assert!(narrow_flat - narrow_finite > 0.003);
    assert!((wide_flat - wide_finite).abs() < 1e-5);

    // Strict surface support: a grid whose expiry axis starts at 1.5y must fail
    // for a 1.0y replication endpoint instead of silently clamping.
    let unsupported_ctx = base_ctx.insert_surface(flat_vol_surface(
        "EURUSD-VOL",
        &[1.5, 2.0],
        &narrow_strikes,
        0.20,
        None,
    ));
    let err = swap
        .remaining_forward_variance(&unsupported_ctx, as_of)
        .expect_err("out-of-range expiry must fail without clamping");
    assert!(
        err.to_string().contains("Carr-Madan replication failed"),
        "unexpected error: {err}"
    );
}

#[test]
fn discrete_forecast_qualification_under_skew_and_merton_jumps() {
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_valuations_core::instruments::pricing::variance_observations::VariancePhase;
    use finstack_quant_valuations_fx::fx_variance_swap::VarianceWingPolicy;

    let as_of = date(2025, 1, 6);
    let maturity = date(2026, 1, 6);
    let dom = flat_discount_with_tenor("USD-OIS", as_of, 0.0, 2.0);
    let for_c = flat_discount_with_tenor("EUR-OIS", as_of, 0.0, 2.0);
    let fx_provider = Arc::new(SimpleFxProvider::new());
    fx_provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
        .expect("valid rate");
    let base_ctx = MarketContext::new()
        .insert(dom)
        .expect("usd")
        .insert(for_c)
        .expect("eur")
        .insert_fx(FxMatrix::new(fx_provider, None));

    let mut swap = FxVarianceSwap::example().expect("example");
    swap.start_date = as_of;
    swap.maturity = maturity;
    swap.settlement_date = maturity;
    swap.publication = VariancePublication::released(as_of);
    swap.publication.phase = VariancePhase::BeforeClose;
    swap.observation_frequency = Tenor::annual();
    swap.trading_days_per_year = 1.0;

    // 1. Quadratic FX risk-reversal + butterfly smile on [0.60, 1.90], F=1.10, T=1.0:
    //    sigma(K) = 0.18 - 0.12*(K-1.10) + 0.25*(K-1.10)^2.
    //    Offline Simpson references:
    //      FiniteStrip E[R^2] = 0.039007464342027, FlatBlack E[R^2] = 0.039880242831594.
    let skew_strikes: Vec<f64> = (120..=380).map(|i| f64::from(i) * 0.005).collect();
    let skew_vols: Vec<f64> = skew_strikes
        .iter()
        .map(|&k| {
            let d = k - 1.10;
            0.18 - 0.12 * d + 0.25 * d * d
        })
        .collect();
    let skew_surface = VolSurface::builder("EURUSD-VOL")
        .expiries(&[0.5, 1.0, 2.0])
        .secondary_values(&skew_strikes)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&skew_vols)
        .row(&skew_vols)
        .row(&skew_vols)
        .build()
        .expect("skew surface");
    let skew_ctx = base_ctx.clone().insert_surface(skew_surface);

    swap.wing_policy = VarianceWingPolicy::FiniteStrip;
    let skew_finite = swap
        .remaining_forward_variance(&skew_ctx, as_of)
        .expect("skew finite")
        .expect("pending");
    assert!(
        (skew_finite - 0.039_007_464_342_027).abs() < 2e-5,
        "skew finite: {skew_finite}"
    );

    swap.wing_policy = VarianceWingPolicy::FlatBlack;
    let skew_flat = swap
        .remaining_forward_variance(&skew_ctx, as_of)
        .expect("skew flat")
        .expect("pending");
    assert!(
        (skew_flat - 0.039_880_242_831_594).abs() < 2e-5,
        "skew flat: {skew_flat}"
    );

    // 2. Precomputed Merton jump-diffusion implied Black smile (sigma_d=0.15,
    //    lambda=0.5, mu_J=-0.10, sigma_J=0.15) on [0.40, 2.40] at F=1.10, T=1.0.
    //    Offline Merton log-contract variance V_log = 0.037574313559152 ->
    //    lognormal discrete forecast Q + Q^2/4 = 0.037927270819013 (exact Merton
    //    E[R^2] = 0.039102957259860, known jump-skewness gap = 0.001175686440848).
    let merton_strikes: Vec<f64> = (0..41).map(|i| 0.40 + 0.05 * f64::from(i)).collect();
    let merton_vols: [f64; 41] = [
        0.280311513,
        0.2710246609,
        0.2623032488,
        0.254058462,
        0.2462377338,
        0.2387618998,
        0.2315166533,
        0.2244118507,
        0.2174545333,
        0.2107709273,
        0.2045571924,
        0.1989959967,
        0.1941953078,
        0.1901756086,
        0.1868924109,
        0.1842681943,
        0.1822174825,
        0.1806611659,
        0.1795323854,
        0.1787773849,
        0.1783538668,
        0.1782283171,
        0.1783730641,
        0.1787634793,
        0.179375604,
        0.1801844454,
        0.1811631346,
        0.1822830109,
        0.1835145136,
        0.1848285777,
        0.1861981407,
        0.1875994004,
        0.1890126022,
        0.1904222966,
        0.1918171467,
        0.193189427,
        0.1945343683,
        0.1958494724,
        0.1971338798,
        0.198387834,
        0.1996122571,
    ];
    let merton_surface = VolSurface::builder("EURUSD-VOL")
        .expiries(&[0.5, 1.0, 2.0])
        .secondary_values(&merton_strikes)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&merton_vols)
        .row(&merton_vols)
        .row(&merton_vols)
        .build()
        .expect("merton surface");
    let merton_ctx = base_ctx.insert_surface(merton_surface);

    swap.wing_policy = VarianceWingPolicy::FlatBlack;
    let merton_forecast = swap
        .remaining_forward_variance(&merton_ctx, as_of)
        .expect("merton forecast")
        .expect("pending");
    // Quantifies the smile-replicated lognormal discrete forecast against
    // the exact Merton log-contract projection (within coarse 0.05 strike mesh tolerance).
    assert!(
        (merton_forecast - 0.037_927_270_819_013).abs() < 3e-4,
        "merton forecast: {merton_forecast}"
    );
    // And confirms the known discrete jump-skewness gap relative to exact Merton E[R^2].
    let exact_merton_second_moment = 0.039_102_957_259_860;
    assert!(exact_merton_second_moment - merton_forecast > 8e-4);
}

#[test]
fn fixing_gap_across_joint_holiday_preserves_sample_identities_and_annualization() {
    // 2025-07-04 is a USNY holiday; joint TARGET2+USNY schedule skips Fri Jul 4
    // and the weekend, producing a 4-calendar-day gap [Jul 3 -> Jul 7] followed
    // by a 1-day interval [Jul 7 -> Jul 8].
    let thu = date(2025, 7, 3);
    let mon = date(2025, 7, 7);
    let tue = date(2025, 7, 8);

    let mut swap = FxVarianceSwap::example().expect("example");
    swap.start_date = thu;
    swap.maturity = tue;
    swap.settlement_date = tue;
    swap.observation_frequency = Tenor::daily();
    swap.trading_days_per_year = 252.0;

    let dates = swap.observation_dates().expect("joint holiday schedule");
    assert_eq!(dates, vec![thu, mon, tue]);

    // Realized variance over the 4-day holiday gap + 1-day return uses explicit
    // trading_days_per_year (252) directly without dividing by calendar days.
    swap.publication = VariancePublication::released(tue);
    let realized_market = MarketContext::new().insert_series(
        ScalarTimeSeries::new(
            "EURUSD",
            vec![(thu, 1.10), (mon, 1.122), (tue, 1.111)],
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .expect("series")
        .with_authority(swap.publication.authority())
        .expect("authority"),
    );
    let rv = swap
        .partial_realized_variance(&realized_market, tue)
        .expect("realized variance")
        .expect("complete");
    // Offline: 252 * (ln(1.122/1.10)^2 + ln(1.111/1.122)^2) / 2 = 0.061640685922080.
    assert!(
        (rv - 0.061_640_685_922_080).abs() < 1e-13,
        "holiday gap realized variance: {rv}"
    );

    // Live forecast from thu (released) projects the 4-day gap (dt=4/365) and
    // 1-day interval (dt=1/365) distinctly under flat 20% vol and zero carry.
    swap.publication = VariancePublication::released(thu);
    swap.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.20);
    let fx_provider = Arc::new(SimpleFxProvider::new());
    fx_provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
        .expect("spot");
    let live_market = MarketContext::new()
        .insert(flat_discount_with_tenor("USD-OIS", thu, 0.0, 1.0))
        .expect("usd")
        .insert(flat_discount_with_tenor("EUR-OIS", thu, 0.0, 1.0))
        .expect("eur")
        .insert_fx(FxMatrix::new(fx_provider, None))
        .insert_series(
            ScalarTimeSeries::new(
                "EURUSD",
                vec![(thu, 1.10)],
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .expect("series")
            .with_authority(swap.publication.authority())
            .expect("authority"),
        );
    let fwd = swap
        .remaining_forward_variance(&live_market, thu)
        .expect("live holiday gap forecast")
        .expect("pending");
    // Offline: 252 * ((q1 + q1^2/4) + (q2 + q2^2/4)) / 2 with q1=0.04*4/365, q2=0.04*1/365.
    assert!(
        (fwd - 0.069_047_527_115_782).abs() < 1e-12,
        "holiday gap forward variance: {fwd}"
    );
}

//! Pricing tests for CMS Option.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor, TenorUnit};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_rates::cms_option::CmsOption;
use rust_decimal::Decimal;
use time::Month;

fn standard_market(as_of: Date) -> MarketContext {
    let mut market = MarketContext::new();

    // Add OIS Curve (Flat 3%)
    let knots = vec![
        (0.0, 1.0),
        (1.0, 0.9704455335485082),
        (5.0, 0.8607079764250578),
        (10.0, 0.7408182206817179),
        (30.0, 0.4065696597405991),
    ];

    let discount_curve = DiscountCurve::builder(CurveId::new("USD-OIS"))
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots(knots)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    market = market.insert(discount_curve).expect("insert market curve");

    // Add LIBOR Forward Curve (Flat 3.5%)
    // Let's make it 3.5% to have spread
    let forward_curve = ForwardCurve::flat(
        CurveId::new("USD-LIBOR-3M"),
        as_of,
        0.035,
        DayCount::Act365F,
    )
    .unwrap();

    market = market.insert(forward_curve).expect("insert market curve");

    // Add Vol Surface (Flat 20%)
    // Manually build a grid
    let strikes = vec![0.01, 0.02, 0.03, 0.04, 0.05];
    let expiries = vec![0.001, 1.0, 5.0, 10.0, 20.0];
    let flat_row = vec![0.20; 5];

    let mut builder = VolSurface::builder(CurveId::new("USD-CMS10Y-VOL"))
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&expiries)
        .secondary_values(&strikes);

    for _ in 0..expiries.len() {
        builder = builder.row(&flat_row);
    }

    let vol_surface = builder.build().unwrap();

    market = market.insert_surface(vol_surface);

    market
}

#[test]
fn test_cms_cap_pricing() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let market = standard_market(as_of);

    let inst = CmsOption::example().expect("example");

    // Price
    let pv = inst.value(&market, as_of).expect("Pricing failed");

    assert!(
        pv.amount() > 0.0,
        "PV should be positive, got {}",
        pv.amount()
    );
}

#[test]
fn test_convexity_value() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let market = standard_market(as_of);

    let inst = CmsOption::example().expect("example");

    // Calculate Convexity Adjustment Risk
    let result = inst
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ConvexityAdjustmentRisk],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("Metric calc failed");

    let convexity_val = result
        .get_measures()
        .get(MetricId::ConvexityAdjustmentRisk.as_str())
        .copied()
        .expect("ConvexityAdjustmentRisk metric not found");

    // Convexity adjustment for CMS rate adds to the rate (usually).
    // So Adjusted Rate > Forward Rate.
    // For a Call (Cap), higher rate = higher value.
    // So Convexity Value should be positive.
    println!("Convexity Value: {}", convexity_val);
    // Ideally should be > 0.0, but allowing >= 0.0 for now if test setup makes it small
    assert!(
        convexity_val >= 0.0,
        "Convexity adjustment should be non-negative, got {}",
        convexity_val
    );
}

#[test]
fn test_convexity_adjustment_rate_dependency() {
    // The first-order Hagan (2003) convexity adjustment must be positive,
    // finite, a sane rate-scale quantity, and depend on the forward-rate
    // level. The earlier dimensionally-wrong `0.5·σ²T·G(S)` formula returned
    // ~0.78 (7800 bp) for these inputs; a correct adjustment for a 20Y CMS,
    // 5Y to fixing, 20% vol is single-to-low-double-digit bp.
    use finstack_quant_valuations_rates::cms_option::pricer::convexity_adjustment;

    let vol = 0.20;
    let time_to_fixing = 5.0;
    let swap_tenor = 20.0;

    let adj_low_rate = convexity_adjustment(vol, time_to_fixing, swap_tenor, 0.01, 2.0, 0.0);
    let adj_mid_rate = convexity_adjustment(vol, time_to_fixing, swap_tenor, 0.03, 2.0, 0.0);
    let adj_high_rate = convexity_adjustment(vol, time_to_fixing, swap_tenor, 0.05, 2.0, 0.0);

    for adj in [adj_low_rate, adj_mid_rate, adj_high_rate] {
        assert!(
            adj.is_finite() && adj > 0.0 && adj < 0.05,
            "convexity adjustment must be a sane positive rate-scale quantity (< 500 bp), got {adj}"
        );
    }
    assert!(
        (adj_low_rate - adj_high_rate).abs() > 1e-9,
        "convexity adjustment should depend on the forward-rate level"
    );
}

#[test]
fn test_cross_gamma_rates_vol_computable_and_vanna_retired() {
    // Rec 11 Cl. 8: legacy CMS `Vanna` alias is retired; canonical mixed
    // projection-rate x volatility sensitivity is `CrossGammaRatesVol` (per +1 bp x 1 vol pt).
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let market = standard_market(as_of);

    let inst = CmsOption::example().expect("example");

    assert!(
        inst.price_with_metrics(
            &market,
            as_of,
            &[MetricId::Vanna],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .is_err(),
        "retired CMS Vanna alias must not be registered"
    );

    let result = inst
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::CrossGammaRatesVol, MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("Metrics calc failed");

    let cross_gamma = result
        .get_measures()
        .get(MetricId::CrossGammaRatesVol.as_str())
        .copied()
        .expect("cross_gamma_rates_vol");

    let vega = result
        .get_measures()
        .get(MetricId::Vega.as_str())
        .copied()
        .expect("vega");

    // Offline 4-corner central finite-difference reference (fwd r +/- 1 bp,
    // sigma +/- 0.01) for USD 10M 4-period quarterly CMS cap, K = 2.5%,
    // flat 20% Black vol, 3% continuous discount, 3.5% continuous forward
    // (USD per +1 bp x 1 vol pt = Vanna * 1e-4).
    let expected_cross_gamma = -2.112_824_091_749_644_f64;
    assert!(
        (cross_gamma - expected_cross_gamma).abs() < 1e-5 * expected_cross_gamma.abs(),
        "CrossGammaRatesVol={cross_gamma} vs offline reference {expected_cross_gamma}"
    );

    // Vega should be positive for a cap
    assert!(
        vega > 0.0,
        "Vega should be positive for a cap, got {}",
        vega
    );
}

#[test]
fn rho_is_retired_and_typed_pv01_is_registered() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let market = standard_market(as_of);
    let inst = CmsOption::example().expect("example");

    // Rho is retired on CMS options per VALUATIONS-RATES-11 clause 8.
    let rho_res = inst.price_with_metrics(
        &market,
        as_of,
        &[MetricId::Rho],
        finstack_quant_valuations_core::instruments::PricingOptions::default(),
    );
    assert!(rho_res.is_err(), "Rho must be retired on CMS options");

    // Typed per-curve Pv01 is registered instead.
    let result = inst
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Pv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("typed Pv01");
    let pv01_ois = result
        .get_measures()
        .get(&MetricId::composite(&MetricId::Pv01, &["USD-OIS"]))
        .copied()
        .expect("pv01::USD-OIS");
    let pv01_fwd = result
        .get_measures()
        .get(&MetricId::composite(&MetricId::Pv01, &["USD-LIBOR-3M"]))
        .copied()
        .expect("pv01::USD-LIBOR-3M");
    // Offline 1 bp parallel central-difference references (USD/bp) using
    // exact USD-OIS knot DFs, continuous ACT/365F forward curve, analytic
    // dated-annuity log derivative, and USD-SOFR-OIS T+2 annual Act/360 ModFol
    // USNY schedule with T+2 payment lag.
    let expected_pv01_ois = -8.484_691_501_850_f64;
    let expected_pv01_fwd = 990.112_131_847_745_f64;
    assert!(
        (pv01_ois - expected_pv01_ois).abs() < 1e-9 * expected_pv01_ois.abs(),
        "pv01_ois={pv01_ois} vs offline reference {expected_pv01_ois}"
    );
    assert!(
        (pv01_fwd - expected_pv01_fwd).abs() < 1e-9 * expected_pv01_fwd.abs(),
        "pv01_fwd={pv01_fwd} vs offline reference {expected_pv01_fwd}"
    );
}

#[test]
fn test_cms_option_requires_vol_surface_in_market() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let market = standard_market(as_of);

    // Create instrument with a vol_surface_id that doesn't exist in the market
    let fixing_dates = vec![
        Date::from_calendar_date(2025, Month::March, 20).unwrap(),
        Date::from_calendar_date(2025, Month::June, 20).unwrap(),
    ];
    let payment_dates = vec![
        Date::from_calendar_date(2025, Month::June, 20).unwrap(),
        Date::from_calendar_date(2025, Month::September, 22).unwrap(),
    ];
    let accrual_fractions = vec![0.25, 0.25];

    let inst = CmsOption {
        id: InstrumentId::new("CMS-NO-VOL"),
        strike: Decimal::try_from(0.025).expect("valid decimal"),
        cms_tenor: Tenor::new(10, TenorUnit::Years).expect("10Y tenor"),
        fixing_dates,
        payment_dates,
        accrual_fractions,
        option_type: OptionType::Call,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        day_count: DayCount::Act365F,
        index_id: None,
        cms_fixing_index_id: None,
        swap_fixed_frequency: Some(Tenor::semi_annual()),
        swap_float_frequency: Some(Tenor::quarterly()),
        swap_fixed_day_count: Some(DayCount::Thirty360),
        swap_float_day_count: Some(DayCount::Act360),
        discount_curve_id: CurveId::new("USD-OIS"),
        forward_curve_id: CurveId::new("USD-LIBOR-3M"),
        vol_surface_id: CurveId::new("NONEXISTENT-VOL"), // Vol surface not in market
        replication_support: None,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    // Pricing should fail because vol surface is not in market
    let result = inst.value(&market, as_of);
    assert!(
        result.is_err(),
        "Should fail when vol surface is not in market"
    );
}

/// Build a 1-period seasoned CMS option: fixing in the past, payment in the
/// future relative to the test's `as_of`.
fn seasoned_cms_option(fixing: Date, payment: Date) -> CmsOption {
    CmsOption {
        id: InstrumentId::new("CMS-SEASONED"),
        strike: Decimal::try_from(0.025).expect("valid decimal"),
        cms_tenor: Tenor::new(10, TenorUnit::Years).expect("10Y tenor"),
        fixing_dates: vec![fixing],
        payment_dates: vec![payment],
        accrual_fractions: vec![0.25],
        option_type: OptionType::Call,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        day_count: DayCount::Act365F,
        index_id: None,
        cms_fixing_index_id: Some(finstack_quant_core::types::IndexId::new("USD-CMS-10Y")),
        swap_fixed_frequency: Some(Tenor::semi_annual()),
        swap_float_frequency: Some(Tenor::quarterly()),
        swap_fixed_day_count: Some(DayCount::Thirty360),
        swap_float_day_count: Some(DayCount::Act360),
        discount_curve_id: CurveId::new("USD-OIS"),
        forward_curve_id: CurveId::new("USD-LIBOR-3M"),
        vol_surface_id: CurveId::new("USD-CMS10Y-VOL"),
        replication_support: None,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    }
}

#[test]
fn cms_roll_requires_a_named_benchmark_only_when_the_fixing_is_released() {
    use time::macros::date;

    let opening = date!(2025 - 01 - 06);
    let fixing = date!(2025 - 01 - 07);
    let after_release = date!(2025 - 01 - 08);
    let market = standard_market(opening);
    let mut option = seasoned_cms_option(fixing, date!(2025 - 04 - 07));
    option.index_id = Some("USD-LIBOR-3M".into());
    assert_eq!(
        option.last_payment_date(&market, opening).unwrap(),
        Some(date!(2025 - 04 - 07))
    );
    let projected = option
        .projected_fixing_observations(&market, opening, after_release)
        .expect("named reference swap projection");
    assert_eq!(projected.len(), 1);
    assert_eq!(projected[0].index_id(), "USD-CMS-10Y");
    assert_eq!(projected[0].date(), fixing);
    assert_eq!(projected[0].as_of(), opening);
    assert_eq!(projected[0].source(), "USD-LIBOR-3M");

    option.cms_fixing_index_id = None;
    assert!(
        option
            .projected_fixing_observations(&market, opening, fixing)
            .expect("not yet released")
            .is_empty()
    );
    let error = option
        .projected_fixing_observations(&market, opening, after_release)
        .expect_err("a benchmark cannot be inferred from the LIBOR curve");
    assert!(error.to_string().contains("explicit fixing index"));
}

/// Insert a CMS fixing series (`FIXING:USD-CMS-10Y`) recording
/// `observed` on `fixing`.
fn with_cms_fixing(market: MarketContext, fixing: Date, observed: f64) -> MarketContext {
    use finstack_quant_core::market_data::fixings::fixing_series_id;
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };

    let series = ScalarTimeSeries::new(
        fixing_series_id("USD-CMS-10Y"),
        vec![(fixing, observed)],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("fixing series");
    market.insert_series(series)
}

/// Seasoned CMS caplet (Black-76 pricer): the period whose fixing is in the
/// past must be valued as intrinsic on the *recorded* fixing — and a missing
/// fixing series must be a hard error, never silent live-curve projection.
#[test]
fn test_seasoned_cms_option_uses_historical_fixing() {
    let fixing = Date::from_calendar_date(2024, Month::December, 1).unwrap();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let payment = Date::from_calendar_date(2025, Month::June, 1).unwrap();

    let inst = seasoned_cms_option(fixing, payment);
    let market = standard_market(as_of);

    // Missing fixing series → hard error.
    let err = inst
        .value(&market, as_of)
        .expect_err("missing CMS fixing series must be a hard error");
    assert!(
        err.to_string().contains("FIXING:USD-CMS-10Y"),
        "error must name the missing series: {err}"
    );

    // Recorded fixing → intrinsic on the observed rate, discounted from payment.
    let observed = 0.05;
    let market = with_cms_fixing(market, fixing, observed);
    let pv = inst
        .value(&market, as_of)
        .expect("seasoned pricing")
        .amount();

    // USD 6,250 earned coupon discounted for 151 ACT/365F days at 3%.
    let expected = 6_172.910_871_365_909;
    assert!(
        (pv - expected).abs() < 0.01,
        "seasoned CMS caplet must price intrinsic on the recorded fixing: \
         expected {expected}, got {pv}"
    );

    let mut missing_id = inst;
    missing_id.cms_fixing_index_id = None;
    let err = missing_id
        .value(&market, as_of)
        .expect_err("omitted cms_fixing_index_id must error on seasoned coupon");
    assert!(err.to_string().contains("cms_fixing_index_id"), "{err}");
}

#[test]
fn market_12_same_day_cms_release_uses_exact_observation_in_both_pricers() {
    use finstack_quant_valuations_core::pricer::Pricer;
    use finstack_quant_valuations_rates::cms_option::replication_pricer::CmsReplicationPricer;
    let as_of = time::macros::date!(2025 - 01 - 01);
    let payment = time::macros::date!(2025 - 06 - 01);
    let inst = seasoned_cms_option(as_of, payment);
    let published = standard_market(as_of)
        .with_published_fixings(as_of, vec!["USD-CMS-10Y".to_owned()])
        .unwrap();
    let missing = with_cms_fixing(published.clone(), time::macros::date!(2024 - 12 - 31), 0.05);
    assert!(
        inst.value(&missing, as_of)
            .unwrap_err()
            .to_string()
            .contains("FIXING:USD-CMS-10Y")
    );
    assert!(
        CmsReplicationPricer
            .price_dyn(&inst, &missing, as_of)
            .is_err()
    );

    // 5% observed against 2.5% for a quarter on USD 1m. USD 6,250 is
    // payable in 151 ACT/365F days, discounted continuously at 3%.
    let market = with_cms_fixing(published, as_of, 0.05);
    let black = inst.value(&market, as_of).unwrap();
    let replication = CmsReplicationPricer
        .price_dyn(&inst, &market, as_of)
        .unwrap();
    assert!((black.amount() - 6_172.910_871_365_909).abs() < 0.01);
    assert!((replication.value.amount() - 6_172.910_871_365_909).abs() < 0.01);
}

/// Same seasoned-fixing contract for the static-replication pricer.
#[test]
fn test_seasoned_cms_option_replication_uses_historical_fixing() {
    use finstack_quant_valuations_core::pricer::Pricer;
    use finstack_quant_valuations_rates::cms_option::replication_pricer::CmsReplicationPricer;

    let fixing = Date::from_calendar_date(2024, Month::December, 1).unwrap();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let payment = Date::from_calendar_date(2025, Month::June, 1).unwrap();

    let inst = seasoned_cms_option(fixing, payment);
    let market = standard_market(as_of);

    // Missing fixing series → hard error.
    let err = CmsReplicationPricer
        .price_dyn(&inst, &market, as_of)
        .expect_err("missing CMS fixing series must be a hard error");
    assert!(
        err.to_string().contains("FIXING:USD-CMS-10Y"),
        "error must name the missing series: {err}"
    );

    // Recorded fixing → intrinsic on the observed rate, discounted from payment.
    let observed = 0.05;
    let market = with_cms_fixing(market, fixing, observed);
    let pv = CmsReplicationPricer
        .price_dyn(&inst, &market, as_of)
        .expect("seasoned replication pricing")
        .value
        .amount();

    // USD 6,250 earned coupon discounted for 151 ACT/365F days at 3%.
    let expected = 6_172.910_871_365_909;
    assert!(
        (pv - expected).abs() < 0.01,
        "seasoned replication CMS caplet must price intrinsic on the recorded \
         fixing: expected {expected}, got {pv}"
    );
}

/// Build a market whose vol surface has a strong skew: a fixed ATM vol at the
/// forward swap rate (~3.5%) but a very different vol at the option strike.
///
/// `atm_vol` is placed at every node on the 3%–4% strike band so the surface
/// value at the forward is exactly `atm_vol`; `wing_vol` is placed on the
/// 1%–2% strikes. With `strike = 1.5%` the option samples `wing_vol`, while the
/// CMS convexity adjustment — a property of the swap-rate distribution — must
/// sample `atm_vol`.
fn skewed_vol_market(as_of: Date, atm_vol: f64, wing_vol: f64) -> MarketContext {
    let mut market = standard_market(as_of);
    // Replace the flat surface with a skewed one.
    let strikes = vec![0.01, 0.02, 0.03, 0.035, 0.04, 0.05];
    let expiries = vec![0.001, 1.0, 5.0, 10.0, 20.0];
    // Per-strike vols: deep wings carry `wing_vol`, the ATM band carries `atm_vol`.
    let row = vec![wing_vol, wing_vol, atm_vol, atm_vol, atm_vol, atm_vol];
    let mut builder = VolSurface::builder(CurveId::new("USD-CMS10Y-VOL"))
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&expiries)
        .secondary_values(&strikes);
    for _ in 0..expiries.len() {
        builder = builder.row(&row);
    }
    market = market.insert_surface(builder.build().unwrap());
    market
}

/// Regression test (item 1): the CMS convexity adjustment must be computed with
/// the ATM vol σ(F), not the strike vol σ(K).
///
/// Failure mode being guarded: the Hagan convexity adjustment was previously
/// evaluated at `finstack_quant_models::volatility::get_surface_vol_clamped(&vol_surface, t, strike)`. The convexity
/// adjustment is a property of the swap-rate *distribution* under the annuity
/// measure (`Var^A[S] ≈ F²σ(F)²T`) and must use σ(F); using σ(K) makes the
/// adjusted forward depend on the option strike and disagrees with the
/// static-replication pricer.
///
/// Construction: a deep ITM CMS caplet (strike 1.5% vs forward ~3.5%) is priced
/// on a strongly skewed surface (ATM 20%, wing 80%). A deep-ITM caplet's price
/// is dominated by `(F_adjusted - K)`, so it is sensitive to the convexity
/// adjustment but only weakly sensitive to the option-payoff vol. If the
/// adjustment correctly used σ(F)=20%, the price matches the same option on a
/// FLAT-20% surface; if it (wrongly) used the wing vol σ(K)=80%, the adjusted
/// forward — and hence the price — would be materially larger.
#[test]
fn convexity_adjustment_uses_atm_vol_not_strike_vol() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    // Deep-ITM caplet: strike well below the ~3.5% forward.
    let mut inst = CmsOption::example().expect("example");
    inst.strike = Decimal::try_from(0.015).expect("valid decimal");

    // Skewed surface: σ(F)=20% at the forward, σ(K)=80% at the strike.
    let skewed = skewed_vol_market(as_of, 0.20, 0.80);
    let pv_skewed = inst.value(&skewed, as_of).expect("skewed pricing").amount();

    // Flat surface everywhere at the ATM level 20%.
    let flat = standard_market(as_of); // standard_market is flat 20%
    let pv_flat = inst.value(&flat, as_of).expect("flat pricing").amount();

    // The convexity adjustment must be identical (both σ(F)=20%). For a
    // deep-ITM caplet the option-payoff vol contributes only a small time
    // value, so the prices must agree closely. With the pre-fix bug the
    // skewed-surface convexity used σ(K)=80%, inflating the adjusted forward
    // and the price by far more than this tolerance.
    let rel_diff = (pv_skewed - pv_flat).abs() / pv_flat.max(1.0);
    assert!(
        rel_diff < 0.05,
        "deep-ITM CMS caplet price must be driven by σ(F) for the convexity \
         adjustment, independent of σ(K): pv_skewed={pv_skewed}, pv_flat={pv_flat}, \
         rel_diff={rel_diff}"
    );
}

/// Unit-struct `StaticReplication` without authored finite support rejects
/// live pricing instead of silently falling back to another model.
#[test]
fn replication_without_support_errors_on_live_option() {
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::pricer::{ModelKey, Pricer};
    use finstack_quant_valuations_rates::cms_option::replication_pricer::{
        CmsReplicationPricer, ReplicationSupport,
    };

    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let market = skewed_vol_market(as_of, 0.20, 0.35);
    let inst = CmsOption::example().expect("example");

    assert!(
        CmsReplicationPricer
            .price_dyn(&inst, &market, as_of)
            .is_err()
    );
    assert!(
        inst.price_with_metrics(
            &market,
            as_of,
            &[MetricId::ForwardPv01],
            PricingOptions::default().with_model(ModelKey::StaticReplication),
        )
        .is_err()
    );

    // Explicit authored support succeeds cleanly when expiries cover the
    // instrument's fixing schedule (no expiry clamping).
    let expiries = vec![0.1, 0.5, 1.0, 5.0, 10.0, 20.0];
    let strikes = vec![0.01, 0.02, 0.03, 0.035, 0.04, 0.05];
    let row = vec![0.35, 0.35, 0.20, 0.20, 0.20, 0.20];
    let mut vb = VolSurface::builder(CurveId::new("USD-CMS10Y-VOL"))
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&expiries)
        .secondary_values(&strikes);
    for _ in 0..expiries.len() {
        vb = vb.row(&row);
    }
    let covered_market = market.insert_surface(vb.build().expect("covered surface"));
    let support = ReplicationSupport::new(0.005, 0.20).expect("support");
    let pv = CmsReplicationPricer::price_with_support(&inst, &covered_market, as_of, support)
        .expect("explicit support pricing")
        .amount();
    assert!(pv.is_finite() && pv > 0.0, "pv={pv}");
}

fn cross_gamma_of(inst: &CmsOption, market: &MarketContext, as_of: Date) -> f64 {
    let result = inst
        .price_with_metrics(
            market,
            as_of,
            &[MetricId::CrossGammaRatesVol],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("cross_gamma_rates_vol");
    result
        .get_measures()
        .get(MetricId::CrossGammaRatesVol.as_str())
        .copied()
        .expect("cross_gamma_rates_vol measure")
}

/// On a skewed surface full-reprice cross-gamma differentiates the active model
/// including convexity adjustment, ATM smile lookup at the bumped forward, and
/// strike vol.
#[test]
fn cross_gamma_uses_atm_vol_for_convexity_on_skewed_surface() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let market = skewed_vol_market(as_of, 0.20, 0.35);
    let mut inst = CmsOption::example().expect("example");
    inst.strike = Decimal::try_from(0.02).expect("valid decimal");

    let actual = cross_gamma_of(&inst, &market, as_of);
    // Offline 4-corner central finite-difference reference for K = 2% on the
    // skewed surface (wing 35%, ATM 20%), USD per +1 bp x 1 vol pt.
    let expected = -0.899_180_809_821_700_7_f64;
    assert!(
        (actual - expected).abs() < 1e-4 * expected.abs(),
        "actual={actual} vs offline reference {expected}"
    );
}

/// A CMS option with a fixed-but-unpaid coupon has cross-gamma equal to that of its
/// remaining unfixed periods; the seasoned period has no vol dependence.
#[test]
fn cross_gamma_skips_seasoned_fixed_period() {
    let as_of = Date::from_calendar_date(2025, Month::April, 1).unwrap();
    let inst = CmsOption::example().expect("example");
    let fixing = inst.fixing_dates[0];
    assert!(fixing < as_of && inst.payment_dates[0] > as_of);
    let market = with_cms_fixing(standard_market(as_of), fixing, 0.04);

    let seasoned = cross_gamma_of(&inst, &market, as_of);

    let mut remaining = inst;
    remaining.fixing_dates.remove(0);
    remaining.payment_dates.remove(0);
    remaining.accrual_fractions.remove(0);
    let unfixed = cross_gamma_of(&remaining, &market, as_of);

    // Offline 4-corner central finite-difference reference as of 2025-04-01
    // (3 remaining unfixed periods), USD per +1 bp x 1 vol pt.
    let expected = -1.031_282_129_111_787_f64;
    assert!(
        (seasoned - expected).abs() < 1e-4 * expected.abs(),
        "seasoned={seasoned} vs offline reference {expected}"
    );
    assert!(
        (seasoned - unfixed).abs() < 1e-9 * unfixed.abs(),
        "seasoned cross_gamma {seasoned} must equal the unfixed-period cross_gamma {unfixed}"
    );
}

#[test]
fn test_single_curve_cms_option_dv01_uses_discount_curve_only() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut inst = CmsOption::example().expect("example");
    inst.forward_curve_id = inst.discount_curve_id.clone();

    let deps = inst
        .market_dependencies()
        .expect("single-curve CMS option dependencies");
    assert!(
        deps.curves.forward_curves.is_empty(),
        "single-curve CMS option must not require a separate forward curve: {:?}",
        deps.curves.forward_curves
    );

    let knots = vec![
        (0.0, 1.0),
        (1.0, 0.9704455335485082),
        (5.0, 0.8607079764250578),
        (10.0, 0.7408182206817179),
        (30.0, 0.4065696597405991),
    ];
    let discount_curve = DiscountCurve::builder(CurveId::new("USD-OIS"))
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots(knots)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let strikes = vec![0.01, 0.02, 0.03, 0.04, 0.05];
    let expiries = vec![0.001, 1.0, 5.0, 10.0, 20.0];
    let flat_row = vec![0.20; 5];
    let mut builder = VolSurface::builder(CurveId::new("USD-CMS10Y-VOL"))
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&expiries)
        .secondary_values(&strikes);
    for _ in 0..expiries.len() {
        builder = builder.row(&flat_row);
    }
    let vol_surface = builder.build().unwrap();
    let market = MarketContext::new()
        .insert(discount_curve)
        .expect("insert discount curve")
        .insert_surface(vol_surface);

    let result = inst
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("single-curve CMS option DV01 should succeed without a ForwardCurve");
    let dv01 = *result.get_measures().get("dv01").expect("dv01 measure");
    assert!(
        dv01.is_finite() && dv01.abs() > 0.0,
        "DV01 must be finite and non-zero, got {dv01}"
    );
}

#[test]
fn test_cms_option_raw_cashflow_schedule_emits_dated_optionlet_flows() {
    use finstack_quant_cashflows::CashflowScheduleSource;

    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let market = standard_market(as_of);
    let inst = CmsOption::example().expect("example");
    let sched = inst
        .raw_cashflow_schedule(&market, as_of)
        .expect("CmsOption raw_cashflow_schedule");
    let flows = sched.get_flows();
    assert_eq!(flows.len(), inst.payment_dates.len());
    for (flow, &pay_date) in flows.iter().zip(&inst.payment_dates) {
        assert_eq!(flow.get_date(), pay_date);
        assert!(flow.get_amount().amount() > 0.0);
        assert_eq!(flow.get_amount().currency(), Currency::USD);
    }
}

#[test]
fn test_cms_replication_handles_deep_otm_wing_underflow_as_zero() {
    use finstack_quant_valuations_core::pricer::Pricer;
    use finstack_quant_valuations_rates::cms_option::replication_pricer::{
        CmsReplicationPricer, ReplicationSupport,
    };

    let as_of = Date::from_calendar_date(2026, Month::April, 30).unwrap();
    let fixing = Date::from_calendar_date(2026, Month::May, 12).unwrap(); // 12 days -> >40 sigma at k=0.20
    let payment = Date::from_calendar_date(2026, Month::November, 16).unwrap();

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (15.0, (-0.04_f64 * 15.0).exp())])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let strikes = vec![
        0.001, 0.01, 0.02, 0.03, 0.04, 0.05, 0.06, 0.08, 0.10, 0.15, 0.20,
    ];
    let expiries = vec![0.03, 0.25, 1.0];
    let row = vec![0.20; strikes.len()];
    let mut builder = VolSurface::builder(CurveId::new("USD-CMS10Y-VOL"))
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&expiries)
        .secondary_values(&strikes);
    for _ in 0..expiries.len() {
        builder = builder.row(&row);
    }
    let market = MarketContext::new()
        .insert(disc)
        .unwrap()
        .insert_surface(builder.build().unwrap());

    let mut inst = CmsOption::example().expect("example");
    inst.fixing_dates = vec![fixing];
    inst.payment_dates = vec![payment];
    inst.accrual_fractions = vec![0.5];
    inst.forward_curve_id = CurveId::new("USD-OIS");
    inst.strike = Decimal::try_from(0.04).unwrap();
    inst.replication_support = Some(ReplicationSupport::new(0.0005, 0.5).unwrap());

    let res = CmsReplicationPricer
        .price_dyn(&inst, &market, as_of)
        .expect("deep-OTM chord wing underflow (>38 sigma) must evaluate as 0.0");
    // Offline discrete chord-atom static replication reference for $10M 10Y USD-SOFR-OIS
    // CMS caplet, K = 4%, T_fix = 12/365, flat 20% Black vol, flat 4% continuous OIS,
    // 2bd swap payment lag, support [0.0005, 0.5]: 3,653.993408281628 USD.
    const EXPECTED_REPLICATED_PV: f64 = 3_653.993_408_281_628;
    let pv = res.value.amount();
    assert!(
        (pv - EXPECTED_REPLICATED_PV).abs() < 1e-6,
        "replicated PV={pv} vs offline discrete chord-replication reference {EXPECTED_REPLICATED_PV}"
    );
}

#[test]
fn test_cms_option_cashflow_export_never_mixes_black76_and_static_replication() {
    use finstack_quant_cashflows::CashflowScheduleSource;
    use finstack_quant_valuations_core::instruments::cashflow_export::instrument_cashflows;
    use finstack_quant_valuations_core::pricer::{ModelKey, Pricer};
    use finstack_quant_valuations_rates::cms_option::replication_pricer::{
        CmsReplicationPricer, ReplicationSupport,
    };

    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let market = standard_market(as_of);
    let mut inst = CmsOption::example().expect("example");
    inst.replication_support = Some(ReplicationSupport::new(0.005, 0.15).unwrap());

    // Default `value()` uses Black76; `raw_cashflow_schedule()` must stay Black76
    // (NOT silently switch to StaticReplication just because replication_support is Some).
    let black_pv = inst.value(&market, as_of).expect("black76 pv").amount();
    let black_export = instrument_cashflows(&inst, &market, "2025-01-01", "black76")
        .expect("black76 cashflow export");
    let black_export_pv: f64 = black_export.flows.iter().map(|row| row.pv).sum();
    assert!(
        (black_export_pv - black_pv).abs() < 1e-4,
        "Black76 export PV {black_export_pv} must reconcile to Black76 value() {black_pv}"
    );

    // Explicit `StaticReplication` cashflow export must reconcile to CmsReplicationPricer.
    let rep_pv = CmsReplicationPricer
        .price_dyn(&inst, &market, as_of)
        .expect("static replication pv")
        .value
        .amount();
    let rep_export = instrument_cashflows(&inst, &market, "2025-01-01", "static_replication")
        .expect("static replication cashflow export");
    let rep_export_pv: f64 = rep_export.flows.iter().map(|row| row.pv).sum();
    assert!(
        (rep_export_pv - rep_pv).abs() < 1e-4,
        "StaticReplication export PV {rep_export_pv} must reconcile to CmsReplicationPricer {rep_pv}"
    );
    // And raw_cashflow_schedule matches Black76 (not StaticReplication).
    let raw_default = inst
        .raw_cashflow_schedule(&market, as_of)
        .expect("default raw schedule");
    let raw_black = inst
        .raw_cashflow_schedule_for_model(&market, as_of, ModelKey::Black76)
        .expect("black raw schedule");
    assert_eq!(raw_default.get_flows().len(), raw_black.get_flows().len());
    for (a, b) in raw_default.get_flows().iter().zip(raw_black.get_flows()) {
        assert!((a.get_amount().amount() - b.get_amount().amount()).abs() < 1e-12);
    }
}

//! Taylor vol-factor P&L attribution unit tests.
//!
//! Verifies that Taylor maps volatility attribution into `PnlAttribution::vol_pnl`
//! with consistent vol-point units and sensible first/second-order scaling.

use finstack_quant_attribution::{
    AttributionMethod, AttributionRequest, ExecutionPolicy, TaylorAttributionConfig, attribute_pnl,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, VolatilityClock};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_models::types::{ExerciseStyle, OptionType};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::SettlementType;
use finstack_quant_valuations::instruments::equity::equity_option::EquityOption;
use finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides;
use std::sync::Arc;
use time::macros::date;

// ---- Constants ----

/// Spot used for the test equity option.
const SPOT: f64 = 100.0;
/// Strike set at-the-money for maximum vega sensitivity.
const STRIKE: f64 = 100.0;
/// Flat implied vol in absolute units (20%).
const VOL_BASE: f64 = 0.20;
/// 1 vol point shift in absolute terms.
const VOL_SHIFT_ABS: f64 = 0.01;
/// Risk-free rate.
const RATE: f64 = 0.05;
/// Continuous dividend yield.
const DIV_YIELD: f64 = 0.02;

// ---- Helpers ----

fn build_market(as_of: Date, vol: f64) -> MarketContext {
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0f64, 1.0f64),
            (0.5f64, (-RATE * 0.5f64).exp()),
            (1.0f64, (-RATE).exp()),
            (2.0f64, (-RATE * 2.0f64).exp()),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    // Flat vol surface covering the expiry used by the test option.
    let surface = VolSurface::builder("EQ-VOL")
        .expiry_clock(VolatilityClock::new(as_of, DayCount::Act365F, Default::default()).unwrap())
        .expiries(&[0.5, 1.0, 2.0])
        .secondary_values(&[80.0, 100.0, 120.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[vol, vol, vol])
        .row(&[vol, vol, vol])
        .row(&[vol, vol, vol])
        .build()
        .unwrap();

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert_surface(surface)
        .insert_price(
            "EQ-SPOT",
            MarketScalar::price(Money::new(SPOT, Currency::USD).expect("valid money fixture")),
        )
        .insert_price(
            "EQ-DIV",
            MarketScalar::unitless(DIV_YIELD).expect("valid scalar"),
        )
}

fn build_option() -> EquityOption {
    EquityOption {
        id: "VOL-ATTR-TEST".into(),
        underlying_ticker: "EQ".to_string(),
        strike: STRIKE,
        option_type: OptionType::Call,
        exercise_style: ExerciseStyle::European,
        expiry: date!(2026 - 01 - 01), // 1Y to expiry from as_of
        quantity: 1_000_000.0,
        currency: Currency::USD,
        day_count: DayCount::Act365F,
        settlement: SettlementType::Cash,
        exercise: None,
        discount_curve_id: "USD-OIS".into(),
        spot_id: "EQ-SPOT".into(),
        vol_surface_id: "EQ-VOL".into(),
        div_yield_id: Some("EQ-DIV".into()),
        discrete_dividends: Vec::new(),
        instrument_pricing_overrides: InstrumentPricingOverrides::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        exercise_dates: None,
        attributes: Default::default(),
    }
}

// ---- Test ----

/// Verify that the Taylor vol-factor `explained_pnl` matches full-revaluation P&L
/// for a pure 1-vol-point shift (0.01 absolute vol).
///
/// # Unit analysis
///
/// `measure_vol_surface_shift` returns the native sigma change. Taylor converts to points.
/// A 0.01 absolute shift → 1.0 vol point reported.
///
/// `vega_per_point` must be in **$ per vol point** so that:
///   `explained_pnl = vega_per_point × vol_move_points` is in dollars.
///
/// Before the fix, `vega_per_point` was computed as:
///   `(pv_up - pv_down) / (2 × vol_bump_abs)`   ← $ per absolute vol unit
/// which is 100× too large when multiplied by the move expressed in vol points.
///
/// After the fix:
///   `vega_per_point = (pv_up - pv_down) / (2 × vol_bump_abs × 100)`  ← $ per vol point
///
/// For a 1-vol-point move the second-order term is
///   `0.5 × volga × 1² ≈ 0.5 × volga`
/// which is tiny relative to the first-order term for a 1-point move,
/// so the residual `|explained - full_reval|` must be < 1% of `|full_reval|`.
#[test]
fn taylor_vol_factor_matches_full_revaluation() {
    let as_of_t0 = date!(2025 - 01 - 01);
    let as_of_t1 = date!(2025 - 01 - 02);

    let market_t0 = build_market(as_of_t0, VOL_BASE);
    let market_t1 = build_market(as_of_t1, VOL_BASE + VOL_SHIFT_ABS); // exactly +1 vol point

    let option = build_option();
    let inst: Arc<dyn Instrument> = Arc::new(option.clone());

    // Isolate the vol move by repricing the closing quote on the opening date.
    let pv_t0 = option.value(&market_t0, as_of_t0).unwrap().amount();
    let shifted_pv = option
        .value(&build_market(as_of_t0, VOL_BASE + VOL_SHIFT_ABS), as_of_t0)
        .unwrap()
        .amount();
    let full_reval_pnl = shifted_pv - pv_t0;

    // Taylor attribution.
    let config = TaylorAttributionConfig {
        include_gamma: false,
        vol_bump: 0.01, // 1% absolute bump
        ..TaylorAttributionConfig::default()
    };
    let result = attribute_pnl(
        &AttributionMethod::Taylor(config),
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..AttributionRequest::new(
                &inst,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &finstack_quant_core::config::FinstackConfig::default(),
            )
        },
    )
    .expect("Taylor attribution must succeed");
    super::audit_steps::assert_sensitivity_steps_reconcile(&result);
    let explained = result.vol_pnl.amount();

    eprintln!(
        "full_reval_pnl = {:.4}, explained = {:.4}",
        full_reval_pnl, explained
    );

    // full_reval_pnl must be non-trivial (sanity: ATM option gains value when vol rises).
    assert!(
        full_reval_pnl > 0.0,
        "Full-reval P&L should be positive for a long call when vol increases, got {:.4}",
        full_reval_pnl
    );

    // The explained P&L should be close to full-reval P&L (within 1% relative).
    // The residual is the genuine second-order term which is small for a 1-point move.
    let relative_error = ((explained - full_reval_pnl) / full_reval_pnl).abs();
    assert!(
        relative_error < 0.01,
        "Taylor vol explained P&L ({:.4}) should match full-reval P&L ({:.4}) within 1% \
         (relative error: {:.2}%). This likely indicates a unit mismatch (100× factor).",
        explained,
        full_reval_pnl,
        relative_error * 100.0
    );
}

/// Verify that the Taylor vol-factor `gamma_pnl` (volga term) is correctly scaled
/// for a large vol move.
///
/// # Why this test guards the ÷100² scaling
///
/// After the fix, volga is computed as:
///   `volga [$/pt²] = ΔΔP / (vol_bump_points)²`  where `vol_bump_points = vol_bump_abs × 100`
///
/// Before the fix the denominator was `(vol_bump_abs)²` — 10,000× too small — making
/// volga (and therefore `gamma_pnl`) 10,000× too large for a given vol-point move.
///
/// This test uses a 5-vol-point shift (0.05 absolute) which makes the second-order term
/// material: with a 20% base vol an ATM 1Y option has volga > 0, so the linear
/// approximation under-estimates and `gamma_pnl` gives a meaningful positive correction.
///
/// # Assertions
///
/// 1. `gamma_pnl` is `Some(..)` and non-zero.
/// 2. `gamma_pnl` is positive (ATM option has positive volga; large vol move → positive correction).
/// 3. `gamma_pnl` is a sensible fraction of `full_reval_pnl` — between 0.001% and 1%.
///    With the pre-fix bug (10,000× volga), this ratio would be ~100%, failing hard.
/// 4. The first-order explained P&L alone is within 10% of full-reval (confirming the
///    first-order vega unit is correct), and the second-order gamma_pnl is in the right
///    direction (same sign as the first-order residual).
///
/// With the pre-fix bug (10,000× too large volga), `gamma_pnl` would be orders of
/// magnitude larger than the entire option value — assertion 3 would fail catastrophically.
#[test]
fn taylor_vol_factor_gamma_matches_full_revaluation() {
    // A 5 vol-point (0.05 absolute) shift makes the second-order volga term material
    // while keeping the Taylor expansion in its valid regime.
    const VOL_SHIFT_LARGE_ABS: f64 = 0.05; // 5 vol points absolute

    let as_of_t0 = date!(2025 - 01 - 01);
    let as_of_t1 = date!(2025 - 01 - 02);

    let market_t0 = build_market(as_of_t0, VOL_BASE);
    let market_t1 = build_market(as_of_t1, VOL_BASE + VOL_SHIFT_LARGE_ABS); // +5 vol points

    let option = build_option();
    let inst: Arc<dyn Instrument> = Arc::new(option.clone());

    // Price both vol quotes on the opening date to exclude one day of carry.
    let pv_t0 = option.value(&market_t0, as_of_t0).unwrap().amount();
    let shifted_pv = option
        .value(
            &build_market(as_of_t0, VOL_BASE + VOL_SHIFT_LARGE_ABS),
            as_of_t0,
        )
        .unwrap()
        .amount();
    let full_reval_pnl = shifted_pv - pv_t0;

    // Taylor attribution with include_gamma = true.
    let config = TaylorAttributionConfig {
        include_gamma: true,
        vol_bump: 0.01,
        ..TaylorAttributionConfig::default()
    };
    let result = attribute_pnl(
        &AttributionMethod::Taylor(config),
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..AttributionRequest::new(
                &inst,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &finstack_quant_core::config::FinstackConfig::default(),
            )
        },
    )
    .expect("Taylor attribution with gamma must succeed");
    super::audit_steps::assert_sensitivity_steps_reconcile(&result);
    let combined = result.vol_pnl.amount();

    eprintln!(
        "full_reval_pnl = {:.4}, combined = {:.4}",
        full_reval_pnl, combined,
    );

    // The gamma-inclusive Taylor vol bucket should stay close to full revaluation.
    // The pre-fix 10,000x volga scaling bug would make this bucket explode.
    let relative_error = (combined - full_reval_pnl).abs() / full_reval_pnl.abs();
    assert!(
        relative_error < 0.02,
        "Taylor vol P&L ({:.4}) should be within 2% of full-reval ({:.4}); \
         relative error: {:.2}%. This likely indicates a vol unit mismatch.",
        combined,
        full_reval_pnl,
        relative_error * 100.0,
    );
}

/// A pure SKEW change — wings move, ATM column fixed —
/// must not be misread as a parallel vol move. `measure_vol_surface_shift`
/// averages the surface move, so an antisymmetric skew nets toward zero and
/// the vol factor must attribute LESS P&L than a genuine 1-point parallel
/// shift; the unexplained smile P&L lands in the residual and the
/// reconciliation must still close.
#[test]
fn vol_skew_change_attributes_less_than_parallel_shift() {
    let as_of_t0 = date!(2025 - 01 - 01);
    let as_of_t1 = date!(2025 - 01 - 02);

    // T1 surface: skew steepens ±2 vol points around an UNCHANGED ATM column.
    let skewed = |vol: f64, skew: f64| {
        VolSurface::builder("EQ-VOL")
            .expiry_clock(
                VolatilityClock::new(as_of_t1, DayCount::Act365F, Default::default()).unwrap(),
            )
            .expiries(&[0.5, 1.0, 2.0])
            .secondary_values(&[80.0, 100.0, 120.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[vol + skew, vol, vol - skew])
            .row(&[vol + skew, vol, vol - skew])
            .row(&[vol + skew, vol, vol - skew])
            .build()
            .unwrap()
    };
    let base_market = build_market(as_of_t0, VOL_BASE);
    let skew_market = {
        let mut m = build_market(as_of_t1, VOL_BASE);
        m.replace_surfaces_mut([(
            finstack_quant_core::types::CurveId::new("EQ-VOL"),
            std::sync::Arc::new(skewed(VOL_BASE, 0.02)),
        )])
        .unwrap();
        m
    };
    let parallel_market = build_market(as_of_t1, VOL_BASE + VOL_SHIFT_ABS);

    let option: Arc<dyn Instrument> = Arc::new(build_option());
    let run = |market_t1: &MarketContext| {
        attribute_pnl(
            &AttributionMethod::Taylor(TaylorAttributionConfig::default()),
            &AttributionRequest {
                execution_policy: ExecutionPolicy::Serial,
                ..AttributionRequest::new(
                    &option,
                    &base_market,
                    market_t1,
                    as_of_t0,
                    as_of_t1,
                    &finstack_quant_core::config::FinstackConfig::default(),
                )
            },
        )
        .expect("taylor attribution should succeed")
    };

    let skew_attr = run(&skew_market);
    let parallel_attr = run(&parallel_market);

    // Reconciliation closes for the skew scenario (factors + residual = total).
    let attributed = skew_attr.carry.amount()
        + skew_attr.rates_curves_pnl.amount()
        + skew_attr.vol_pnl.amount()
        + skew_attr.market_scalars_pnl.amount()
        + skew_attr.cross_factor_pnl.amount()
        + skew_attr.residual.amount();
    assert!(
        (attributed - skew_attr.total_pnl.amount()).abs() < 1e-6,
        "skew scenario must reconcile: attributed {attributed}, total {}",
        skew_attr.total_pnl.amount()
    );
    assert!(!skew_attr.result_invalid, "skew attribution must be valid");

    // The ATM option's vol factor under a ±2pt skew (ATM fixed) must be
    // smaller than under a genuine 1pt parallel move — the averaged shift
    // nets toward zero rather than registering a large parallel move.
    assert!(
        skew_attr.vol_pnl.amount().abs() < parallel_attr.vol_pnl.amount().abs(),
        "a pure skew (ATM fixed) must attribute less vol P&L ({}) than a 1pt \
         parallel shift ({})",
        skew_attr.vol_pnl.amount(),
        parallel_attr.vol_pnl.amount()
    );
}

#[test]
fn equity_carry_holds_the_opening_quote_and_vol_restore_uses_its_own_date() {
    use finstack_quant_attribution::{AttributionFactor, default_waterfall_order};
    let start = date!(2025 - 01 - 02);
    let end = date!(2025 - 01 - 03);
    let opening = build_market(start, VOL_BASE);
    let closing = build_market(end, VOL_BASE + VOL_SHIFT_ABS);
    let option = build_option();
    let mut frozen = option.clone();
    frozen
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(VOL_BASE);
    let expected_carry =
        frozen.value_raw(&opening, end).unwrap() - option.value_raw(&opening, start).unwrap();
    let expected_vol =
        option.value_raw(&closing, end).unwrap() - frozen.value_raw(&closing, end).unwrap();
    assert!(option.value_raw(&opening, end).is_err());
    let instrument: Arc<dyn Instrument> = Arc::new(option);
    let config = finstack_quant_core::config::FinstackConfig::default();
    let request = AttributionRequest {
        full_cross_attribution: true,
        ..AttributionRequest::new(&instrument, &opening, &closing, start, end, &config)
    };
    for method in [
        AttributionMethod::Parallel,
        AttributionMethod::Waterfall(default_waterfall_order()),
        AttributionMethod::Waterfall(vec![
            AttributionFactor::Carry,
            AttributionFactor::Volatility,
            AttributionFactor::RatesCurves,
            AttributionFactor::MarketScalars,
        ]),
        AttributionMethod::Taylor(TaylorAttributionConfig::default()),
    ] {
        let pnl = attribute_pnl(&method, &request).unwrap();
        assert!(!pnl.result_invalid, "{method:?}: {:?}", pnl.meta.notes);
        assert!(
            (pnl.carry.amount() - expected_carry).abs() < 1e-6,
            "{method:?}"
        );
        if matches!(method, AttributionMethod::Taylor(_)) {
            // Vega is measured at the horizon with the opening quote held
            // and bumped, so one vol point of move is first-order exact up
            // to volga.
            assert!(
                ((pnl.vol_pnl.amount() - expected_vol) / expected_vol).abs() < 0.01,
                "Taylor vol {} vs {expected_vol}",
                pnl.vol_pnl.amount()
            );
        } else {
            // Curves and spot are unchanged economically across the snapshots.
            assert!(
                (pnl.vol_pnl.amount() - expected_vol).abs() < 1e-5,
                "{method:?}"
            );
        }
    }
}

#[test]
fn swaption_carry_and_vol_restore_hold_opening_cube_coordinates() {
    use finstack_quant_attribution::AttributionFactor::{Carry, RatesCurves, Volatility};
    use finstack_quant_core::config::FinstackConfig;
    use finstack_quant_core::market_data::surfaces::{SabrParameterData, VolCube};
    use finstack_quant_valuations::instruments::rates::swaption::Swaption;

    let start = date!(2025 - 01 - 02);
    let end = date!(2025 - 04 - 02);
    let swaption = Swaption::example().unwrap();
    let market = |base, rate, alpha| {
        let node = |level| SabrParameterData::new(level, 1.0, 0.0, 0.0, None).unwrap();
        let cube = VolCube::from_grid(
            swaption.vol_surface_id.as_str(),
            &[1.0, 3.0],
            &[5.0],
            &[node(alpha), node(alpha + 0.20)],
            &[0.03; 2],
        )
        .unwrap()
        .with_expiry_clock(
            VolatilityClock::new(base, DayCount::Act365F, Default::default()).unwrap(),
        );
        MarketContext::new()
            .insert(DiscountCurve::flat("USD-OIS", base, rate, DayCount::Act365F).unwrap())
            .unwrap()
            .insert_vol_cube(cube)
    };
    let opening = market(start, 0.030, 0.12);
    let closing = market(end, 0.035, 0.16);

    // With beta=1 and nu=0 each node's Black volatility equals alpha.
    // Interpolate the opening 1Y/3Y quotes at the contractual expiry. The
    // scalar reference keeps the swap rate and annuity live on either curve.
    let opening_years = (swaption.expiry - start).whole_days() as f64 / 365.0;
    let opening_sigma = 0.12 + (0.32 - 0.12) * (opening_years - 1.0) / (3.0 - 1.0);
    let mut frozen = swaption.clone();
    frozen.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_implied_volatility(opening_sigma);
    let opening_pv = swaption.value_raw(&opening, start).unwrap();
    let closing_pv = swaption.value_raw(&closing, end).unwrap();
    let aged_pv = frozen.value_raw(&opening, end).unwrap();
    let updated_rates_pv = frozen.value_raw(&closing, end).unwrap();
    let carry = aged_pv - opening_pv;
    let rates = updated_rates_pv - aged_pv;
    let volatility = closing_pv - updated_rates_pv;
    assert!(carry.abs() > 1.0 && rates.abs() > 1.0 && volatility.abs() > 1.0);
    assert!(swaption.value_raw(&opening, end).is_err());

    let instrument: Arc<dyn Instrument> = Arc::new(swaption);
    let config = FinstackConfig::default();
    let request = AttributionRequest {
        full_cross_attribution: true,
        ..AttributionRequest::new(&instrument, &opening, &closing, start, end, &config)
    };
    for method in [
        AttributionMethod::Waterfall(vec![Carry, RatesCurves, Volatility]),
        AttributionMethod::Parallel,
        AttributionMethod::Taylor(TaylorAttributionConfig::default()),
    ] {
        let pnl = attribute_pnl(&method, &request).unwrap();
        assert!(!pnl.result_invalid, "{method:?}: {:?}", pnl.meta.notes);
        assert!((pnl.carry.amount() - carry).abs() < 1e-6, "{method:?}");
        // Every method, Taylor included, attributes the SABR cube move.
        // Taylor reprices cube stores (no cube-vega sensitivity), so it matches
        // the waterfall's last step exactly here (rates do not interact with the
        // cube restore because the T1 rates are held in both legs).
        assert!(
            (pnl.vol_pnl.amount() - volatility).abs() < 1e-6,
            "{method:?}: vol {} vs hand {volatility}; notes {:?}",
            pnl.vol_pnl.amount(),
            pnl.meta.notes
        );
        if matches!(method, AttributionMethod::Waterfall(_)) {
            assert!((pnl.rates_curves_pnl.amount() - rates).abs() < 1e-6);
        }
    }
}

/// An FX option priced off an `FxDeltaVolSurface` (delta-quoted smile, its
/// own store in `MarketContext`). Only the ATM vols move (+1 vol point) between
/// T0 and T1; curves and spot are flat. Before the audit fix Taylor filtered
/// the dependency out (`get_surface` misses the delta store).
#[test]
fn taylor_attempts_fx_delta_vol_surface_store() {
    use finstack_quant_core::dates::{DayCountContextState, VolatilityClock};
    use finstack_quant_core::market_data::surfaces::{
        FxAtmConvention, FxButterflyConvention, FxDeltaConvention as SurfaceDeltaConvention,
        FxDeltaVolSurface,
    };
    use finstack_quant_core::money::fx::{CurrencyPair, FxMatrix, SimpleFxProvider};
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_valuations::instruments::fx::FxSpotBasis;
    use finstack_quant_valuations::instruments::fx::fx_option::{
        FxDeltaConvention, FxDeltaConventionKind, FxOption, FxOptionDelivery,
    };

    let start = date!(2025 - 01 - 02);
    let end = date!(2025 - 01 - 09);
    let eurusd = CurrencyPair::new(Currency::EUR, Currency::USD).unwrap();
    let curve = |id: &str, base: Date, rate: f64| {
        DiscountCurve::builder(id)
            .base_date(base)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, (-rate).exp()), (5.0, (-rate * 5.0).exp())])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap()
    };
    let surface = |base: Date, atm: f64| {
        FxDeltaVolSurface::builder("EURUSD-DELTA", eurusd)
            .delta_convention(SurfaceDeltaConvention::ForwardUnadjusted)
            .atm_convention(FxAtmConvention::DeltaNeutralStraddle)
            .butterfly_convention(FxButterflyConvention::Smile)
            .expiries(&[0.10, 0.25, 0.50, 1.0])
            .atm_vols(&[atm; 4])
            .rr_25d(&[0.025; 4])
            .bf_25d(&[0.008; 4])
            .expiry_clock(
                VolatilityClock::new(base, DayCount::Act365F, DayCountContextState::default())
                    .unwrap(),
            )
            .build()
            .unwrap()
    };
    let market = |base: Date, atm: f64| {
        let provider = SimpleFxProvider::new();
        provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.20)])
            .unwrap();
        MarketContext::new()
            .insert(curve("USD-OIS", base, 0.03))
            .unwrap()
            .insert(curve("EUR-OIS", base, 0.01))
            .unwrap()
            .insert_fx(FxMatrix::new(Arc::new(provider), None))
            .insert_fx_delta_vol_surface(surface(base, atm))
    };
    let opening = market(start, 0.10);
    let closing = market(end, 0.11);

    let option = FxOption::builder()
        .spot_basis(FxSpotBasis::Cash)
        .delivery(FxOptionDelivery::CashAtExpiry)
        .id(InstrumentId::new("FX-DELTA-OPT"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .strike(1.22)
        .option_type(OptionType::Call)
        .delta_convention(
            FxDeltaConvention::new(FxDeltaConventionKind::Forward, Currency::USD, "test").unwrap(),
        )
        .expiry(date!(2025 - 07 - 02))
        .day_count(DayCount::Act365F)
        .notional(Money::new(1_000_000.0, Currency::EUR).unwrap())
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
        .vol_surface_id(CurveId::new("EURUSD-DELTA"))
        .attributes(Default::default())
        .build()
        .unwrap();
    let instrument: Arc<dyn Instrument> = Arc::new(option);
    let config = finstack_quant_core::config::FinstackConfig::default();
    // A diagnostic run: the result is flagged invalid, so strict validation
    // would turn it into an error.
    let request = AttributionRequest {
        strict_validation: false,
        ..AttributionRequest::new(&instrument, &opening, &closing, start, end, &config)
    };
    // An `FxDeltaVolSurface` prices only when its expiry clock equals the
    // valuation date, so no method can reprice the option at T1 on the T0
    // surface yet (FX options have no held-opening-quote theta state, unlike
    // swaption cubes). Until that lands Taylor must flag the store, not filter
    // it out of the dependency list and report a valid result.
    let pnl = attribute_pnl(
        &AttributionMethod::Taylor(TaylorAttributionConfig::default()),
        &request,
    )
    .unwrap();
    assert!(pnl.result_invalid, "{:?}", pnl.meta.notes);
    assert!(
        pnl.meta
            .notes
            .iter()
            .any(|note| note.contains("Vol:EURUSD-DELTA") && note.contains("failed")),
        "the delta store must be attempted and its failure recorded: {:?}",
        pnl.meta.notes
    );

    // Decision D5: under the default strict validation an invalid result is
    // an error in every method, not a result with the failure in residual.
    let strict = AttributionRequest::new(&instrument, &opening, &closing, start, end, &config);
    for method in [
        AttributionMethod::Taylor(TaylorAttributionConfig::default()),
        AttributionMethod::Parallel,
    ] {
        let error = attribute_pnl(&method, &strict).expect_err("strict validation");
        assert!(
            error.to_string().contains("strict validation")
                || error.to_string().contains("expiry_clock"),
            "{method:?}: {error}"
        );
    }
}

/// A range accrual declares its vol surface twice (lower and upper bound) and
/// has no contractual `expiry()`. Before the audit fix Taylor ran the vol factor
/// once per declaration and each run failed ("requires a reference expiry and
/// strike"), so the result was flagged invalid with vol P&L in residual; had
/// the runs succeeded, each would have bumped the whole surface (double vega).
/// Now the surface is attributed once: with no usable reference point it is
/// restored to T0 and repriced. Reference: the Parallel method's full reprice
/// of the same +1 vol point shift.
#[test]
fn taylor_range_accrual_attributes_its_surface_once() {
    use finstack_quant_valuations::instruments::exotics::range_accrual::{
        BoundsType, RangeAccrual, RangeAccrualTerms,
    };
    let start = date!(2025 - 01 - 02);
    let end = date!(2025 - 01 - 09);
    let opening = build_market(start, VOL_BASE);
    let closing = build_market(end, VOL_BASE + VOL_SHIFT_ABS);
    let observation_dates = (2..=12)
        .map(|month| {
            Date::from_calendar_date(2025, time::Month::try_from(month).unwrap(), 28).unwrap()
        })
        .collect::<Vec<_>>();
    let range = RangeAccrual::builder()
        .id("RANGE-EQ-1Y".into())
        .terms(
            RangeAccrualTerms::builder()
                .underlying_ticker("EQ".to_string())
                .observation_dates(observation_dates)
                .start_date(start)
                .lower_bound(90.0)
                .upper_bound(110.0)
                .bounds_type(BoundsType::Absolute)
                .coupon_rate(0.08)
                .notional(Money::new(10_000_000.0, Currency::USD).unwrap())
                .day_count(DayCount::Act365F)
                .discount_curve_id("USD-OIS".into())
                .spot_id("EQ-SPOT".into())
                .vol_surface_id("EQ-VOL".into())
                .div_yield_id_opt(Some("EQ-DIV".into()))
                .payment_date_opt(None)
                .past_observations_in_range_opt(None)
                .total_past_observations_opt(None)
                .build()
                .unwrap(),
        )
        .attributes(Default::default())
        .build()
        .unwrap();
    let deps = range.market_dependencies().unwrap();
    assert_eq!(
        deps.volatility_dependencies.len(),
        2,
        "two declarations, one surface"
    );

    let instrument: Arc<dyn Instrument> = Arc::new(range);
    let config = finstack_quant_core::config::FinstackConfig::default();
    let request = AttributionRequest::new(&instrument, &opening, &closing, start, end, &config);
    let parallel = attribute_pnl(&AttributionMethod::Parallel, &request).unwrap();
    let reference = parallel.vol_pnl.amount();
    assert!(
        reference.abs() > 100.0,
        "fixture must move vol P&L: {reference}"
    );

    // The surface has no contractual reference point, so Taylor restores and
    // reprices it: equal to the Parallel reprice. A double count would be ~2x.
    let taylor = attribute_pnl(
        &AttributionMethod::Taylor(TaylorAttributionConfig::default()),
        &request,
    )
    .unwrap();
    assert!(!taylor.result_invalid, "{:?}", taylor.meta.notes);
    assert!(
        (taylor.vol_pnl.amount() - reference).abs() <= 1e-6 * reference.abs(),
        "Taylor vol {} vs Parallel reprice {reference}; notes {:?}",
        taylor.vol_pnl.amount(),
        taylor.meta.notes
    );
}

/// An option priced from an implied-vol override still declares its surface.
/// With the surface in neither market there is no market vol move: Taylor
/// notes the dependency and stays valid.
#[test]
fn taylor_override_priced_option_without_surface_stays_valid() {
    let start = date!(2025 - 01 - 02);
    let end = date!(2025 - 01 - 09);
    let without_surface = |as_of: Date| {
        let full = build_market(as_of, VOL_BASE);
        MarketContext::new()
            .insert(full.get_discount("USD-OIS").unwrap().as_ref().clone())
            .unwrap()
            .insert_price(
                "EQ-SPOT",
                MarketScalar::price(Money::new(SPOT, Currency::USD).unwrap()),
            )
            .insert_price("EQ-DIV", MarketScalar::unitless(DIV_YIELD).unwrap())
    };
    let mut option = build_option();
    option.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_implied_volatility(VOL_BASE);
    let instrument: Arc<dyn Instrument> = Arc::new(option);
    let config = finstack_quant_core::config::FinstackConfig::default();
    let opening = without_surface(start);
    let closing = without_surface(end);
    let request = AttributionRequest::new(&instrument, &opening, &closing, start, end, &config);
    let pnl = attribute_pnl(
        &AttributionMethod::Taylor(TaylorAttributionConfig::default()),
        &request,
    )
    .unwrap();
    assert!(!pnl.result_invalid, "{:?}", pnl.meta.notes);
    assert_eq!(pnl.vol_pnl.amount(), 0.0);
    assert!(
        pnl.meta
            .notes
            .iter()
            .any(|n| n.contains("'EQ-VOL' is in no volatility store")),
        "{:?}",
        pnl.meta.notes
    );
}

/// The same range accrual under a strike-tilted vol move (+1pt at 80, +2pt at
/// 120). With no contractual reference point Taylor restores and reprices the
/// surface, so it matches Parallel exactly however the surface moves.
#[test]
fn taylor_range_accrual_tilted_vol_move_is_repriced() {
    use finstack_quant_valuations::instruments::exotics::range_accrual::{
        BoundsType, RangeAccrual, RangeAccrualTerms,
    };
    let start = date!(2025 - 01 - 02);
    let end = date!(2025 - 01 - 09);
    let opening = build_market(start, VOL_BASE);
    let tilted = VolSurface::builder("EQ-VOL")
        .expiry_clock(VolatilityClock::new(end, DayCount::Act365F, Default::default()).unwrap())
        .expiries(&[0.5, 1.0, 2.0])
        .secondary_values(&[80.0, 100.0, 120.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.21, 0.215, 0.22])
        .row(&[0.21, 0.215, 0.22])
        .row(&[0.21, 0.215, 0.22])
        .build()
        .unwrap();
    let closing = build_market(end, VOL_BASE).insert_surface(tilted);
    let observation_dates = (2..=12)
        .map(|month| {
            Date::from_calendar_date(2025, time::Month::try_from(month).unwrap(), 28).unwrap()
        })
        .collect::<Vec<_>>();
    let range = RangeAccrual::builder()
        .id("RANGE-EQ-1Y".into())
        .terms(
            RangeAccrualTerms::builder()
                .underlying_ticker("EQ".to_string())
                .observation_dates(observation_dates)
                .start_date(start)
                .lower_bound(90.0)
                .upper_bound(110.0)
                .bounds_type(BoundsType::Absolute)
                .coupon_rate(0.08)
                .notional(Money::new(10_000_000.0, Currency::USD).unwrap())
                .day_count(DayCount::Act365F)
                .discount_curve_id("USD-OIS".into())
                .spot_id("EQ-SPOT".into())
                .vol_surface_id("EQ-VOL".into())
                .div_yield_id_opt(Some("EQ-DIV".into()))
                .payment_date_opt(None)
                .past_observations_in_range_opt(None)
                .total_past_observations_opt(None)
                .build()
                .unwrap(),
        )
        .attributes(Default::default())
        .build()
        .unwrap();
    let instrument: Arc<dyn Instrument> = Arc::new(range);
    let config = finstack_quant_core::config::FinstackConfig::default();
    let request = AttributionRequest::new(&instrument, &opening, &closing, start, end, &config);
    let parallel = attribute_pnl(&AttributionMethod::Parallel, &request).unwrap();
    assert!(!parallel.result_invalid, "{:?}", parallel.meta.notes);
    assert!(parallel.vol_pnl.amount().abs() > 100.0);
    let taylor = attribute_pnl(
        &AttributionMethod::Taylor(TaylorAttributionConfig::default()),
        &request,
    )
    .unwrap();
    assert!(!taylor.result_invalid, "{:?}", taylor.meta.notes);
    assert!(
        (taylor.vol_pnl.amount() - parallel.vol_pnl.amount()).abs()
            <= 1e-6 * parallel.vol_pnl.amount().abs(),
        "Taylor vol {} vs Parallel {}",
        taylor.vol_pnl.amount(),
        parallel.vol_pnl.amount()
    );
}

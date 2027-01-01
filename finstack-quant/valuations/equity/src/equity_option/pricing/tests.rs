//! Unit tests for equity-option Black-Scholes, tree, lifecycle, and dividend pricing.

use super::black::EquityOptionGreeks;
use super::inputs::adjust_spot_for_discrete_dividends;
use super::*;
use crate::equity_option::types::{EquityOption, EquityOptionExercise};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::VolSurface;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_models::types::{ExerciseStyle, OptionType};
use finstack_quant_valuations_core::instruments::pricing_overrides::ThetaDayBasis;
use finstack_quant_valuations_core::instruments::{Instrument, SettlementType};
use finstack_quant_valuations_core::pricer::ModelKey;
use time::Month;

pub(super) fn date(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, Month::try_from(month).expect("valid month"), day)
        .expect("valid date")
}

pub(super) fn market(as_of: Date, spot: f64, vol: f64, rate: f64, div_yield: f64) -> MarketContext {
    let curve = DiscountCurve::flat("USD-OIS", as_of, rate, DayCount::Act365F).expect("curve");
    let surface = VolSurface::builder("SPX-VOL")
        .expiry_clock(finstack_quant_valuations_test_support::volatility::act365f_clock(as_of))
        .expiries(&[0.25, 0.5, 1.0, 2.0])
        .secondary_values(&[80.0, 100.0, 120.0, 150.0])
        .secondary_axis(finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike)
        .quote_type(finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal)
        .interpolation_mode(finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol)
        .row(&[vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol])
        .build()
        .expect("surface");

    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert_surface(surface)
        .insert_price(
            "SPX-SPOT",
            MarketScalar::unitless(spot).expect("valid scalar"),
        )
        .insert_price(
            "SPX-DIV",
            MarketScalar::unitless(div_yield).expect("valid scalar"),
        )
}

pub(super) fn option(
    expiry: Date,
    option_type: OptionType,
    exercise_style: ExerciseStyle,
) -> EquityOption {
    EquityOption::builder()
        .id(InstrumentId::new("EQ-OPT-TEST"))
        .underlying_ticker("SPX".to_string())
        .strike(100.0)
        .option_type(option_type)
        .exercise_style(exercise_style)
        .expiry(expiry)
        .exercise_dates_opt(matches!(exercise_style, ExerciseStyle::Bermudan).then(|| vec![expiry]))
        .quantity(100.0)
        .currency(Currency::USD)
        .day_count(DayCount::Act365F)
        .settlement(SettlementType::Cash)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .spot_id("SPX-SPOT".into())
        .vol_surface_id(CurveId::new("SPX-VOL"))
        .div_yield_id_opt(Some(PriceId::new("SPX-DIV")))
        .attributes(Attributes::new())
        .build()
        .expect("equity option")
}

#[test]
fn equity_option_default_equals_black76_for_pv_and_raw() {
    let as_of = date(2025, 1, 1);
    let option = option(date(2026, 1, 1), OptionType::Call, ExerciseStyle::European);
    let market = market(as_of, 100.0, 0.20, 0.03, 0.01);
    let registry = crate::EQUITY.pricers();

    let default = option
        .price_with_metrics(
            &market,
            as_of,
            &[],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("default equity-option price");
    let black_scholes = registry
        .price_with_metrics(
            &option,
            ModelKey::BlackScholes,
            &market,
            as_of,
            &[],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("BlackScholes equity-option price");
    let default_raw = option
        .value_raw(&market, as_of)
        .expect("default equity-option raw price");
    let black_scholes_raw = registry
        .price_raw(&option, ModelKey::BlackScholes, &market, as_of)
        .expect("BlackScholes equity-option raw price");

    assert_eq!(default.value, black_scholes.value);
    assert_eq!(default_raw, black_scholes_raw);
    assert!(
        registry
            .price_with_metrics(
                &option,
                ModelKey::Black76,
                &market,
                as_of,
                &[],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .is_err(),
        "EquityOption Black76 alias must be retired"
    );
}

#[test]
fn capture_tree_embedded_equity_tree_reconciles_unit_pv() {
    use finstack_quant_models::capture::{CaptureRequest, TreeWindow};
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::metrics::MetricId;

    let as_of = date(2025, 1, 1);
    let option = option(date(2026, 1, 1), OptionType::Put, ExerciseStyle::American);
    let market = market(as_of, 95.0, 0.20, 0.05, 0.0);
    let registry = crate::EQUITY.pricers();
    let price = |options| {
        registry
            .price_with_metrics(
                &option,
                ModelKey::Tree,
                &market,
                as_of,
                &[MetricId::Delta],
                options,
            )
            .expect("Tree early exercise")
    };
    let ordinary = price(PricingOptions::default());
    black::TREE_PRICES.with(|n| n.set(0));
    let captured = price(PricingOptions::default().with_capture(CaptureRequest {
        tree: Some(TreeWindow::default()),
        paths: None,
    }));
    assert_eq!(ordinary.value, captured.value);
    assert_eq!(
        ordinary.metric(MetricId::Delta),
        captured.metric(MetricId::Delta)
    );
    assert_eq!(black::TREE_PRICES.with(|n| n.get()), 3);
    assert!(ordinary.capture.is_none());
    let tree = captured
        .capture
        .expect("capture")
        .tree
        .expect("embedded tree");
    assert_eq!(tree.model, "leisen_reimer");
    assert_eq!(tree.currency.as_deref(), Some("USD"));
    assert_eq!(tree.quantity, Some(option.quantity));
    assert_eq!(tree.nodes.len(), 15);
    assert_eq!(tree.edges.len(), 20);
    assert!(tree.truncated);
    assert_eq!(tree.nodes[0].value, tree.root_value);
    assert_eq!(tree.nodes[0].spot, Some(95.0));
    // QuantLib 1.43 Leisen-Reimer American put, 201 steps. Check
    // the per-share root and the USD premium for 100 shares separately.
    assert!((tree.root_value.expect("root") - 8.447_814_267_888_18).abs() < 1e-10);
    assert!((captured.value.amount() - 844.781_426_788_818).abs() < 1e-8);
    assert_eq!(captured.value.currency(), option.currency);
}

#[test]
fn expiry_requires_observed_lifecycle_state() {
    let expiry = date(2025, 6, 20);
    let option = option(expiry, OptionType::Call, ExerciseStyle::European);
    let error = compute_pv(&option, &market(expiry, 120.0, 0.2, 0.05, 0.0), expiry)
        .expect_err("expiry without an observation must fail");
    assert!(error.to_string().contains("exercise/expiry observation"));
}

#[test]
fn cash_exercise_remains_until_payment() {
    let expiry = date(2025, 6, 20);
    let settlement = date(2025, 6, 23);
    let mut option = option(expiry, OptionType::Call, ExerciseStyle::European);
    option.exercise = Some(EquityOptionExercise::new(expiry, 120.0, settlement, true));
    let market = market(expiry, 121.0, 0.2, 0.05, 0.0);

    let pv = compute_pv(&option, &market, expiry)
        .expect("fixed cash payoff")
        .amount();
    // USD 2,000 fixed cash, three days at 5% continuous ACT/365F.
    assert!((pv - 1999.17825105587).abs() < 1e-9);

    let after_settlement = date(2025, 6, 24);
    assert!(
        compute_pv(&option, &market, after_settlement).is_err(),
        "past-due exercised option without discharge proof must error"
    );
    option.exercise =
        Some(EquityOptionExercise::new(expiry, 120.0, settlement, true).with_discharged(true));
    assert_eq!(
        compute_pv(&option, &market, after_settlement)
            .expect("discharged settled option")
            .amount(),
        0.0
    );
}

#[test]
fn physical_exercise_marks_delivery_obligation() {
    let expiry = date(2025, 6, 20);
    let settlement = date(2025, 6, 23);
    let mut option = option(expiry, OptionType::Call, ExerciseStyle::European);
    option.settlement = SettlementType::Physical;
    option.exercise = Some(EquityOptionExercise::new(expiry, 120.0, settlement, true));
    let market = market(expiry, 121.0, 0.2, 0.05, 0.0);

    let pv = compute_pv(&option, &market, expiry)
        .expect("physical delivery mark")
        .amount();
    // USD 12,100 delivery less the strike payment deferred three days.
    assert!((pv - 2104.10874472066).abs() < 1e-9);
    let greeks = compute_greeks(&option, &market, expiry).expect("delivery risk");
    assert!((greeks.delta - 100.0).abs() < 1e-12);
}

#[test]
fn american_discrete_dividend_preserves_pre_exercise_spot() {
    let as_of = date(2025, 1, 2);
    let expiry = date(2026, 1, 2);
    let mut american = option(expiry, OptionType::Call, ExerciseStyle::American);
    american.div_yield_id = None;
    american.strike = 50.0;
    american
        .instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
    american.discrete_dividends = vec![
        finstack_quant_core::market_data::dividends::DividendEvent::new(
            "div-0",
            date(2025, 2, 3),
            date(2025, 2, 3),
            finstack_quant_core::money::Money::new(
                20.0,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("div money"),
        )
        .expect("div event"),
    ];
    american.validate().expect("valid discrete-dividend option");
    let mut european = american.clone();
    european.exercise_style = ExerciseStyle::European;
    let market = market(as_of, 100.0, 0.2, 0.05, 0.0);

    let american_pv = compute_pv(&american, &market, as_of)
        .expect("American discrete-dividend price")
        .amount();
    let european_pv = compute_pv(&european, &market, as_of)
        .expect("European escrowed-dividend price")
        .amount();

    assert!(american_pv >= 5000.0);
    assert!(
        american_pv > european_pv,
        "large near-term dividend should create an early-exercise premium"
    );
}

#[test]
fn theta_day_basis_is_explicit_and_configurable() {
    let as_of = date(2025, 1, 2);
    let expiry = date(2026, 1, 2);
    let calendar = option(expiry, OptionType::Call, ExerciseStyle::European);
    let mut trading = calendar.clone();
    trading.metric_pricing_overrides.theta_day_basis = Some(ThetaDayBasis::Trading252);
    let market = market(as_of, 100.0, 0.2, 0.05, 0.01);

    let calendar_theta = compute_greeks(&calendar, &market, as_of)
        .expect("calendar theta")
        .theta;
    let trading_theta = compute_greeks(&trading, &market, as_of)
        .expect("trading theta")
        .theta;
    // QuantLib 1.43 theta for 100 calls per calendar or trading day.
    assert!((calendar_theta - (-1.57031971150934)).abs() < 1e-12);
    assert!((trading_theta - (-2.27447101071789)).abs() < 1e-12);
}

#[test]
fn test_adjust_spot_for_discrete_dividends_single() {
    // Stock at $100, dividend of $2 in 0.25 years, r = 5%
    let s_adj = adjust_spot_for_discrete_dividends(100.0, 0.05, &[(0.25, 2.0)])
        .expect("valid adjusted spot");
    // PV(div) = 2 × e^{-0.05×0.25} ≈ 1.9751
    assert!((s_adj - 98.0248).abs() < 0.01);
}

#[test]
fn test_adjust_spot_for_discrete_dividends_multiple() {
    let s_adj = adjust_spot_for_discrete_dividends(100.0, 0.05, &[(0.25, 1.5), (0.5, 1.5)])
        .expect("valid adjusted spot");
    let expected = 97.0556684312167; // Prepaid spot at continuous 5%.
    assert!((s_adj - expected).abs() < 1e-10);
}

#[test]
fn test_adjust_spot_for_discrete_dividends_rejects_nonpositive_result() {
    let error = adjust_spot_for_discrete_dividends(1.0, 0.01, &[(0.1, 50.0)])
        .expect_err("dividend PV above spot must fail");
    assert!(
        error
            .to_string()
            .contains("escrowed-dividend model invalid")
    );
}

#[test]
fn test_adjust_spot_for_discrete_dividends_empty() {
    let s_adj = adjust_spot_for_discrete_dividends(100.0, 0.05, &[]).expect("unchanged spot");
    assert!((s_adj - 100.0).abs() < 1e-12);
}

#[test]
fn test_adjust_spot_for_discrete_dividends_skips_past() {
    // Dividend at t=0 or negative should be skipped
    let s_adj = adjust_spot_for_discrete_dividends(100.0, 0.05, &[(0.0, 5.0), (-0.1, 3.0)])
        .expect("past dividends ignored");
    assert!((s_adj - 100.0).abs() < 1e-12);
}

/// Escrowed-dividend rho must include the `∂S*/∂r` chain-rule term.
///
/// With discrete dividends the BS inputs use `S* = S − Σ D·e^{−r·t}`, which
/// depends on `r`. The analytic rho from `compute_greeks` must therefore
/// match a finite-difference rho computed by bumping the discount-curve
/// rate (which re-derives `S*` at the bumped rate). Before the fix, rho
/// held `S*` fixed and disagreed with the FD rho by `delta·∂S*/∂r`.
#[test]
fn escrowed_dividend_rho_includes_spot_rate_sensitivity() {
    let as_of = date(2025, 1, 1);
    let expiry = date(2026, 1, 1); // ~1y
    let mut opt = option(expiry, OptionType::Call, ExerciseStyle::European);
    opt.div_yield_id = None;
    // A sizeable dividend mid-life makes ∂S*/∂r materially non-zero.
    opt.discrete_dividends = vec![
        finstack_quant_core::market_data::dividends::DividendEvent::new(
            "div-0",
            date(2025, 7, 1),
            date(2025, 7, 1),
            finstack_quant_core::money::Money::new(
                8.0,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("div money"),
        )
        .expect("div event"),
    ];

    let base_rate = 0.04;
    let analytic = compute_greeks(&opt, &market(as_of, 100.0, 0.20, base_rate, 0.0), as_of)
        .expect("analytic greeks")
        .rho;

    // QuantLib 1.43 central 1 bp USD rho, revaluing the escrowed
    // day-181 dividend at each rate.
    let fd_rho: f64 = 0.381809065745244;

    let denom = analytic.abs().max(fd_rho.abs()).max(1e-9);
    assert!(
        (analytic - fd_rho).abs() / denom < 5e-3,
        "escrowed-dividend rho must match FD rho of the full PV (which \
         re-derives S* at the bumped rate): analytic={analytic} fd={fd_rho}"
    );

    // QuantLib rho holding the prepaid spot fixed, in USD per bp.
    let naive = 0.36404127023334;
    assert!(
        (analytic - naive).abs() / denom > 1e-3,
        "the ∂S*/∂r correction must move rho away from the S*-fixed value: \
         analytic={analytic} naive={naive}"
    );
}

#[test]
fn cash_settlement_has_zero_delta_at_expiry() {
    let as_of = date(2025, 1, 1);
    let mut call = option(as_of, OptionType::Call, ExerciseStyle::European);
    let mut put = option(as_of, OptionType::Put, ExerciseStyle::European);
    call.exercise = Some(EquityOptionExercise::new(as_of, 100.0, as_of, true));
    put.exercise = Some(EquityOptionExercise::new(as_of, 100.0, as_of, true));
    let curves = market(as_of, 100.0, 0.20, 0.03, 0.01);

    let call_greeks = compute_greeks(&call, &curves, as_of).expect("call greeks");
    let put_greeks = compute_greeks(&put, &curves, as_of).expect("put greeks");

    assert_eq!(call_greeks, EquityOptionGreeks::default());
    assert_eq!(put_greeks, EquityOptionGreeks::default());
}

/// Short-dated tree FD gamma must be well-conditioned.
///
/// An American call on a non-dividend-paying underlying is never optimally
/// exercised early, so its price (and gamma) equals the European value.
/// For a short-dated near-ATM option the analytic BS gamma is therefore a
/// reliable oracle. With the old 1%-of-spot gamma bump the tree second
/// difference is noise-dominated and gamma drifts well off the analytic
/// value; the wider `σ√t`-scaled bump keeps it close.
#[test]
fn short_dated_tree_gamma_is_well_conditioned() {
    let as_of = date(2025, 1, 1);
    // ~3-week expiry: short enough that a 1%-of-spot bump is noise-prone.
    let expiry = date(2025, 1, 22);
    let mut american = option(expiry, OptionType::Call, ExerciseStyle::American);
    american
        .instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
    american
        .metric_pricing_overrides
        .bump_config
        .spot_bump_decimal = Some(0.02);
    // Zero dividend yield => American call == European call.
    let curves = market(as_of, 100.0, 0.20, 0.03, 0.0);

    let tree_greeks = compute_greeks(&american, &curves, as_of).expect("tree greeks");

    // QuantLib 1.43 European gamma for 100 ATM calls over 21 days.
    let analytic = 8.30110710418228;

    assert!(
        analytic > 0.0 && tree_greeks.gamma > 0.0,
        "gamma must be positive: analytic={analytic} tree={}",
        tree_greeks.gamma
    );
    let rel_err = (tree_greeks.gamma - analytic).abs() / analytic;
    assert!(
        rel_err < 0.05,
        "short-dated tree gamma must track analytic gamma within 5%: \
         analytic={analytic} tree={} rel_err={rel_err}",
        tree_greeks.gamma
    );
}

#[test]
fn test_american_call_tree_path_prices_above_european() {
    let as_of = date(2025, 1, 1);
    let expiry = date(2025, 7, 1);
    let european = option(expiry, OptionType::Call, ExerciseStyle::European);
    let mut american = option(expiry, OptionType::Call, ExerciseStyle::American);
    american
        .instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
    american
        .metric_pricing_overrides
        .bump_config
        .spot_bump_decimal = Some(0.02);
    let curves = market(as_of, 105.0, 0.22, 0.03, 0.01);

    let european_pv = compute_pv(&european, &curves, as_of).expect("european pv");
    let american_pv = compute_pv(&american, &curves, as_of).expect("american pv");

    assert!(american_pv.amount().is_finite());
    // Exercise dominance compares the same discretization. LR's finite
    // European approximation can lie either side of the analytic value.
    let mut at_expiry = european;
    at_expiry.exercise_style = ExerciseStyle::Bermudan;
    at_expiry.exercise_dates = Some(vec![expiry]);
    let tree_european = compute_pv(&at_expiry, &curves, as_of).expect("European lattice");
    assert!(american_pv.amount() >= tree_european.amount());
    assert!((tree_european.amount() - european_pv.amount()).abs() < 1.0);
    // QuantLib 1.43 BlackCalculator, USD for 100 calls.
    assert!((european_pv.amount() - 968.935185906171).abs() < 1e-8);
}

#[test]
fn bermudan_schedule_rejects_out_of_order_and_post_expiry_rights() {
    let as_of = date(2025, 1, 1);
    let expiry = date(2025, 7, 1);
    let mut filtered = option(expiry, OptionType::Put, ExerciseStyle::Bermudan);
    let mut noisy = option(expiry, OptionType::Put, ExerciseStyle::Bermudan);
    filtered.exercise_dates = Some(vec![date(2025, 3, 1), date(2025, 5, 1)]);
    noisy.exercise_dates = Some(vec![
        as_of,
        date(2024, 12, 15),
        date(2025, 3, 1),
        date(2025, 5, 1),
        date(2025, 8, 1),
    ]);
    let curves = market(as_of, 95.0, 0.25, 0.03, 0.0);

    let filtered_pv = compute_pv(&filtered, &curves, as_of).expect("filtered bermudan pv");
    assert!(filtered_pv.amount() > 0.0);
    assert!(compute_pv(&noisy, &curves, as_of).is_err());
}

#[test]
fn dated_bermudan_keeps_the_day_after_a_dividend_distinct() {
    let as_of = date(2025, 1, 1);
    let mut trade = option(date(2026, 1, 1), OptionType::Call, ExerciseStyle::Bermudan);
    trade.quantity = 1.0;
    trade.strike = 99.0;
    trade.discrete_dividends = vec![
        finstack_quant_core::market_data::dividends::DividendEvent::new(
            "div-0",
            as_of + time::Duration::days(181),
            as_of + time::Duration::days(181),
            finstack_quant_core::money::Money::new(
                3.0,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("div money"),
        )
        .expect("div event"),
    ];
    trade.exercise_dates = Some(vec![as_of + time::Duration::days(182)]);
    let curves = market(as_of, 100.0, 0.2, 0.0, 0.0);
    let price = compute_pv(&trade, &curves, as_of)
        .expect("dated 365-step LR")
        .amount();
    // Independently priced by QuantLib 1.43 on 365 LR steps, S*=97 and K=99.
    assert!((price - 6.846724486800689).abs() < 1e-9, "{price}");
    trade
        .instrument_pricing_overrides
        .model_config
        .tree_node_budget = Some(67_160);
    assert!(compute_pv(&trade, &curves, as_of).is_err());
}

#[test]
fn canonical_theta_uses_calendar_365_basis() {
    let as_of = date(2025, 1, 1);
    let expiry = date(2026, 1, 1);
    let curves = market(as_of, 100.0, 0.20, 0.03, 0.0);
    let option = option(expiry, OptionType::Call, ExerciseStyle::European);
    let theta = finstack_quant_valuations_core::instruments::OptionGreeksProvider::option_greeks(
        &option,
        &curves,
        as_of,
        &finstack_quant_valuations_core::instruments::OptionGreeksRequest {
            greek: finstack_quant_valuations_core::instruments::OptionGreekKind::Theta,
            base_pv: None,
            bumps: finstack_quant_valuations_core::instruments::GreekBumps::default(),
        },
    )
    .map(|greeks| greeks.theta)
    .expect("theta")
    .expect("supported");
    // QuantLib 1.43 daily USD theta on 100 calls.
    let expected = -1.47408165577032;

    assert!((theta - expected).abs() < 1e-12);
}

#[test]
fn option_rejects_spot_price_in_wrong_currency() {
    let as_of = date(2025, 1, 1);
    let expiry = date(2026, 1, 1);
    let curves = market(as_of, 100.0, 0.20, 0.03, 0.0).insert_price(
        "SPX-SPOT",
        MarketScalar::price(Money::from((100_i64, Currency::EUR))),
    );
    let option = option(expiry, OptionType::Call, ExerciseStyle::European);

    assert!(matches!(
        compute_pv(&option, &curves, as_of),
        Err(finstack_quant_core::Error::CurrencyMismatch {
            expected: Currency::USD,
            actual: Currency::EUR,
        })
    ));
}

#[test]
fn post_expiry_value_and_greeks_are_zero_without_market_data() {
    let expiry = date(2025, 1, 1);
    let as_of = date(2025, 1, 2);
    let mut option = option(expiry, OptionType::Call, ExerciseStyle::European);
    option.exercise = Some(EquityOptionExercise::new(expiry, 100.0, expiry, false));
    let empty = MarketContext::new();
    let pv = compute_pv(&option, &empty, as_of).expect("post-expiry PV");
    let greeks = compute_greeks(&option, &empty, as_of).expect("post-expiry greeks");
    assert_eq!(pv.amount(), 0.0);
    assert_eq!(greeks.delta, 0.0);
    assert_eq!(greeks.gamma, 0.0);
    assert_eq!(greeks.vega, 0.0);
}

/// The July 4 holiday leaves one NYSE business day in the four-day interval.
fn holiday_surface(near_vol: f64) -> VolSurface {
    use finstack_quant_core::dates::{DayCountContextState, VolatilityClock};
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
    };
    let context = DayCountContextState::new(Some("nyse".into()), None, None, None, None).unwrap();
    let clock = VolatilityClock::new(date(2025, 7, 3), DayCount::Bus252, context).unwrap();
    VolSurface::builder("SPX-VOL")
        .expiry_clock(clock)
        .expiries(&[0.003_968_253_968_253_968, 0.010_958_904_109_589_041])
        .secondary_values(&[100.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[near_vol])
        .row(&[0.40])
        .build()
        .unwrap()
}

#[test]
fn holiday_clock_prices_source_expiry_and_reports_quote_vega() {
    let as_of = date(2025, 7, 3);
    let mut call = option(date(2025, 7, 7), OptionType::Call, ExerciseStyle::European);
    call.quantity = 1.0;
    let curves = market(as_of, 100.0, 0.20, 0.0, 0.0);
    let curves = curves.insert_surface(holiday_surface(0.20));
    let pv = call.value_raw(&curves, as_of).unwrap();
    // ATM Black references for one trading day at 20%, vega per vol point.
    assert!((pv - 0.502616705).abs() < 1e-6);
    let quote_vega = 0.0251305028361365;
    let native_vega = compute_greeks(&call, &curves, as_of).unwrap().vega;
    assert!(
        (native_vega - quote_vega).abs() < 1e-7,
        "{native_vega} vs {quote_vega}"
    );
}

#[test]
fn horizon_holds_opening_quote_while_direct_valuation_requires_current_calibration() {
    let as_of = date(2025, 7, 3);
    let tomorrow = date(2025, 7, 4);
    let call = option(date(2025, 7, 7), OptionType::Call, ExerciseStyle::European);
    let curves = market(as_of, 100.0, 0.20, 0.0, 0.0).insert_surface(holiday_surface(0.20));
    let error = call
        .value(&curves, tomorrow)
        .expect_err("stale calibration");
    assert!(error.to_string().contains("anchored"), "{error}");
    let held = call
        .theta_observed_state(&curves, as_of, tomorrow, call.default_model())
        .unwrap()
        .unwrap();
    let mut frozen_model = call.clone();
    frozen_model
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.120350018629525); // One trading day over four calendar days.
    assert!(
        (held.value_raw(&curves, tomorrow).unwrap()
            - frozen_model.value_raw(&curves, tomorrow).unwrap())
        .abs()
            < 1e-8
    );
    use finstack_quant_valuations_core::metrics::MetricId;
    let metrics = [MetricId::Theta, MetricId::Charm, MetricId::Color];
    let price_metrics = |trade: &EquityOption| {
        crate::EQUITY
            .pricers()
            .price_with_metrics(
                trade,
                ModelKey::BlackScholes,
                &curves,
                as_of,
                &metrics,
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .unwrap()
    };
    let from_surface = price_metrics(&call);
    let from_scalar = price_metrics(&frozen_model);
    for metric in metrics {
        assert!(
            (from_surface.get_measures()[&metric] - from_scalar.get_measures()[&metric]).abs()
                < 1e-7,
            "{metric}"
        );
    }
    // A selected parameterized model does not need the auxiliary Black surface.
    assert!(
        call.theta_observed_state(
            &MarketContext::new(),
            as_of,
            tomorrow,
            ModelKey::HestonFourier
        )
        .unwrap()
        .is_none()
    );
}

#[test]
fn equity_surface_requires_dated_calibration_positive_source_time_and_pathwise_clock() {
    use finstack_quant_valuations_test_support::volatility::flat_vol_surface;
    let as_of = date(2025, 7, 3);
    let expiry = date(2025, 7, 7);
    let curves = market(as_of, 100.0, 0.20, 0.0, 0.0);
    let mut call = option(expiry, OptionType::Call, ExerciseStyle::European);
    let unclocked =
        curves
            .clone()
            .insert_surface(flat_vol_surface("SPX-VOL", &[1.0], &[100.0], 0.20, None));
    let error = call.value(&unclocked, as_of).expect_err("missing clock");
    assert!(error.to_string().contains("expiry_clock"), "{error}");
    call.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.0);
    assert_eq!(call.value_raw(&unclocked, as_of).unwrap(), 0.0);
    let mut american = call.clone();
    american.exercise_style = ExerciseStyle::American;
    assert!(american.value_raw(&unclocked, as_of).unwrap().abs() < 1e-10);
    call.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = None;
    let curves = curves.insert_surface(holiday_surface(0.20));
    // A Friday holiday to a Sunday expiry has zero business time.
    let friday = date(2025, 7, 4);
    let source = holiday_surface(0.20);
    let clock = source.expiry_clock().unwrap();
    let zero_clock = finstack_quant_core::dates::VolatilityClock::new(
        friday,
        clock.get_day_count(),
        clock.get_context().clone(),
    )
    .unwrap();
    let sunday = option(date(2025, 7, 6), OptionType::Call, ExerciseStyle::European);
    let error = sunday
        .value(
            &curves
                .clone()
                .insert_surface(source.with_expiry_clock(zero_clock)),
            friday,
        )
        .expect_err("future expiry with zero business time");
    assert!(error.to_string().contains("invalid time"), "{error}");
    for style in [ExerciseStyle::American, ExerciseStyle::Bermudan] {
        let early = option(expiry, OptionType::Call, style);
        let error = early
            .value(&curves, as_of)
            .expect_err("intermediate exercise clock");
        assert!(error.to_string().contains("matching"), "{error}");
    }
    call.div_yield_id = None;
    call.discrete_dividends = vec![
        finstack_quant_core::market_data::dividends::DividendEvent::new(
            "div-0",
            date(2025, 7, 5),
            date(2025, 7, 5),
            finstack_quant_core::money::Money::new(
                1.0,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("div money"),
        )
        .expect("div event"),
    ];
    let error = call
        .value(&curves, as_of)
        .expect_err("dividend before expiry");
    assert!(error.to_string().contains("matching"), "{error}");
}

#[test]
fn native_greeks_respect_registry_replacements_in_any_order() {
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};
    use finstack_quant_valuations_core::pricer::InstrumentType;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    struct Replacement {
        calls: AtomicUsize,
        fail: bool,
    }
    impl MetricCalculator for Replacement {
        fn calculate(&self, _: &mut MetricContext) -> finstack_quant_core::Result<f64> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            if self.fail {
                return Err(finstack_quant_core::Error::Validation(
                    "custom gamma failed".into(),
                ));
            }
            Ok(123.0)
        }
    }
    let as_of = date(2025, 1, 1);
    let opt = option(date(2026, 1, 1), OptionType::Call, ExerciseStyle::European);
    let curves = market(as_of, 100.0, 0.20, 0.03, 0.01);
    for fail in [false, true] {
        let replacement = Arc::new(Replacement {
            calls: AtomicUsize::new(0),
            fail,
        });
        let mut registry = crate::EQUITY.metrics().clone();
        registry.replace_metric(
            MetricId::Gamma,
            Arc::<Replacement>::clone(&replacement),
            &[InstrumentType::EquityOption],
        );
        let options = PricingOptions::default().with_metric_registry(Arc::new(registry));
        for ids in [
            vec![MetricId::Delta],
            vec![MetricId::Gamma],
            vec![MetricId::Delta, MetricId::Gamma],
            vec![MetricId::Gamma, MetricId::Delta, MetricId::Gamma],
        ] {
            let result = opt.price_with_metrics(&curves, as_of, &ids, options.clone());
            let requests_gamma = ids.contains(&MetricId::Gamma);
            assert_eq!(
                replacement.calls.swap(0, Ordering::Relaxed),
                usize::from(requests_gamma),
                "{ids:?}"
            );
            if fail && requests_gamma {
                assert!(
                    result
                        .expect_err("failed replacement")
                        .to_string()
                        .contains("custom gamma failed")
                );
            } else {
                let result = result.expect("registered Greeks");
                assert_eq!(
                    result.metric(MetricId::Gamma),
                    requests_gamma.then_some(123.0)
                );
                assert_eq!(result.metric(MetricId::ThetaPeriodDays), None);
            }
        }
    }
}

#[test]
fn native_greeks_cache_is_scoped_to_market_and_theta_horizon() {
    use finstack_quant_core::dates::Tenor;
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::metrics::MetricId;
    let as_of = date(2025, 1, 1);
    let mut opt = option(date(2026, 1, 1), OptionType::Call, ExerciseStyle::European);
    let mut deltas = Vec::new();
    for spot in [95.0, 105.0] {
        let curves = market(as_of, spot, 0.20, 0.03, 0.01);
        for (tenor, expected_days) in [(Tenor::daily(), None), (Tenor::weekly(), Some(7.0))] {
            opt.metric_pricing_overrides.theta_period = Some(tenor);
            let price = |ids: &[MetricId]| {
                opt.price_with_metrics(&curves, as_of, ids, PricingOptions::default())
                    .expect("option Greeks")
            };
            let delta = price(&[MetricId::Delta])
                .metric(MetricId::Delta)
                .expect("delta");
            let theta = price(&[MetricId::Theta])
                .metric(MetricId::Theta)
                .expect("theta");
            for ids in [
                [MetricId::Theta, MetricId::Delta],
                [MetricId::Delta, MetricId::Theta],
            ] {
                let result = price(&ids);
                assert_eq!(result.metric(MetricId::Delta), Some(delta));
                assert_eq!(result.metric(MetricId::Theta), Some(theta));
                assert_eq!(result.metric(MetricId::ThetaPeriodDays), expected_days);
            }
            deltas.push(delta);
        }
    }
    assert!(deltas[0] < deltas[2]);
}

#[test]
fn american_tree_prices_per_greek_menu() {
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::metrics::MetricId;

    let as_of = date(2025, 1, 1);
    let opt = option(date(2026, 1, 1), OptionType::Call, ExerciseStyle::American);
    let curves = market(as_of, 100.0, 0.20, 0.03, 0.01);
    let value = opt.value(&curves, as_of).expect("American option");
    for (ids, count) in [
        (vec![], 1),
        (vec![MetricId::Delta], 3),
        (vec![MetricId::Gamma], 3),
        (vec![MetricId::Vega], 3),
        (vec![MetricId::Rho], 3),
        (vec![MetricId::Theta], 2),
        (vec![MetricId::Delta, MetricId::Theta], 4),
        (vec![MetricId::Theta, MetricId::Delta], 4),
        (
            vec![
                MetricId::Gamma,
                MetricId::Delta,
                MetricId::Theta,
                MetricId::Vega,
                MetricId::Rho,
            ],
            10,
        ),
    ] {
        black::TREE_PRICES.with(|n| n.set(0));
        let result = opt
            .price_with_metrics(&curves, as_of, &ids, PricingOptions::default())
            .expect("American option");
        assert_eq!(black::TREE_PRICES.with(|n| n.get()), count, "{ids:?}");
        assert_eq!(result.value, value, "{ids:?}");
        for id in ids {
            assert!(result.metric(id).is_some_and(|v| v.is_finite() && v != 0.0));
        }
    }
}

#[test]
fn tree_greeks_match_quantlib_leisen_reimer_references() {
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::metrics::MetricId;
    let as_of = date(2025, 1, 1);
    let next = date(2025, 1, 2);
    let expiry = date(2025, 1, 22);
    // QuantLib 1.43 Leisen–Reimer on the prepaid stock, 63 steps to
    // align the dividend on day one and 51 after the roll. USD for 100
    // puts. Exercise begins ex-dividend. Only rho differs by style.
    for (style, exercise_dates, rho) in [
        (ExerciseStyle::American, None, -0.031_918_678_189_711),
        (
            ExerciseStyle::Bermudan,
            Some(vec![next, expiry]),
            -0.034_093_873_430_632,
        ),
    ] {
        let mut opt = option(expiry, OptionType::Put, style);
        opt.instrument_pricing_overrides
            .model_config
            .vol_surface_extrapolation =
            finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
        opt.exercise_dates = exercise_dates;
        opt.discrete_dividends = vec![
            finstack_quant_core::market_data::dividends::DividendEvent::new(
                "div-0",
                next,
                next,
                finstack_quant_core::money::Money::new(
                    1.0,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("div money"),
            )
            .expect("div event"),
        ];
        opt.instrument_pricing_overrides.model_config.tree_steps = Some(51);
        opt.metric_pricing_overrides.bump_config.spot_bump_decimal = Some(0.01);
        opt.metric_pricing_overrides.bump_config.vol_bump_decimal = Some(0.01);
        opt.metric_pricing_overrides.bump_config.rate_bump_bp = Some(100.0);
        // Central spot widths USD 1 and 2, vega per vol point, rho per
        // bp from 1% rate shocks and one day of theta on the ex-date.
        let expected = [
            (MetricId::Delta, -57.319_426_643_561),
            (MetricId::Gamma, 8.138_637_908_476),
            (MetricId::Vega, 9.311_196_612_639),
            (MetricId::Rho, rho),
            (MetricId::Theta, -4.486_945_974_945),
        ];
        let curves = market(as_of, 100.0, 0.2, 0.0, 0.0);
        let ids: Vec<_> = expected.iter().map(|(id, _)| id.clone()).collect();
        let price_menu = |menu: &[MetricId]| {
            opt.price_with_metrics(&curves, as_of, menu, PricingOptions::default())
                .expect("tree metrics")
        };
        let all = price_menu(&ids);
        for (id, reference) in expected {
            let mut single_opt = opt.clone();
            if id == MetricId::Gamma {
                // QuantLib reference uses a USD 2 (2%) central width for gamma.
                single_opt
                    .metric_pricing_overrides
                    .bump_config
                    .spot_bump_decimal = Some(0.02);
            }
            let single = single_opt
                .price_with_metrics(
                    &curves,
                    as_of,
                    std::slice::from_ref(&id),
                    PricingOptions::default(),
                )
                .expect("tree metric");
            let measured = single.metric(id.clone()).expect("Greek in menu");
            if id != MetricId::Gamma {
                assert_eq!(all.metric(id.clone()), Some(measured));
            }
            assert!(
                (measured - reference).abs() < 1e-7,
                "{style:?} {id}: {measured} vs {reference}"
            );
        }
    }
}

/// QuantLib 1.44.1 `FdBlackScholesVanillaEngine` (escrowed cash dividends,
/// 1600 time by 3200 space steps) differenced over one valuation day. USD for
/// 100 options struck at 100 with a 4% rate and quarterly cash dividends of
/// 0.60. The reduced day count alternates between odd and even over the four
/// dates, so consecutive thetas compare grids of both parities.
#[test]
fn american_dividend_theta_is_steady_across_valuation_dates() {
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::metrics::MetricId;

    let expiry = date(2026, 1, 2);
    for (side, spot, vol, thetas) in [
        (
            OptionType::Put,
            105.0,
            0.25,
            [-0.857_231, -0.859_069, -0.861_106],
        ),
        (
            OptionType::Put,
            108.0,
            0.40,
            [-1.620_269, -1.623_363, -1.626_657],
        ),
        (
            OptionType::Call,
            100.0,
            0.25,
            [-1.831_187, -1.833_119, -1.835_029],
        ),
    ] {
        let mut opt = option(expiry, side, ExerciseStyle::American);
        opt.metric_pricing_overrides.bump_config.spot_bump_decimal = Some(0.02);
        opt.discrete_dividends = vec![
            finstack_quant_core::market_data::dividends::DividendEvent::new(
                "div-0",
                date(2025, 2, 18),
                date(2025, 2, 18),
                finstack_quant_core::money::Money::new(
                    0.6,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("div money"),
            )
            .expect("div event"),
            finstack_quant_core::market_data::dividends::DividendEvent::new(
                "div-1",
                date(2025, 5, 20),
                date(2025, 5, 20),
                finstack_quant_core::money::Money::new(
                    0.6,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("div money"),
            )
            .expect("div event"),
            finstack_quant_core::market_data::dividends::DividendEvent::new(
                "div-2",
                date(2025, 8, 19),
                date(2025, 8, 19),
                finstack_quant_core::money::Money::new(
                    0.6,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("div money"),
            )
            .expect("div event"),
            finstack_quant_core::market_data::dividends::DividendEvent::new(
                "div-3",
                date(2025, 11, 18),
                date(2025, 11, 18),
                finstack_quant_core::money::Money::new(
                    0.6,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("div money"),
            )
            .expect("div event"),
        ];
        for (day, expected) in (2..).zip(thetas) {
            let as_of = date(2025, 1, day);
            let theta = opt
                .price_with_metrics(
                    &market(as_of, spot, vol, 0.04, 0.0),
                    as_of,
                    &[MetricId::Theta],
                    PricingOptions::default(),
                )
                .expect("American theta")
                .metric(MetricId::Theta)
                .expect("theta");
            // 0.0004 per option: the early-exercise error of a 201-step tree.
            assert!(
                (theta - expected).abs() < 0.04,
                "{side:?} spot {spot} on {as_of}: {theta} vs {expected}"
            );
        }
    }
}

/// QuantLib 1.44.1 finite differences as above, on the pricer's own gamma
/// stencil. One cash dividend of 2.00 falls exactly halfway to expiry, which
/// only an even step count can place on a node.
#[test]
fn american_gamma_holds_when_the_dividend_is_halfway_to_expiry() {
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::metrics::MetricId;

    let as_of = date(2025, 1, 7);
    let expiry = date(2026, 1, 2);
    for (side, spot, vol, price, gamma) in [
        (OptionType::Call, 108.0, 0.40, 2_134.514, 0.857_740),
        (OptionType::Put, 100.0, 0.20, 717.145, 2.193_047),
        (OptionType::Call, 92.0, 0.20, 471.278, 2.170_640),
    ] {
        let mut opt = option(expiry, side, ExerciseStyle::American);
        opt.metric_pricing_overrides.bump_config.spot_bump_decimal = Some(0.02);
        opt.discrete_dividends = vec![
            finstack_quant_core::market_data::dividends::DividendEvent::new(
                "div-0",
                date(2025, 7, 6),
                date(2025, 7, 6),
                finstack_quant_core::money::Money::new(
                    2.0,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("div money"),
            )
            .expect("div event"),
        ];
        let result = opt
            .price_with_metrics(
                &market(as_of, spot, vol, 0.04, 0.0),
                as_of,
                &[MetricId::Gamma],
                PricingOptions::default(),
            )
            .expect("American gamma");
        let measured = result.metric(MetricId::Gamma).expect("gamma");
        assert!(
            (measured / gamma - 1.0).abs() < 0.01,
            "{side:?} spot {spot}: gamma {measured} vs {gamma}"
        );
        assert!((result.value.amount() - price).abs() < 0.4);
    }
}

/// QuantLib 1.44.1 finite differences: exercise 90 and 270 days out and at
/// expiry after 360 days, with a cash dividend of 2.00 at day 180.
#[test]
fn bermudan_put_prices_on_an_even_event_grid() {
    let as_of = date(2025, 1, 7);
    let expiry = date(2026, 1, 2);
    let mut opt = option(expiry, OptionType::Put, ExerciseStyle::Bermudan);
    opt.exercise_dates = Some(vec![date(2025, 4, 7), date(2025, 10, 4), expiry]);
    opt.discrete_dividends = vec![
        finstack_quant_core::market_data::dividends::DividendEvent::new(
            "div-0",
            date(2025, 7, 6),
            date(2025, 7, 6),
            finstack_quant_core::money::Money::new(
                2.0,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("div money"),
        )
        .expect("div event"),
    ];
    let pv = compute_pv(&opt, &market(as_of, 100.0, 0.25, 0.04, 0.0), as_of)
        .expect("Bermudan put")
        .amount();
    assert!((pv - 887.248_9).abs() < 0.3, "{pv}");
}

#[test]
fn tree_greeks_avoid_unrequested_stochastic_shocks_and_roll_to_intrinsic() {
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::metrics::MetricId;

    let as_of = date(2025, 1, 1);
    let mut opt = option(date(2025, 1, 2), OptionType::Call, ExerciseStyle::American);
    opt.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.0);
    // Enough work for the 201-step deterministic path but not for bumped vol.
    opt.instrument_pricing_overrides
        .model_config
        .tree_node_budget = Some(300);
    let curves = market(as_of, 110.0, 0.2, 0.03, 0.0);
    black::TREE_PRICES.with(|n| n.set(0));
    let result = opt
        .price_with_metrics(
            &curves,
            as_of,
            &[MetricId::Delta, MetricId::Theta],
            PricingOptions::default(),
        )
        .expect("deterministic Delta and Theta");
    assert_eq!(black::TREE_PRICES.with(|n| n.get()), 3);
    let delta = result.metric(MetricId::Delta).expect("delta");
    assert!((delta - 100.0).abs() < 1e-8);
    let theta = result.metric(MetricId::Theta).expect("theta");
    // Deterministic USD call, 100 shares one day before expiry at 3%.
    assert!((result.value.amount() - 1000.8218840317).abs() < 1e-8);
    assert!((theta - (-0.821884031700915)).abs() < 1e-8);
    let err = opt
        .price_with_metrics(&curves, as_of, &[MetricId::Vega], PricingOptions::default())
        .expect_err("stochastic vega must enforce its own budget");
    assert!(err.to_string().contains("node evaluations"), "{err}");
    opt.instrument_pricing_overrides
        .model_config
        .tree_node_budget = None;
    let result = opt
        .price_with_metrics(&curves, as_of, &[MetricId::Vega], PricingOptions::default())
        .expect("one-sided vega");
    // The one-day 10% ITM call has negligible vega over the first vol point.
    assert!(result.metric(MetricId::Vega).expect("vega").abs() < 1e-8);
}

#[test]
fn exercised_thirty360_month_end_greeks_are_finite() {
    let as_of = date(2025, 1, 30);
    let jan_31 = date(2025, 1, 31);
    let feb_15 = date(2025, 2, 15);
    let curves = market(as_of, 110.0, 0.20, 0.05, 0.0);

    for settlement in [SettlementType::Cash, SettlementType::Physical] {
        let mut opt = option(as_of, OptionType::Call, ExerciseStyle::European);
        opt.day_count = DayCount::Thirty360;
        opt.settlement = settlement;
        opt.quantity = 10.0;
        opt.exercise = Some(EquityOptionExercise::new(as_of, 110.0, jan_31, true));
        let g = compute_greeks(&opt, &curves, as_of).expect("exercised 30/360 greeks");
        assert!(g.delta.is_finite() && g.gamma.is_finite() && g.vega.is_finite());
        assert_eq!(g.rho, 0.0);
        assert_eq!(g.theta, 0.0);
    }

    // Physical settlement with t > 0 but a discrete dividend on Jan 31 (dt == 0 under Thirty360).
    let mut opt = option(as_of, OptionType::Call, ExerciseStyle::European);
    opt.day_count = DayCount::Thirty360;
    opt.settlement = SettlementType::Physical;
    opt.div_yield_id = None;
    opt.quantity = 10.0;
    opt.discrete_dividends = vec![
        finstack_quant_core::market_data::dividends::DividendEvent::new(
            "div-0",
            jan_31,
            jan_31,
            finstack_quant_core::money::Money::new(
                1.5,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("div money"),
        )
        .expect("div event"),
    ];
    opt.exercise = Some(EquityOptionExercise::new(as_of, 110.0, feb_15, true));
    let g = compute_greeks(&opt, &curves, as_of).expect("exercised 30/360 div greeks");
    assert!(g.delta.is_finite());
    assert!(g.rho.is_finite());
    assert!(g.theta.is_finite());
}

#[test]
fn equity_option_dispatch_enforces_black_scholes_and_tree_with_lattice_method() {
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::instruments::pricing_overrides::LatticeMethod;

    let as_of = date(2025, 1, 1);
    let expiry = date(2026, 1, 1);
    let curves = market(as_of, 100.0, 0.20, 0.05, 0.0);
    let registry = crate::EQUITY.pricers();

    let euro = option(expiry, OptionType::Put, ExerciseStyle::European);
    assert_eq!(euro.default_model(), ModelKey::BlackScholes);
    assert!(
        registry
            .price_with_metrics(
                &euro,
                ModelKey::Black76,
                &curves,
                as_of,
                &[],
                PricingOptions::default()
            )
            .is_err()
    );
    assert!(
        registry
            .price_with_metrics(
                &euro,
                ModelKey::Tree,
                &curves,
                as_of,
                &[],
                PricingOptions::default()
            )
            .is_err()
    );

    let mut amer_lr = option(expiry, OptionType::Put, ExerciseStyle::American);
    assert_eq!(amer_lr.default_model(), ModelKey::Tree);
    assert!(
        registry
            .price_with_metrics(
                &amer_lr,
                ModelKey::BlackScholes,
                &curves,
                as_of,
                &[],
                PricingOptions::default()
            )
            .is_err()
    );
    amer_lr.instrument_pricing_overrides.model_config.tree_steps = Some(201);
    amer_lr
        .instrument_pricing_overrides
        .model_config
        .lattice_method = Some(LatticeMethod::LeisenReimer);
    let mut amer_crr = amer_lr.clone();
    amer_crr
        .instrument_pricing_overrides
        .model_config
        .lattice_method = Some(LatticeMethod::Crr);

    let lr_pv = registry
        .price_raw(&amer_lr, ModelKey::Tree, &curves, as_of)
        .expect("LR tree");
    let crr_pv = registry
        .price_raw(&amer_crr, ModelKey::Tree, &curves, as_of)
        .expect("CRR tree");
    assert_ne!(
        lr_pv.to_bits(),
        crr_pv.to_bits(),
        "explicit CRR and Leisen-Reimer selections must produce distinct finite-step prices"
    );
    // Quantity is 100.0; Broadie-Detemple reference envelope around ~609.0 for 1Y ATM American put (r=5%, sigma=20%).
    assert!((lr_pv - 609.0).abs() < 2.0, "lr_pv={lr_pv}");
    assert!((crr_pv - 609.0).abs() < 2.0, "crr_pv={crr_pv}");
}

#[test]
fn exercised_physical_delivery_greeks_match_fd_for_each_carry_mode() {
    let as_of = date(2025, 1, 1);
    let settle = date(2025, 4, 1);
    let div_date = date(2025, 2, 15);
    let r = 0.05;
    let q = 0.03;
    let spot = 110.0;

    let mut continuous = option(as_of, OptionType::Call, ExerciseStyle::European);
    continuous.settlement = SettlementType::Physical;
    continuous.quantity = 100.0;
    continuous.exercise = Some(EquityOptionExercise::new(as_of, spot, settle, true));

    let mut discrete = continuous.clone();
    discrete.div_yield_id = None;
    discrete.discrete_dividends = vec![
        finstack_quant_core::market_data::dividends::DividendEvent::new(
            "div-phys",
            div_date,
            div_date,
            finstack_quant_core::money::Money::new(
                2.0,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("div money"),
        )
        .expect("div event"),
    ];

    for opt in [&continuous, &discrete] {
        let base_mkt = market(as_of, spot, 0.20, r, q);
        let g = compute_greeks(opt, &base_mkt, as_of).expect("exercised physical greeks");

        let ds = 0.01;
        let pv_sp = compute_pv(opt, &market(as_of, spot + ds, 0.20, r, q), as_of)
            .expect("pv s+")
            .amount();
        let pv_sm = compute_pv(opt, &market(as_of, spot - ds, 0.20, r, q), as_of)
            .expect("pv s-")
            .amount();
        let fd_delta = (pv_sp - pv_sm) / (2.0 * ds);
        assert!(
            (g.delta - fd_delta).abs() < 1e-6,
            "delta={} fd_delta={fd_delta}",
            g.delta
        );

        let dr = 1e-4;
        let pv_rp = compute_pv(opt, &market(as_of, spot, 0.20, r + dr, q), as_of)
            .expect("pv r+")
            .amount();
        let pv_rm = compute_pv(opt, &market(as_of, spot, 0.20, r - dr, q), as_of)
            .expect("pv r-")
            .amount();
        let fd_rho = (pv_rp - pv_rm) / 2.0;
        assert!(
            (g.rho - fd_rho).abs() < 1e-6,
            "rho={} fd_rho={fd_rho}",
            g.rho
        );

        let tomorrow = as_of + time::Duration::days(1);
        let pv0 = compute_pv(opt, &base_mkt, as_of).expect("pv0").amount();
        let pv1 = compute_pv(opt, &market(tomorrow, spot, 0.20, r, q), tomorrow)
            .expect("pv1")
            .amount();
        let fd_theta = pv1 - pv0;
        assert!(
            (g.theta - fd_theta).abs() < 1e-2,
            "theta={} fd_theta={fd_theta}",
            g.theta
        );
    }

    // Combining div_yield_id with future discrete_dividends must be rejected.
    let mut combined = discrete;
    combined.div_yield_id = Some(PriceId::new("SPX-DIV"));
    assert!(compute_greeks(&combined, &market(as_of, spot, 0.20, r, q), as_of).is_err());
}

#[test]
fn european_payment_date_after_expiry_greeks_and_implied_vol_match_fd() {
    use finstack_quant_models::closed_form::IvControls;
    use finstack_quant_valuations_core::instruments::{GreekBumps, OptionGreekKind};

    let as_of = date(2025, 1, 1);
    let expiry = date(2026, 1, 1);
    let pay_date = date(2026, 7, 1);
    let spot = 100.0;
    let vol = 0.20;
    let r = 0.05;
    let q = 0.01;

    let mut opt = option(expiry, OptionType::Call, ExerciseStyle::European);
    opt.payment_date = Some(pay_date);
    opt.quantity = 100.0;

    let base_mkt = market(as_of, spot, vol, r, q);
    let pv = compute_pv(&opt, &base_mkt, as_of).expect("pv");
    let g = compute_greeks(&opt, &base_mkt, as_of).expect("greeks");

    // Rho must include d(payment_scale)/dr = -(T_pay - T_exp) * payment_scale.
    let dr = 1e-4;
    let pv_rp = compute_pv(&opt, &market(as_of, spot, vol, r + dr, q), as_of)
        .expect("pv r+")
        .amount();
    let pv_rm = compute_pv(&opt, &market(as_of, spot, vol, r - dr, q), as_of)
        .expect("pv r-")
        .amount();
    let fd_rho = (pv_rp - pv_rm) / 2.0;
    assert!(
        (g.rho - fd_rho).abs() < 1e-4,
        "rho={} fd_rho={fd_rho}",
        g.rho
    );

    // Theta matches one-day roll at flat rate (payment_scale = D(E,P) is time-invariant).
    let tomorrow = as_of + time::Duration::days(1);
    let pv1 = compute_pv(&opt, &market(tomorrow, spot, vol, r, q), tomorrow)
        .expect("pv1")
        .amount();
    let fd_theta = pv1 - pv.amount();
    assert!(
        (g.theta - fd_theta).abs() < 1e-2,
        "theta={} fd_theta={fd_theta}",
        g.theta
    );

    // Second-order FD Vanna & Volga must include payment_scale.
    let bumps = GreekBumps::default();
    let vanna =
        compute_european_fd_second_order(&opt, &base_mkt, as_of, bumps, OptionGreekKind::Vanna)
            .expect("vanna")
            .expect("some vanna");
    let volga =
        compute_european_fd_second_order(&opt, &base_mkt, as_of, bumps, OptionGreekKind::Volga)
            .expect("volga")
            .expect("some volga");

    let dv = bumps.vol_bump_decimal;
    let ds = spot * bumps.spot_bump_decimal;
    let v_pp = compute_pv(&opt, &market(as_of, spot + ds, vol + dv, r, q), as_of)
        .expect("v_pp")
        .amount();
    let v_pm = compute_pv(&opt, &market(as_of, spot + ds, vol - dv, r, q), as_of)
        .expect("v_pm")
        .amount();
    let v_mp = compute_pv(&opt, &market(as_of, spot - ds, vol + dv, r, q), as_of)
        .expect("v_mp")
        .amount();
    let v_mm = compute_pv(&opt, &market(as_of, spot - ds, vol - dv, r, q), as_of)
        .expect("v_mm")
        .amount();
    let fd_vanna = (v_pp - v_pm - v_mp + v_mm) / ((2.0 * ds) * (2.0 * dv * 100.0));
    assert!(
        (vanna - fd_vanna).abs() < 1e-6,
        "vanna={vanna} fd_vanna={fd_vanna}"
    );

    let v_up = compute_pv(&opt, &market(as_of, spot, vol + dv, r, q), as_of)
        .expect("v_up")
        .amount();
    let v_dn = compute_pv(&opt, &market(as_of, spot, vol - dv, r, q), as_of)
        .expect("v_dn")
        .amount();
    let w = dv * 100.0;
    let fd_volga = (v_up - 2.0 * pv.amount() + v_dn) / (w * w);
    assert!(
        (volga - fd_volga).abs() < 1e-4,
        "volga={volga} fd_volga={fd_volga}"
    );

    // Implied vol recovers exact 0.20 even with Act360 curve vs Act365F option clock.
    let disc_360 = finstack_quant_valuations_test_support::discount_forward_curves::flat_discount(
        "USD-OIS",
        as_of,
        r,
        DayCount::Act360,
    );
    let mkt_360 = base_mkt.insert(disc_360).expect("insert act360");
    let pv_360 = compute_pv(&opt, &mkt_360, as_of).expect("pv act360");
    let controls = IvControls::new(5.0, 1e-10, 100, 1e-10, 1e-10).expect("iv controls");
    let iv = opt
        .implied_vol(&mkt_360, as_of, pv_360.amount(), &controls)
        .expect("iv round trip");
    assert!((iv - vol).abs() < 1e-8, "iv={iv} expected={vol}");
}

#[test]
fn discharged_exercise_before_or_on_settlement_zeros_both_pv_and_schedule() {
    use finstack_quant_cashflows::CashflowScheduleSource;
    use finstack_quant_cashflows::builder::CashflowRepresentation;
    use finstack_quant_valuations_core::instruments::SettlementType;

    let expiry = date(2025, 6, 15);
    let settle = date(2025, 6, 18);
    let mut opt = option(expiry, OptionType::Call, ExerciseStyle::European);
    opt.settlement = SettlementType::Cash;
    opt.exercise = Some(
        crate::equity_option::EquityOptionExercise::new(expiry, 115.0, settle, true)
            .with_discharged(true),
    );
    let mkt = market(expiry, 115.0, 0.20, 0.04, 0.0);

    for check_date in [expiry, date(2025, 6, 16), settle] {
        let pv = compute_pv_raw(&opt, &mkt, check_date).expect("discharged pv");
        assert_eq!(pv, 0.0, "discharged PV must be 0.0 on {check_date}");
        let sched = opt
            .raw_cashflow_schedule(&mkt, check_date)
            .expect("discharged schedule");
        assert!(sched.get_flows().is_empty());
        assert_eq!(
            sched.get_meta().representation,
            CashflowRepresentation::NoResidual
        );
    }
}

#[test]
fn physical_exercised_option_rejects_cash_only_schedule_and_double_dividends() {
    use finstack_quant_cashflows::CashflowScheduleSource;
    use finstack_quant_valuations_core::instruments::SettlementType;

    let expiry = date(2025, 6, 15);
    let settle = date(2025, 6, 20);
    let mut opt = option(expiry, OptionType::Call, ExerciseStyle::European);
    opt.settlement = SettlementType::Physical;
    opt.exercise = Some(crate::equity_option::EquityOptionExercise::new(
        expiry, 115.0, settle, true,
    ));
    let mkt = market(expiry, 115.0, 0.20, 0.04, 0.02);

    // Cash-only schedule is unavailable for open physical delivery.
    let sched_err = opt
        .raw_cashflow_schedule(&mkt, expiry)
        .expect_err("physical delivery cannot emit cash-only schedule");
    assert!(sched_err.to_string().contains("physical delivery"));

    // Physical delivery rejects combining continuous div_yield_id with future discrete_dividends.
    opt.discrete_dividends = vec![
        finstack_quant_core::market_data::dividends::DividendEvent::new(
            "div-phys",
            date(2025, 6, 18),
            date(2025, 6, 18),
            finstack_quant_core::money::Money::new(
                1.0,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("money"),
        )
        .expect("div"),
    ];
    let div_err = compute_pv_raw(&opt, &mkt, expiry)
        .expect_err("physical delivery must reject combining div_yield_id and discrete_dividends");
    assert!(div_err.to_string().contains("cannot combine"));
}

#[test]
fn equity_option_honors_vol_surface_extrapolation_policy() {
    use finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation;

    let as_of = date(2025, 1, 1);
    let expiry = date(2026, 1, 1);
    let mut opt = option(expiry, OptionType::Call, ExerciseStyle::European);
    // Strike 160 is a near-edge out-of-bounds strike outside the fixture surface's
    // [80, 150] strike grid.
    opt.strike = 160.0;
    let mkt = market(as_of, 100.0, 0.20, 0.04, 0.0);

    // Default policy is Error: must reject out-of-bounds strike.
    assert!(
        compute_pv_raw(&opt, &mkt, as_of).is_err(),
        "default VolSurfaceExtrapolation::Error must reject out-of-bounds strike"
    );

    // Explicit Clamp policy succeeds and reproduces the exact Black-Scholes call
    // price at the clamped edge volatility (20%): S=100, K=160, r=4%, q=0, T=1y,
    // qty=100 (offline 60-digit Decimal reference: 13.8998464543373506845...).
    opt.instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation = VolSurfaceExtrapolation::Clamp;
    let pv = compute_pv_raw(&opt, &mkt, as_of).expect("Clamp extrapolation succeeds");
    const EXPECTED_CLAMPED_PV: f64 = 13.899_846_454_337_351;
    assert!(
        (pv - EXPECTED_CLAMPED_PV).abs() < 1e-10,
        "clamped out-of-bounds strike PV={pv} vs offline 60-digit reference {EXPECTED_CLAMPED_PV}"
    );
}

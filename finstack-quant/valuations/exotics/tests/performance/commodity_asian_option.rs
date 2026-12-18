//! B4 commodity Asian panel, corresponding to `benches/commodity_pricing.rs`.
//!
//! The adjacent 17 USD position references and the per-unit edge cases
//! use offline compensated double sums over the dated lognormal forwards.
//! Black integration of the first two moments gives the Turnbull-Wakeman
//! approximation, and the joint log moments give the Kemna-Vorst price.
//! Independent Python math.fsum and NormalDist use the stated Act/365F
//! linear curves and history. Half the original parity budget per leg
//! bounds both the premium error and the put-call spread error.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, PriceCurve};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::types::{Attributes, CurveId, InstrumentId};
use finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod;
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_exotics::commodity::CommodityUnderlyingParams;
use finstack_quant_valuations_exotics::commodity::commodity_asian_option::CommodityAsianOption;
use finstack_quant_valuations_test_support::commodity_curves::{
    contango_price_curve, flat_price_curve,
};
use finstack_quant_valuations_test_support::volatility::flat_vol_surface;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use time::macros::date;

struct Case {
    id: String,
    method: AveragingMethod,
    observations: usize,
    horizon_days: usize,
    realized: usize,
    volatility: f64,
    flat_forward: bool,
}

fn cases() -> Vec<Case> {
    let mut cases = vec![Case {
        id: "commodity_asian_option/obs_count/12obs".into(),
        method: AveragingMethod::Arithmetic,
        observations: 12,
        horizon_days: 360,
        realized: 0,
        volatility: 0.30,
        flat_forward: false,
    }];
    for (name, method) in [
        ("arithmetic", AveragingMethod::Arithmetic),
        ("geometric", AveragingMethod::Geometric),
    ] {
        cases.push(Case {
            id: format!("commodity_asian_option/method/{name}"),
            method,
            observations: 12,
            horizon_days: 360,
            realized: 0,
            volatility: 0.30,
            flat_forward: false,
        });
        for observations in [12, 60, 252, 1260] {
            cases.push(Case {
                id: format!("commodity_asian_option/fixing_count/{name}/{observations}"),
                method,
                observations,
                horizon_days: 1260,
                realized: 0,
                volatility: 0.30,
                flat_forward: false,
            });
        }
        cases.push(Case {
            id: format!("commodity_asian_option/seasoned/{name}_252obs_126realized"),
            method,
            observations: 252,
            horizon_days: 1260,
            realized: 126,
            volatility: 0.30,
            flat_forward: false,
        });
        for (label, volatility) in [("zero", 0.0), ("small", 1.0e-5)] {
            cases.push(Case {
                id: format!("commodity_asian_option/volatility/{name}_252obs_{label}"),
                method,
                observations: 252,
                horizon_days: 1260,
                realized: 0,
                volatility,
                flat_forward: true,
            });
        }
    }
    cases
}

fn market(case: &Case) -> MarketContext {
    let base = date!(2025 - 01 - 01);
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (0.5, 0.975),
            (1.0, 0.95),
            (2.0, 0.90),
            (5.0, 0.78),
            (10.0, 0.60),
        ])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("benchmark discount curve");
    let mut market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve");
    // Five-year forward quotes prepared offline at 5%, 2% and 4% continuous carry.
    for (id, spot, far_price) in [
        ("WTI-FWD", 75.0, 96.30190625158062),
        ("CL-FORWARD", 75.0, 96.30190625158062),
        ("NG-FORWARD", 3.5, 3.8680982132647665),
        ("RBOB-FORWARD", 90.0, 109.92624823441528),
    ] {
        market = market
            .insert(if id == "CL-FORWARD" && case.flat_forward {
                flat_price_curve(id, base, spot, 5.0)
            } else {
                contango_price_curve(id, base, spot, far_price, 5.0)
            })
            .expect("insert market curve");
    }
    for (id, strikes, sigma) in [
        ("WTI-VOL", [50.0, 60.0, 70.0, 80.0, 90.0], 0.30),
        ("CL-VOL", [50.0, 60.0, 70.0, 80.0, 90.0], case.volatility),
        ("NG-VOL", [2.0, 3.0, 4.0, 5.0, 6.0], 0.35),
        ("RBOB-VOL", [60.0, 75.0, 90.0, 105.0, 120.0], 0.32),
    ] {
        let expiries: &[f64] = if id == "CL-VOL" && case.horizon_days == 1260 {
            &[0.25, 0.5, 1.0, 2.0, 5.0]
        } else {
            &[0.25, 0.5, 1.0, 2.0]
        };
        market = market.insert_surface(flat_vol_surface(id, expiries, &strikes, sigma));
    }
    market
}

fn instrument(case: &Case) -> (CommodityAsianOption, Date) {
    let base = date!(2025 - 01 - 01);
    assert_eq!(case.horizon_days % case.observations, 0);
    let spacing = case.horizon_days / case.observations;
    let fixing_dates: Vec<_> = (1..=case.observations)
        .map(|index| base + time::Duration::days((spacing * index) as i64))
        .collect();
    let as_of = base + time::Duration::days((spacing * case.realized) as i64);
    let history: Vec<f64> = serde_json::from_str(include_str!("commodity_asian_history.json"))
        .expect("historical CL observations");
    let past_fixings = fixing_dates[..case.realized]
        .iter()
        .copied()
        .zip(history[..case.realized].iter().copied())
        .collect();
    let option = CommodityAsianOption::builder()
        .id(InstrumentId::new(if case.horizon_days == 360 {
            "CL-ASIAN-BENCH"
        } else {
            "CL-ASIAN-MATRIX"
        }))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .strike(if case.flat_forward { 70.0 } else { 75.0 })
        .option_type(OptionType::Call)
        .averaging_method(case.method)
        .fixing_dates(fixing_dates)
        .past_fixings(past_fixings)
        .quantity(1000.0)
        .expiry(base + time::Duration::days((case.horizon_days + 2) as i64))
        .forward_curve_id(CurveId::new("CL-FORWARD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("CL-VOL"))
        .day_count(DayCount::Act365F)
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::default())
        .build()
        .expect("benchmark commodity Asian fixture");
    (option, as_of)
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Moments {
    arithmetic_m1: f64,
    arithmetic_m2: f64,
    geometric_log_variance: f64,
    geometric_forward: f64,
    historical_sum: f64,
    historical_log_sum: f64,
    price_scale: f64,
    currency_scale: f64,
    call: f64,
    put: Option<f64>,
}

#[derive(serde::Serialize)]
struct Bound {
    actual: f64,
    reference: f64,
    absolute_error: f64,
    absolute_limit: f64,
    passed: bool,
}

impl Bound {
    fn new(actual: f64, reference: f64, absolute_limit: f64) -> Self {
        let absolute_error = (actual - reference).abs();
        Self {
            actual,
            reference,
            absolute_error,
            absolute_limit,
            passed: actual.is_finite()
                && reference.is_finite()
                && absolute_limit.is_finite()
                && absolute_limit >= 0.0
                && absolute_error <= absolute_limit,
        }
    }
}

fn run_case(case: &Case) -> (Value, bool) {
    let (option, as_of) = instrument(case);
    let market = market(case);
    option
        .validate_past_fixings(as_of)
        .expect("complete benchmark history");
    let curve = market
        .get_price_curve(&option.forward_curve_id)
        .expect("benchmark forward curve");
    let forwards: Vec<_> = option
        .fixing_dates
        .iter()
        .filter(|date| **date > as_of)
        .map(|date| {
            (
                option
                    .day_count
                    .year_fraction(as_of, *date, DayCountContext::default())
                    .expect("fixing model time"),
                curve.price_on_date(*date).expect("fixing forward"),
            )
        })
        .collect();
    assert_eq!(forwards.len(), case.observations - case.realized);
    assert!(
        forwards
            .iter()
            .all(|(time, value)| *time > 0.0 && value.is_finite() && *value > 0.0)
    );
    let df = market
        .get_discount(&option.discount_curve_id)
        .expect("benchmark discount curve")
        .df_between_dates(as_of, option.expiry)
        .expect("date-based discount factor");
    let references: BTreeMap<String, Moments> =
        serde_json::from_str(include_str!("commodity_asian_option.json")).expect("B4 references");
    let reference = &references[&case.id];
    let call = option
        .value(&market, as_of)
        .expect("public benchmark call pricing");
    let mut put_option = option.clone();
    put_option.option_type = OptionType::Put;
    let price_limit = 1.0e-12 * reference.currency_scale;
    let mut bounds = BTreeMap::new();
    bounds.insert(
        "production_call_pv",
        Bound::new(call.amount(), reference.call, price_limit),
    );
    // A null reference denotes a positive K=70 put value below the
    // representable range. Deterministic puts have a literal zero price.
    let put = match reference.put {
        Some(expected) => {
            let value = put_option.value(&market, as_of).expect("price put");
            bounds.insert(
                "production_put_pv",
                Bound::new(value.amount(), expected, price_limit),
            );
            Some(value)
        }
        None => {
            let err = put_option
                .value(&market, as_of)
                .expect_err("underflowed put");
            assert!(
                matches!(err, finstack_quant_core::Error::Internal(_)),
                "{err}"
            );
            None
        }
    };
    let currency_ok = call.currency() == Currency::USD
        && put.as_ref().is_none_or(|p| p.currency() == Currency::USD);
    let values_ok = call.amount().is_finite()
        && call.amount() >= 0.0
        && put
            .as_ref()
            .is_none_or(|p| p.amount().is_finite() && p.amount() >= 0.0);
    let passed = currency_ok && values_ok && bounds.values().all(|bound| bound.passed);
    // Keep this object identical to benchmark capture, so the root's fixture
    // hash can establish that the numerical panel used the timed workload.
    let mut dimensions = json!({
        "total_fixings": case.observations, "realized_fixing_count": case.realized,
        "future_fixings": forwards.len(), "fixing_horizon_days": case.horizon_days,
        "payment_lag_days": 2, "averaging_method": case.method, "volatility": case.volatility
    });
    if case.horizon_days == 1260 {
        dimensions["fixing_spacing_days"] = json!(case.horizon_days / case.observations);
        dimensions["forward_shape"] = json!(if case.flat_forward {
            "flat"
        } else {
            "linear_contango"
        });
    }
    if case.realized > 0 {
        dimensions["remaining_fixing_horizon_days"] =
            json!(case.horizon_days * (case.observations - case.realized) / case.observations);
    }
    let record = json!({
        "case": case.id,
        "fixture": {
            "instrument": &option,
            "market": &market, "as_of": as_of.to_string(), "model": option.default_model(),
            "requested_metrics": [],
            "dimensions": dimensions
        },
        "companion_put_instrument": &put_option,
        "projection": { "future_time_forward_pairs": &forwards, "discount_factor": df,
            "historical_sum": reference.historical_sum, "historical_log_sum": reference.historical_log_sum},
        "moments": { "compensated_quadratic_reference": reference },
        "output": { "value": call.amount(), "currency": call.currency(), "production_call": call.amount(),
            "production_put": put.as_ref().map(|p| p.amount()), "put_underflow": put.is_none(),
            "reference_call": reference.call, "reference_put": reference.put},
        "scales":{"price_per_unit":reference.price_scale,"currency":reference.currency_scale},
        "bounds": bounds,
        "currency_ok": currency_ok, "finite_nonnegative_values": values_ok, "passed": passed,
        "accuracy_contract": "Public USD call and representable put values against fixed quadratic-moment references, each within half of the B4 parity allowance."
    });
    (record, passed)
}

#[test]
fn commodity_asian_b4_numerical_panel() {
    let cases = cases();
    assert_eq!(cases.len(), 17);
    let mut failures = Vec::new();
    for case in cases {
        let (record, passed) = run_case(&case);
        println!("FQ_COMMODITY_DIAGNOSTIC {record}");
        if !passed {
            failures.push(case.id);
        }
    }
    assert!(
        failures.is_empty(),
        "commodity B4 frozen numerical bounds failed: {failures:?}"
    );
}

fn assert_edge_bound(label: &str, actual: f64, reference: f64, limit: f64) {
    let bound = Bound::new(actual, reference, limit);
    assert!(
        bound.passed,
        "{label}: actual={actual}, reference={reference}, error={}, limit={limit}",
        bound.absolute_error
    );
}

/// Dates establish a valid history partition; private numerical model times
/// are supplied separately so equal times do not require duplicate dates.
fn validate_edge_history(
    method: AveragingMethod,
    future_count: usize,
    history: &[f64],
    strike: f64,
) {
    let base = date!(2025 - 01 - 01);
    let total_count = history.len() + future_count;
    let mut option = CommodityAsianOption::example().expect("edge option");
    option.averaging_method = method;
    option.strike = strike;
    option.quantity = 1000.0;
    option.fixing_dates = (1..=total_count)
        .map(|index| base + time::Duration::days(index as i64))
        .collect();
    option.past_fixings = option
        .fixing_dates
        .iter()
        .copied()
        .zip(history.iter().copied())
        .collect();
    option.expiry = base + time::Duration::days((total_count + 2) as i64);
    let as_of = base + time::Duration::days(history.len() as i64);
    option
        .validate_past_fixings(as_of)
        .expect("valid edge history");
}

fn check_moment_edge(
    label: &str,
    forwards: &[(f64, f64)],
    sigma: f64,
    history: &[f64],
    strike: f64,
    prices: [[f64; 2]; 2],
    limit: f64,
) {
    assert!(!forwards.is_empty());
    assert!(forwards.windows(2).all(|pair| pair[0].0 <= pair[1].0));
    let df = 0.96;
    for (method, [reference_call, reference_put]) in
        [AveragingMethod::Arithmetic, AveragingMethod::Geometric]
            .into_iter()
            .zip(prices)
    {
        validate_edge_history(method, forwards.len(), history, strike);
        let price = |kind| {
            let value = super::fixture_price(method, kind, strike, sigma, df, history, forwards)
                .expect("finite projected price");
            assert!(
                value.is_finite() && value >= 0.0,
                "{label}: {method:?} {kind:?} price {value}"
            );
            value
        };
        let call = price(OptionType::Call);
        let put = price(OptionType::Put);
        assert_edge_bound(
            &format!("{label}: {method:?} call"),
            call,
            reference_call,
            limit,
        );
        assert_edge_bound(
            &format!("{label}: {method:?} put"),
            put,
            reference_put,
            limit,
        );
    }
}

#[test]
fn moment_single_fixing() {
    check_moment_edge(
        "single fixing",
        &[(0.5, 75.)],
        0.30,
        &[],
        75.,
        [
            [6.081841916872418, 6.081841916872418],
            [6.081841916872404, 6.081841916872438],
        ],
        7.2e-11,
    );
}

#[test]
fn moment_equal_times() {
    check_moment_edge(
        "equal model times",
        &[(0.25, 70.0), (0.25, 75.0), (0.75, 80.0), (0.75, 85.0)],
        0.30,
        &[],
        77.0,
        [
            [5.805896997645502, 5.325896997645502],
            [5.340313183607547, 5.470675041727415],
        ],
        8.16e-11,
    );
}

#[test]
fn moment_irregular_times() {
    check_moment_edge(
        "irregular model times",
        &[(0.01, 70.0), (0.125, 80.0), (0.51, 76.0), (1.75, 91.0)],
        0.30,
        &[],
        80.0,
        [
            [4.647752979598331, 5.367752979598331],
            [3.4729010837473684, 5.724945019125152],
        ],
        8.736e-11,
    );
}

#[test]
fn moment_high_volatility() {
    check_moment_edge(
        "high volatility",
        &[(0.01, 70.0), (0.125, 80.0), (0.51, 76.0), (1.75, 91.0)],
        1.0,
        &[],
        80.0,
        [
            [19.737218528192717, 20.45721852819272],
            [8.153555923533677, 21.389354806022826],
        ],
        8.736e-11,
    );
}

#[test]
fn zero_volatility_adjacent_forwards_has_no_roundoff_premium() {
    // Independently rounded raw moments can leave M2 > M1^2 even though zero
    // volatility makes the average certain. Direct covariance must stay zero.
    check_moment_edge(
        "zero volatility adjacent forwards",
        &[(0.25, 1.0), (0.75, 1.0 + f64::EPSILON)],
        0.0,
        &[],
        1.0,
        [[0., 0.], [0., 0.]],
        9.6e-13,
    );
}

fn adjacent_forward_option_market(volatility: f64) -> (CommodityAsianOption, MarketContext, Date) {
    let as_of = date!(2025 - 01 - 01);
    let fixing_dates = vec![
        as_of + time::Duration::days(365),
        as_of + time::Duration::days(730),
    ];
    let forward = PriceCurve::builder("CL-FORWARD")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 1.0), (2.0, 1.0 + f64::EPSILON)])
        .build()
        .expect("adjacent forwards curve");
    for (&fixing, expected) in fixing_dates.iter().zip([1.0, 1.0 + f64::EPSILON]) {
        assert_eq!(
            forward.price_on_date(fixing).expect("fixing forward"),
            expected
        );
    }
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (3.0, 1.0)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("unit discount curve");
    let market = MarketContext::new()
        .insert(forward)
        .expect("insert market curve")
        .insert(discount)
        .expect("insert market curve")
        .insert_surface(flat_vol_surface(
            "CL-VOL",
            &[1.0, 3.0],
            &[0.5, 1.5],
            volatility,
        ));
    let mut option = CommodityAsianOption::example().expect("adjacent forwards option");
    option.averaging_method = AveragingMethod::Arithmetic;
    option.option_type = OptionType::Call;
    option.fixing_dates = fixing_dates;
    option.past_fixings.clear();
    option.expiry = as_of + time::Duration::days(732);
    option.strike = 1.0;
    option.quantity = 1000.0;
    option.day_count = DayCount::Act365F;
    option.forward_curve_id = CurveId::new("CL-FORWARD");
    option.discount_curve_id = CurveId::new("USD-OIS");
    option.vol_surface_id = CurveId::new("CL-VOL");
    (option, market, as_of)
}

#[test]
fn public_zero_volatility_adjacent_forwards_has_no_roundoff_premium() {
    let (mut option, market, as_of) = adjacent_forward_option_market(0.0);
    let call = option.value(&market, as_of).expect("zero volatility call");
    option.option_type = OptionType::Put;
    let put = option.value(&market, as_of).expect("zero volatility put");
    assert_eq!(call.currency(), Currency::USD);
    assert_eq!(put.currency(), Currency::USD);
    let currency_scale = 1_000.0;
    assert_edge_bound(
        "public zero volatility call",
        call.amount(),
        0.0,
        1.0e-12 * currency_scale,
    );
    assert_edge_bound(
        "public zero volatility put",
        put.amount(),
        0.0,
        1.0e-12 * currency_scale,
    );
}

// Offline ATM lognormal erf identity using the covariance sum avoids
// cancellation at 1e-10 volatility. Each side has half the parity allowance.
fn check_tiny_volatility_prices(
    label: &str,
    call: f64,
    put: f64,
    reference: f64,
    currency_scale: f64,
) {
    for (kind, value) in [("call", call), ("put", put)] {
        assert!(
            value.is_finite() && value > 0.0,
            "{label}: {kind} must retain positive tiny-volatility time value, got {value}"
        );
        assert_edge_bound(
            &format!("{label}: {kind} frozen reference bound"),
            value,
            reference,
            1.0e-9 * currency_scale,
        );
        // At sigma=1e-10 every legacy exp term rounds to one. Its naive
        // quadratic numerator rounds to four, hence the legacy ATM PV is zero.
        assert_edge_bound(
            &format!("{label}: {kind} frozen baseline bound"),
            value,
            0.0,
            1.0e-9 * currency_scale,
        );
        assert_edge_bound(
            &format!("{label}: {kind} tiny-volatility accuracy"),
            value,
            reference,
            1.0e-12 * currency_scale,
        );
    }
}

#[test]
fn tiny_positive_volatility_adjacent_forwards_retains_time_value() {
    let forwards = [(0.25, 1.0), (0.75, 1.0 + f64::EPSILON)];
    let sigma = 1.0e-10;
    let df = 0.96;
    let price = |kind| {
        super::fixture_price(
            AveragingMethod::Arithmetic,
            kind,
            1.0,
            sigma,
            df,
            &[],
            &forwards,
        )
        .expect("finite arithmetic price")
    };
    check_tiny_volatility_prices(
        "model adjacent forwards",
        price(OptionType::Call),
        price(OptionType::Put),
        2.3452920571340153e-11,
        0.96,
    );
}

#[test]
fn public_tiny_positive_volatility_adjacent_forwards_retains_time_value() {
    let sigma = 1.0e-10;
    let (mut option, market, as_of) = adjacent_forward_option_market(sigma);
    let call = option.value(&market, as_of).expect("tiny volatility call");
    option.option_type = OptionType::Put;
    let put = option.value(&market, as_of).expect("tiny volatility put");
    assert_eq!(call.currency(), Currency::USD);
    assert_eq!(put.currency(), Currency::USD);
    check_tiny_volatility_prices(
        "public adjacent forwards",
        call.amount(),
        put.amount(),
        4.460310290381928e-8,
        1000.,
    );
}

#[test]
fn moment_scale_homogeneity() {
    for (strike, levels, history, fresh, seasoned, limit) in [
        (
            83e-6,
            [80e-6, 82e-6, 84e-6, 86e-6],
            [77e-6, 79e-6, 76e-6],
            [
                [6.587131680543477e-6, 6.587131680543477e-6],
                [6.204290519305189e-6, 6.791300448951254e-6],
            ],
            [
                [2.80545870981693e-6, 5.136887281245502e-6],
                [2.310848321973824e-6, 5.4162602212629204e-6],
            ],
            8.256e-17,
        ),
        (
            83.,
            [80., 82., 84., 86.],
            [77., 79., 76.],
            [
                [6.587131680543493, 6.587131680543493],
                [6.204290519305166, 6.791300448951258],
            ],
            [
                [2.80545870981694, 5.136887281245517],
                [2.3108483219738263, 5.4162602212629025],
            ],
            8.256e-11,
        ),
        (
            83e6,
            [80e6, 82e6, 84e6, 86e6],
            [77e6, 79e6, 76e6],
            [
                [6587131.680543494, 6587131.680543494],
                [6204290.519305078, 6791300.448951351],
            ],
            [
                [2805458.70981694, 5136887.281245518],
                [2310848.3219737923, 5416260.221262953],
            ],
            8.256e-5,
        ),
    ] {
        let forwards: Vec<_> = [0.25, 0.5, 0.75, 1.0].into_iter().zip(levels).collect();
        check_moment_edge(
            &format!("fresh strike {strike}"),
            &forwards,
            0.30,
            &[],
            strike,
            fresh,
            limit,
        );
        check_moment_edge(
            &format!("seasoned strike {strike}"),
            &forwards,
            0.30,
            &history,
            strike,
            seasoned,
            limit,
        );
    }
}

#[test]
fn seasoned_moment_reference() {
    check_moment_edge(
        "seasoned moments",
        &[(0.20, 78.0), (0.45, 81.0), (0.70, 85.0)],
        0.35,
        &[77.0, 79.0, 76.0],
        80.0,
        [
            [2.9259471256497216, 3.565947125649726],
            [2.4670295755390654, 3.8108588873963205],
        ],
        8.16e-11,
    );
}

#[test]
fn one_remaining_fixing() {
    check_moment_edge(
        "one remaining fixing",
        &[(0.5, 85.0)],
        0.30,
        &[70.0, 72.0, 74.0, 76.0, 78.0],
        75.0,
        [
            [1.5600439957876961, 0.7600439957876938],
            [1.247337448494943, 0.8183702763820769],
        ],
        8.16e-11,
    );
}

#[test]
fn nonpositive_effective_strike() {
    let forwards = [(0.5, 80.0)];
    let history = [120.0, 120.0];
    // Fully supported arithmetic payoff, per unit at 0.96 discount.
    let df = 0.96;
    for (strike, expected) in [(80., 25.6), (75., 30.4)] {
        let price = |kind| {
            super::fixture_price(
                AveragingMethod::Arithmetic,
                kind,
                strike,
                0.30,
                df,
                &history,
                &forwards,
            )
            .expect("finite supported price")
        };
        let call = price(OptionType::Call);
        let put = price(OptionType::Put);
        assert_edge_bound(
            "nonpositive effective strike call",
            call,
            expected,
            2.304e-10,
        );
        assert_eq!(put, 0.0);
    }
}

#[test]
fn fully_observed_before_payment() {
    let as_of = date!(2025 - 01 - 10);
    let expiry = date!(2025 - 01 - 15);
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 0.951_229_424_500_714)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("fully observed discount curve");
    let df = discount
        .df_between_dates(as_of, expiry)
        .expect("payment discount factor");
    assert!(df < 1.0);
    // No forward curve or volatility surface: a fully observed average must
    // reach only the realized-payoff and payment-discounting path.
    let market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve");
    // Paid five days after the valuation at 5% continuously compounded.
    for (method, strike, call_ref, put_ref) in [
        (AveragingMethod::Arithmetic, 75., 4996.576515025953, 0.),
        (AveragingMethod::Arithmetic, 85., 0., 4996.576515025953),
        (AveragingMethod::Geometric, 75., 4578.007462290102, 0.),
        (AveragingMethod::Geometric, 85., 0., 5415.145567761803),
    ] {
        let mut option = CommodityAsianOption::example().expect("fully observed option");
        option.averaging_method = method;
        option.option_type = OptionType::Call;
        option.quantity = 1000.0;
        option.strike = strike;
        option.expiry = expiry;
        option.fixing_dates = vec![
            date!(2025 - 01 - 05),
            date!(2025 - 01 - 06),
            date!(2025 - 01 - 07),
        ];
        option.past_fixings = option
            .fixing_dates
            .iter()
            .copied()
            .zip([70.0, 80.0, 90.0])
            .collect();
        let call = option
            .value(&market, as_of)
            .expect("fully observed call with discount data only");
        option.option_type = OptionType::Put;
        let put = option
            .value(&market, as_of)
            .expect("fully observed put with discount data only");
        assert_eq!(call.currency(), Currency::USD);
        assert_eq!(put.currency(), Currency::USD);
        assert!(call.amount().is_finite() && call.amount() >= 0.0);
        assert!(put.amount().is_finite() && put.amount() >= 0.0);
        assert_edge_bound(
            "fully observed call",
            call.amount(),
            call_ref,
            8.993837727046716e-8,
        );
        assert_edge_bound(
            "fully observed put",
            put.amount(),
            put_ref,
            8.993837727046716e-8,
        );
    }
}

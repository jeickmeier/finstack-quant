//! Adversarial OIS references, prepared offline from daily products and
//! discounted fixed-leg sums. See the source entry in ois_reference.json.

use super::{
    ANNUITY_BOUND, Bounds, FACTOR_BOUND, FIXED_PV_BOUND, RAW_RATE_BOUND, benchmark_market,
    benchmark_swap, close, compact_market, compact_swap, emit, reference,
};
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::builder::{
    CashFlowSchedule, CashflowRepresentation, FloatingLegCompounding, build_periods,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, DayCount, DayCountContext, StubKind, Tenor, adjust,
    calendar_by_id_strict,
};
use finstack_quant_core::market_data::bumps::BumpSpec;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::pricing::overnight::{
    OvernightCouponProjection, OvernightCouponProjectionInput, OvernightProjectionCurve,
    project_overnight_coupon,
};
use finstack_quant_valuations_core::instruments::{Instrument, PayReceive, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::ModelKey;
use finstack_quant_valuations_rates::irs::InterestRateSwap;
use rust_decimal_macros::dec;
use serde_json::{Value, json};
use time::macros::date;

#[derive(serde::Deserialize, serde::Serialize)]
struct Coupon {
    start: Date,
    end: Date,
    payment: Date,
    alpha: f64,
    factor: f64,
    rate: f64,
    amount: f64,
}

#[derive(serde::Deserialize, serde::Serialize)]
struct Oracle {
    pv_usd: f64,
    pv_fixed_usd: f64,
    pv_float_usd: f64,
    annuity: f64,
    par_rate_decimal: f64,
    bounds: Bounds,
    amount_bound: f64,
    fixed_rows: Vec<(Date, f64, f64, CFKind)>,
    coupons: Vec<Coupon>,
    dates: String,
    rates: String,
}

fn check_price(
    swap: &InterestRateSwap,
    market: &MarketContext,
    as_of: Date,
    oracle: &Oracle,
) -> (CashFlowSchedule, Value) {
    assert_eq!(swap.default_model(), ModelKey::Discounting);
    let before = swap.cashflow_schedule(market, as_of).unwrap();
    let before_json = serde_json::to_value(&before).unwrap();
    let value = swap.value(market, as_of).unwrap();
    assert_eq!(value.currency(), Currency::USD);
    close(
        "control PV",
        value.amount(),
        oracle.pv_usd,
        oracle.bounds.pv_usd,
    );
    assert_eq!(
        before_json,
        serde_json::to_value(swap.cashflow_schedule(market, as_of).unwrap()).unwrap()
    );
    assert_eq!(
        before.get_meta().representation,
        CashflowRepresentation::Projected
    );
    assert_eq!(
        before.get_flows().len(),
        oracle.fixed_rows.len() + oracle.coupons.len()
    );
    let floating: Vec<_> = before
        .get_flows()
        .iter()
        .filter(|flow| flow.get_kind() == CFKind::Floating)
        .collect();
    assert_eq!(floating.len(), oracle.coupons.len());
    for (flow, expected) in floating.iter().zip(&oracle.coupons) {
        assert_eq!(flow.get_date(), expected.payment);
        assert_eq!(flow.get_amount().currency(), Currency::USD);
        close(
            "control floating accrual",
            flow.get_accrual_factor(),
            expected.alpha,
            1e-15,
        );
        close(
            "control coupon amount",
            flow.get_amount().amount(),
            expected.amount,
            oracle.amount_bound,
        );
        close(
            "control coupon rate",
            flow.get_rate().unwrap(),
            expected.rate,
            FACTOR_BOUND,
        );
    }
    let fixed: Vec<_> = before
        .get_flows()
        .iter()
        .filter(|flow| matches!(flow.get_kind(), CFKind::Fixed | CFKind::Stub))
        .collect();
    assert_eq!(fixed.len(), oracle.fixed_rows.len());
    for (flow, (payment, alpha, amount, kind)) in fixed.iter().zip(&oracle.fixed_rows) {
        assert_eq!(flow.get_date(), *payment);
        assert_eq!(flow.get_kind(), *kind);
        assert_eq!(flow.get_amount().currency(), Currency::USD);
        close(
            "control fixed accrual",
            flow.get_accrual_factor(),
            *alpha,
            1e-15,
        );
        close(
            "control signed fixed amount",
            flow.get_amount().amount(),
            *amount,
            FIXED_PV_BOUND,
        );
        close(
            "control fixed rate",
            flow.get_rate().unwrap(),
            0.04,
            FACTOR_BOUND,
        );
    }
    let dates: Vec<Date> = reference(&oracle.dates);
    let rates: Vec<f64> = reference(&oracle.rates);
    let raw = &before.get_meta().projected_fixings;
    assert_eq!(dates.len(), rates.len());
    let mut projected = raw.iter();
    for (date, rate) in dates.into_iter().zip(rates) {
        // These USD-OIS controls have start-of-day information.
        if date < as_of {
            let actual = market
                .get_series("FIXING:USD-OIS")
                .unwrap()
                .get_value_exact(date)
                .unwrap();
            close("control exact fixing", actual, rate, RAW_RATE_BOUND);
        } else {
            let actual = projected.next().expect("missing raw fixing");
            assert_eq!(actual.index_id(), "USD-OIS");
            assert_eq!(actual.date(), date);
            close("control raw fixing", actual.value(), rate, RAW_RATE_BOUND);
        }
    }
    assert!(projected.next().is_none());
    assert_eq!(
        swap.get_settlements(market, as_of, as_of, true).unwrap(),
        before
            .get_settlements(finstack_quant_core::dates::Date::MIN, true)
            .unwrap()
    );
    let record = json!({"value": value, "model": swap.default_model(), "reference": oracle, "cashflows": before});
    (before, record)
}

fn history_market(
    swap: &InterestRateSwap,
    market: &MarketContext,
    dates: &str,
    count: usize,
) -> MarketContext {
    let grid: Vec<Date> = reference(dates);
    let observations: Vec<_> = grid[..count].iter().map(|&d| (d, 0.05)).collect();
    let float = &swap.float_leg;
    market.clone().insert_series(
        ScalarTimeSeries::new(
            format!("FIXING:{}", float.index_id),
            observations,
            None,
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .unwrap(),
    )
}

fn metrics_and_dv01(
    swap: &InterestRateSwap,
    market: &MarketContext,
    as_of: Date,
    oracle: &Oracle,
    forward_id: Option<&str>,
    case: &str,
) -> Value {
    let requested = [
        MetricId::PvFixed,
        MetricId::PvFloat,
        MetricId::ParRate,
        MetricId::Dv01,
    ];
    let result = swap
        .price_with_metrics(market, as_of, &requested, PricingOptions::default())
        .unwrap();
    assert_eq!(result.value.currency(), Currency::USD);
    close(
        "metric request PV",
        result.value.amount(),
        oracle.pv_usd,
        oracle.bounds.pv_usd,
    );
    for metric in &requested {
        assert!(result.get_measures()[metric].is_finite());
    }
    for (metric, expected, bound) in [
        (MetricId::PvFixed, oracle.pv_fixed_usd, FIXED_PV_BOUND),
        (MetricId::PvFloat, oracle.pv_float_usd, oracle.bounds.pv_usd),
        (
            MetricId::ParRate,
            oracle.par_rate_decimal,
            oracle.bounds.par_rate_decimal,
        ),
    ] {
        close(
            metric.as_str(),
            result.get_measures()[&metric],
            expected,
            bound,
        );
    }
    let annuity_result = swap
        .price_with_metrics(
            market,
            as_of,
            &[MetricId::Annuity],
            PricingOptions::default(),
        )
        .unwrap();
    close(
        "separately requested annuity",
        annuity_result.get_measures()[&MetricId::Annuity],
        oracle.annuity,
        ANNUITY_BOUND,
    );
    let mut ids = vec!["USD-OIS"];
    if let Some(id) = forward_id {
        assert_ne!(id, "USD-OIS");
        ids.push(id);
    }
    let bump = |width| {
        let bumps: Vec<_> = ids
            .iter()
            .map(|id| {
                market
                    .curve_target(id)
                    .expect("curve target")
                    .into_bump(BumpSpec::parallel_bp(width))
            })
            .collect();
        market.bump(bumps).unwrap()
    };
    let up = bump(1.0);
    let down = bump(-1.0);
    let up_oracle = reference(&format!("{case}_up"));
    let down_oracle = reference(&format!("{case}_down"));
    let (_, up_record) = check_price(swap, &up, as_of, &up_oracle);
    let (_, down_record) = check_price(swap, &down, as_of, &down_oracle);
    let [expected, bound]: [f64; 2] = reference(&format!("{case}_risk"));
    close(
        "control combined DV01",
        result.get_measures()[&MetricId::Dv01],
        expected,
        bound,
    );
    json!({"requested": requested, "measures": result.get_measures(),
        "separate_annuity_request": annuity_result.get_measures(),
        "bump_curve_ids": ids, "bump_width_bp": 1.0, "calibration": null,
        "dv01_reference": expected, "dv01_bound": bound,
        "up": {"market": up, "result": up_record},
        "down": {"market": down, "result": down_record}})
}

#[test]
fn ois_control_lookback_shift_and_cutoff_match_dated_references() {
    let as_of = date!(2025 - 01 - 02);
    let shifted_dates = vec![
        date!(2025 - 01 - 02),
        date!(2025 - 01 - 03),
        date!(2025 - 01 - 06),
        date!(2025 - 01 - 07),
    ];
    let mut rates = Vec::new();
    for (label, compounding, expected_dates) in [
        (
            "lookback_2bd",
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 2 },
            &shifted_dates,
        ),
        (
            "observation_shift_2bd",
            FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 2 },
            &shifted_dates,
        ),
        (
            "cutoff_2bd",
            FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 2 },
            &shifted_dates,
        ),
    ] {
        let mut swap = compact_swap();
        swap.float_leg.compounding = compounding;
        let market = if label == "cutoff_2bd" {
            compact_market()
        } else {
            compact_market().insert_series(
                ScalarTimeSeries::new(
                    "FIXING:USD-OIS",
                    vec![
                        (date!(2024 - 12 - 31), 0.031),
                        (date!(2025 - 01 - 01), 0.047),
                    ],
                    None,
                    finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                    finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
                )
                .unwrap(),
            )
        };
        let oracle: Oracle = reference(label);
        let (schedule, record) = check_price(&swap, &market, as_of, &oracle);
        rates.push(
            schedule
                .get_flows()
                .iter()
                .find(|f| f.get_kind() == CFKind::Floating)
                .unwrap()
                .get_rate()
                .unwrap(),
        );
        assert_eq!(
            schedule
                .get_meta()
                .projected_fixings
                .iter()
                .map(|fixing| fixing.date())
                .collect::<Vec<_>>(),
            *expected_dates
        );
        let missing_error = if label == "cutoff_2bd" {
            None
        } else {
            let missing = market.clone().insert_series(
                ScalarTimeSeries::new(
                    "FIXING:USD-OIS",
                    vec![(date!(2025 - 01 - 01), 0.047)],
                    None,
                    finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                    finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
                )
                .unwrap(),
            );
            let expected = "Validation error: Missing fixing for 'USD-OIS' on 2024-12-31 in series 'FIXING:USD-OIS': no exact observation: Requested item not found: series 'FIXING:USD-OIS' observation on 2024-12-31 (valuation date: 2025-01-02)";
            for error in [
                swap.value(&missing, as_of).unwrap_err(),
                swap.cashflow_schedule(&missing, as_of).unwrap_err(),
            ] {
                let finstack_quant_core::Error::Validation(message) = error else {
                    panic!("unexpected shifted-fixing error {error:?}")
                };
                assert_eq!(message, expected);
            }
            Some(expected)
        };
        emit(
            &format!("ois_p3/{label}"),
            json!({
                "fixture": {"instrument": swap, "market": market, "as_of": as_of.to_string(), "source": "discount", "fixing_calendar": "weekends_only"},
                "result": record, "missing_shifted_fixing_error": missing_error,
            }),
        );
    }
    assert!(
        (rates[0] - rates[1]).abs() > FACTOR_BOUND,
        "unequal historical rates must distinguish shifted and unshifted weights"
    );
}

#[test]
fn ois_control_explicit_forward_sources_match_dated_references() {
    let as_of = date!(2025 - 01 - 01);
    let base = benchmark_market();
    let mut swap = benchmark_swap(5);
    swap.float_leg.forward_curve_id = "USD-SOFR-OIS".into();
    let explicit = ForwardCurve::builder("USD-SOFR-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (0.125, 0.995611221459588),
            (0.25, 0.991195240930358),
            (0.375, 0.986752592135641),
            (0.5, 0.982283810160798),
            (0.625, 0.977789431347014),
            (0.75, 0.973269993185277),
            (0.875, 0.968726034210573),
            (1.0, 0.964158093896324),
            (1.125, 0.959574209193318),
            (1.25, 0.954982273933355),
            (1.375, 0.950382612946264),
            (1.5, 0.945775550224929),
            (1.625, 0.941161408888927),
            (1.75, 0.936540511148462),
            (1.875, 0.93191317826863),
            (2.0, 0.927279730533999),
            (2.1875, 0.920324184202576),
            (2.375, 0.913367292399534),
            (2.5625, 0.906409877451143),
            (2.75, 0.899452755535353),
            (2.9375, 0.892496736538075),
            (3.125, 0.885542623912392),
            (3.3125, 0.878591214540736),
            (3.5, 0.871643298600053),
            (3.6875, 0.864699659429976),
            (3.875, 0.857761073404031),
            (4.0625, 0.850828309803906),
            (4.25, 0.843902130696782),
            (4.4375, 0.836983290815769),
            (4.625, 0.830072537443442),
            (4.8125, 0.823170610298508),
            (5.0, 0.81627824142561),
            (5.3125, 0.804840362948709),
            (5.625, 0.793485262077054),
            (5.9375, 0.782213972982446),
            (6.25, 0.771027490817996),
            (6.5625, 0.759926771886431),
            (6.875, 0.74891273382482),
            (7.1875, 0.737986255805403),
            (7.5, 0.727148178752154),
            (7.8125, 0.71639930557274),
            (8.125, 0.705740401405505),
            (8.4375, 0.695172193881119),
            (8.75, 0.684695373398532),
            (9.0625, 0.674310593414836),
            (9.375, 0.664018470748686),
            (9.6875, 0.653819585896884),
            (10.0, 0.643714483363737),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let disc_ois = base.get_discount("USD-OIS").unwrap();
    let derived = ForwardCurve::from_discount_curve("USD-SOFR-OIS", disc_ois.as_ref(), None);
    for (label, forward) in [
        ("explicit_forward", explicit),
        ("discount_derived_forward", derived),
    ] {
        let market = base.clone().insert(forward).expect("insert market curve");
        assert!(market.get_forward("USD-OIS").is_err());
        assert_eq!(
            market.get_forward("USD-SOFR-OIS").unwrap().base_date(),
            as_of
        );
        let oracle: Oracle = reference(label);
        assert_eq!(oracle.coupons.len(), 5);
        let (_, record) = check_price(&swap, &market, as_of, &oracle);
        let risk = if label == "explicit_forward" {
            Some(metrics_and_dv01(
                &swap,
                &market,
                as_of,
                &oracle,
                Some("USD-SOFR-OIS"),
                label,
            ))
        } else {
            None
        };
        let forward_only = market
            .bump([market
                .curve_target("USD-SOFR-OIS")
                .expect("curve target")
                .into_bump(BumpSpec::parallel_bp(1.0))])
            .unwrap();
        let shifted_oracle = reference(&format!("{label}_forward"));
        let (_, source_record) = check_price(&swap, &forward_only, as_of, &shifted_oracle);
        assert_ne!(
            record["value"], source_record["value"],
            "forward projection must change the swap value"
        );
        // Size of the change against the two stored references.
        let expected_change = shifted_oracle.pv_usd - oracle.pv_usd;
        let actual_change = swap.value(&forward_only, as_of).unwrap().amount()
            - swap.value(&market, as_of).unwrap().amount();
        let change_bound = oracle.bounds.pv_usd + shifted_oracle.bounds.pv_usd;
        assert!(
            expected_change.abs() > change_bound,
            "explicit forward must affect coupon economics"
        );
        close(
            "forward-only source sensitivity",
            actual_change,
            expected_change,
            change_bound,
        );
        emit(
            &format!("ois_p3/{label}"),
            json!({
                "fixture": {"instrument": swap, "market": market, "as_of": as_of.to_string(), "source": "forward", "forward_id": "USD-SOFR-OIS", "fixing_calendar": "usny", "payment_calendar": "usny"},
                "result": record, "risk": risk,
            "forward_only_bump":{"width_bp":1.0,"result":source_record},
            }),
        );
    }
}

#[test]
fn ois_control_seasoned_and_arithmetic_spread_match_references() {
    let base = benchmark_market();
    let swap = benchmark_swap(5);
    let seasoned_as_of = date!(2025 - 07 - 01);
    let oracle: Oracle = reference("seasoned");
    let seasoned = history_market(&swap, &base, &oracle.dates, 124);
    let (_, record) = check_price(&swap, &seasoned, seasoned_as_of, &oracle);
    let risk = metrics_and_dv01(&swap, &seasoned, seasoned_as_of, &oracle, None, "seasoned");
    emit(
        "ois_p3/seasoned_5Y",
        json!({
            "fixture": {"instrument": swap, "market": seasoned, "as_of": seasoned_as_of.to_string(), "source": "discount", "fixing_calendar": "usny", "payment_calendar": "usny"},
            "result": record, "risk": risk,
        }),
    );

    let as_of = date!(2025 - 01 - 01);
    let zero_oracle = reference("zero");
    let (zero_schedule, zero_record) = check_price(&swap, &base, as_of, &zero_oracle);
    let zero_pv = swap.value(&base, as_of).unwrap().amount();
    let mut spread_swap = swap;
    spread_swap.float_leg.spread_bp = dec!(10);
    let spread_oracle = reference("spread");
    let (spread_schedule, spread_record) = check_price(&spread_swap, &base, as_of, &spread_oracle);
    assert_eq!(
        zero_schedule.get_meta().projected_fixings,
        spread_schedule.get_meta().projected_fixings
    );
    assert_ne!(zero_record["value"], spread_record["value"]);
    // Stored USD increment of the 10 bp arithmetic spread (`extra`).
    let extra_pv: f64 = reference("extra");
    close(
        "arithmetic spread PV increment",
        spread_swap.value(&base, as_of).unwrap().amount() - zero_pv,
        extra_pv,
        zero_oracle.bounds.pv_usd + spread_oracle.bounds.pv_usd,
    );
    emit(
        "ois_p3/arithmetic_spread_10bp",
        json!({
            "fixture": {"instrument": spread_swap, "market": base, "as_of": as_of.to_string(), "source": "discount", "fixing_calendar": "usny", "payment_calendar": "usny"},
        "zero_spread":zero_record,"spread":spread_record,
        }),
    );
}

fn projection_record(projection: &OvernightCouponProjection) -> Value {
    json!({
        "factor": projection.compound_factor, "rate": projection.rate,
        "alpha": projection.accrual_year_fraction, "fixing_date": projection.fixing_date.to_string(),
        "parallel_forward_sensitivity": projection.parallel_forward_sensitivity,
        "parallel_forward_second_sensitivity": projection.parallel_forward_second_sensitivity,
        "observations": projection.observation_exposures.iter().map(|observation| json!({
            "start": observation.observation_start.to_string(), "end": observation.observation_end.to_string(),
            "raw_rate": observation.projected_rate, "rate_alpha": observation.rate_accrual_year_fraction,
            "factor_alpha": observation.factor_accrual_year_fraction, "derivative": observation.coupon_forward_derivative,
        })).collect::<Vec<_>>(),
    })
}

#[test]
fn ois_control_compounded_spread_stays_on_daily_projection() {
    let as_of = date!(2025 - 01 - 01);
    let market = benchmark_market();
    #[derive(serde::Deserialize)]
    struct Compound {
        start: Date,
        end: Date,
        alpha: f64,
        factor: f64,
        rate: f64,
        observations: Vec<(Date, Date, f64, f64, f64)>,
    }
    let grid: Compound = reference("compounded");
    let expected_factor = grid.factor;
    let expected_rate = grid.rate;
    let curve = market.get_discount("USD-OIS").unwrap();
    let calendar = calendar_by_id_strict("usny").unwrap();
    let compounding = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
    let project = |need_observation_exposures| {
        project_overnight_coupon(OvernightCouponProjectionInput {
            published_today: false,
            curve: OvernightProjectionCurve::Discount(curve.as_ref()),
            fixings: None,
            fixing_id: "USD-OIS",
            as_of,
            accrual_start: grid.start,
            accrual_end: grid.end,
            end_is_termination_date: None,
            day_count: DayCount::Act360,
            coupon_frequency: Some(Tenor::annual()),
            coupon_period: (grid.start, grid.end),
            compounding: &compounding,
            fixing_calendar: calendar,
            compounded_spread: 0.001,
            need_observation_exposures,
        })
        .unwrap()
    };
    let economics = project(false);
    let diagnostics = project(true);
    for projection in [&economics, &diagnostics] {
        close(
            "compounded-spread factor",
            projection.compound_factor,
            expected_factor,
            FACTOR_BOUND,
        );
        close(
            "compounded-spread rate",
            projection.rate,
            expected_rate,
            FACTOR_BOUND,
        );
        close(
            "compounded-spread accrual",
            projection.accrual_year_fraction,
            grid.alpha,
            1e-15,
        );
        assert_eq!(projection.fixing_date, grid.observations.last().unwrap().0);
        assert!(projection.parallel_forward_sensitivity.is_finite());
        assert!(projection.parallel_forward_second_sensitivity.is_finite());
    }
    assert_eq!(
        economics.accrual_year_fraction,
        diagnostics.accrual_year_fraction
    );
    assert_eq!(economics.fixing_date, diagnostics.fixing_date);
    close(
        "compounded-spread modes factor",
        economics.compound_factor,
        diagnostics.compound_factor,
        FACTOR_BOUND,
    );
    close(
        "compounded-spread modes rate",
        economics.rate,
        diagnostics.rate,
        FACTOR_BOUND,
    );
    assert_eq!(
        diagnostics.observation_exposures.len(),
        grid.observations.len()
    );
    for (actual, expected) in diagnostics
        .observation_exposures
        .iter()
        .zip(&grid.observations)
    {
        assert_eq!(actual.observation_start, expected.0);
        assert_eq!(actual.observation_end, expected.1);
        close(
            "compounded-spread raw rate",
            actual.projected_rate,
            expected.4,
            RAW_RATE_BOUND,
        );
        close(
            "compounded-spread rate weight",
            actual.rate_accrual_year_fraction,
            expected.2,
            1e-15,
        );
        close(
            "compounded-spread factor weight",
            actual.factor_accrual_year_fraction,
            expected.3,
            1e-15,
        );
    }
    emit(
        "ois_p3/compounded_spread_10bp",
        json!({
            "fixture": {"market": market, "as_of": as_of.to_string(), "source": "discount", "start": grid.start.to_string(), "end": grid.end.to_string(), "day_count": "act_360", "coupon_frequency": "1Y", "fixing_calendar": "usny", "compounded_spread": 0.001},
            "reference": {"factor": expected_factor, "rate": expected_rate, "alpha": grid.alpha, "observations": grid.observations, "factor_bound": FACTOR_BOUND, "rate_bound": FACTOR_BOUND, "raw_rate_bound": RAW_RATE_BOUND},
            "economics": projection_record(&economics), "diagnostics": projection_record(&diagnostics),
        }),
    );
}

#[test]
fn ois_control_holiday_adjusted_spread_matches_full_export() {
    let as_of = date!(2024 - 12 - 02);
    let mut swap = benchmark_swap(1);
    swap.id = "OIS-HOLIDAY-SPREAD".into();
    swap.notional = Money::new(1_000_000.0, Currency::USD).unwrap();
    swap.fixed_leg.start = date!(2025 - 01 - 02);
    swap.fixed_leg.end = date!(2025 - 07 - 04);
    swap.fixed_leg.calendar_id = Some("usny".into());
    swap.fixed_leg.business_day_convention = BusinessDayConvention::ModifiedFollowing;
    swap.fixed_leg.stub = StubKind::ShortFront;
    swap.float_leg.start = swap.fixed_leg.start;
    swap.float_leg.end = swap.fixed_leg.end;
    swap.float_leg.calendar_id = Some("usny".into());
    swap.float_leg.fixing_calendar_id = Some("usny".into());
    swap.float_leg.business_day_convention = BusinessDayConvention::ModifiedFollowing;
    swap.float_leg.stub = StubKind::ShortFront;
    swap.float_leg.spread_bp = dec!(100);
    swap.validate().unwrap();
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .day_count(DayCount::Act365F)
                .knots([(0.0, 1.0), (2.0, 1.0)])
                .interp(InterpStyle::Linear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .unwrap(),
        )
        .expect("insert market curve");
    let oracle: Oracle = reference("holiday");
    let (schedule, record) = check_price(&swap, &market, as_of, &oracle);
    let floating = schedule
        .get_flows()
        .iter()
        .find(|flow| flow.get_kind() == CFKind::Floating)
        .unwrap();
    close(
        "holiday actual spread cash",
        floating.get_amount().amount(),
        5_166.666_666_666_667,
        1e-9,
    );
    emit(
        "ois_p3/holiday_adjusted_spread",
        json!({
            "fixture": {"instrument": swap, "market": market, "as_of": as_of.to_string(), "source": "discount", "fixing_calendar": "usny", "payment_calendar": "usny"},
            "result": record,
        }),
    );
}

#[test]
fn ois_control_act365l_preserves_full_coupon_context() {
    let origin = date!(2023 - 07 - 03);
    let as_of = date!(2024 - 03 - 04);
    let end = date!(2024 - 07 - 03);
    let mut swap = benchmark_swap(1);
    swap.id = "OIS-ACT365L-FULL-COUPON".into();
    swap.fixed_leg.start = origin;
    swap.fixed_leg.end = end;
    swap.fixed_leg.calendar_id = Some("weekends_only".into());
    swap.float_leg.start = origin;
    swap.float_leg.end = end;
    swap.float_leg.calendar_id = Some("weekends_only".into());
    swap.float_leg.fixing_calendar_id = Some("weekends_only".into());
    swap.float_leg.day_count = DayCount::Act365L;
    swap.validate().unwrap();
    let base = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(origin)
                .day_count(DayCount::Act365F)
                .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.80)])
                .interp(InterpStyle::Linear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .unwrap(),
        )
        .expect("insert market curve");
    let pts: Vec<(Date, f64)> = reference("leap_market");
    for forward_id in [None, Some("USD-SOFR-OIS")] {
        let mut variant = swap.clone();
        let market = if let Some(id) = forward_id {
            variant.float_leg.forward_curve_id = id.into();
            base.clone()
                .insert(
                    ForwardCurve::from_dates(
                        id,
                        origin,
                        &pts,
                        DayCount::Act365F,
                        InterpStyle::LogLinear,
                        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
                        None,
                    )
                    .unwrap(),
                )
                .expect("insert market curve")
        } else {
            base.clone()
        };
        let oracle: Oracle = reference(if forward_id.is_none() {
            "leap_disc"
        } else {
            "leap_fwd"
        });
        let market = history_market(&variant, &market, &oracle.dates, 175);
        let (schedule, record) = check_price(&variant, &market, as_of, &oracle);
        // The dated reference includes 175 known observations through March 1.
        // Only the 87 weekdays from March 4 through July 2 are projections.
        let dates: Vec<Date> = reference(&oracle.dates);
        assert_eq!(dates.len(), 262);
        assert_eq!(schedule.get_meta().projected_fixings.len(), 87);
        let flow = schedule
            .get_flows()
            .iter()
            .find(|f| f.get_kind() == CFKind::Floating)
            .unwrap();
        close(
            "ACT365L full coupon denominator",
            flow.get_accrual_factor(),
            1.0,
            1e-15,
        );
        emit(
            if forward_id.is_some() {
                "ois_p3/act365l_explicit_forward"
            } else {
                "ois_p3/act365l_discount"
            },
            json!({
                "fixture": {"instrument": variant, "market": market, "as_of": as_of.to_string(), "source": if forward_id.is_some() { "forward" } else { "discount" }, "forward_id": forward_id, "fixing_calendar": "weekends_only", "payment_calendar": "weekends_only", "coupon_period": [origin.to_string(), end.to_string()]},
                "historical_observations": 175, "full_observations": 262, "result": record,
            }),
        );
    }
}

#[test]
fn ois_control_nonpositive_daily_accrual_preserves_errors() {
    let month_end = (
        date!(2025 - 01 - 29),
        date!(2025 - 02 - 03),
        date!(2025 - 01 - 30),
        date!(2025 - 01 - 31),
    );
    let leap_day = (
        date!(2024 - 02 - 27),
        date!(2024 - 03 - 01),
        date!(2024 - 02 - 28),
        date!(2024 - 02 - 29),
    );
    let calendar = calendar_by_id_strict("weekends_only").unwrap();
    for (label, day_count, (start, end, zero_start, zero_end)) in [
        ("thirty360", DayCount::Thirty360, month_end),
        ("thirty_e_360", DayCount::ThirtyE360, month_end),
        ("thirty_e_360_isda", DayCount::ThirtyE360Isda, month_end),
        ("thirty_360_it", DayCount::Thirty360It, month_end),
        ("nl_365", DayCount::Nl365, leap_day),
    ] {
        let mut swap = compact_swap();
        swap.id = format!("OIS-ZERO-DAILY-ACCRUAL-{label}").into();
        swap.fixed_leg.start = start;
        swap.fixed_leg.end = end;
        swap.float_leg.start = start;
        swap.float_leg.end = end;
        swap.float_leg.day_count = day_count;
        swap.validate().unwrap();
        assert_eq!(swap.default_model(), ModelKey::Discounting);
        let context = DayCountContext {
            calendar: Some(calendar),
            frequency: Some(Tenor::annual()),
            coupon_period: Some((start, end)),
            end_is_termination_date: Some(false),
            ..DayCountContext::default()
        };
        let full_alpha = day_count.year_fraction(start, end, context).unwrap();
        assert!(full_alpha.is_finite() && full_alpha > 0.0);
        assert_eq!(
            day_count
                .year_fraction(zero_start, zero_end, context)
                .unwrap(),
            0.0,
        );
        let base = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(start)
                    .day_count(DayCount::Act365F)
                    .knots([(0.0, 1.0), (1.0, 0.96)])
                    .interp(InterpStyle::Linear)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .unwrap(),
            )
            .expect("insert market curve");
        let expected_error = format!(
            "Overnight observation has non-positive day-count fraction for {zero_start} -> {zero_end}"
        );
        for (state, as_of) in [("future", start), ("seasoned", zero_start)] {
            let market = if as_of == start {
                base.clone()
            } else {
                base.clone().insert_series(
                    ScalarTimeSeries::new(
                        "FIXING:USD-OIS",
                        vec![(start, 0.05)],
                        None,
                        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
                    )
                    .unwrap(),
                )
            };
            assert_eq!(market.get_discount("USD-OIS").unwrap().base_date(), start);
            let mut errors = Vec::new();
            for (operation, error) in [
                ("value", swap.value(&market, as_of).unwrap_err()),
                (
                    "cashflow_schedule",
                    swap.cashflow_schedule(&market, as_of).unwrap_err(),
                ),
            ] {
                let finstack_quant_core::Error::Validation(message) = error else {
                    panic!("unexpected nonpositive-daily-accrual error {error:?}")
                };
                assert_eq!(message, expected_error);
                errors.push(
                    json!({"operation": operation, "error_kind": "validation", "message": message}),
                );
            }
            emit(
                &format!("ois_p3/nonpositive_daily_accrual/{label}/{state}"),
                json!({
                    "fixture": {"instrument": swap, "market": market,
                        "as_of": as_of.to_string(), "model": swap.default_model(),
                        "source": "discount", "fixing_calendar": "weekends_only",
                        "payment_calendar": "weekends_only"},
                    "reference": {"full_coupon_alpha": full_alpha,
                        "zero_interval": [zero_start.to_string(), zero_end.to_string()],
                        "zero_interval_alpha": 0.0, "expected_error": expected_error},
                    "errors": errors,
                }),
            );
        }
    }
}

#[test]
fn ois_control_calendar_range_exhaustion_preserves_errors() {
    let start = Date::MIN;
    let end = start.next_day().unwrap();
    let mut swap = compact_swap();
    swap.id = "OIS-CALENDAR-RANGE-EXHAUSTION".into();
    swap.fixed_leg.stub = StubKind::ShortBack;
    swap.fixed_leg.start = start;
    swap.fixed_leg.end = end;
    swap.fixed_leg.business_day_convention = BusinessDayConvention::Unadjusted;
    swap.fixed_leg.payment_lag_days = 0;
    swap.float_leg.stub = StubKind::ShortBack;
    swap.float_leg.start = start;
    swap.float_leg.end = end;
    swap.float_leg.business_day_convention = BusinessDayConvention::Unadjusted;
    swap.float_leg.payment_lag_days = 0;
    swap.float_leg.reset_lag_days = 0;
    swap.float_leg.compounding = FloatingLegCompounding::CompoundedInArrears { lookback_days: 1 };
    swap.validate().unwrap();
    assert_eq!(swap.default_model(), ModelKey::Discounting);

    // Both legs accrue for one representable day. The one-day observation
    // lookback is the only operation that needs a date before Date::MIN.
    for periods in [
        build_periods(swap.fixed_leg.schedule_params(false)).unwrap(),
        build_periods(
            swap.float_leg
                .schedule_params("weekends_only", None, false)
                .unwrap(),
        )
        .unwrap(),
    ] {
        assert_eq!(periods.len(), 1);
        assert_eq!(periods[0].get_accrual_start(), start);
        assert_eq!(periods[0].get_accrual_end(), end);
        assert_eq!(periods[0].get_payment_date(), end);
        close(
            "date-range-edge accrual",
            periods[0].get_accrual_year_fraction(),
            0.002_777_777_777_777_778,
            1e-15,
        );
    }

    let calendar = calendar_by_id_strict("weekends_only").unwrap();
    assert!(calendar.is_business_day(start).unwrap());
    assert!(calendar.is_business_day(end).unwrap());
    let expected_error = start.add_business_days(-1, calendar).unwrap_err();
    assert_eq!(expected_error, start.add_days(-1).unwrap_err());
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(start)
                .day_count(DayCount::Act365F)
                .knots([(0.0, 1.0), (1.0, 0.96)])
                .interp(InterpStyle::Linear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .unwrap(),
        )
        .expect("insert market curve");
    assert!(market.get_forward("USD-OIS").is_err());
    let value_error = swap.value(&market, start).unwrap_err();
    let schedule_error = swap.cashflow_schedule(&market, start).unwrap_err();
    assert_eq!(value_error, expected_error);
    assert_eq!(schedule_error, expected_error);
    emit(
        "ois_p3/calendar_range_exhaustion",
        json!({
            "fixture": {"instrument": swap, "market": market,
                "as_of": start.to_string(), "model": swap.default_model(),
                "source": "discount", "fixing_calendar": "weekends_only",
                "payment_calendar": "weekends_only"},
            "reference": {"advance_start": start.to_string(), "business_days": -1,
                "coupon_end": end.to_string(), "expected_error": expected_error},
            "errors": {"value": value_error, "cashflow_schedule": schedule_error},
        }),
    );
}

fn minimum_date_swap(start: Date, end: Date) -> (InterestRateSwap, MarketContext) {
    let mut swap = compact_swap();
    swap.id = "OIS-MINIMUM-DATE".into();
    swap.fixed_leg.start = start;
    swap.fixed_leg.end = end;
    swap.fixed_leg.stub = StubKind::ShortBack;
    swap.fixed_leg.business_day_convention = BusinessDayConvention::Unadjusted;
    swap.fixed_leg.payment_lag_days = 0;
    swap.float_leg.start = start;
    swap.float_leg.end = end;
    swap.float_leg.stub = StubKind::ShortBack;
    swap.float_leg.business_day_convention = BusinessDayConvention::Unadjusted;
    swap.float_leg.payment_lag_days = 0;
    swap.float_leg.reset_lag_days = 0;
    swap.float_leg.fixing_calendar_id = Some("usny".into());
    swap.validate().unwrap();
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(start)
                .day_count(DayCount::Act365F)
                .knots([(0.0, 1.0), (1.0, 0.96)])
                .interp(InterpStyle::Linear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .unwrap(),
        )
        .expect("insert market curve");
    assert!(market.get_forward("USD-OIS").is_err());
    (swap, market)
}

#[test]
fn ois_control_nonbusiness_minimum_date_requires_preceding_fixing() {
    let calendar = calendar_by_id_strict("usny").unwrap();
    // New Year's Day is the first date in the qualified USNY calendar.
    let start = date!(1971 - 01 - 01);
    assert!(!calendar.is_business_day(start).unwrap());
    let end = start.add_business_days(1, calendar).unwrap();
    let (swap, market) = minimum_date_swap(start, end);
    assert_eq!(end, date!(1971 - 01 - 04));
    let expected = calendar.is_business_day(date!(1970 - 12 - 31)).unwrap_err();
    assert!(
        matches!(&expected, finstack_quant_core::Error::Validation(message)
        if message.contains("usny") && message.contains("1970-12-31"))
    );
    assert_eq!(
        adjust(start, BusinessDayConvention::Preceding, calendar).unwrap_err(),
        expected
    );
    let pricing_error = swap.value(&market, start).unwrap_err();
    let schedule_error = swap.cashflow_schedule(&market, start).unwrap_err();
    assert_eq!(pricing_error, expected);
    assert_eq!(schedule_error, expected);
    emit(
        "ois_p3/nonbusiness_minimum_date",
        json!({
            "fixture": {"instrument": swap, "market": market, "as_of": start.to_string(),
                "source": "discount", "fixing_calendar": "usny"},
            "reference": {"start_is_business_day": false, "first_business_day": end.to_string(),
                "required_fixing_convention": "preceding", "expected_error": expected},
            "errors": {"value": pricing_error, "cashflow_schedule": schedule_error},
        }),
    );
}

#[test]
fn ois_control_first_business_day_projects_overnight_fixing() {
    let calendar = calendar_by_id_strict("usny").unwrap();
    let start = date!(1971 - 01 - 04);
    let end = start.add_business_days(1, calendar).unwrap();
    assert!(calendar.is_business_day(start).unwrap() && calendar.is_business_day(end).unwrap());
    let alpha = 0.002_777_777_777_777_778;
    let (swap, market) = minimum_date_swap(start, end);
    assert_eq!(swap.default_model(), ModelKey::Discounting);
    assert_eq!(swap.side, PayReceive::Pay);
    assert_eq!(swap.fixed_leg.rate, dec!(0.04));
    assert_eq!(swap.float_leg.spread_bp, dec!(0));
    assert_eq!(swap.fixed_leg.day_count, DayCount::Act360);
    assert_eq!(swap.float_leg.day_count, DayCount::Act360);
    assert_eq!(
        swap.float_leg.compounding,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }
    );
    assert_eq!(swap.fixed_leg.discount_curve_id.as_str(), "USD-OIS");
    assert_eq!(swap.float_leg.discount_curve_id.as_str(), "USD-OIS");
    assert_eq!(swap.float_leg.forward_curve_id.as_str(), "USD-OIS");

    // Both legs accrue over the same first full, representable overnight interval.
    for periods in [
        build_periods(swap.fixed_leg.schedule_params(false)).unwrap(),
        build_periods(
            swap.float_leg
                .schedule_params("weekends_only", None, false)
                .unwrap(),
        )
        .unwrap(),
    ] {
        assert_eq!(periods.len(), 1);
        assert_eq!(periods[0].get_accrual_start(), start);
        assert_eq!(periods[0].get_accrual_end(), end);
        assert_eq!(periods[0].get_payment_date(), end);
        close(
            "minimum-date coupon accrual",
            periods[0].get_accrual_year_fraction(),
            alpha,
            1e-15,
        );
    }
    assert_eq!(
        adjust(start, BusinessDayConvention::Unadjusted, calendar).unwrap(),
        start
    );
    assert_eq!(
        adjust(end, BusinessDayConvention::Unadjusted, calendar).unwrap(),
        end
    );

    let curve = market.get_discount("USD-OIS").unwrap();
    assert_eq!(curve.base_date(), start);
    let oracle: Oracle = reference("minimum");
    // The first full fixing interval has the independently computed discount-ratio price.
    let (schedule, record) = check_price(&swap, &market, start, &oracle);
    assert_eq!(schedule.get_meta().projected_fixings.len(), 1);
    assert_eq!(schedule.get_meta().projected_fixings[0].date(), start);
    // A one-day lookback crosses the same history boundary on both public routes.
    let mut lookback = swap.clone();
    lookback.float_leg.compounding =
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 1 };
    let history_error = calendar.is_business_day(date!(1970 - 12 - 31)).unwrap_err();
    assert_eq!(lookback.value(&market, start).unwrap_err(), history_error);
    assert_eq!(
        lookback.cashflow_schedule(&market, start).unwrap_err(),
        history_error
    );
    emit(
        "ois_p3/first_business_day_after_minimum_date",
        json!({
            "fixture": {"instrument": swap, "market": market,
                "as_of": start.to_string(), "model": swap.default_model(),
                "source": "discount", "fixing_calendar": "usny",
                "payment_calendar": "weekends_only"},
            "reference": {"start_is_business_day": true,
                "first_business_day": start.to_string(), "observation_count": 1,
        "alpha":alpha,"payer_pv_usd":oracle.pv_usd},
            "result": record,
        }),
    );
}

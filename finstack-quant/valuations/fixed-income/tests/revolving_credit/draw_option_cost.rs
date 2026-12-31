//! Draw option cost of a stochastic revolver: the value to the lender of
//! having committed to lend at the contractual margin when the path's fair
//! spread differs, one forward loan per simulated draw.

use finstack_quant_cashflows::CashflowScheduleSource;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::revolving_credit::CreditSpreadProcessSpec;
use time::macros::date;

use crate::support::revolver_draws::{AS_OF, HAZARD_ID, market, revolver, widening_hazard_curve};

#[test]
fn raw_cashflow_schedule_matches_independent_six_path_fixture() {
    let facility = revolver(
        "RCF-EXPECTED",
        0.25,
        CreditSpreadProcessSpec::MarketAnchored {
            credit_curve_id: HAZARD_ID.into(),
            kappa: 0.5,
            implied_vol: 0.4,
            tenor_years: None,
        },
        3,
    );
    let market = market()
        .insert(widening_hazard_curve())
        .expect("insert market curve");
    let schedule = facility
        .raw_cashflow_schedule(&market, AS_OF)
        .expect("stochastic schedule");
    let rows = schedule.get_flows();
    let balances = schedule.outstanding_by_date().expect("drawn stock");
    assert_eq!(
        schedule
            .get_opening()
            .expect("tracked principal")
            .balance
            .amount(),
        10_000_000.0
    );
    assert_eq!(rows.len(), 61);

    // Deterministic Philox4x32-10 + OU schedule regression pin:
    // streams 0..2 of RCF-EXPECTED/base and their antithetic partners, exact OU
    // transitions on the ACT/365F weekly grid with quarterly observations. USD to
    // the nearest microdollar. Balance date, lender cash, principal change, closing funded balance.
    let principal = [
        (
            date!(2024 - 02 - 29),
            -4_512_474.773597,
            4_512_474.773597,
            14_512_474.773597,
        ),
        (
            date!(2024 - 05 - 30),
            -3_954_261.304731,
            3_954_261.304731,
            18_466_736.078328,
        ),
        (
            date!(2024 - 08 - 30),
            -2_849_294.157965,
            2_849_294.157965,
            21_316_030.236293,
        ),
        (
            date!(2024 - 11 - 30),
            -1_934_769.788625,
            1_934_769.788625,
            23_250_800.024918,
        ),
        (
            date!(2025 - 03 - 01),
            -1_474_885.924067,
            1_474_885.924067,
            24_725_685.948985,
        ),
        (
            date!(2025 - 05 - 30),
            -1_163_859.722194,
            1_163_859.722194,
            25_889_545.671179,
        ),
        (
            date!(2025 - 08 - 30),
            -915_800.384999,
            915_800.384999,
            26_805_346.056178,
        ),
        (
            date!(2025 - 11 - 30),
            -711_762.028635,
            711_762.028635,
            27_517_108.084813,
        ),
        (
            date!(2026 - 03 - 01),
            -542_580.209537,
            542_580.209537,
            28_059_688.294350,
        ),
        (
            date!(2026 - 05 - 30),
            -428_160.064203,
            428_160.064203,
            28_487_848.358552,
        ),
        (
            date!(2026 - 08 - 30),
            -336_904.133858,
            336_904.133858,
            28_824_752.492411,
        ),
        (
            date!(2026 - 11 - 30),
            -261_842.617341,
            261_842.617341,
            29_086_595.109752,
        ),
        (
            date!(2027 - 01 - 15),
            29_086_595.109752,
            -29_086_595.109752,
            0.0,
        ),
    ];
    let (opening, changes) = balances.split_first().expect("opening balance");
    assert_eq!(opening.0, AS_OF);
    assert_eq!(opening.1.amount(), 10_000_000.0);
    assert_eq!(changes.len(), principal.len());
    for ((date, cash, delta, balance), (stock_date, stock)) in principal.into_iter().zip(changes) {
        assert_eq!(*stock_date, date);
        assert!((stock.amount() - balance).abs() < 1e-6, "{date}: {stock:?}");
        let row = rows
            .iter()
            .find(|row| row.get_kind() == CFKind::Notional && row.get_date() == date)
            .expect("principal flow");
        assert_eq!(row.get_balance_date(), Some(date));
        assert_eq!(row.get_rate(), None);
        assert_eq!(row.get_reset_date(), None);
        assert!((row.get_amount().amount() - cash).abs() < 1e-6, "{row:?}");
        assert!(
            (row.get_principal_delta()
                .expect("principal change")
                .amount()
                - delta)
                .abs()
                < 1e-6,
            "{row:?}"
        );
    }

    // ACT/360 charges. Payment, fixing, coupon rate, interest, commitment,
    // usage and facility fees. The first reset is an observed fixing.
    // The USD fixing calendar excludes Columbus Day on 14 Oct 2024
    // and 13 Oct 2025 when counting two business days back.
    let charges = [
        (
            date!(2024 - 04 - 15),
            date!(2024 - 01 - 11),
            0.06500000000000,
            201_376.789286,
            23_851.961096,
            3_098.104451,
            6_319.444444,
        ),
        (
            date!(2024 - 07 - 15),
            date!(2024 - 04 - 11),
            0.06500221493333,
            270_942.610338,
            21_176.707682,
            4_168.205816,
            6_319.444444,
        ),
        (
            date!(2024 - 10 - 15),
            date!(2024 - 07 - 11),
            0.06500443003005,
            330_440.495188,
            19_236.060761,
            5_083.353474,
            6_388.888889,
        ),
        (
            date!(2025 - 01 - 15),
            date!(2024 - 10 - 10),
            0.06500443003005,
            370_177.512142,
            17_707.818111,
            5_694.650533,
            6_388.888889,
        ),
        (
            date!(2025 - 04 - 15),
            date!(2025 - 01 - 13),
            0.06500000000000,
            389_808.948538,
            16_257.348133,
            5_997.060747,
            6_250.000000,
        ),
        (
            date!(2025 - 07 - 15),
            date!(2025 - 04 - 11),
            0.06500221493333,
            415_832.356924,
            15_604.215009,
            6_397.202885,
            6_319.444444,
        ),
        (
            date!(2025 - 10 - 15),
            date!(2025 - 07 - 11),
            0.06500443003005,
            437_690.179174,
            15_111.354032,
            6_733.236165,
            6_388.888889,
        ),
        (
            date!(2026 - 01 - 15),
            date!(2025 - 10 - 10),
            0.06500443003005,
            451_208.910518,
            14_591.438261,
            6_941.202474,
            6_388.888889,
        ),
        (
            date!(2026 - 04 - 15),
            date!(2026 - 01 - 13),
            0.06500000000000,
            451_561.470581,
            13_882.251132,
            6_947.099547,
            6_250.000000,
        ),
        (
            date!(2026 - 07 - 15),
            date!(2026 - 04 - 13),
            0.06500221493333,
            464_569.551338,
            13_729.771405,
            7_146.980327,
            6_319.444444,
        ),
        (
            date!(2026 - 10 - 15),
            date!(2026 - 07 - 13),
            0.06500443003005,
            476_045.432737,
            13_636.252506,
            7_323.276775,
            6_388.888889,
        ),
        (
            date!(2027 - 01 - 15),
            date!(2026 - 10 - 13),
            0.06500443003005,
            481_018.696069,
            13_444.986183,
            7_399.783305,
            6_388.888889,
        ),
    ];
    for (pay, reset, rate, interest, commitment, usage, facility) in charges {
        for (kind, fixing, expected_rate, expected_amount) in [
            (CFKind::Floating, Some(reset), rate, interest),
            (CFKind::CommitmentFee, None, 0.0025, commitment),
            (CFKind::UsageFee, None, 0.001, usage),
            (CFKind::FacilityFee, None, 0.0005, facility),
        ] {
            let row = rows
                .iter()
                .find(|row| row.get_kind() == kind && row.get_date() == pay)
                .expect("scheduled charge");
            assert_eq!(row.get_reset_date(), fixing, "{row:?}");
            assert_eq!(row.get_principal_delta(), None);
            assert_eq!(row.get_balance_date(), None);
            assert!(
                (row.get_rate().expect("annual charge rate") - expected_rate).abs() < 1e-12,
                "{row:?}"
            );
            assert!(
                (row.get_amount().amount() - expected_amount).abs() < 1e-6,
                "{row:?}"
            );
        }
    }

    // Reconcile raw_cashflow_schedule row-for-row against path-averaged captured MC pricing schedules.
    let (_, captured_paths) = super::captured(&facility, &market, AS_OF);
    let path_count = captured_paths.paths.len() as f64;
    assert_eq!(captured_paths.paths.len(), 6);
    for (idx, expected_row) in rows.iter().enumerate() {
        let mut avg_amount = 0.0;
        let mut avg_delta = 0.0;
        let mut has_delta = false;
        let mut avg_rate = 0.0;
        let mut has_rate = false;
        for path in &captured_paths.paths {
            let sched = path.schedule.as_ref().expect("captured path schedule");
            let p_rows = sched.get_flows();
            assert_eq!(p_rows.len(), rows.len());
            let matches: Vec<_> = p_rows
                .iter()
                .filter(|r| {
                    r.get_kind() == expected_row.get_kind()
                        && r.get_date() == expected_row.get_date()
                        && r.get_reset_date() == expected_row.get_reset_date()
                        && r.get_balance_date() == expected_row.get_balance_date()
                })
                .collect();
            assert_eq!(
                matches.len(),
                1,
                "expected unique matching row for {:?} on {:?}",
                expected_row.get_kind(),
                expected_row.get_date()
            );
            let p_row = matches[0];
            avg_amount += p_row.get_amount().amount() / path_count;
            if let Some(d) = p_row.get_principal_delta() {
                avg_delta += d.amount() / path_count;
                has_delta = true;
            }
            if let Some(r) = p_row.get_rate() {
                avg_rate += r / path_count;
                has_rate = true;
            }
        }
        assert!(
            (avg_amount - expected_row.get_amount().amount()).abs() < 1e-6,
            "row {idx} ({:?}): captured avg {avg_amount} vs raw {}",
            expected_row.get_kind(),
            expected_row.get_amount().amount()
        );
        if has_delta {
            let expected_delta = expected_row.get_principal_delta().expect("delta").amount();
            assert!(
                (avg_delta - expected_delta).abs() < 1e-6,
                "row {idx} delta: captured avg {avg_delta} vs raw {expected_delta}"
            );
        }
        if has_rate {
            let expected_rate = expected_row.get_rate().expect("rate");
            assert!(
                (avg_rate - expected_rate).abs() < 1e-12,
                "row {idx} rate: captured avg {avg_rate} vs raw {expected_rate}"
            );
        }
    }
}

/// A constant spread process, at any level, prices every draw at fair value:
/// the fair spread is anchored to the margin, so the option cost is exactly
/// zero on every path, and so is the metric.
#[test]
fn constant_spread_at_any_level_has_zero_option_cost_on_every_path() {
    let facility = revolver(
        "RCF-FAIR",
        0.25,
        CreditSpreadProcessSpec::Constant(0.045),
        8,
    );
    let market = market();
    let (result_details, result) = super::captured(&facility, &market, AS_OF);
    assert_eq!(result.paths.len(), 16);
    let mut drew = false;
    for path in &result.paths {
        assert_eq!(path.draw_option_cost.expect("cost"), 0.0);
        let utilization: Vec<_> = path.states.iter().step_by(3).copied().collect();
        drew |= utilization.windows(2).any(|w| w[1] > w[0] + 1e-9);
    }
    assert!(drew, "the paths must carry genuine draws");
    assert_eq!(result_details.draw_spread_attribution.mean.amount(), 0.0);
    assert_eq!(result_details.draw_spread_attribution.stderr, Some(0.0));

    let priced = facility
        .price_with_metrics(
            &market,
            AS_OF,
            &[MetricId::custom("draw_spread_attribution")],
            PricingOptions::default(),
        )
        .expect("metric");
    assert_eq!(
        priced.get_measures().get("draw_spread_attribution"),
        Some(&0.0)
    );
}

/// On a market-anchored path that widens, draws are made at a margin below
/// the fair spread, so the lender's option cost is negative.
#[test]
fn widening_market_anchored_spread_gives_a_negative_option_cost() {
    let facility = revolver(
        "RCF-WIDEN",
        0.25,
        CreditSpreadProcessSpec::MarketAnchored {
            credit_curve_id: HAZARD_ID.into(),
            kappa: 0.5,
            implied_vol: 0.4,
            tenor_years: None,
        },
        32,
    );
    let market = market()
        .insert(widening_hazard_curve())
        .expect("insert market curve");
    let (result_details, result) = super::captured(&facility, &market, AS_OF);
    let cost = result_details.draw_spread_attribution.mean.amount();
    assert!(cost < 0.0, "expected a negative option cost, got {cost}");
    assert!(
        result_details
            .draw_spread_attribution
            .ci_95
            .expect("confidence interval")
            .1
            .amount()
            < 0.0,
        "the whole confidence interval must be negative: {:?}",
        result_details.draw_spread_attribution.ci_95
    );
    assert_eq!(result_details.draw_spread_attribution.num_paths, 32);
    assert!(
        result
            .paths
            .iter()
            .all(|p| p.draw_option_cost.expect("cost").is_finite())
    );

    let priced = facility
        .price_with_metrics(
            &market,
            AS_OF,
            &[MetricId::custom("draw_spread_attribution")],
            PricingOptions::default(),
        )
        .expect("metric");
    let metric = priced
        .get_measures()
        .get("draw_spread_attribution")
        .copied()
        .expect("metric present");
    assert!(
        (metric - cost).abs() < 1e-9,
        "metric {metric} vs result {cost}"
    );
}

/// The option cost depends on spread changes since the valuation date, not
/// on the margin level: two facilities differing only in their margin carry
/// identical draw option costs on every path.
#[test]
fn draw_option_cost_is_independent_of_the_margin_level() {
    let market = market()
        .insert(widening_hazard_curve())
        .expect("insert market curve");
    let spread = || CreditSpreadProcessSpec::MarketAnchored {
        credit_curve_id: HAZARD_ID.into(),
        kappa: 0.5,
        implied_vol: 0.4,
        tenor_years: None,
    };
    // One id for both, so they share the derived seed (common random numbers).
    let tight = revolver("RCF-MARGIN", 0.25, spread(), 16);
    let mut wide = revolver("RCF-MARGIN", 0.25, spread(), 16);
    let RateSpec::Floating(spec) = &mut wide.rate else {
        panic!("expected a floating facility");
    };
    spec.spread_bp = rust_decimal::Decimal::from(650);
    let (a_details, a) = super::captured(&tight, &market, AS_OF);
    let (_, b) = super::captured(&wide, &market, AS_OF);
    assert_eq!(a.paths.len(), 32);
    assert_eq!(b.paths.len(), 32);
    for (pa, pb) in a.paths.iter().zip(&b.paths) {
        assert!(
            (pa.draw_option_cost.expect("cost") - pb.draw_option_cost.expect("cost")).abs() < 1e-6,
            "{:?} vs {:?}",
            pa.draw_option_cost,
            pb.draw_option_cost
        );
    }
    assert!(a_details.draw_spread_attribution.mean.amount() < 0.0);
}

/// A diagnostic sample selects physical legs independently of the estimator
/// grouping, and must preserve all contractual data for the selected IDs.
#[test]
fn sampled_capture_preserves_schedule_and_pair_estimates() {
    use finstack_quant_models::capture::{CaptureRequest, PathDataset, PathRequest};
    use finstack_quant_valuations_core::results::ValuationDetails;
    use finstack_quant_valuations_fixed_income::revolving_credit::{
        RevolvingCreditPricer,
        cashflow_engine::{PathAwareCashflowSchedule, ThreeFactorPathData},
    };
    let facility = revolver(
        "RCF-SELECT",
        0.25,
        CreditSpreadProcessSpec::MarketAnchored {
            credit_curve_id: HAZARD_ID.into(),
            kappa: 0.5,
            implied_vol: 0.4,
            tenor_years: None,
        },
        9,
    );
    let market = market().insert(widening_hazard_curve()).expect("curve");
    let (full, all) = super::captured(&facility, &market, AS_OF);
    let priced = facility
        .price_with_metrics(
            &market,
            AS_OF,
            &[MetricId::custom("draw_spread_attribution")],
            PricingOptions::default().with_capture(CaptureRequest {
                paths: Some(PathRequest::sample(3, 42)),
                tree: None,
            }),
        )
        .expect("sampled base valuation with metrics");
    let Some(ValuationDetails::RevolvingCredit(details)) = &priced.details else {
        panic!("missing stochastic estimates")
    };
    assert_eq!(priced.value, full.pv.mean);
    assert_eq!(details.pv.ci_95, full.pv.ci_95);
    assert_eq!(
        details.draw_spread_attribution.ci_95,
        full.draw_spread_attribution.ci_95
    );
    assert_eq!(
        priced.get_measures().get("draw_spread_attribution"),
        Some(&full.draw_spread_attribution.mean.amount())
    );
    let paths = priced.capture.expect("capture").paths.expect("paths");
    assert!(!paths.is_complete());
    assert_eq!(paths.paths.len(), 3);
    assert_eq!(paths.num_paths_total, all.num_paths_total);
    let json = serde_json::to_string(&paths).expect("serialize");
    let restored: PathDataset = serde_json::from_str(&json).expect("restore");
    for path in &restored.paths {
        let source = all.path(path.path_id).expect("full population");
        assert_eq!(path.partner, source.partner);
        assert_eq!(path.pv, source.pv);
        assert_eq!(path.draw_option_cost, source.draw_option_cost);
        assert_eq!(path.states, source.states);
        assert_eq!(path.times, source.times);
        assert_eq!(path.simulation_states, source.simulation_states);
        assert_eq!(path.simulation_times, source.simulation_times);
        assert_eq!(
            path.simulation_times.len(),
            restored.run.as_ref().unwrap().num_steps + 1
        );
        assert_eq!(
            path.simulation_states.len(),
            3 * path.simulation_times.len()
        );
        assert_eq!(path.dates, source.dates);
        assert_eq!(path.states.len(), 3 * path.dates.len());
        assert_eq!(
            serde_json::to_value(&path.schedule).unwrap(),
            serde_json::to_value(&source.schedule).unwrap()
        );
        let input = PathAwareCashflowSchedule {
            schedule: *path.schedule.clone().expect("complete schedule"),
            path_data: Some(ThreeFactorPathData {
                utilization_path: path
                    .states
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|row| row[0])
                    .collect(),
                short_rate_path: path
                    .states
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|row| row[1])
                    .collect(),
                credit_spread_path: path
                    .states
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|row| row[2])
                    .collect(),
                time_points: path.times.clone(),
                payment_dates: path
                    .dates
                    .iter()
                    .copied()
                    .collect::<Option<Vec<_>>>()
                    .expect("contractual observations are dated"),
                bank_discounts: path.bank_discounts.clone(),
            }),
        };
        let (pv, draw_cost) =
            RevolvingCreditPricer::price_single_path(&facility, &market, AS_OF, &input)
                .expect("reprice original contractual schedule");
        assert_eq!(pv.amount(), path.pv);
        assert_eq!(Some(draw_cost.amount()), path.draw_option_cost);
    }
}

/// Full scalar exports cross physical batch boundaries and retain estimator
/// pairing without constructing any diagnostic schedules or state buffers.
#[test]
fn chunked_revolver_outcomes_match_the_unobserved_price() {
    use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_path_chunks};
    use std::{cell::Cell, rc::Rc};

    let facility = revolver(
        "RCF-STREAM",
        0.25,
        CreditSpreadProcessSpec::Constant(0.02),
        513,
    );
    let market = market();
    let expected = facility.value(&market, AS_OF).expect("plain price");
    let mut request = PathRequest::all();
    request.states = false;
    request.cashflows = false;
    request.events = false;
    let next = Rc::new(Cell::new(0));
    let count = Rc::clone(&next);
    let result = with_path_chunks(
        move |chunk| {
            assert_eq!(chunk.chunk_start, Some(count.get()));
            for path in chunk.paths {
                assert_eq!(path.path_id, count.get());
                assert_eq!(path.partner, Some(path.path_id ^ 1));
                assert!(path.states.is_empty() && path.events.is_empty());
                assert!(path.simulation_times.is_empty() && path.simulation_states.is_empty());
                assert!(path.schedule.is_none() && path.bank_discounts.is_none());
                assert_eq!(path.draw_option_cost, Some(0.0));
                count.set(count.get() + 1);
            }
            Ok(())
        },
        || {
            facility.price_with_metrics(
                &market,
                AS_OF,
                &[],
                PricingOptions::default().with_capture(CaptureRequest {
                    paths: Some(request),
                    tree: None,
                }),
            )
        },
    )
    .expect("streamed valuation");
    assert_eq!(result.value, expected);
    let capture = result.capture.expect("delivery summary");
    assert_eq!(capture.streamed_paths, 1026);
    assert_eq!(next.get(), capture.streamed_paths);
    assert!(capture.paths.is_none() && capture.error.is_none());
}

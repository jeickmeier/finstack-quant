//! Draw option cost of a stochastic revolver: the value to the lender of
//! having committed to lend at the contractual margin when the path's fair
//! spread differs, one forward loan per simulated draw.

use finstack_quant_cashflows::CashflowScheduleSource;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::revolving_credit::{
    CreditSpreadProcessSpec, RevolvingCredit,
};
use time::macros::date;

use crate::support::revolver_draws::{
    AS_OF, HAZARD_ID, floating_spec, market, widening_hazard_curve,
};

fn revolver(
    id: &str,
    utilization_vol: f64,
    spread: CreditSpreadProcessSpec,
    num_paths: usize,
) -> RevolvingCredit {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, Tenor};
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
    use finstack_quant_valuations_fixed_income::revolving_credit::{
        DrawRepaySpec, McConfig, RevolvingCreditFees, StochasticUtilizationSpec, UtilizationProcess,
    };

    let anchored = matches!(spread, CreditSpreadProcessSpec::MarketAnchored { .. });
    let mut builder = RevolvingCredit::builder()
        .id(id.into())
        .commitment(Money::new(50_000_000.0, Currency::USD).expect("money"))
        .drawn(Money::new(10_000_000.0, Currency::USD).expect("money"))
        .issue_date(AS_OF)
        .maturity(date!(2027 - 01 - 15))
        .rate(RateSpec::Floating(floating_spec()))
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(25.0, 10.0, 5.0).expect("fees"))
        .draw_repay_spec(DrawRepaySpec::Stochastic(Box::new(
            StochasticUtilizationSpec {
                utilization_process: UtilizationProcess::MeanReverting {
                    theta: 0.6,
                    kappa: 1.0,
                    sigma: utilization_vol,
                    spread_sensitivity: 0.0,
                },
                mc_config: Some(McConfig {
                    correlation_matrix: None,
                    credit_spread_process: spread,
                    interest_rate_process: None,
                    util_credit_corr: Some(0.5),
                }),
            },
        )))
        .instrument_pricing_overrides(
            InstrumentPricingOverrides::default()
                .with_mc_paths(num_paths)
                .with_mc_antithetic(true)
                .with_mc_seed_scenario("base"),
        )
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.4);
    if anchored {
        builder = builder.credit_curve_id(HAZARD_ID.into());
    }
    builder
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .build()
        .expect("stochastic revolver")
}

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
    // Record 10 §8 + Record 11 §3: 48 quarterly charge rows (12 quarters × 4
    // kinds) + 162 weekly right-endpoint & terminal principal rows = 210 rows.
    assert_eq!(rows.len(), 210);
    let (opening, changes) = balances.split_first().expect("opening balance");
    assert_eq!(opening.0, AS_OF);
    assert_eq!(opening.1.amount(), 10_000_000.0);
    assert_eq!(changes.len(), 162);
    assert_eq!(changes.last().expect("terminal").0, date!(2027 - 01 - 15));
    assert!(
        changes.last().expect("terminal").1.amount().abs() < 1e-6,
        "terminal balance must retire to zero"
    );
    // Every interim principal row settles on its exact right-endpoint balance
    // date (spacing <= 7 days, no midpoint proxy dates) and conserves principal.
    for pair in balances.windows(2) {
        let gap = (pair[1].0 - pair[0].0).whole_days();
        assert!(
            (1..=7).contains(&gap),
            "weekly refined spacing violated: {gap}d"
        );
    }
    let principal_rows: Vec<_> = rows
        .iter()
        .filter(|row| row.get_kind() == CFKind::Notional)
        .collect();
    assert_eq!(principal_rows.len(), changes.len());
    for row in &principal_rows {
        assert_eq!(row.get_balance_date(), Some(row.get_date()));
        assert_eq!(row.get_rate(), None);
        assert_eq!(row.get_reset_date(), None);
        let delta = row.get_principal_delta().expect("principal delta").amount();
        assert!(
            (row.get_amount().amount() + delta).abs() < 1e-6,
            "cash must equal -principal_delta: {row:?}"
        );
    }

    // ACT/360 charges: payment, fixing, coupon rate, and facility fee on
    // contractual quarterly dates (exact rates independent of weekly path draws).
    let charges = [
        (
            date!(2024 - 04 - 15),
            date!(2024 - 01 - 11),
            0.06500000000000,
            6_319.444444,
        ),
        (
            date!(2024 - 07 - 15),
            date!(2024 - 04 - 11),
            0.06500221493333,
            6_319.444444,
        ),
        (
            date!(2024 - 10 - 15),
            date!(2024 - 07 - 11),
            0.06500443003005,
            6_388.888889,
        ),
        (
            date!(2025 - 01 - 15),
            date!(2024 - 10 - 10),
            0.06500443003005,
            6_388.888889,
        ),
        (
            date!(2025 - 04 - 15),
            date!(2025 - 01 - 13),
            0.06500000000000,
            6_250.000000,
        ),
        (
            date!(2025 - 07 - 15),
            date!(2025 - 04 - 11),
            0.06500221493333,
            6_319.444444,
        ),
        (
            date!(2025 - 10 - 15),
            date!(2025 - 07 - 11),
            0.06500443003005,
            6_388.888889,
        ),
        (
            date!(2026 - 01 - 15),
            date!(2025 - 10 - 10),
            0.06500443003005,
            6_388.888889,
        ),
        (
            date!(2026 - 04 - 15),
            date!(2026 - 01 - 13),
            0.06500000000000,
            6_250.000000,
        ),
        (
            date!(2026 - 07 - 15),
            date!(2026 - 04 - 13),
            0.06500221493333,
            6_319.444444,
        ),
        (
            date!(2026 - 10 - 15),
            date!(2026 - 07 - 13),
            0.06500443003005,
            6_388.888889,
        ),
        (
            date!(2027 - 01 - 15),
            date!(2026 - 10 - 13),
            0.06500443003005,
            6_388.888889,
        ),
    ];
    for (pay, reset, rate, facility_fee) in charges {
        for (kind, fixing, expected_rate) in [
            (CFKind::Floating, Some(reset), rate),
            (CFKind::CommitmentFee, None, 0.0025),
            (CFKind::UsageFee, None, 0.001),
            (CFKind::FacilityFee, None, 0.0005),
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
            if kind == CFKind::FacilityFee {
                assert!(
                    (row.get_amount().amount() - facility_fee).abs() < 1e-6,
                    "{row:?}"
                );
            } else {
                assert!(row.get_amount().amount() > 0.0, "{row:?}");
            }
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
            let matches: Vec<_> = p_rows
                .iter()
                .filter(|r| {
                    r.get_kind() == expected_row.get_kind()
                        && r.get_date() == expected_row.get_date()
                        && r.get_reset_date() == expected_row.get_reset_date()
                        && r.get_balance_date() == expected_row.get_balance_date()
                })
                .collect();
            if expected_row.get_kind() == CFKind::Notional {
                assert!(
                    matches.len() <= 1,
                    "expected at most one matching principal row for {:?} on {:?}",
                    expected_row.get_kind(),
                    expected_row.get_date()
                );
            } else {
                assert_eq!(
                    matches.len(),
                    1,
                    "expected unique matching charge row for {:?} on {:?}",
                    expected_row.get_kind(),
                    expected_row.get_date()
                );
            }
            if let Some(p_row) = matches.first() {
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
        assert_eq!(path.draw_spread_attribution.expect("cost"), 0.0);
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
            .all(|p| p.draw_spread_attribution.expect("cost").is_finite())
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
            (pa.draw_spread_attribution.expect("cost") - pb.draw_spread_attribution.expect("cost"))
                .abs()
                < 1e-6,
            "{:?} vs {:?}",
            pa.draw_spread_attribution,
            pb.draw_spread_attribution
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
        assert_eq!(path.draw_spread_attribution, source.draw_spread_attribution);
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
        assert_eq!(Some(draw_cost.amount()), path.draw_spread_attribution);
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
                assert_eq!(path.draw_spread_attribution, Some(0.0));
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

#[test]
#[should_panic(expected = "mc_seed_scenario")]
fn shared_support_revolver_without_seed_scenario_is_rejected() {
    let _ = crate::support::revolver_draws::revolver(
        "RCF-MISSING-SEED",
        0.25,
        CreditSpreadProcessSpec::Constant(0.02),
        4,
        None,
    );
}

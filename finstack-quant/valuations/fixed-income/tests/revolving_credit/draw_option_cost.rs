//! Draw option cost of a stochastic revolver: the value to the lender of
//! having committed to lend at the contractual margin when the path's fair
//! spread differs, one forward loan per simulated draw.

use finstack_quant_cashflows::CashflowScheduleSource;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::cashflow::CashFlow;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::revolving_credit::CreditSpreadProcessSpec;

use crate::support::revolver_draws::{
    AS_OF, HAZARD_ID, MARGIN_BP, market, revolver, widening_hazard_curve,
};

#[test]
fn raw_cashflow_schedule_matches_full_pricing_path_averages() {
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
    let (_, result) = super::captured(&facility, &market, AS_OF);
    let expected = facility
        .raw_cashflow_schedule(&market, AS_OF)
        .expect("expected schedule");
    assert_eq!(expected.get_notional().initial, facility.drawn);
    let expected_stocks = expected
        .outstanding_by_date()
        .expect("expected drawn stock");
    let dates: Vec<_> = expected_stocks.iter().map(|(date, _)| *date).collect();
    let zero = Money::zero(facility.drawn.currency());
    let mut totals = vec![zero; dates.len()];
    for path in &result.paths {
        for (total, stock) in totals.iter_mut().zip(
            path.schedule
                .as_ref()
                .expect("schedule")
                .outstanding_at_dates(&dates)
                .expect("path stocks"),
        ) {
            *total = total.checked_add(stock).expect("stock sum");
        }
    }
    for ((_, stock), total) in expected_stocks.iter().zip(totals) {
        assert_eq!(
            *stock,
            total
                .checked_div_f64(result.paths.len() as f64)
                .expect("mean stock")
        );
    }
    assert_eq!(expected_stocks.last().expect("terminal stock").1, zero);
    let key = |cf: &CashFlow| {
        (
            cf.get_date(),
            cf.get_reset_date(),
            cf.get_kind(),
            cf.get_balance_date(),
        )
    };
    let mut remaining: finstack_quant_core::FxHashSet<_> = result
        .paths
        .iter()
        .flat_map(|path| {
            path.schedule
                .as_ref()
                .expect("schedule")
                .get_flows()
                .iter()
                .map(key)
        })
        .collect();
    for cf in expected.get_flows() {
        assert!(remaining.remove(&key(cf)), "one expected row per flow key");
        let mut amount = Money::zero(facility.commitment.currency());
        let mut delta = Money::zero(facility.commitment.currency());
        let mut rate_sum = 0.0;
        let mut rate_count = 0;
        for path in &result.paths {
            for flow in path
                .schedule
                .as_ref()
                .expect("schedule")
                .get_flows()
                .iter()
                .filter(|flow| key(flow) == key(cf))
            {
                amount = amount
                    .checked_add(flow.get_amount())
                    .expect("same currency");
                if let Some(change) = flow.get_principal_delta() {
                    delta = delta.checked_add(change).expect("same currency");
                }
                if let Some(rate) = flow.get_rate() {
                    rate_sum += rate;
                    rate_count += 1;
                }
            }
        }
        let paths = result.paths.len() as f64;
        let mean_cash = amount.checked_div_f64(paths).expect("path average");
        if let Some(change) = cf.get_principal_delta() {
            assert_eq!(cf.get_amount(), change.checked_neg());
            // The principal cash mean carries the rounding residual needed
            // to match the admitted mean closing stock.
            assert_eq!(cf.get_amount().amount(), mean_cash.amount());
            assert_eq!(
                change.amount(),
                delta.checked_div_f64(paths).expect("delta mean").amount()
            );
        } else {
            assert_eq!(cf.get_amount(), mean_cash);
        }
        if rate_count > 0 {
            assert_eq!(cf.get_rate(), Some(rate_sum / f64::from(rate_count)));
        }
    }
    assert!(
        remaining.is_empty(),
        "all generated flow keys must be exported"
    );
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
    assert_eq!(result_details.draw_option_cost.mean.amount(), 0.0);
    assert_eq!(result_details.draw_option_cost.stderr, Some(0.0));

    let priced = facility
        .price_with_metrics(
            &market,
            AS_OF,
            &[MetricId::custom("draw_option_cost")],
            PricingOptions::default(),
        )
        .expect("metric");
    assert_eq!(priced.measures.get("draw_option_cost"), Some(&0.0));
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
    let cost = result_details.draw_option_cost.mean.amount();
    assert!(cost < 0.0, "expected a negative option cost, got {cost}");
    assert!(
        result_details
            .draw_option_cost
            .ci_95
            .expect("confidence interval")
            .1
            .amount()
            < 0.0,
        "the whole confidence interval must be negative: {:?}",
        result_details.draw_option_cost.ci_95
    );
    assert_eq!(result_details.draw_option_cost.num_paths, 32);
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
            &[MetricId::custom("draw_option_cost")],
            PricingOptions::default(),
        )
        .expect("metric");
    let metric = priced
        .measures
        .get("draw_option_cost")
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
    if let RateSpec::Floating(spec) = &mut wide.rate {
        spec.spread_bp = rust_decimal::Decimal::from(MARGIN_BP + 400);
    }
    let (a_details, a) = super::captured(&tight, &market, AS_OF);
    let (_, b) = super::captured(&wide, &market, AS_OF);
    for (pa, pb) in a.paths.iter().zip(&b.paths) {
        assert!(
            (pa.draw_option_cost.expect("cost") - pb.draw_option_cost.expect("cost")).abs() < 1e-6,
            "{:?} vs {:?}",
            pa.draw_option_cost,
            pb.draw_option_cost
        );
    }
    assert!(a_details.draw_option_cost.mean.amount() < 0.0);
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
            &[MetricId::custom("draw_option_cost")],
            PricingOptions::default().with_capture(CaptureRequest {
                paths: Some(PathRequest::sample(3, 42)),
                tree: None,
            }),
        )
        .expect("sampled base valuation with metrics");
    let Some(ValuationDetails::RevolvingCredit(details)) = priced.details else {
        panic!("missing stochastic estimates")
    };
    assert_eq!(priced.value, full.pv.mean);
    assert_eq!(details.pv.ci_95, full.pv.ci_95);
    assert_eq!(details.draw_option_cost.ci_95, full.draw_option_cost.ci_95);
    assert_eq!(
        priced.measures.get("draw_option_cost"),
        Some(&full.draw_option_cost.mean.amount())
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
                utilization_path: path.states.chunks_exact(3).map(|row| row[0]).collect(),
                short_rate_path: path.states.chunks_exact(3).map(|row| row[1]).collect(),
                credit_spread_path: path.states.chunks_exact(3).map(|row| row[2]).collect(),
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

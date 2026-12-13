//! Draw option cost at the deal level: revolver draws at fixed margins
//! valued against the path's fair spread, allocated to tranches by running
//! the waterfall on actual and on fairly priced draw interest.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::dates::Date;
use finstack_quant_models::capture::{CaptureRequest, PathDataset, PathRequest};
use finstack_quant_models::credit::pool::StochasticDefaultSpec;
use finstack_quant_valuations_core::results::structured_credit::{
    StochasticPricingResult, StructuredCreditPricingMode,
};
use finstack_quant_valuations_core::{instruments::Instrument, results::ValuationDetails};
use finstack_quant_valuations_fixed_income::bond::Bond;
use finstack_quant_valuations_fixed_income::revolving_credit::CreditSpreadProcessSpec;
use finstack_quant_valuations_structured_credit::structured_credit::{
    CoverageTestSpec, InstrumentCollateral, StructuredCredit,
};
use time::macros::date;

use super::instrument_pool_tests::{DealSpec, deal_with};
use crate::support::revolver_draws::{HAZARD_ID, market, revolver, widening_hazard_curve};

const CLOSING: Date = date!(2024 - 01 - 15);
const MATURITY: Date = date!(2027 - 01 - 15);

fn pool_of(
    bonds: Vec<Bond>,
    spread: CreditSpreadProcessSpec,
    utilization_vol: f64,
) -> StructuredCredit {
    let mut deal = deal_with(DealSpec {
        collateral: InstrumentCollateral {
            bonds,
            revolvers: vec![revolver("RCF-POOL", utilization_vol, spread, 2)],
            ..Default::default()
        },
        reserve: 45_000_000.0,
        reserve_target: None,
        closing: CLOSING,
        maturity: MATURITY,
        senior: 49_500_000.0,
        equity: 5_500_000.0,
    });
    deal.credit_model.recovery_spec =
        finstack_quant_cashflows::builder::RecoveryModelSpec::with_lag(0.4, 0);
    deal
}

fn monte_carlo(num_paths: usize) -> StructuredCreditPricingMode {
    StructuredCreditPricingMode::MonteCarlo {
        num_paths,
        antithetic: true,
    }
}

fn capture(paths: PathRequest) -> CaptureRequest {
    CaptureRequest {
        paths: Some(paths),
        tree: None,
    }
}

fn recorded(result: &StochasticPricingResult) -> &PathDataset {
    let capture = result.capture.as_ref().expect("capture requested");
    assert!(capture.error.is_none(), "{:?}", capture.error);
    capture.paths.as_ref().expect("path records")
}

fn draw_costs(result: &StochasticPricingResult) -> Vec<f64> {
    let dataset = recorded(result);
    assert!(dataset.is_complete());
    dataset
        .paths
        .iter()
        .enumerate()
        .map(|(id, path)| {
            assert_eq!(path.path_id, id);
            assert_eq!(path.group, id / 2);
            assert_eq!(path.partner, Some(id ^ 1));
            path.draw_option_cost.expect("stochastic revolver")
        })
        .collect()
}

fn tranche_cost(result: &StochasticPricingResult, id: &str) -> f64 {
    result
        .tranche_results
        .iter()
        .find(|t| t.tranche_id == id)
        .unwrap_or_else(|| panic!("tranche {id}"))
        .draw_option_cost
        .amount()
}

/// The Monte Carlo entry point is the explicit mode with the same estimator
/// count and pairing.
#[test]
fn price_stochastic_matches_the_explicit_mode() {
    let deal = pool_of(Vec::new(), CreditSpreadProcessSpec::Constant(0.025), 0.25);
    let explicit = deal
        .price_stochastic_with_mode(&market(), CLOSING, monte_carlo(4), None)
        .expect("explicit mode");
    let paths = deal
        .price_stochastic(&market(), CLOSING, Some(4), Some(true), None)
        .expect("monte carlo");
    assert_eq!(paths.npv, explicit.npv);
    assert_eq!(paths.num_paths, explicit.num_paths);
    assert_eq!(paths.pricing_mode, monte_carlo(4));
}

/// An omitted override falls back to the deal's `model_config`, so a deal
/// configured without antithetic pairing is priced that way by every caller.
#[test]
fn price_stochastic_omitted_overrides_use_the_deal_model_config() {
    let mut deal = pool_of(Vec::new(), CreditSpreadProcessSpec::Constant(0.025), 0.25);
    deal.instrument_pricing_overrides.model_config.mc_paths = Some(3);
    deal.instrument_pricing_overrides.model_config.mc_antithetic = Some(false);
    let configured = deal
        .price_stochastic(&market(), CLOSING, None, None, None)
        .expect("configured");
    assert_eq!(
        configured.pricing_mode,
        StructuredCreditPricingMode::MonteCarlo {
            num_paths: 3,
            antithetic: false,
        }
    );
    let overridden = deal
        .price_stochastic(&market(), CLOSING, Some(4), Some(true), None)
        .expect("overridden");
    assert_eq!(overridden.pricing_mode, monte_carlo(4));
}

/// A constant spread equal to the contractual margin: the counterfactual
/// waterfall is the actual one, so the deal and tranche option costs are
/// exactly zero on every path.
#[test]
fn constant_spread_at_the_margin_has_zero_deal_option_cost() {
    let deal = pool_of(Vec::new(), CreditSpreadProcessSpec::Constant(0.025), 0.25);
    let result = deal
        .price_stochastic_with_mode(
            &market(),
            CLOSING,
            monte_carlo(4),
            Some(&capture(PathRequest::all())),
        )
        .expect("pricing");
    assert!(
        result.expected_collateral_draws.amount() > 0.0,
        "the paths must carry draws"
    );
    assert_eq!(result.draw_option_cost.amount(), 0.0);
    assert_eq!(draw_costs(&result), vec![0.0; 8]);
    assert_eq!(tranche_cost(&result, "A"), 0.0);
    assert_eq!(tranche_cost(&result, "EQ"), 0.0);
}

/// A single-revolver pass-through pool bears the same option cost the
/// standalone facility reports. The fair spread is anchored to the margin at
/// the valuation date in both engines, so a facility on a constant spread
/// (here zero, no hazard curve) carries exactly no option cost in either;
/// with credit risk the two engines apply different default models to the
/// annuity (the standalone its path hazard, the pool the name's hazard curve
/// or the deal model) and agree only in expectation.
#[test]
fn single_revolver_pool_matches_the_standalone_option_cost() {
    let spread = CreditSpreadProcessSpec::Constant(0.0);
    let facility = revolver("RCF-POOL", 1e-6, spread.clone(), 2);
    let market = market();
    let Some(ValuationDetails::RevolvingCredit(details)) = facility
        .price_with_metrics(&market, CLOSING, &[], Default::default())
        .expect("standalone pricing")
        .details
    else {
        panic!("missing revolver details")
    };
    let standalone = details.draw_option_cost.mean.amount();
    assert_eq!(
        standalone, 0.0,
        "a constant spread is anchored to the margin: {standalone}"
    );

    // A senior coupon the revolver's interest always covers, so every period's
    // interest reaches the notes as it arrives (no reserve draws for
    // shortfalls deferring cash to the deal's end).
    let mut deal = pool_of(Vec::new(), spread, 1e-6);
    for tranche in deal.tranches.tranches.iter_mut() {
        if tranche.id.as_str() == "A" {
            tranche.coupon = RateSpec::Fixed { rate: 0.01 };
        }
    }
    let pooled = deal
        .price_stochastic_with_mode(&market, CLOSING, monte_carlo(2), None)
        .expect("pool pricing");
    let deal_cost = pooled.draw_option_cost.amount();
    assert!(
        (deal_cost - standalone).abs() <= 1e-9,
        "deal {deal_cost} vs standalone {standalone}"
    );
    // Pass-through: the tranche shares add up to the deal cost.
    let shares = tranche_cost(&pooled, "A") + tranche_cost(&pooled, "EQ");
    assert!((shares - deal_cost).abs() <= 1e-9);
}

/// Market-anchored widening with genuine utilization volatility: the deal
/// bears a negative option cost, the tranche shares sum to it, and the
/// equity tranche, which receives the residual interest, bears the largest
/// share.
#[test]
fn tranche_option_costs_sum_to_the_deal_cost_and_equity_bears_the_most() {
    let mut deal = pool_of(
        vec![Bond::example().expect("fixed bond")],
        CreditSpreadProcessSpec::MarketAnchored {
            credit_curve_id: "BORROWER-HZ".into(),
            kappa: 0.5,
            implied_vol: 0.4,
            tenor_years: None,
        },
        0.25,
    );
    deal.instrument_pricing_overrides
        .model_config
        .structured_credit_pool_granularity =
        Some(finstack_quant_models::credit::pool::PoolGranularity::PerName);
    deal.credit_model.stochastic_default_spec =
        Some(StochasticDefaultSpec::gaussian_copula(0.01, 0.3));
    let market = market()
        .insert(widening_hazard_curve())
        .expect("insert market curve");
    let aggregate = deal
        .price_stochastic_with_mode(&market, CLOSING, monte_carlo(100), None)
        .expect("aggregate pricing");
    assert!(aggregate.capture.is_none());
    let result = deal
        .price_stochastic_with_mode(
            &market,
            CLOSING,
            monte_carlo(100),
            Some(&capture(PathRequest::all())),
        )
        .expect("pricing");

    // The same ordered reduction computes every full-run statistic.
    let mut only_economics = result.clone();
    only_economics.capture = None;
    assert_eq!(
        serde_json::to_value(&aggregate).unwrap(),
        serde_json::to_value(&only_economics).unwrap()
    );

    let deal_cost = result.draw_option_cost.amount();
    assert!(deal_cost < 0.0, "deal cost {deal_cost}");
    let costs = draw_costs(&result);
    assert_eq!(costs.len(), 200);
    let path_mean = costs.iter().sum::<f64>() / 200.0;
    assert!((path_mean - deal_cost).abs() <= 1e-6 * deal_cost.abs());

    let senior = tranche_cost(&result, "A");
    let equity = tranche_cost(&result, "EQ");
    assert!(
        (senior + equity - deal_cost).abs() <= 1e-6 * deal_cost.abs(),
        "senior {senior} + equity {equity} vs deal {deal_cost}"
    );
    assert!(
        equity.abs() > senior.abs(),
        "equity {equity} must bear more than senior {senior}"
    );
}

/// With credit risk the standalone facility discounts its annuity on the
/// spread path's hazard while the pool realizes defaults name by name, so the
/// two option costs agree in expectation rather than path by path: their
/// Monte Carlo means must coincide within the combined standard error.
#[test]
fn credit_risky_single_revolver_pool_matches_the_standalone_option_cost_in_expectation() {
    const PATHS: usize = 512;
    let spread = CreditSpreadProcessSpec::MarketAnchored {
        credit_curve_id: HAZARD_ID.into(),
        kappa: 0.5,
        implied_vol: 0.4,
        tenor_years: None,
    };
    let facility = revolver("RCF-POOL", 0.25, spread.clone(), PATHS / 2);
    let market = market()
        .insert(widening_hazard_curve())
        .expect("insert market curve");
    let Some(ValuationDetails::RevolvingCredit(details)) = facility
        .price_with_metrics(&market, CLOSING, &[], Default::default())
        .expect("standalone pricing")
        .details
    else {
        panic!("missing revolver details")
    };
    let standalone = details.draw_option_cost;

    let mut deal = pool_of(Vec::new(), spread, 0.25);
    for tranche in deal.tranches.tranches.iter_mut() {
        if tranche.id.as_str() == "A" {
            tranche.coupon = RateSpec::Fixed { rate: 0.01 };
        }
    }
    let mut outcomes = PathRequest::all();
    outcomes.states = false;
    outcomes.events = false;
    outcomes.cashflows = false;
    let pooled = deal
        .price_stochastic_with_mode(
            &market,
            CLOSING,
            monte_carlo(PATHS / 2),
            Some(&capture(outcomes)),
        )
        .expect("pool pricing");
    let paths = draw_costs(&pooled);
    assert!(
        recorded(&pooled)
            .paths
            .iter()
            .all(|p| p.states.is_empty() && p.events.is_empty() && p.cashflows.is_empty())
    );
    let stats =
        finstack_quant_models::monte_carlo::estimate::independent_estimator_stats(&paths, true)
            .expect("paired costs");
    let pool_mean = stats.get_mean().unwrap().unwrap();
    let pool_se = stats.get_stderr().unwrap().unwrap();
    let standalone_mean = standalone.mean.amount();
    let tolerance =
        3.0 * (pool_se.powi(2) + standalone.stderr.expect("standard error").powi(2)).sqrt();
    assert!(
        standalone_mean < 0.0 && pool_mean < 0.0,
        "both costs are negative under widening: pool {pool_mean}, standalone {standalone_mean}"
    );
    assert!(
        (pool_mean - standalone_mean).abs() <= tolerance,
        "pool {pool_mean} (se {pool_se}) vs standalone {standalone_mean} (se {}) differ by more \
         than {tolerance}",
        standalone.stderr.expect("standard error")
    );
}

/// Instrument-pool twin of the positional coverage test: an OC position
/// after A's coupon traps the residual and pays it to A's principal only.
/// The draw option cost allocation runs the same waterfall, so the tranche
/// shares still sum to the deal cost.
#[test]
fn senior_coverage_position_diverts_to_the_senior_note_only() {
    let build = |tests: Vec<CoverageTestSpec>| {
        let mut deal = StructuredCredit {
            coverage_triggers: tests,
            ..pool_of(
                vec![Bond::example().expect("fixed bond")],
                CreditSpreadProcessSpec::MarketAnchored {
                    credit_curve_id: HAZARD_ID.into(),
                    kappa: 0.5,
                    implied_vol: 0.4,
                    tenor_years: None,
                },
                0.25,
            )
        };
        // A 1% senior coupon leaves excess spread every period, so there is
        // a residual for the failing position to trap.
        for tranche in deal.tranches.tranches.iter_mut() {
            if tranche.id.as_str() == "A" {
                tranche.coupon = RateSpec::Fixed { rate: 0.01 };
            }
        }
        deal.instrument_pricing_overrides
            .model_config
            .structured_credit_pool_granularity =
            Some(finstack_quant_models::credit::pool::PoolGranularity::PerName);
        deal.credit_model.stochastic_default_spec =
            Some(StochasticDefaultSpec::gaussian_copula(0.01, 0.3));
        deal
    };
    // A 5.0x OC level the collateral can never reach: the position fails on
    // every payment date and diverts everything below A's coupon.
    let breached = build(vec![CoverageTestSpec::oc("A", 5.0)]);
    let control = build(Vec::new());
    let market = market()
        .insert(widening_hazard_curve())
        .expect("insert market curve");

    let run = breached
        .run_simulation(&market, CLOSING)
        .expect("simulation")
        .tranches;
    let base = control
        .run_simulation(&market, CLOSING)
        .expect("simulation")
        .tranches;
    let on = |flows: &[(Date, finstack_quant_core::money::Money)], date: Date| -> f64 {
        flows
            .iter()
            .filter(|(flow_date, _)| *flow_date == date)
            .map(|(_, amount)| amount.amount())
            .sum()
    };
    assert!(
        run["A"].deferred_flows.is_empty(),
        "A's coupon ranks above the test and is never deferred"
    );
    // Before legal final A is outstanding, so the trapped residual can only
    // pay A: on every date the control deal paid equity, the breached deal
    // pays at least that residual to A's principal on top of the scheduled
    // paydown, and exactly it on the first date, before the earlier cures
    // have lowered A's coupon and enlarged the residual.
    let residual_dates: Vec<Date> = base["EQ"]
        .interest_flows
        .iter()
        .filter(|(date, amount)| *date < MATURITY && amount.amount() > 0.0)
        .map(|(date, _)| *date)
        .collect();
    assert!(
        residual_dates.len() >= 4,
        "the control deal pays equity a residual most periods, got {residual_dates:?}"
    );
    for (i, date) in residual_dates.iter().enumerate() {
        let residual = on(&base["EQ"].interest_flows, *date);
        let extra_paydown =
            on(&run["A"].principal_flows, *date) - on(&base["A"].principal_flows, *date);
        assert!(
            extra_paydown >= residual - 1.0,
            "on {date} A's extra paydown {extra_paydown} must cover the trapped residual {residual}"
        );
        assert!(
            i > 0 || (extra_paydown - residual).abs() < 1.0,
            "on the first breach {date} A's extra paydown {extra_paydown} is exactly the \
             residual {residual}"
        );
        assert!(
            on(&run["EQ"].interest_flows, *date) < 1.0
                && on(&run["EQ"].principal_flows, *date) < 1.0,
            "equity receives nothing on {date} while the position fails"
        );
    }

    let result = breached
        .price_stochastic_with_mode(&market, CLOSING, monte_carlo(50), None)
        .expect("pricing");
    let deal_cost = result.draw_option_cost.amount();
    assert!(deal_cost < 0.0, "deal cost {deal_cost}");
    let senior_share = tranche_cost(&result, "A");
    let equity_share = tranche_cost(&result, "EQ");
    assert!(
        (senior_share + equity_share - deal_cost).abs() <= 1e-6 * deal_cost.abs(),
        "senior {senior_share} + equity {equity_share} vs deal {deal_cost}"
    );
    // The cure only accelerates A's principal; the fair-versus-actual draw
    // interest still lands on the residual holder at legal final.
    assert!(
        equity_share.abs() > senior_share.abs(),
        "equity {equity_share} still bears more of the cost than senior {senior_share}"
    );
}

#[test]
fn selected_waterfalls_match_complete_physical_paths_and_registry_results() {
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::pricer::ModelKey;

    let mut deal = pool_of(Vec::new(), CreditSpreadProcessSpec::Constant(0.025), 0.25);
    deal.instrument_pricing_overrides.model_config.mc_paths = Some(8);
    deal.instrument_pricing_overrides.model_config.mc_antithetic = Some(true);
    let market = market();
    let all = deal
        .price_stochastic(
            &market,
            CLOSING,
            None,
            Some(true),
            Some(&capture(PathRequest::all())),
        )
        .expect("all");
    let selection = PathRequest::sample(3, 42);
    let request = capture(selection);
    let sampled = deal
        .price_stochastic(&market, CLOSING, None, Some(true), Some(&request))
        .expect("sample");
    let expected = recorded(&all);
    let ids = selection.selection(all.num_paths).expect("physical IDs");
    let selected = recorded(&sampled);
    assert_eq!(sampled.npv, all.npv);
    assert_eq!(sampled.pv_std_error, all.pv_std_error);
    assert_eq!(sampled.pv_confidence_interval, all.pv_confidence_interval);
    assert_eq!(selected.paths.len(), 3);
    for path in &selected.paths {
        assert!(ids.contains(path.path_id));
        assert_eq!(
            serde_json::to_value(path).unwrap(),
            serde_json::to_value(expected.path(path.path_id).unwrap()).unwrap()
        );
        assert_eq!(path.dates.first(), Some(&Some(CLOSING)));
        assert_eq!(path.states.len(), selected.factors.len() * path.times.len());
        assert!(!path.cashflows.is_empty());
        assert!(path.events.iter().any(|event| event.kind == "systematic_z"));
        assert_eq!(
            path.outcomes["draw_option_cost::A"] + path.outcomes["draw_option_cost::EQ"],
            path.draw_option_cost.unwrap()
        );
        assert_eq!(
            path.outcomes["draws_from_reserve"] + path.outcomes["draws_from_principal"],
            path.outcomes["collateral_draws"]
        );
    }
    let restored: StochasticPricingResult =
        serde_json::from_value(serde_json::to_value(&sampled).unwrap())
            .expect("round trip selected waterfalls");
    assert_eq!(recorded(&restored).paths.len(), selected.paths.len());
    let registry = deal
        .price_with_metrics(
            &market,
            CLOSING,
            &[],
            PricingOptions {
                model: Some(ModelKey::StructuredCreditStochastic),
                capture: Some(request),
                ..Default::default()
            },
        )
        .expect("registered stochastic price");
    let Some(ValuationDetails::StructuredCreditStochastic(details)) = registry.details else {
        panic!("structured credit statistics")
    };
    assert!(details.capture.is_none());
    assert_eq!(
        serde_json::to_value(registry.capture).unwrap(),
        serde_json::to_value(&sampled.capture).unwrap()
    );
}

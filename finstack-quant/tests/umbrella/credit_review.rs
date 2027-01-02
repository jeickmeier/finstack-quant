//! Same synthetic decision snapshot as the analyst notebook and web facade.
use finstack_quant::{
    core::dates::{Date, PeriodId, days_since_epoch, parse_iso_date},
    core::market_data::context::MarketContext,
    covenants::CovenantEngine,
    econ::{
        self, ArdlOrder, ArdlPredictionSpec, ArdlSpec, BridgeRule, ConditionalVarSpec,
        EventEvaluationSpec, ExplanationSpec, FiscalPeriod, ForecastComponent,
        ForecastEvaluationSpec, ForecastOutcome, FrozenProjection, InitialMoments, MonthlyRelease,
        NowcastSpec, ProjectionPath, Release, ReleasePolicy, SampleSpec, Scenario,
    },
    portfolio::credit_decision::{
        AllocationPolicy, CreditAction, CreditAllocationSpec, CreditPoliciesSpec,
        credit_allocation, credit_policies,
    },
    scenarios::{ScenarioSpec, compute_horizon_return},
    statements::evaluator::{Evaluator, ObservationCutoff, StatementResult},
    statements_analytics::analysis::{
        CovenantBridgePoint, CovenantCushionBinding, CreditDownsideSpec, CreditWatchlistSpec,
        DownsideConstraint, FinancialReviewSpec, FirstConstraint, GoalSeekSpec,
        StatementCovenantAssessment, StatementCovenantSpec, WatchStatus, WatchlistBorrower,
        assess_statement_covenants, covenant_bridge, credit_downside, credit_watchlist,
        financial_review, goal_seek,
    },
    valuations::{instruments::Instrument, pricer::parse_boxed_instrument_from_json},
};
use serde_json::Value;
use std::sync::Arc;

const STUDY: &str = include_str!("../fixtures/credit_review.json");

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-8 + 1e-12 * expected.abs(),
        "{actual} vs {expected}"
    );
}

#[test]
fn reconcile_borrower_to_ticket() -> Result<(), Box<dyn std::error::Error>> {
    let mut data: Value = serde_json::from_str(STUDY)?;
    let review: FinancialReviewSpec = serde_json::from_value(data["financial_review"].take())?;
    let panel: SampleSpec = serde_json::from_value(data["sample"].take())?;
    let forecasts: ForecastEvaluationSpec =
        serde_json::from_value(data["evaluate_forecasts"].take())?;
    let events: EventEvaluationSpec = serde_json::from_value(data["evaluate_events"].take())?;
    let stress: CreditDownsideSpec = serde_json::from_value(data["credit_downside"].take())?;
    let mut mandate: CreditAllocationSpec =
        serde_json::from_value(data["credit_allocation"].take())?;

    let filings = financial_review(&review)?;
    let sample = econ::sample(&panel)?;
    assert_eq!(filings.issuer, stress.obligor_id);
    assert_eq!(filings.as_of, stress.as_of);
    assert_eq!(filings.as_of, events.as_of);
    assert_eq!(stress.as_of, mandate.as_of);
    assert_eq!(filings.currency, stress.currency);
    assert_eq!(filings.currency, mandate.base_currency);
    assert_eq!(mandate.horizon_months, 12);
    assert_eq!(sample.rows.len(), 4);
    assert_eq!(filings.quarters.len(), sample.rows.len());
    // Juniper management accounts, p.4, as filed by 2026-02-15. The March
    // amendment is not available at this review date. All amounts in USD.
    let accounts = [
        (20209, [90_000_000., 20_000_000., 12_000_000.]),
        (20307, [105_000_000., 24_000_000., 14_000_000.]),
        (20395, [115_000_000., 26_000_000., 14_000_000.]),
        (20494, [132_000_000., 30_000_000., 4_000_000.]),
    ];
    for ((quarter, row), (day, amounts)) in filings.quarters.iter().zip(&sample.rows).zip(accounts)
    {
        assert_eq!(row.available, day);
        assert_eq!(days_since_epoch(quarter.observation.available), day);
        assert_eq!(quarter.observation.source, row.id);
        assert_eq!(filings.issuer, row.entity);
        assert_eq!(quarter.balance_gap, Some(0.));
        assert_eq!(quarter.cash_gap, Some(0.));
        assert_eq!(quarter.free_cash_flow_gap, Some(0.));
        assert!(
            !quarter
                .flags
                .iter()
                .any(|flag| flag.starts_with("check:cash_reconciliation:")),
            "{:?}",
            quarter.flags
        );
        assert_eq!(row.values, amounts.map(Some));
        assert_eq!(
            [
                quarter.observation.revenue,
                quarter.reported_ebitda,
                quarter.observation.free_cash_flow
            ],
            amounts.map(Some)
        );
    }
    let latest = &filings.quarters[3];
    let budget = latest.budget.as_ref().ok_or("budget missing")?;
    let bridge = budget.sales_bridge.as_ref().ok_or("bridge missing")?;
    close(bridge.change, 32_000_000.);
    // 10m cartons at USD 10 budgeted, 11m at USD 12 filed.
    close(bridge.price, 20_000_000.);
    close(bridge.volume, 10_000_000.);
    close(bridge.mix, 0.);
    close(bridge.interaction, 2_000_000.);
    close(bridge.unexplained, 0.);
    let miss = budget.free_cash_flow_change.ok_or("missing actual cash")?;
    close(miss, -6_000_000.);
    let report = econ::evaluate_forecasts(&forecasts)?;
    assert_eq!(report.matched, 1);
    assert_eq!(report.as_of, sample.as_of);
    assert_eq!(
        report.rows[0].actual_id.as_ref(),
        Some(&latest.observation.source)
    );
    assert_eq!(
        report.rows[0].actual_available,
        Some(days_since_epoch(latest.observation.available))
    );
    let summary = &report.summaries[0];
    close(
        summary
            .scores
            .get("management")
            .ok_or("management missing")?
            .bias,
        6_000_000.,
    );
    close(
        summary
            .scores
            .get("challenger")
            .ok_or("challenger missing")?
            .mae,
        2_000_000.,
    );
    let ranking = econ::evaluate_events(&events)?;
    assert_eq!(ranking.overall.model.hits, 1);
    assert_eq!(ranking.overall.policy.missed, 1);

    // Require an explicit tie-out before using a scenario or a supplied loss rate.
    let trailing = latest.ttm.as_ref().ok_or("incomplete filing history")?;
    let paths = credit_downside(&stress)?;
    close(
        paths.base.periods[0]
            .observation
            .ebitda
            .ok_or("missing EBITDA")?,
        100_000_000.,
    );
    close(
        trailing
            .contractual_ebitda
            .ok_or("contractual EBITDA missing")?,
        100_000_000.,
    );
    assert_eq!(paths.downside.periods[0].breach, Some(false));
    assert_eq!(
        paths.severe.first_breach,
        Some(stress.severe.periods[0].date)
    );
    let loan = &mandate.positions[0];
    assert_eq!(loan.parent, stress.obligor_id);
    assert_eq!(loan.id, stress.facilities[0].facility_id);
    // Fully drawn USD 8m loan, 2.5% base default probability at
    // 40% loss severity, USD 7.2m senior distribution in the severe case.
    close(loan.funded, 8_000_000.);
    close(loan.expected_loss, 0.01);
    close(loan.stress_loss, 0.10);
    close(paths.funded, 8_000_000.);
    close(paths.ead, 8_000_000.);
    close(
        paths.base.expected_loss.ok_or("missing expected loss")?,
        80_000.,
    );
    let recovery = paths.severe.recovery.as_ref().ok_or("missing recovery")?;
    close(recovery.total_recovered.amount(), 7_200_000.);

    let choice = credit_allocation(&mandate)?;
    assert_eq!(choice.action, CreditAction::Buy);
    assert_eq!(choice.position_id, "B");
    close(choice.amount, 1_500_000.);
    close(choice.incremental_return, 73_500.);
    close(choice.before.expected_loss, 80_000.);
    close(choice.before.stress_loss, 800_000.);
    close(choice.after.stress_loss, 950_000.);
    close(choice.after.cash, 90_500_000.);
    close(choice.after.funded, 9_500_000.);
    assert_eq!(choice.binding_limits, ["stress_limit"]);
    mandate.positions[1].minimum_ticket = 2_000_000.;
    let alternate = credit_allocation(&mandate)?;
    assert_eq!(alternate.position_id, "C");
    // C earns 240 bp above cash after credit and execution costs.
    close(alternate.amount, 1_500_000.);
    close(alternate.incremental_return, 36_000.);
    close(alternate.after.cash, 90_500_000.);
    close(alternate.after.funded, 9_500_000.);
    Ok(())
}

type Run = (StatementCovenantAssessment, StatementResult);

/// The leverage test on one borrower's filings as known on `cutoff`.
fn leverage_test(
    input: &Value,
    name: &str,
    cutoff: Date,
) -> Result<Run, Box<dyn std::error::Error>> {
    let engine = CovenantEngine::from_json(&input["engine"].to_string())?;
    let model = serde_json::from_value(input["models"][name].clone())?;
    let mut spec: StatementCovenantSpec = serde_json::from_value(input["spec"].clone())?;
    spec.observed_through = cutoff;

    let cut = ObservationCutoff::Through(cutoff);
    let results =
        Evaluator::new().evaluate_with_market(&model, &MarketContext::new(), cutoff, cut)?;
    let assessment = assess_statement_covenants(&engine, &model, &results, &spec)?;
    Ok((assessment, results))
}

/// The restatement as a covenant bridge, the ranked follow-up list and the
/// constraint that the revised cash plan moves.
#[test]
fn monitor_the_borrowers_and_the_cash_plan() -> Result<(), Box<dyn std::error::Error>> {
    let data: Value = serde_json::from_str(STUDY)?;
    let tests = &data["covenants"];
    let decision = parse_iso_date("2026-02-15")?;
    let amended = parse_iso_date("2026-03-06")?;

    let february = leverage_test(tests, "Juniper Packaging", decision)?;
    let march = leverage_test(tests, "restated", amended)?;
    let period = PeriodId::quarter(2025, 4)?;
    let binding: CovenantCushionBinding = serde_json::from_value(tests["binding"].clone())?;
    let bridge = covenant_bridge(
        CovenantBridgePoint {
            assessment: &february.0,
            results: &february.1,
            period,
        },
        CovenantBridgePoint {
            assessment: &march.0,
            results: &march.1,
            period,
        },
        &binding,
    )?;
    // USD 400m of debt over trailing EBITDA of USD 100m, restated to USD 98m.
    close(bridge.before.ratio, 4.);
    close(bridge.after.ratio, 4.081_632_653_061_225);
    close(bridge.numerator_effect, 0.);
    close(bridge.denominator_effect, 0.081_632_653_061_225);
    close(
        bridge.after.headroom.ok_or("missing headroom")?,
        0.918_367_346_938_775,
    );

    let mut reviews: Vec<FinancialReviewSpec> =
        vec![serde_json::from_value(data["financial_review"].clone())?];
    reviews.extend(serde_json::from_value::<Vec<FinancialReviewSpec>>(
        data["watchlist_reviews"].clone(),
    )?);
    let borrowers = reviews
        .iter()
        .map(|review| {
            Ok(WatchlistBorrower {
                review: financial_review(review)?,
                covenants: Some(leverage_test(tests, &review.issuer, decision)?.0),
            })
        })
        .collect::<Result<Vec<_>, Box<dyn std::error::Error>>>()?;
    let limits = &tests["watchlist"];
    let ranked = credit_watchlist(&CreditWatchlistSpec {
        as_of: decision,
        maximum_filing_age: serde_json::from_value(limits["maximum_filing_age"].clone())?,
        minimum_headroom: serde_json::from_value(limits["minimum_headroom"].clone())?,
        flags: serde_json::from_value(limits["flags"].clone())?,
        borrowers,
    })?;
    let order: Vec<_> = ranked
        .iter()
        .map(|row| (row.issuer.as_str(), row.status))
        .collect();
    assert_eq!(
        order,
        [
            ("Alder", WatchStatus::LowHeadroom),
            ("Juniper Packaging", WatchStatus::Flagged),
            ("Spruce", WatchStatus::Clear),
        ]
    );
    // Alder: 336 / 70 = 4.8 times against 5 times.
    close(ranked[0].headroom.ok_or("missing headroom")?, 0.04);

    let plan = &data["cash_plan"];
    let model = serde_json::from_value(plan["model"].clone())?;
    // The two plans need EBITDA of USD 100m and USD 76m to cover the payments.
    for (name, break_even) in [("february", 100_000_000.), ("revised", 76_000_000.)] {
        let goal: GoalSeekSpec = serde_json::from_value(plan[name]["goal"].clone())?;
        let solved = goal_seek(&model, &goal, &MarketContext::new())?;
        assert!((solved.solved_value.value() - break_even).abs() < 0.05);
    }
    let first = |name: &str| -> Result<FirstConstraint, Box<dyn std::error::Error>> {
        let spec: CreditDownsideSpec = serde_json::from_value(plan[name]["downside"].clone())?;
        Ok(credit_downside(&spec)?.downside.first_constraint)
    };
    assert_eq!(
        first("february")?,
        FirstConstraint::Reached {
            date: parse_iso_date("2026-03-31")?,
            constraints: vec![
                DownsideConstraint::CashShortfall,
                DownsideConstraint::MaturityGap,
            ],
        }
    );
    assert_eq!(first("revised")?, FirstConstraint::None);
    Ok(())
}

/// Loan B revalued as an instrument sets the ticket that the policies are
/// compared with, and both loans share the downside.
#[test]
fn repriced_loan_sets_the_ticket() -> Result<(), Box<dyn std::error::Error>> {
    let data: Value = serde_json::from_str(STUDY)?;
    let both: CreditDownsideSpec = serde_json::from_value(data["proposed_downside"].clone())?;
    let paths = credit_downside(&both)?;
    // 1% of USD 9.25m drawn; the severe estate of USD 8.325m repays 90%.
    close(
        paths.base.expected_loss.ok_or("missing expected loss")?,
        92_500.,
    );
    let recovery = paths.severe.recovery.as_ref().ok_or("missing recovery")?;
    let unpaid: Vec<_> = recovery
        .claims
        .iter()
        .map(|claim| claim.shortfall.amount())
        .collect();
    assert_eq!(unpaid.len(), 2);
    close(unpaid[0], 800_000.);
    close(unpaid[1], 125_000.);

    let input = &data["repricing"];
    let loan: Arc<dyn Instrument> = Arc::from(
        parse_boxed_instrument_from_json(&input["instrument"].to_string(), None, None)?
            .into_boxed(),
    );
    let market: MarketContext = serde_json::from_value(input["market"].clone())?;
    let decision = parse_iso_date("2026-02-15")?;
    let horizon = |name: &str| -> Result<f64, Box<dyn std::error::Error>> {
        let scenario: ScenarioSpec = serde_json::from_value(input[name].clone())?;
        let result = compute_horizon_return(
            &loan,
            &market,
            decision,
            &scenario,
            finstack_quant::scenarios::HorizonControls {
                model: None,
                method: finstack_quant::attribution::AttributionMethod::Parallel,
                execution_policy: finstack_quant::attribution::ExecutionPolicy::Parallel,
                full_cross_attribution: false,
                residual_abs: 1.0,
                residual_fraction: 0.001,
                calendar_id: None,
            },
            None,
        )?;
        Ok(result
            .total_return()
            .ok_or("missing positive opening mark")?)
    };
    let (held, stressed) = (horizon("hold")?, horizon("stress")?);
    // References from a separate flat-hazard discounting of the loan and its
    // swap quotes. It ignores the pricer's settlement and roll conventions, so
    // it agrees to a few hundredths of a percentage point.
    assert!((held - 0.084_948).abs() < 5e-4, "{held}");
    assert!((stressed + 0.115_922).abs() < 5e-4, "{stressed}");

    let mut mandate: CreditAllocationSpec =
        serde_json::from_value(data["credit_allocation"].clone())?;
    mandate.positions[1].return_before_loss = held;
    mandate.positions[1].stress_loss = -stressed;
    let ticket = credit_allocation(&mandate)?;
    assert_eq!(ticket.action, CreditAction::Buy);
    assert_eq!(ticket.position_id, "B");
    assert_eq!(ticket.binding_limits, ["stress_limit"]);
    // USD 150,000 of stress room over the reference stress loss. That loss is
    // per dollar of market value, so the ticket is cash spent, not principal.
    assert!((ticket.amount / 1_293_977. - 1.).abs() < 2e-3);

    let mut policies: Value = data["credit_policies"].clone();
    policies["allocation"] = serde_json::to_value(&mandate)?;
    let policies: CreditPoliciesSpec = serde_json::from_value(policies)?;
    let compared = credit_policies(&policies)?;
    let feasible: Vec<_> = compared
        .policies
        .iter()
        .filter(|row| row.feasible)
        .map(|row| row.policy)
        .collect();
    assert_eq!(
        feasible,
        [AllocationPolicy::NoTrade, AllocationPolicy::Recommended]
    );
    Ok(())
}

struct BridgeFixture {
    monthly: Vec<MonthlyRelease>,
    rules: Vec<BridgeRule>,
    min_history: usize,
    min_errors: usize,
}

struct DecisionFixture {
    origin: i32,
    period_end: i32,
    decision: i32,
    cutoff: i32,
    slot: String,
}

struct BorrowerFixture {
    calendar: Vec<FiscalPeriod>,
    decisions: Vec<DecisionFixture>,
    releases: Vec<Release>,
    guidance: Vec<Release>,
    scenarios: Vec<Scenario>,
    nowcast: BridgeFixture,
    max_lags: usize,
}

fn json_i32(v: &Value, key: &str) -> Result<i32, Box<dyn std::error::Error>> {
    Ok(v[key]
        .as_i64()
        .ok_or_else(|| format!("missing integer {key}"))?
        .try_into()?)
}

fn json_usize(v: &Value, key: &str) -> Result<usize, Box<dyn std::error::Error>> {
    Ok(v[key]
        .as_u64()
        .ok_or_else(|| format!("missing usize {key}"))?
        .try_into()?)
}

fn json_str(v: &Value, key: &str) -> Result<String, Box<dyn std::error::Error>> {
    Ok(v[key]
        .as_str()
        .ok_or_else(|| format!("missing string {key}"))?
        .to_string())
}

impl BorrowerFixture {
    fn load(raw: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let mut root: Value = serde_json::from_str(raw)?;
        let decisions = root["decisions"]
            .as_array()
            .ok_or("missing decisions")?
            .iter()
            .map(|d| {
                Ok(DecisionFixture {
                    origin: json_i32(d, "origin")?,
                    period_end: json_i32(d, "period_end")?,
                    decision: json_i32(d, "decision")?,
                    cutoff: json_i32(d, "cutoff")?,
                    slot: json_str(d, "slot")?,
                })
            })
            .collect::<Result<Vec<_>, Box<dyn std::error::Error>>>()?;
        Ok(Self {
            calendar: serde_json::from_value(root["calendar"].take())?,
            decisions,
            releases: serde_json::from_value(root["releases"].take())?,
            guidance: serde_json::from_value(root["guidance"].take())?,
            scenarios: serde_json::from_value(root["scenarios"].take())?,
            nowcast: BridgeFixture {
                min_history: json_usize(&root["nowcast"], "min_history")?,
                min_errors: json_usize(&root["nowcast"], "min_errors")?,
                monthly: serde_json::from_value(root["nowcast"]["monthly"].take())?,
                rules: serde_json::from_value(root["nowcast"]["rules"].take())?,
            },
            max_lags: json_usize(&root, "max_lags")?,
        })
    }
}

#[test]
fn quarterly_forecast_matches_the_credit_review_inputs() -> Result<(), Box<dyn std::error::Error>> {
    let mut data: Value = serde_json::from_str(STUDY)?;
    let review: FinancialReviewSpec = serde_json::from_value(data["financial_review"].take())?;
    let mut spec: ForecastEvaluationSpec =
        serde_json::from_value(data["evaluate_forecasts"].take())?;
    let borrower =
        BorrowerFixture::load(include_str!("../../econ/examples/quarterly_borrower.json"))?;
    let september = &spec.schedule[0];
    let decision = borrower
        .decisions
        .iter()
        .find(|d| d.decision == september.decision)
        .ok_or("missing September decision")?;
    assert_eq!(decision.cutoff, september.cutoff);
    assert_eq!(decision.slot, september.slot);
    assert_eq!(decision.origin, 8102);
    assert_eq!(decision.cutoff, 20360);
    let q4 = 8103;
    // The linked cases use different ordinal origins. Join on fiscal end and
    // publication day so both the original filing and its revision reconcile.
    for observation in &review.observations {
        for (name, amount) in [
            ("revenue", observation.revenue),
            ("ebitda", observation.ebitda),
            ("fcf", observation.free_cash_flow),
        ] {
            let release = borrower
                .releases
                .iter()
                .find(|r| {
                    r.entity == review.issuer
                        && r.name == name
                        && r.period_end == days_since_epoch(observation.period_end)
                        && r.available == days_since_epoch(observation.available)
                })
                .ok_or("missing quarterly release")?;
            close(release.value, amount.ok_or("missing statement amount")?);
        }
    }
    for plan in &review.plans {
        let entry = borrower
            .guidance
            .iter()
            .find(|g| {
                g.entity == review.issuer
                    && g.name == "fcf_management"
                    && g.period == q4
                    && g.available == days_since_epoch(plan.available)
            })
            .ok_or("missing management guidance")?;
        close(
            entry.value,
            plan.free_cash_flow.ok_or("missing planned FCF")?,
        );
    }
    // Signed September schedule, USD. The October plan is a separate
    // later disclosure. Verify each source explicitly, without a model fallback.
    let seasonal = borrower
        .releases
        .iter()
        .find(|r| r.id == "r0.59.00")
        .ok_or("seasonal filing")?;
    assert_eq!(seasonal.period, 8099);
    assert_eq!(seasonal.available, 20124);
    close(seasonal.value, 12_000_000.);
    for (model, day, amount) in [
        ("management", 20098, 10_000_000.),
        ("supplied", 20357, 6_000_000.),
    ] {
        let entry = borrower
            .guidance
            .iter()
            .find(|g| {
                g.entity == review.issuer
                    && g.name == format!("fcf_{model}")
                    && g.period == q4
                    && g.available == day
            })
            .ok_or("missing guidance")?;
        close(entry.value, amount);
    }
    assert_eq!(spec.forecasts.len(), 3);
    for (point, (model, day, amount)) in spec.forecasts.iter().zip([
        ("management", 20098, 10_000_000.),
        ("seasonal", 20360, 12_000_000.),
        ("challenger", 20357, 6_000_000.),
    ]) {
        assert_eq!(point.model, model);
        assert_eq!(point.issued, day);
        close(point.value.ok_or("missing forecast")?, amount);
    }
    spec.as_of = 20518;
    spec.policy = ReleasePolicy::First;
    let first = econ::evaluate_forecasts(&spec)?;
    spec.policy = ReleasePolicy::Latest;
    let revised = econ::evaluate_forecasts(&spec)?;
    for (report, day, index, errors) in [
        (&first, 20494, 0, [2_000_000., 6_000_000., 8_000_000.]),
        (&revised, 20518, 1, [3_000_000., 7_000_000., 9_000_000.]),
    ] {
        assert_eq!(report.matched, 1);
        assert_eq!(report.models, ["challenger", "management", "seasonal"]);
        assert_eq!(
            report.rows[0].issued,
            [Some(20357), Some(20098), Some(20360)]
        );
        assert_eq!(report.rows[0].actual_available, Some(day));
        assert_eq!(report.rows[0].actual_row, Some(index));
        assert_eq!(report.rows[0].errors, errors.map(Some));
        for (name, error) in report.models.iter().zip(errors) {
            close(report.summaries[0].scores[name].bias, error);
        }
    }
    let first_q4 = &spec.actuals[first.rows[0].actual_row.ok_or("first release")?];
    let latest_q4 = &spec.actuals[revised.rows[0].actual_row.ok_or("latest release")?];

    // Compose nowcast -> conditional_var -> ardl -> predict_ardl -> explain_forecast at September cutoff.
    let targets = vec!["output".into(), "cost".into(), "rate".into()];
    let bridge = econ::nowcast(&NowcastSpec {
        entity: "macro".into(),
        targets: targets.clone(),
        releases: borrower.releases.clone(),
        factor: None,
        monthly: borrower.nowcast.monthly,
        rules: borrower.nowcast.rules,
        calendar: borrower.calendar,
        first: decision.origin,
        last: decision.origin,
        period_end: decision.period_end,
        cutoff: decision.cutoff,
        previous_cutoff: None,
        window: None,
        min_history: borrower.nowcast.min_history,
        min_errors: borrower.nowcast.min_errors,
    })?;
    // The vintage file records complete observations as published. Its
    // row IDs identify the four archive sources, in column order. Let the
    // production sampler apply each date cutoff and retain eligible revisions.
    let mut vintage: SampleSpec =
        serde_json::from_str(include_str!("../fixtures/credit_review_vintages.json"))?;
    assert_eq!(vintage.as_of, decision.cutoff);
    let history = econ::sample(&vintage)?;
    assert_eq!(history.rows.len(), 62);
    assert_eq!(history.rows[0].period, 8040);
    assert_eq!(history.rows[61].period, 8101);
    assert_eq!(history.rows[61].id, "q61.0/q61.1/q61.2/r0.61.00");
    let drivers = |r: &econ::SampleRow| {
        r.values[..3]
            .iter()
            .copied()
            .collect::<Option<Vec<_>>>()
            .ok_or("missing driver")
    };
    let mut macro_history = Vec::new();
    let mut fcf_history = Vec::new();
    for row in &history.rows {
        macro_history.push((row.period, drivers(row)?));
        fcf_history.push((row.period, row.values[3].ok_or("missing FCF")?));
    }
    // Independent NumPy OLS. First two months visible, a single
    // quarterly lag and weighted input-price growth (1:2).
    assert_eq!(bridge.rows.len(), 3);
    for (row, (source, value)) in bridge.rows.iter().zip([
        ("q61.0", 0.021727210313001993),
        ("q61.1", -0.007422584447867744),
        ("q61.2", 0.05070870678428575),
    ]) {
        assert_eq!(row.equations[0].source_ids[0], source);
        assert_eq!(row.equations[0].mask, [true, true, false]);
        assert!((row.value.ok_or("missing nowcast")? - value).abs() < 1e-12);
    }
    let var_fit = econ::conditional_var(&ConditionalVarSpec {
        names: targets.clone(),
        history: macro_history.clone(),
        initial: Some(InitialMoments {
            mean: bridge
                .means
                .into_iter()
                .map(|v| v.ok_or("missing bridge mean"))
                .collect::<Result<Vec<_>, _>>()?,
            covariance: bridge.covariance.ok_or("missing bridge covariance")?,
        }),
        current: decision.origin,
        end: q4,
        max_lags: borrower.max_lags,
        scenarios: borrower.scenarios,
    })?;
    let base_path = &var_fit.paths[0];
    // Common-window Schwarz BIC selects one lag among the two candidates.
    assert_eq!(base_path.name, "base");
    assert_eq!(base_path.lags, 1);
    assert_eq!(base_path.first, 8102);
    assert_eq!(base_path.mean.len(), 6);
    for (&value, target) in base_path.mean.iter().zip([
        0.021727210313001993,
        -0.007422584447867744,
        0.05070870678428575,
        -3.558009695034734e-05,
        0.006076997038647903,
        0.049106479549653796,
    ]) {
        assert!((value - target).abs() < 1e-12);
    }
    let periods: Vec<i32> = macro_history.iter().map(|(p, _)| *p).collect();
    let x_flat: Vec<f64> = macro_history
        .iter()
        .flat_map(|(_, v)| v.iter().copied())
        .collect();
    let y: Vec<_> = history.rows.iter().map(|r| r.values[3]).collect();
    let fit = econ::ardl(
        &x_flat,
        &y,
        &periods,
        &ArdlSpec {
            names: targets,
            orders: vec![ArdlOrder { p: 1, q: 0 }, ArdlOrder { p: 1, q: 1 }],
            seasonal: true,
            start: None,
        },
    )?;
    assert_eq!(fit.order, ArdlOrder { p: 1, q: 0 });
    let mut pred_drivers = macro_history;
    pred_drivers.push((8102, base_path.mean[..3].to_vec()));
    pred_drivers.push((8103, base_path.mean[3..].to_vec()));
    let pred = econ::predict_ardl(
        &fit,
        &ArdlPredictionSpec {
            history: fcf_history.clone(),
            drivers: pred_drivers.clone(),
            end: q4,
        },
    )?;
    // NumPy least squares on USD millions with quarterly dummies, lagged FCF and
    // current macro regressors. Dollar controls allow floating-point solver error.
    assert_eq!(pred.periods, [8102, 8103]);
    assert_eq!(pred.mean.len(), 2);
    close(pred.mean[0], 11_924_861.101634648);
    close(pred.mean[1], 6_164_987.478903589);
    vintage.as_of = first_q4.available;
    let realized = econ::sample(&vintage)?;
    assert_eq!(realized.rows.len(), 64);
    assert_eq!(realized.rows[62].id, "q62.0/q62.1/q62.2/r0.62.00");
    assert_eq!(realized.rows[63].id, "q63.0/q63.1/q63.2/r0.63.00");
    let realized_drivers = vec![drivers(&realized.rows[62])?, drivers(&realized.rows[63])?];
    let explanation = econ::explain_forecast(&ExplanationSpec {
        target: format!("{}:{}:USD", review.issuer, september.target),
        period: q4,
        decision: decision.decision,
        components: vec![ForecastComponent {
            model: "dynamic".into(),
            weight: 1.0,
            forecast: pred.mean[1],
            realized: None,
            projection: Some(FrozenProjection {
                fit,
                initial: ProjectionPath {
                    last_period: 8101,
                    history: fcf_history.into_iter().map(|(_, v)| v).collect(),
                    drivers: pred_drivers.into_iter().map(|(_, row)| row).collect(),
                },
                realized: Some(realized_drivers),
            }),
        }],
        update: None,
        actual: Some(ForecastOutcome {
            first: first_q4.value,
            first_day: first_q4.available,
            latest: Some(latest_q4.value),
            latest_day: Some(latest_q4.available),
        }),
    })?;
    // Replaying the frozen equation on realized drivers yields USD
    // 4,209,723.392891854. The filing is revised from USD 4m to USD 3m.
    close(explanation.forecast, 6_164_987.478903589);
    close(
        explanation.contributions[0]
            .realized
            .ok_or("missing replay")?,
        4_209_723.392891854,
    );
    let err = explanation.error.ok_or("missing error breakdown")?;
    close(
        err.driver_error.ok_or("missing driver error")?,
        1_955_264.086011735,
    );
    close(
        err.residual_error.ok_or("missing residual error")?,
        209_723.392891854,
    );
    close(err.unattributed, 0.);
    close(err.first_error, 2_164_987.478903589);
    close(err.revision.ok_or("missing revision")?, 1_000_000.);
    close(
        err.latest_error.ok_or("missing latest error")?,
        3_164_987.478903589,
    );
    Ok(())
}

#[test]
fn new_disclosures_preserve_prior_decisions_and_missing_quarters_stay_missing()
-> Result<(), Box<dyn std::error::Error>> {
    let mut data: Value = serde_json::from_str(STUDY)?;
    let mut spec: FinancialReviewSpec = serde_json::from_value(data["financial_review"].take())?;
    let original = financial_review(&spec)?;
    assert_eq!(original.quarters[3].reported_ebitda, Some(30_000_000.));
    let revision = spec.observations.last_mut().ok_or("no revision")?;
    revision.ebitda = Some(23_000_000.);
    let later = revision.available;
    assert_eq!(financial_review(&spec)?, original);
    spec.as_of = later;
    let updated = financial_review(&spec)?;
    assert_eq!(updated.quarters[3].reported_ebitda, Some(23_000_000.));
    spec.observations.remove(1);
    let incomplete = financial_review(&spec)?;
    assert!(incomplete.quarters[2].ttm.is_none());
    Ok(())
}

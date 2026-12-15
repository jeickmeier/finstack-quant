//! Same synthetic decision snapshot as the analyst notebook and web facade.
use finstack_quant::{
    core::dates::days_since_epoch,
    econ::{
        self, EventEvaluationSpec, ForecastEvaluationSpec, QuarterlyForecastSpec, ReleasePolicy,
        SampleSpec,
    },
    portfolio::{CreditAction, CreditAllocationSpec, credit_allocation},
    statements_analytics::analysis::{
        CreditDownsideSpec, FinancialReviewSpec, credit_downside, financial_review,
    },
};
use serde_json::Value;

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
    for (quarter, row) in filings.quarters.iter().zip(&sample.rows) {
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
        assert_eq!(
            row.values,
            [
                quarter.observation.revenue,
                quarter.reported_ebitda,
                quarter.observation.free_cash_flow
            ]
        );
    }
    let latest = &filings.quarters[3];
    let budget = latest.budget.as_ref().ok_or("budget missing")?;
    let bridge = budget.sales_bridge.as_ref().ok_or("bridge missing")?;
    close(bridge.change, 32_000_000.);
    close(
        bridge.price + bridge.volume + bridge.mix + bridge.interaction + bridge.unexplained,
        bridge.change,
    );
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
        -miss,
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
        trailing
            .contractual_ebitda
            .ok_or("contractual EBITDA missing")?,
    );
    assert_eq!(paths.downside.periods[0].breach, Some(false));
    assert_eq!(
        paths.severe.first_breach,
        Some(stress.severe.periods[0].date)
    );
    let loan = &mandate.positions[0];
    assert_eq!(loan.parent, stress.obligor_id);
    assert_eq!(loan.id, stress.facilities[0].facility_id);
    close(loan.funded, paths.funded);
    close(
        loan.expected_loss * loan.funded,
        paths.base.expected_loss.ok_or("missing expected loss")?,
    );
    let recovery = paths.severe.recovery.as_ref().ok_or("missing recovery")?;
    close(
        loan.stress_loss * loan.funded,
        paths.ead - recovery.total_distributed,
    );

    let choice = credit_allocation(&mandate)?;
    assert_eq!(choice.action, CreditAction::Buy);
    assert_eq!(choice.position_id, "B");
    close(choice.amount, 1_500_000.);
    close(choice.incremental_return, 73_500.);
    close(choice.after.stress_loss, mandate.limits.stress_limit);
    close(choice.after.cash + choice.after.funded, mandate.capital);
    assert_eq!(choice.binding_limits, ["stress_limit"]);
    mandate.positions[1].minimum_ticket = 2_000_000.;
    let alternate = credit_allocation(&mandate)?;
    assert_eq!(alternate.position_id, "C");
    assert!(alternate.incremental_return < choice.incremental_return);
    Ok(())
}

#[test]
fn quarterly_forecast_matches_the_credit_review_inputs() -> Result<(), Box<dyn std::error::Error>> {
    let mut data: Value = serde_json::from_str(STUDY)?;
    let review: FinancialReviewSpec = serde_json::from_value(data["financial_review"].take())?;
    let mut spec: ForecastEvaluationSpec =
        serde_json::from_value(data["evaluate_forecasts"].take())?;
    let borrower: QuarterlyForecastSpec =
        serde_json::from_str(include_str!("../../econ/examples/quarterly_borrower.json"))?;
    let september = &spec.schedule[0];
    let decision = borrower
        .decisions
        .iter()
        .find(|d| d.decision == september.decision)
        .ok_or("missing September decision")?;
    assert_eq!(decision.cutoff, september.cutoff);
    assert_eq!(decision.slot, september.slot);
    let q4 = decision.origin + 1;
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
                    && g.name == september.target
                    && g.period == q4
                    && g.model == "management"
                    && g.available == days_since_epoch(plan.available)
            })
            .ok_or("missing management guidance")?;
        close(
            entry.value,
            plan.free_cash_flow.ok_or("missing planned FCF")?,
        );
    }
    for point in &spec.forecasts {
        let expected = if point.model == "seasonal" {
            borrower
                .releases
                .iter()
                .find(|r| {
                    r.entity == september.issuer
                        && r.name == september.target
                        && r.period == q4 - 4
                        && r.available <= september.cutoff
                })
                .ok_or("missing seasonal input")?
                .value
        } else {
            let model = if point.model == "challenger" {
                "supplied"
            } else {
                "management"
            };
            let entry = borrower
                .guidance
                .iter()
                .filter(|g| {
                    g.entity == september.issuer
                        && g.name == september.target
                        && g.period == q4
                        && g.model == model
                        && g.available <= september.cutoff
                })
                .max_by_key(|g| g.available)
                .ok_or("missing September guidance")?;
            assert_eq!(point.issued, entry.available);
            entry.value
        };
        close(point.value.ok_or("missing point forecast")?, expected);
    }
    // Keep the decision and forecasts fixed. Only change the scoring policy.
    spec.as_of = spec.actuals[1].available;
    for (policy, errors) in [
        (ReleasePolicy::First, [6., 8., 2.]),
        (ReleasePolicy::Latest, [7., 9., 3.]),
    ] {
        spec.policy = policy;
        let report = econ::evaluate_forecasts(&spec)?;
        for (name, error) in ["management", "seasonal", "challenger"].iter().zip(errors) {
            close(report.summaries[0].scores[*name].bias, error * 1_000_000.);
        }
    }
    Ok(())
}

#[test]
fn new_disclosures_preserve_prior_decisions_and_missing_quarters_stay_missing()
-> Result<(), Box<dyn std::error::Error>> {
    let mut data: Value = serde_json::from_str(STUDY)?;
    let mut spec: FinancialReviewSpec = serde_json::from_value(data["financial_review"].take())?;
    let original = financial_review(&spec)?;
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

//! Bind each future cash-only term observation to its contractual event nodes.
//! Known fixings retain their ordinary settlement. Missing or path-dependent
//! observations cannot be projected by the recombining two-factor tree.

use finstack_quant_cashflows::builder::{CashFlowSchedule, CouponType, RateControls};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::{Error, Result};
use finstack_quant_models::trees::two_factor_rates_credit::NodeCoupon;

fn event_node(
    date: Date,
    origin: Date,
    end: Date,
    day_count: DayCount,
    grid: &[f64],
) -> Result<usize> {
    let invalid = || {
        Error::Validation(format!(
            "term coupon event {date} requires an exact tree node between {origin} and {end}"
        ))
    };
    if date < origin || date > end || end <= origin {
        return Err(invalid());
    }
    if matches!(day_count, DayCount::Act365F | DayCount::Act360) {
        let total = i128::from((end - origin).whole_days());
        let ordinal = i128::from((date - origin).whole_days()) * (grid.len() - 1) as i128;
        if ordinal % total != 0 {
            return Err(invalid());
        }
        let position = usize::try_from(ordinal / total).map_err(|_| invalid())?;
        let horizon = day_count.year_fraction(origin, end, DayCountContext::default())?;
        let expected = horizon * (position as f64 / (grid.len() - 1) as f64);
        if grid[position].to_bits() != expected.to_bits() {
            return Err(invalid());
        }
        return Ok(position);
    }
    let t = day_count.year_fraction(origin, date, DayCountContext::default())?;
    grid.binary_search_by(|value| value.total_cmp(&t))
        .map_err(|_| invalid())
}

pub(crate) fn build_node_coupons(
    schedule: &CashFlowSchedule,
    origin: Date,
    end: Date,
    day_count: DayCount,
    grid: &[f64],
    exercise_dates: &std::collections::BTreeSet<Date>,
) -> Result<Vec<NodeCoupon>> {
    if grid.len() < 2 {
        return Err(Error::Validation(
            "build_node_coupons requires at least two time steps".into(),
        ));
    }
    let node = |date| event_node(date, origin, end, day_count, grid);
    let mut coupons = Vec::new();
    let parents = &schedule.get_meta().coupon_calculations;
    let rows = schedule.get_coupon_parent_indices()?;
    for (flow, id) in schedule.get_flows().iter().zip(&rows) {
        if flow.get_kind() == CFKind::Floating && flow.get_date() > origin && id.is_none() {
            return Err(Error::Validation(
                "floating payment lacks a contractual coupon parent".into(),
            ));
        }
    }
    for (parent, c) in parents.iter().enumerate() {
        if c.payment_date <= origin {
            continue;
        }
        let Some(spec) = &c.floating else { continue };
        let term = c.term.as_ref().ok_or_else(|| {
            Error::Validation(
                "stochastic term-loan coupons require one resolved in-advance term observation"
                    .into(),
            )
        })?;
        if term.published {
            continue;
        }
        if c.deferral.is_some() || c.coupon_type != CouponType::Cash || c.contributions.len() != 1 {
            return Err(Error::Validation(
                "stochastic term coupon requires fixed principal and one full cash settlement"
                    .into(),
            ));
        }
        if rows.iter().filter(|id| **id == Some(parent)).count() != 1 {
            return Err(Error::Validation(
                "folded coupon requires one matching cash settlement".into(),
            ));
        }
        if exercise_dates
            .range((
                std::ops::Bound::Excluded(term.fixing_date),
                std::ops::Bound::Excluded(c.payment_date),
            ))
            .next()
            .is_some()
        {
            return Err(Error::Validation(format!(
                "cannot fold floating coupon fixing {} paying {}: intervening exercise date",
                term.fixing_date, c.payment_date
            )));
        }
        if schedule.get_flows().iter().any(|flow| {
            let d = flow.get_date();
            d > term.fixing_date
                && d < c.payment_date
                && (flow.get_kind().is_principal_like()
                    || flow.get_kind().is_repayment_like()
                    || flow.get_kind() == CFKind::Pik)
        }) {
            return Err(Error::Validation(format!(
                "cannot fold floating coupon fixing {} paying {}: intervening balance or entitlement change",
                term.fixing_date, c.payment_date
            )));
        }
        let reset_step = node(term.fixing_date)?;
        let index_start = node(term.start)?;
        let index_end = node(term.end)?;
        let payment_step = node(c.payment_date)?;
        validate_coupon_node_order(reset_step, index_start, index_end, payment_step)?;
        coupons.push(NodeCoupon {
            parent,
            reset_step,
            index_start,
            index_end,
            payment_step,
            index_accrual: term.alpha,
            accrual: c.accrual.year_fraction()?,
            notional: c.contributions[0].balance,
            payer: c.payer,
            base_index_rate: term.raw_rate,
            params: RateControls::try_from(spec)?,
        });
    }
    Ok(coupons)
}

fn validate_coupon_node_order(
    reset_step: usize,
    index_start: usize,
    index_end: usize,
    payment_step: usize,
) -> Result<()> {
    if reset_step > index_start || index_start >= index_end {
        return Err(Error::Validation(format!(
            "a folded term coupon requires 0 <= reset_step ({reset_step}) <= index_start ({index_start}) < index_end ({index_end})"
        )));
    }
    if reset_step >= payment_step {
        return Err(Error::Validation(
            "a folded term coupon must fix before payment".into(),
        ));
    }
    Ok(())
}

/// A future floating PIK coupon capitalizes a node-dependent amount into
/// principal, making outstanding balance, recovery, and redemption
/// path-dependent. The engines reject that combination in stochastic-rate
/// mode rather than misstate principal.
pub(crate) fn has_future_pik(schedule: &CashFlowSchedule, grid_origin: Date) -> bool {
    schedule
        .get_flows()
        .iter()
        .any(|cf| cf.get_kind() == CFKind::Pik && cf.get_date() > grid_origin)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn term_events_must_be_exact_nodes() {
        use time::macros::date;
        // ACT/365F coordinates at 0, 2 and 4 calendar days.
        let grid = [0.0, 0.005_479_452_054_794_521, 0.010_958_904_109_589_041];
        let node = |date| {
            event_node(
                date,
                date!(2025 - 01 - 01),
                date!(2025 - 01 - 05),
                DayCount::Act365F,
                &grid,
            )
        };
        assert_eq!(node(date!(2025 - 01 - 03)).unwrap(), 1);
        assert!(node(date!(2025 - 01 - 02)).is_err());
        assert!(node(date!(2025 - 01 - 06)).is_err());
    }

    #[test]
    fn build_node_coupons_rejects_degenerate_time_grid() {
        use finstack_quant_core::currency::Currency;

        use finstack_quant_core::money::Money;
        use time::macros::date;

        let origin = date!(2025 - 01 - 15);
        let maturity = date!(2026 - 01 - 15);
        let schedule = CashFlowSchedule::builder()
            .principal(
                Money::from((100_i64, Currency::USD)),
                origin,
                origin,
                maturity,
            )
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .build(None, None)
            .expect("schedule");
        for time_steps in [&[][..], &[0.0][..]] {
            let err = build_node_coupons(
                &schedule,
                origin,
                maturity,
                DayCount::Act365F,
                time_steps,
                &std::collections::BTreeSet::new(),
            )
            .expect_err("degenerate time grid must error");
            assert!(err.to_string().contains("at least two time steps"));
        }
    }

    #[test]
    fn build_node_coupons_rejects_intervening_exercise_and_balance_change() {
        use crate::term_loan::TermLoan;
        use crate::term_loan::pricing::discounting::TermLoanDiscountingPricer;
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
        use time::Duration;

        let mut loan = TermLoan::example_floating_with_ddtl().expect("floating loan example");
        loan.ddtl = None;
        loan.amortization = finstack_quant_cashflows::builder::AmortizationSpec::None;
        let as_of = loan.issue_date;
        let disc = DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc");
        let fwd = ForwardCurve::from_discount_curve(
            "USD-SOFR-3M",
            &disc,
            Some(finstack_quant_core::dates::Tenor::quarterly()),
        );
        let market = MarketContext::new()
            .insert(disc)
            .expect("disc")
            .insert(fwd)
            .expect("fwd")
            .insert_series(
                finstack_quant_core::market_data::scalars::ScalarTimeSeries::new(
                    "FIXING:USD-SOFR-3M",
                    (1..=14)
                        .rev()
                        .map(|days| (as_of - Duration::days(days), 0.04))
                        .collect(),
                    None,
                    finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                    finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
                )
                .expect("fixing series"),
            );
        let schedule = TermLoanDiscountingPricer::pricing_schedule(&loan, &market, as_of)
            .expect("loan pricing schedule");
        let first_future = schedule
            .get_meta()
            .coupon_calculations
            .iter()
            .find(|c| {
                c.payment_date > as_of
                    && c.term.as_ref().is_some_and(|t| {
                        !t.published && t.fixing_date > as_of + Duration::days(180)
                    })
                    && c.contributions
                        .first()
                        .is_some_and(|contrib| contrib.balance.amount() > 0.0)
            })
            .expect("at least one unpublished floating coupon with positive balance");
        let fixing = first_future.term.as_ref().expect("term").fixing_date;
        let payment = first_future.payment_date;
        let target_balance = first_future.contributions[0].balance.amount() * 0.5;
        assert!(payment > fixing + Duration::DAY);
        let intervening = fixing + Duration::DAY;

        let span_days = (loan.maturity - as_of).whole_days() as usize;
        let horizon = span_days as f64 / 365.0;
        let grid: Vec<f64> = (0..=span_days)
            .map(|k| horizon * (k as f64 / span_days as f64))
            .collect();

        // Intervening exercise date strictly between fixing and payment declines fold.
        let mut exercise_dates = std::collections::BTreeSet::new();
        exercise_dates.insert(intervening);
        let err = build_node_coupons(
            &schedule,
            as_of,
            loan.maturity,
            DayCount::Act365F,
            &grid,
            &exercise_dates,
        )
        .expect_err("intervening exercise date must decline fold");
        assert!(
            err.to_string().contains("intervening exercise date"),
            "unexpected error: {err}"
        );

        // 2a. Intervening principal/balance change via StepRemaining splits contributions
        // and declines the fold.
        let mut amort_loan = loan;
        amort_loan.amortization =
            finstack_quant_cashflows::builder::AmortizationSpec::StepRemaining {
                schedule: vec![(
                    intervening,
                    finstack_quant_core::money::Money::new(target_balance, amort_loan.currency)
                        .expect("money"),
                )],
            };
        let amort_schedule =
            TermLoanDiscountingPricer::pricing_schedule(&amort_loan, &market, as_of)
                .expect("amortizing schedule");
        let err = build_node_coupons(
            &amort_schedule,
            as_of,
            amort_loan.maturity,
            DayCount::Act365F,
            &grid,
            &std::collections::BTreeSet::new(),
        )
        .expect_err("intervening amortization must decline fold");
        assert!(
            err.to_string().contains("fixed principal"),
            "unexpected error: {err}"
        );

        // 2b. Intervening balance/entitlement change via DDTL draw between fixing and payment
        // hits the explicit flow guard and declines the fold.
        let ddtl_loan = TermLoan::example_floating_with_ddtl().expect("floating ddtl example");
        let ddtl_schedule = TermLoanDiscountingPricer::pricing_schedule(&ddtl_loan, &market, as_of)
            .expect("ddtl schedule");
        let err = build_node_coupons(
            &ddtl_schedule,
            as_of,
            ddtl_loan.maturity,
            DayCount::Act365F,
            &grid,
            &std::collections::BTreeSet::new(),
        )
        .expect_err("intervening draw must decline fold");
        assert!(
            err.to_string().contains("balance or entitlement change"),
            "unexpected error: {err}"
        );

        // 3. Invalid index ordering: reset_step > index_start, index_start >= index_end,
        // and reset_step >= payment_step.
        let err = validate_coupon_node_order(5, 4, 10, 10)
            .expect_err("reset_step > index_start must fail");
        assert!(
            err.to_string().contains("reset_step"),
            "unexpected error: {err}"
        );
        let err = validate_coupon_node_order(4, 5, 5, 10)
            .expect_err("index_start >= index_end must fail");
        assert!(
            err.to_string().contains("index_end"),
            "unexpected error: {err}"
        );
        let err = validate_coupon_node_order(5, 5, 10, 5)
            .expect_err("reset_step >= payment_step must fail");
        assert!(
            err.to_string().contains("fix before payment"),
            "unexpected error: {err}"
        );
        assert!(validate_coupon_node_order(2, 2, 10, 10).is_ok());
    }
}

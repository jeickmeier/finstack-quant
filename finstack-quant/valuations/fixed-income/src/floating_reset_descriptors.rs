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
        let reset_step = node(term.fixing_date)?;
        let payment_step = node(c.payment_date)?;
        if reset_step >= payment_step {
            return Err(Error::Validation(
                "a folded term coupon must fix before payment".into(),
            ));
        }
        coupons.push(NodeCoupon {
            parent,
            reset_step,
            index_start: node(term.start)?,
            index_end: node(term.end)?,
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
            let err =
                build_node_coupons(&schedule, origin, maturity, DayCount::Act365F, time_steps)
                    .expect_err("degenerate time grid must error");
            assert!(err.to_string().contains("at least two time steps"));
        }
    }
}

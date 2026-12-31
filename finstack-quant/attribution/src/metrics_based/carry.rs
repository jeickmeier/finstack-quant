use super::context::MetricsContext;
use super::note_warning;
use crate::pnl_support::*;
use crate::{CarryDetail, PnlAttribution, SourceLine};
use finstack_quant_core::Result;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::metrics::MetricId;

pub(super) fn apply(
    inputs: &MetricsContext<'_>,
    attribution: &mut PnlAttribution,
    period_cash: Money,
    non_finite_detected: &mut bool,
) -> Result<()> {
    let time_period_days = inputs.time_period_days;

    if time_period_days <= 0.0 {
        attribution.carry = Money::from((0_i64, inputs.ccy));
        return Ok(());
    }

    // Theta and carry metrics are PERIOD TOTALS over their own producers'
    // horizons (`theta_period_days` for Theta; `carry_period_days` for
    // CarryTotal / CouponIncome / PullToPar / RollDown / FundingCost).
    // PullToPar and RollDown also contain payment-date price drops, so
    // replacing only CouponIncome cannot make linear rescaling valid.
    let measures_t0 = inputs.val_t0.get_measures();
    let theta_horizon_days = measures_t0.get(MetricId::ThetaPeriodDays.as_str()).copied();
    let carry_horizon_days = measures_t0.get(MetricId::CarryPeriodDays.as_str()).copied();

    let has_carry_total = measures_t0.get(MetricId::CarryTotal.as_str()).is_some();
    let has_theta = measures_t0.get(MetricId::Theta.as_str()).is_some();
    let has_coupon = measures_t0.get(MetricId::CouponIncome.as_str()).is_some();
    let needs_carry_horizon = has_carry_total || has_coupon;

    // Theta/carry cap their roll at the instrument's last payment or expiry.
    // Inside the window that cap is the instrument's whole remaining life, so
    // a horizon equal to the days to that date is the full-window carry.
    let terminated_horizon = inputs
        .instrument
        .last_payment_date(inputs.market_t0, inputs.as_of_t0)?
        .map(|end| (end - inputs.as_of_t0).whole_days().max(0) as f64)
        .filter(|days| *days < time_period_days);
    let check_horizon = |horizon_days: Option<f64>,
                         stamp_name: &str,
                         notes: &mut Vec<String>|
     -> Result<()> {
        match horizon_days {
            Some(horizon)
                if terminated_horizon
                    .is_some_and(|days| horizon.is_finite() && (horizon - days).abs() <= 1e-9) =>
            {
                notes.push(format!(
                    "carry covers the instrument's remaining {horizon} days; it terminates \
                     inside the {time_period_days}-day window"
                ));
                Ok(())
            }
            None if time_period_days > 1.0 => Err(finstack_quant_core::Error::Validation(format!(
                "metrics-based carry requires {stamp_name} when the attribution \
                 window is {time_period_days} days (≠ 1-day producer default); \
                 discrete coupons must not be linearly extrapolated"
            ))),
            Some(horizon)
                if !horizon.is_finite()
                    || horizon <= 0.0
                    || (horizon - time_period_days).abs() > 1e-9 =>
            {
                Err(finstack_quant_core::Error::Validation(format!(
                    "metrics-based carry requires a matching {stamp_name} horizon ({time_period_days} days); \
                     recompute carry metrics over the attribution window because coupon-related price drops cannot be scaled"
                )))
            }
            _ => Ok(()),
        }
    };
    if has_carry_total {
        check_horizon(
            carry_horizon_days,
            MetricId::CarryPeriodDays.as_str(),
            &mut attribution.meta.notes,
        )?;
    } else if has_theta {
        check_horizon(
            theta_horizon_days,
            MetricId::ThetaPeriodDays.as_str(),
            &mut attribution.meta.notes,
        )?;
        if has_coupon && carry_horizon_days.is_some() {
            check_horizon(
                carry_horizon_days,
                MetricId::CarryPeriodDays.as_str(),
                &mut attribution.meta.notes,
            )?;
        }
    } else if needs_carry_horizon {
        check_horizon(
            carry_horizon_days,
            MetricId::CarryPeriodDays.as_str(),
            &mut attribution.meta.notes,
        )?;
    }

    let get_money = |id: MetricId, notes: &mut Vec<String>, flag: &mut bool| -> Option<Money> {
        inputs
            .val_t0
            .get_measures()
            .get(id.as_str())
            .map(|value| factor_money_or_invalid(*value, inputs.ccy, id.as_str(), notes, flag))
    };

    if has_carry_total {
        let coupon_income = get_money(
            MetricId::CouponIncome,
            &mut attribution.meta.notes,
            non_finite_detected,
        );
        let pull_to_par = get_money(
            MetricId::PullToPar,
            &mut attribution.meta.notes,
            non_finite_detected,
        );
        let roll_down = get_money(
            MetricId::RollDown,
            &mut attribution.meta.notes,
            non_finite_detected,
        );
        let funding_cost = get_money(
            MetricId::FundingCost,
            &mut attribution.meta.notes,
            non_finite_detected,
        );

        if let Some(carry_total) = inputs
            .val_t0
            .get_measures()
            .get(MetricId::CarryTotal.as_str())
        {
            attribution.carry = inputs.money(
                *carry_total,
                "carry total",
                attribution,
                non_finite_detected,
            );
        }

        // CarryTotal is net of financing; endpoint P&L is gross. Keep
        // financing as a separately reported detail on every attribution path.
        let funding = funding_cost.ok_or_else(|| finstack_quant_core::Error::Validation(
            "gross carry attribution requires funding_cost alongside net carry_total (supply zero for an unfunded position)".into()
        ))?;
        attribution.carry = attribution.carry.checked_add(funding)?;
        attribution.carry_detail = Some(CarryDetail {
            total: attribution.carry,
            coupon_income: coupon_income.map(SourceLine::scalar),
            pull_to_par,
            roll_down: roll_down.map(SourceLine::scalar),
            funding_cost,
        });
    } else if let Some(theta) = inputs.val_t0.get_measures().get(MetricId::Theta.as_str()) {
        attribution.carry = inputs.money(*theta, "carry/theta", attribution, non_finite_detected);
        // Theta is total-return: it includes the cash the instrument pays in
        // the window. Report that cash as income and only the price change as
        // roll-down, as the repricing split does.
        let paid = (period_cash.amount().abs() > 0.0).then_some(period_cash);
        let price_change = match paid {
            Some(cash) => attribution.carry.checked_sub(cash)?,
            None => attribution.carry,
        };
        attribution.carry_detail = Some(CarryDetail {
            total: attribution.carry,
            coupon_income: paid.map(SourceLine::scalar),
            pull_to_par: None,
            roll_down: Some(SourceLine::scalar(price_change)),
            funding_cost: None,
        });
    } else {
        note_warning(
            attribution,
            "Metrics-based carry attribution skipped: neither CarryTotal nor Theta metric was present; carry P&L set to zero",
            inputs.instrument.id(),
            "carry",
        );
    }
    Ok(())
}

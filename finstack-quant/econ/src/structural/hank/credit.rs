//! Forward Phillips curve, nominal rule, bank cash flows and loan pricing.
//!
//! An announced write-down reduces the value of inherited credit. New loans carry the
//! current quote and determine exposure to the next date's default.

use super::types::*;
use crate::check_finite;
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{exp, log},
        summation::{neumaier_sum, scaled_dot},
    },
};

pub(super) fn invalid(message: &str) -> Error {
    Error::Validation(format!("HANK: {message}"))
}
pub(super) fn failed(message: &str) -> Error {
    Error::Computation(format!("HANK: {message}"))
}

pub(super) struct Benchmark {
    pub deposits: f64,
    pub loans: f64,
    pub equity: f64,
    pub dividend: f64,
    pub earnings: f64,
    pub output: f64,
}

impl Benchmark {
    pub(super) fn new(spec: &HankSpec, ss: &crate::HouseholdFit) -> Result<Self> {
        let rate = spec.household.rate;
        let deposits = ss.assets;
        let equity = deposits / (spec.bank.leverage - 1.);
        let loans = deposits + equity;
        let dividend = rate * equity + spec.bank.spread * loans;
        let earnings = scaled_dot(&ss.state_mass, &spec.household.income)?;
        let output = ss.consumption;
        check_finite(&[deposits, equity, loans, dividend, earnings, output])?;
        if deposits <= 0. || equity <= 0. || earnings <= 0. || output <= 0. {
            return Err(invalid(
                "positive stationary deposits, income and production required",
            ));
        }
        if (output - earnings - rate * deposits).abs() > spec.tolerance {
            return Err(failed("stationary goods budget does not reconcile"));
        }
        Ok(Self {
            deposits,
            loans,
            equity,
            dividend,
            earnings,
            output,
        })
    }

    // The firm wants L/L* = exp(gap − duration × Δloan_rate). The bank
    // quotes a power schedule in leverage. In log loan units excess supply
    // is strictly increasing. This bracket follows from nonnegative spreads.
    fn quote(&self, spec: &HankSpec, gap: f64, equity: f64, rate: f64) -> Result<(f64, f64, f64)> {
        let b = spec.bank;
        let base = spec.household.rate;
        let equity_gap = log(equity / self.equity);
        let target = gap - b.duration * (rate - base);
        let rhs = target + b.duration * b.spread;
        let mut high = rhs;
        let mut low = target.min(equity_gap);
        check_finite(&[low, high, equity_gap])?;
        let spread = |u: f64| b.spread * exp(b.sensitivity * (u - equity_gap));
        for _ in 0..80 {
            let mid = low.midpoint(high);
            let residual = mid + b.duration * spread(mid) - rhs;
            if residual > 0. {
                high = mid;
            } else {
                low = mid;
            }
        }
        let u = low.midpoint(high);
        let margin = spread(u);
        let loans = self.loans * exp(u);
        let desired = self.loans * exp(target - b.duration * (margin - b.spread));
        let error = (loans - desired).abs();
        check_finite(&[margin, loans, error, rate + margin, loans / equity])?;
        if margin <= 0. || loans <= equity {
            return Err(invalid("nonpositive spread or deposit demand"));
        }
        if error > spec.tolerance {
            return Err(failed("loan demand and offered rate do not clear"));
        }
        Ok((loans, margin, error))
    }
}

pub(super) fn finance(
    spec: &HankSpec,
    ss: &Benchmark,
    rule: HankRule,
    gaps: &[f64],
) -> Result<Vec<HankPeriod>> {
    let h = gaps.len();
    let mut inflation = vec![0.; h + 1];
    for t in (0..h).rev() {
        inflation[t] =
            spec.household.beta * inflation[t + 1] + spec.slope * gaps[t] + spec.shocks[t].cost;
        if !(inflation[t].is_finite() && inflation[t] > -1.) {
            return Err(invalid(
                "inflation implies a nonpositive or nonfinite gross price change",
            ));
        }
    }
    let base = spec.household.rate;
    let mut nominal = base;
    let mut real = base;
    let mut coupon = base + spec.bank.spread;
    let mut capital = ss.loans;
    let mut equity = ss.equity;
    let mut path = Vec::with_capacity(h);
    for (t, (shock, &gap)) in spec.shocks.iter().zip(gaps).enumerate() {
        let shadow_rate = base
            + rule.smoothing * (nominal - base)
            + (1. - rule.smoothing) * (rule.inflation * inflation[t] + rule.output * gap)
            + shock.monetary;
        nominal = rule
            .floor
            .map_or(shadow_rate, |floor| floor.max(shadow_rate));
        let real_rate = (nominal - inflation[t + 1]) / (1. + inflation[t + 1]);
        if nominal <= -1. || real_rate <= -1. || 1. + coupon <= shock.default {
            return Err(invalid("nonpositive gross return on deposits or loans"));
        }
        let output = ss.output * exp(gap);
        let labor = ss.earnings * exp(gap);
        let receipts = (coupon - shock.default) * capital;
        let profits = output - labor - receipts;
        let dividends = ss.dividend + spec.bank.payout * (equity - ss.equity);
        let transfer = profits + dividends - shock.purchases;
        let net_worth = neumaier_sum([equity, receipts, -real * (capital - equity), -dividends])?;
        check_finite(&[
            nominal,
            real_rate,
            shadow_rate,
            output,
            labor,
            transfer,
            net_worth,
        ])?;
        if output <= 0. || labor <= 0. || net_worth <= 0. {
            return Err(invalid("nonpositive output, labor bill or bank equity"));
        }
        let (loans, spread, loan_error) = ss.quote(spec, gap, net_worth, real_rate)?;
        let loan_rate = real_rate + spread;
        path.push(HankPeriod {
            date: t,
            output,
            gap,
            inflation: inflation[t],
            shadow_rate,
            nominal_rate: nominal,
            real_rate,
            loan_rate,
            spread,
            wage: 0.,
            profits,
            dividends,
            transfer,
            loans,
            investment: loans - capital,
            net_worth,
            leverage: loans / net_worth,
            deposits: 0.,
            consumption: 0.,
            state_mass: vec![],
            consumption_by_state: vec![],
            lower_mass: 0.,
            credit_error: 0.,
            goods_error: 0.,
            budget_error: 0.,
            loan_error,
        });
        capital = loans;
        equity = net_worth;
        real = real_rate;
        coupon = loan_rate;
    }
    Ok(path)
}

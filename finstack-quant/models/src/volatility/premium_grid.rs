//! Exact call-premium comparisons shared by surface diagnostics and smile repair.

use crate::volatility::arbitrage::{
    ArbitrageReport, ArbitrageType, ArbitrageViolation, CheckCoverage, ViolationLocation,
};
use finstack_quant_core::{Error, Result};
use num_rational::BigRational as Price;
use num_traits::{Signed, ToPrimitive, Zero};

fn exact(x: f64) -> Result<Price> {
    Price::from_float(x)
        .ok_or_else(|| Error::Validation("call grid contains a nonfinite value".into()))
}

fn native(x: &Price) -> Result<f64> {
    x.to_f64()
        .filter(|v| v.is_finite())
        .ok_or_else(|| Error::Validation("call grid value exceeds the native premium range".into()))
}

pub(super) struct Target {
    premium: Price,
    at_intrinsic: bool,
}

impl Target {
    pub(super) fn display_price(&self) -> Result<f64> {
        native(&self.premium)
    }

    pub(super) fn inverse_premium(&self) -> Result<Option<f64>> {
        if self.at_intrinsic {
            Ok(None)
        } else {
            native(&self.premium).map(Some)
        }
    }

    pub(super) fn accepts(&self, actual: f64, raw: f64, limit: f64, tol: f64) -> Result<bool> {
        let actual = exact(actual)?;
        let reduction = exact(raw)? - &actual;
        Ok(!reduction.is_negative()
            && reduction <= exact(limit)?
            && (actual - &self.premium).abs() <= exact(tol)?)
    }
}

pub(super) struct Grid {
    strikes: Vec<Price>,
    calls: Vec<Price>,
    forward: Price,
    anchor: usize,
}

impl Grid {
    pub(super) fn new(
        forward: f64,
        strikes: &[f64],
        prices: &[f64],
        shift: Option<f64>,
    ) -> Result<Self> {
        if strikes.len() != prices.len() || strikes.len() + usize::from(shift.is_some()) < 2 {
            return Err(Error::Validation(
                "call grid requires two aligned strikes and premiums including any anchor".into(),
            ));
        }
        let forward = exact(forward)?;
        let mut k = Vec::with_capacity(strikes.len() + 1);
        let mut c = Vec::with_capacity(prices.len() + 1);
        if let Some(shift) = shift {
            let shift = exact(shift)?;
            c.push(&forward + &shift);
            k.push(-shift);
        }
        let anchor = k.len();
        for (&strike, &price) in strikes.iter().zip(prices) {
            let strike = exact(strike)?;
            if k.last().is_some_and(|prev| *prev >= strike) {
                return Err(Error::Validation(
                    "call strikes must be strictly ascending inside quote support".into(),
                ));
            }
            k.push(strike);
            c.push(exact(price)?);
        }
        Ok(Self {
            strikes: k,
            calls: c,
            forward,
            anchor,
        })
    }

    fn intrinsic(&self, i: usize) -> Price {
        (&self.forward - &self.strikes[i]).max(Price::zero())
    }

    pub(super) fn violations(&self, expiry: f64, tol: f64) -> Result<Vec<ArbitrageViolation>> {
        let tol = exact(tol)?;
        let mut violations = Vec::new();
        let mut record = |kind, i: usize, excess: Price, reason: &str| -> Result<()> {
            if excess > tol {
                let mut magnitude = native(&excess)?;
                if exact(magnitude)? < excess {
                    magnitude = magnitude.next_up();
                    if !magnitude.is_finite() {
                        return Err(Error::Validation(
                            "call constraint excess exceeds the native premium range".into(),
                        ));
                    }
                }
                let strike = native(&self.strikes[i])?;
                let location = match kind {
                    ArbitrageType::VerticalSpread => {
                        let lower = native(&self.strikes[i - 1])?;
                        format!("Vertical spread at T={expiry}, K=[{lower}, {strike}]")
                    }
                    ArbitrageType::Butterfly => format!("Butterfly at T={expiry}, K={strike}"),
                    _ => format!("Call premium at T={expiry}, K={strike}"),
                };
                violations.push(ArbitrageViolation {
                    violation_type: kind,
                    location: ViolationLocation {
                        strike,
                        expiry,
                        adjacent_expiry: None,
                    },
                    magnitude,
                    description: format!("{location} {reason} by {magnitude:e}"),
                });
            }
            Ok(())
        };
        for i in self.anchor..self.calls.len() {
            record(
                ArbitrageType::PremiumBounds,
                i,
                self.intrinsic(i) - &self.calls[i],
                "falls below intrinsic",
            )?;
            if self.anchor != 0 {
                record(
                    ArbitrageType::PremiumBounds,
                    i,
                    &self.calls[i] - &self.calls[0],
                    "exceeds its support bound",
                )?;
            }
        }
        for i in 1..self.calls.len() {
            let spread = &self.calls[i - 1] - &self.calls[i];
            let width = &self.strikes[i] - &self.strikes[i - 1];
            record(
                ArbitrageType::VerticalSpread,
                i,
                -&spread,
                "falls below zero",
            )?;
            record(
                ArbitrageType::VerticalSpread,
                i,
                spread - width,
                "exceeds its strike width",
            )?;
        }
        for i in 1..self.calls.len() - 1 {
            let excess = &self.calls[i] - self.chord(&self.calls, i - 1, i, i + 1);
            record(
                ArbitrageType::Butterfly,
                i,
                excess,
                "exceeds the strike-weighted call premium chord",
            )?;
        }
        Ok(violations)
    }

    pub(super) fn report(&self, expiry: f64, tol: f64) -> Result<ArbitrageReport> {
        let violations = self.violations(expiry, tol)?;
        let mut coverage = Vec::new();
        for (kind, family, count) in [
            (
                ArbitrageType::PremiumBounds,
                "premium_bounds",
                self.calls.len() - self.anchor,
            ),
            (
                ArbitrageType::VerticalSpread,
                "vertical_spreads",
                self.calls.len() - 1,
            ),
            (ArbitrageType::Butterfly, "convexity", self.calls.len() - 2),
        ] {
            if count > 0 {
                let selected: Vec<_> = violations
                    .iter()
                    .filter(|v| v.violation_type == kind)
                    .cloned()
                    .collect();
                coverage.push(CheckCoverage::new(
                    family,
                    count,
                    count,
                    &selected,
                    Vec::new(),
                ));
            }
        }
        Ok(ArbitrageReport::from_violations(
            "sabr-smile".into(),
            violations,
            coverage,
        ))
    }

    fn chord(&self, prices: &[Price], left: usize, i: usize, right: usize) -> Price {
        &prices[left]
            + (&prices[right] - &prices[left]) * (&self.strikes[i] - &self.strikes[left])
                / (&self.strikes[right] - &self.strikes[left])
    }

    pub(super) fn targets(&self, limit: f64) -> Result<Vec<Option<Target>>> {
        let limit = exact(limit)?;
        let mut caps = self.calls.clone();
        for i in 0..caps.len() {
            if caps[i] < self.intrinsic(i) {
                return Err(Error::Validation(
                    "SABR premium below intrinsic has no down-only repair".into(),
                ));
            }
            if i > 0 && caps[i - 1] < caps[i] {
                caps[i] = caps[i - 1].clone();
            }
        }
        for i in (0..caps.len() - 1).rev() {
            let ceiling = &caps[i + 1] + (&self.strikes[i + 1] - &self.strikes[i]);
            if ceiling < caps[i] {
                caps[i] = ceiling;
            }
        }
        let mut hull: Vec<usize> = Vec::with_capacity(caps.len());
        for i in 0..caps.len() {
            while hull.len() >= 2 {
                let a = hull[hull.len() - 2];
                let b = hull[hull.len() - 1];
                if (&caps[b] - &caps[a]) * (&self.strikes[i] - &self.strikes[b])
                    < (&caps[i] - &caps[b]) * (&self.strikes[b] - &self.strikes[a])
                {
                    break;
                }
                hull.pop();
            }
            hull.push(i);
        }
        let mut out: Vec<_> = (self.anchor..self.calls.len()).map(|_| None).collect();
        for segment in hull.windows(2) {
            let (a, b) = (segment[0], segment[1]);
            for i in a.max(self.anchor)..=b {
                let value = self.chord(&caps, a, i, b);
                let reduction = &self.calls[i] - &value;
                if reduction > limit {
                    return Err(Error::Validation(format!(
                        "SABR repair exceeds max_abs_reduction at strike {}",
                        native(&self.strikes[i])?
                    )));
                }
                if !reduction.is_zero() {
                    let intrinsic = self.intrinsic(i);
                    let at_intrinsic = value == intrinsic;
                    if self.anchor != 0 && value >= self.calls[0] {
                        return Err(Error::Internal(
                            "changed Black target reaches the support bound".into(),
                        ));
                    }
                    if !at_intrinsic {
                        let rounded = exact(native(&value)?)?;
                        if rounded <= intrinsic || (self.anchor != 0 && rounded >= self.calls[0]) {
                            return Err(Error::Validation(
                                "SABR interior repair target rounded to a support bound".into(),
                            ));
                        }
                    }
                    out[i - self.anchor] = Some(Target {
                        premium: value,
                        at_intrinsic,
                    });
                }
            }
        }
        Ok(out)
    }
}

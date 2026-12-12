//! Immutable pool inputs shared by ordinary and prepared tranche pricing.
use super::heterogeneous::PreparedHeterogeneousPool;
use super::pricer::{CdsTranchePricer, PoolExposure};
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::term_structures::CreditIndexData;
use finstack_quant_core::{Error, Result};

/// Apply the payoff to each default state before averaging. A band is
/// normalized on the live tranche so integration accuracy is independent of
/// the distance between its strikes.
#[derive(Clone, Copy)]
pub(super) enum PoolPayoff {
    Cap(f64),
    Band { attach_pct: f64, width_pct: f64 },
    RecoveryBand { detach_pct: f64, width_pct: f64 },
}

impl PoolPayoff {
    pub(super) fn value(self, amount: f64) -> f64 {
        match self {
            Self::Cap(cap) => amount.min(cap),
            Self::Band {
                attach_pct,
                width_pct,
            } => (amount.mul_add(100.0, -attach_pct) / width_pct).clamp(0.0, 1.0),
            Self::RecoveryBand {
                detach_pct,
                width_pct,
            } => (crate::cds_tranche::basis::recovery_hit_pct(amount, detach_pct) / width_pct)
                .clamp(0.0, 1.0),
        }
    }
}

pub(super) struct PreparedPool {
    kind: PoolKind,
    // Issuer pools historically integrate loss/recovery separately, including
    // uniform pools. Preserve that accumulation contract for Student-t.
    separate_pair: bool,
}
enum PoolKind {
    Homogeneous(HomogeneousPool),
    Heterogeneous(PreparedHeterogeneousPool),
}

/// A live homogeneous pool must still contain a whole name. Rounding an
/// unresolved positive survivor to zero would turn it into a write-off.
pub(super) fn live_name_count(count: u16, live_fraction: f64) -> Result<usize> {
    let live = (live_fraction * f64::from(count)).round() as usize;
    if live == 0 {
        return Err(Error::Validation(
            "positive live pool notional requires a surviving homogeneous name".into(),
        ));
    }
    Ok(live)
}

impl PreparedPool {
    pub(super) fn new(
        pricer: &CdsTranchePricer,
        index_data: &CreditIndexData,
        maturity: Date,
        events: &[crate::cds_tranche::TrancheCreditEvent],
        live_fraction: f64,
    ) -> Result<Self> {
        if live_fraction <= 0.0 {
            return Err(Error::Validation(
                "exhausted pool cannot generate projected defaults".into(),
            ));
        }
        if !index_data.has_issuer_curves() {
            if events.iter().any(|e| !e.exited_issuers.is_empty()) {
                return Err(Error::Validation(
                    "homogeneous pool cannot bind named issuer exits".into(),
                ));
            }
            let count = f64::from(index_data.num_constituents());
            let live = live_name_count(index_data.num_constituents(), live_fraction)?;
            if events.iter().any(|e| {
                let exits = (e.loss + e.recovered) * count;
                (exits.round() - exits).abs() > 1e-9
            }) {
                return Err(Error::Validation(
                    "historical defaulted notional must reconcile to whole homogeneous names"
                        .into(),
                ));
            }
            let t = pricer.years_from_base(index_data, maturity)?;
            return Ok(Self {
                kind: PoolKind::Homogeneous(HomogeneousPool::new(
                    pricer,
                    live,
                    pricer.get_default_probability(index_data, t)?,
                    index_data.recovery_rate(),
                )?),
                separate_pair: false,
            });
        }
        let curves = index_data.issuer_credit_curves().ok_or_else(|| {
            Error::Validation("heterogeneous pricing requires issuer curves".to_owned())
        })?;
        let count = usize::from(index_data.num_constituents());
        if count == 0 || curves.len() != count {
            return Err(Error::Validation(
                "heterogeneous pricing requires complete issuer coverage".to_owned(),
            ));
        }
        let mut exited = std::collections::BTreeSet::new();
        for event in events {
            let mut gross = 0.0;
            for id in &event.exited_issuers {
                if !exited.insert(id.as_str()) {
                    return Err(Error::Validation(format!(
                        "issuer '{id}' exits the tranche pool twice"
                    )));
                }
                gross += index_data.get_issuer_weight(id)?;
            }
            if (gross - event.loss - event.recovered).abs() > 1e-12 {
                return Err(Error::Validation(
                    "tranche event does not reconcile to named exited issuer weights".into(),
                ));
            }
        }
        let mut probabilities = Vec::with_capacity(count);
        let mut recoveries = Vec::with_capacity(count);
        let mut weights = Vec::with_capacity(count);
        let mut total_weight = 0.0;
        for (id, curve) in curves {
            let weight = index_data.get_issuer_weight(id)?;
            if !weight.is_finite() || weight < 0.0 {
                return Err(Error::Validation(
                    "issuer weights must be finite and non-negative".to_owned(),
                ));
            }
            total_weight += weight;
            // Names without exposure must not change the loss distribution or
            // the choice between the binomial and heterogeneous algorithms.
            if weight == 0.0 || exited.contains(id.as_str()) {
                continue;
            }
            let time = curve.day_count().year_fraction(
                curve.base_date(),
                maturity,
                DayCountContext::default(),
            )?;
            probabilities.push((1.0 - curve.sp(time)?).clamp(0.0, 1.0));
            recoveries.push(index_data.get_issuer_recovery(id)?);
            weights.push(weight / live_fraction);
        }
        if (total_weight - 1.0).abs() > 1e-9 {
            return Err(Error::Validation(
                "issuer weights must preserve the full pool notional".to_owned(),
            ));
        }
        let count = weights.len();
        if count == 0 {
            return Err(Error::Validation(
                "positive live pool notional requires a surviving issuer".into(),
            ));
        }
        let uniform = |values: &[f64]| values.iter().all(|x| x.to_bits() == values[0].to_bits());
        // The binomial engine assigns 1/n of pool notional to each name.
        // Identical authored weights can still differ from that size.
        let binomial_weight = (1.0 / count as f64).to_bits();
        if uniform(&probabilities)
            && uniform(&recoveries)
            && weights.iter().all(|w| w.to_bits() == binomial_weight)
        {
            return Ok(Self {
                kind: PoolKind::Homogeneous(HomogeneousPool::new(
                    pricer,
                    count,
                    probabilities[0],
                    recoveries[0],
                )?),
                separate_pair: true,
            });
        }
        let thresholds: Vec<_> = probabilities
            .iter()
            .map(|p| pricer.default_threshold_for_copula(*p))
            .collect::<Result<Vec<_>>>()?;

        Ok(Self {
            kind: PoolKind::Heterogeneous(PreparedHeterogeneousPool::new(
                thresholds,
                probabilities,
                weights,
                recoveries,
            )),
            separate_pair: true,
        })
    }

    pub(super) fn expectation(
        &self,
        pricer: &CdsTranchePricer,
        payoff: PoolPayoff,
        correlation: f64,
        exposure: PoolExposure,
    ) -> Result<f64> {
        match &self.kind {
            PoolKind::Homogeneous(pool) => pool.expectation(pricer, payoff, correlation, exposure),
            PoolKind::Heterogeneous(pool) => {
                pool.expectation(pricer, payoff, correlation, exposure)
            }
        }
    }

    pub(super) fn pair(
        &self,
        pricer: &CdsTranchePricer,
        loss_cap: f64,
        recovery_cap: f64,
        correlation: f64,
    ) -> Result<(f64, f64)> {
        if !self.separate_pair
            && let PoolKind::Homogeneous(pool) = &self.kind
        {
            return pool.pair(pricer, loss_cap, recovery_cap, correlation);
        }
        Ok((
            self.expectation(
                pricer,
                PoolPayoff::Cap(loss_cap),
                correlation,
                PoolExposure::Loss,
            )?,
            self.expectation(
                pricer,
                PoolPayoff::Cap(recovery_cap),
                correlation,
                PoolExposure::Recovery,
            )?,
        ))
    }
}

pub(super) struct HomogeneousPool {
    count: usize,
    default_prob: f64,
    recovery: f64,
    threshold: f64,
}
impl HomogeneousPool {
    pub(super) fn new(
        pricer: &CdsTranchePricer,
        count: usize,
        default_prob: f64,
        recovery: f64,
    ) -> Result<Self> {
        Ok(Self {
            count,
            default_prob,
            recovery,
            threshold: pricer.default_threshold_for_copula(default_prob)?,
        })
    }
    fn conditional_pd<'a>(
        &'a self,
        pricer: &'a CdsTranchePricer,
        correlation: f64,
    ) -> impl Fn(&[f64]) -> f64 + 'a {
        move |factors| {
            pricer.conditional_default_prob_copula(
                pricer.copula(),
                self.threshold,
                factors,
                correlation,
            )
        }
    }
    pub(super) fn expectation(
        &self,
        pricer: &CdsTranchePricer,
        payoff: PoolPayoff,
        correlation: f64,
        exposure: PoolExposure,
    ) -> Result<f64> {
        let exposure = match exposure {
            PoolExposure::Loss => 1.0 - self.recovery,
            PoolExposure::Recovery => self.recovery,
        };
        match payoff {
            PoolPayoff::Cap(cap) => {
                if let Some(expected) = pricer.marginal_cap_identity(
                    cap,
                    self.count,
                    self.default_prob,
                    exposure,
                    correlation,
                ) {
                    return Ok(expected);
                }
            }
            PoolPayoff::Band { .. } | PoolPayoff::RecoveryBand { .. } => {
                if payoff.value(exposure) == 0.0 || self.default_prob == 0.0 {
                    return Ok(0.0);
                }
                if self.count == 1
                    || self.default_prob.to_bits() == 1.0_f64.to_bits()
                    || (correlation.to_bits() == 1.0_f64.to_bits()
                        && pricer.copula_spec.is_student_t())
                {
                    return Ok(payoff.value(exposure) * self.default_prob);
                }
            }
        }
        let conditional_p = self.conditional_pd(pricer, correlation);
        pricer.integrate_factors(
            std::slice::from_ref(&self.threshold),
            std::slice::from_ref(&self.default_prob),
            correlation,
            &|factors| {
                pricer.conditional_pool_expectation(
                    self.count,
                    payoff,
                    conditional_p(factors),
                    exposure,
                )
            },
        )
    }
    pub(super) fn pair(
        &self,
        pricer: &CdsTranchePricer,
        loss_cap: f64,
        recovery_cap: f64,
        correlation: f64,
    ) -> Result<(f64, f64)> {
        let loss = pricer.marginal_cap_identity(
            loss_cap,
            self.count,
            self.default_prob,
            1.0 - self.recovery,
            correlation,
        );
        let recovery = pricer.marginal_cap_identity(
            recovery_cap,
            self.count,
            self.default_prob,
            self.recovery,
            correlation,
        );
        let conditional_p = self.conditional_pd(pricer, correlation);
        match (loss, recovery) {
            (Some(loss), Some(recovery)) => return Ok((loss, recovery)),
            (Some(loss), None) => {
                return Ok((
                    loss,
                    pricer.integrate_factors(
                        std::slice::from_ref(&self.threshold),
                        std::slice::from_ref(&self.default_prob),
                        correlation,
                        &|factors| {
                            pricer.conditional_pool_expectation(
                                self.count,
                                PoolPayoff::Cap(recovery_cap),
                                conditional_p(factors),
                                self.recovery,
                            )
                        },
                    )?,
                ));
            }
            (None, Some(recovery)) => {
                return Ok((
                    pricer.integrate_factors(
                        std::slice::from_ref(&self.threshold),
                        std::slice::from_ref(&self.default_prob),
                        correlation,
                        &|factors| {
                            pricer.conditional_pool_expectation(
                                self.count,
                                PoolPayoff::Cap(loss_cap),
                                conditional_p(factors),
                                1.0 - self.recovery,
                            )
                        },
                    )?,
                    recovery,
                ));
            }
            (None, None) => {}
        }

        pricer.integrate_factors_pair(
            std::slice::from_ref(&self.threshold),
            std::slice::from_ref(&self.default_prob),
            correlation,
            &|factors| {
                pricer.conditional_equity_tranche_pair(
                    self.count,
                    loss_cap,
                    recovery_cap,
                    conditional_p(factors),
                    1.0 - self.recovery,
                    self.recovery,
                )
            },
        )
    }
}

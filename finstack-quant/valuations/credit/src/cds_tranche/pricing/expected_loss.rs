//! Expected tranche loss and the expected loss/write-down curve, with the
//! equity-tranche capped expectations they are built from.

#[cfg(test)]
use super::pool::HomogeneousPool;
use super::pool::{PoolPayoff, PreparedPool};
use super::pricer::PoolExposure;
use super::pricer::{CdsTranchePricer, ElWdPoint, INTEGRATION_TOLERANCE};
use crate::cds_tranche::CdsTranche;
use crate::cds_tranche::basis::Erosion;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::term_structures::{BaseCorrelationCurve, CreditIndexData};
use finstack_quant_core::{Error, Result};
#[cfg(test)]
use finstack_quant_models::correlation::CopulaSpec;
use std::sync::{Arc, Mutex};

/// Pre-computed invariants for EL fraction evaluation (hoisted out of the date loop).
#[derive(Clone, Copy)]
struct ElInvariants {
    erosion: Erosion,
}

impl ElInvariants {
    fn direct_band(
        self,
        pricer: &CdsTranchePricer,
        pool: &PreparedPool,
        correlation: f64,
    ) -> Result<(f64, f64)> {
        let erosion = self.erosion;
        let width_pct = (erosion.interval.detachment_pct() - erosion.interval.attachment_pct())
            * erosion.outstanding
            / erosion.pool_factor;
        let loss = pool.expectation(
            pricer,
            PoolPayoff::Band {
                attach_pct: erosion.remaining_attach_pct / erosion.pool_factor,
                width_pct,
            },
            correlation,
            PoolExposure::Loss,
        )?;
        let recovery = pool.expectation(
            pricer,
            PoolPayoff::RecoveryBand {
                detach_pct: (erosion.remaining_detach_pct / erosion.pool_factor).min(100.0),
                width_pct,
            },
            correlation,
            PoolExposure::Recovery,
        )?;
        let el = erosion.prior_loss + erosion.outstanding * loss;
        let wd = erosion.prior_wd + erosion.outstanding * recovery;
        Ok((el, wd))
    }
}

impl CdsTranchePricer {
    /// EL and recovery-writedown fractions at a date using pre-computed
    /// invariants (avoids redundant effective-structure and base-correlation
    /// lookups per date). Returns `(el_fraction, wd_fraction)` with
    /// `el + wd ≤ 1`.
    fn el_wd_fraction_from_caps(
        &self,
        inv: &ElInvariants,
        date: Date,
        [
            (el_to_attach, rec_to_attach_cap),
            (el_to_detach, rec_to_detach_cap),
        ]: [(f64, f64); 2],
    ) -> Result<(f64, f64)> {
        let resolve = |higher, lower| {
            self.resolve_tranchelet_difference(
                higher,
                lower,
                inv.erosion.interval.attachment_pct(),
                inv.erosion.interval.detachment_pct(),
                date,
            )
        };
        // Principal erodes from the top. Its cap order is reversed.
        let loss = resolve(el_to_detach, el_to_attach)?;
        let recovery = resolve(rec_to_attach_cap, rec_to_detach_cap)?;
        let erosion = inv.erosion;
        Ok((
            erosion.prior_loss + (loss * erosion.pool_factor) / erosion.interval.width(),
            erosion.prior_wd + (recovery * erosion.pool_factor) / erosion.interval.width(),
        ))
    }

    /// Reject negative increments on either side. An overlap with the
    /// quadrature allowance identifies an unresolved result, never a zero.
    fn resolve_tranchelet_difference(
        &self,
        higher: f64,
        lower: f64,
        attach_pct: f64,
        detach_pct: f64,
        date: Date,
    ) -> Result<f64> {
        let diff = higher - lower;
        if !diff.is_finite() {
            return Err(Error::Validation(
                "non-finite base-correlation tranchelet difference".to_owned(),
            ));
        }
        if diff >= 0.0 {
            return Ok(diff);
        }
        let budget =
            2.0 * self.integration_tolerance() + 16.0 * f64::EPSILON * (higher.abs() + lower.abs());
        let reason = if diff < -budget {
            "base-correlation arbitrage"
        } else {
            "numerically unresolved base-correlation tranchelet"
        };
        Err(Error::Validation(format!(
            "{reason} at [{attach_pct}%, {detach_pct}%] on {date}: negative erosion {diff:.5e} (integration budget {budget:.5e})"
        )))
    }

    /// Build the expected loss AND senior-side recovery-writedown curve for
    /// all payment dates.
    ///
    /// Each point carries the cumulative expected loss fraction (erodes the
    /// tranche from the bottom) and the cumulative expected recovery
    /// writedown fraction (amortizes the detachment from the top); their sum
    /// never exceeds 1. The premium leg accrues on
    /// `1 − el_fraction − wd_fraction`, while only the loss side triggers
    /// protection payments.
    ///
    /// Both cumulative components must remain feasible and nondecreasing.
    #[cfg(test)]
    pub(super) fn build_el_wd_curve(
        &self,
        tranche: &CdsTranche,
        index_data: &CreditIndexData,
        dates: &[Date],
    ) -> Result<Vec<ElWdPoint>> {
        self.prepare_el_wd_curve(
            tranche,
            index_data,
            index_data.index_credit_curve().base_date(),
            dates,
        )?
        .evaluate(self, index_data.base_correlation_curve())
    }

    pub(super) fn prepare_el_wd_curve(
        &self,
        tranche: &CdsTranche,
        index_data: &CreditIndexData,
        as_of: Date,
        dates: &[Date],
    ) -> Result<PreparedExpectedLoss> {
        if dates.first().is_some_and(|&date| date <= as_of)
            || dates.last().is_some_and(|&date| date > tranche.maturity)
            || dates.windows(2).any(|pair| pair[0] >= pair[1])
        {
            return Err(Error::Validation(
                "tranche projection dates must increase from valuation close through maturity"
                    .into(),
            ));
        }
        let historical = tranche.erosion()?;
        let erosion = if historical.exhausted() {
            historical
        } else {
            // Use the original count or the original surviving exposures.
            // The historical residual checks consistency but never rescales
            // a live name to absorb historical representation error.
            let factor = if let Some(members) = index_data.members() {
                let exited = tranche.exited_issuers();
                finstack_quant_core::math::summation::neumaier_sum(
                    members
                        .iter()
                        .filter(|(id, _)| !exited.contains(id.as_str()))
                        .map(|(_, member)| member.weight),
                )?
            } else {
                let count = index_data.num_constituents();
                super::pool::live_name_count(count, historical.pool_factor)? as f64
                    / f64::from(count)
            };
            use finstack_quant_core::math::summation::neumaier_sum;
            let (loss, recovered) = tranche.recognized_amounts()?;
            let total = neumaier_sum([loss, recovered, factor])?;
            if factor <= 0.0 || (total - 1.0).abs() > f64::EPSILON {
                return Err(Error::Validation(
                    "live exposures and recognized tranche events do not reconcile".into(),
                ));
            }
            Erosion::from_pool(historical.interval, loss, recovered, factor)?
        };
        let inv = ElInvariants { erosion };
        let pools = if inv.erosion.exhausted() {
            Vec::new()
        } else {
            dates
                .iter()
                .map(|&date| {
                    PreparedPool::new(
                        self,
                        index_data,
                        as_of,
                        date,
                        &tranche.credit_events,
                        inv.erosion.pool_factor,
                    )
                })
                .collect::<Result<Vec<_>>>()?
        };
        Ok(PreparedExpectedLoss {
            inv,
            dates: dates.to_vec(),
            terms: tranche.clone(),
            pools,
            attachment: None,
        })
    }

    /// Shared engine for capped pool expectations `E[min(Σᵢ wᵢ·eᵢ·Bᵢ, cap)]`
    /// with `eᵢ` selected by `exposure` (loss given default or recovery).
    ///
    /// With [`PoolExposure::Loss`] this is the expected loss of an equity
    /// tranche `[0, K]` under the Gaussian copula, using adaptive integration
    /// for numerical stability near the correlation boundaries (0 and 1),
    /// where the conditional default probability has sharp transitions.
    ///
    /// With [`PoolExposure::Recovery`] it is the expected CAPPED RECOVERED
    /// notional `E[min(G, cap)]`, where `G = Σᵢ wᵢ·Rᵢ·Bᵢ` — same conditional
    /// default distribution, with per-name exposure `Rᵢ` instead of LGD
    /// `1 − Rᵢ`. Used to amortize the detachment point from the top: the
    /// senior writedown of tranche `[A, D]` is `E[min(G, 1−A)] − E[min(G, 1−D)]`.
    ///
    /// # Arguments
    /// * `cap_pct` - Cap (detachment point K for losses) in percent
    /// * `correlation` - Asset correlation parameter ρ
    /// * `index_data` - Credit index market data
    /// * `maturity` - Maturity date for the loss calculation
    /// * `exposure` - Per-name exposure: loss given default or recovery
    #[cfg(test)]
    pub(super) fn calculate_equity_tranche_capped(
        &self,
        cap_pct: f64,
        correlation: f64,
        index_data: &CreditIndexData,
        maturity: Date,
        exposure: PoolExposure,
    ) -> Result<f64> {
        PreparedPool::new(
            self,
            index_data,
            index_data.index_credit_curve().base_date(),
            maturity,
            &[],
            1.0,
        )?
        .expectation(
            self,
            PoolPayoff::Cap(finstack_quant_core::types::Rate::from_percent(cap_pct)?.as_decimal()),
            correlation,
            exposure,
        )
    }

    /// Exact capped expectations for nonbinding strikes and the shared
    /// default event at unit correlation, applicable only to valid finite pools.
    /// Invalid inputs still reach the checked conditional/integration path, so
    /// eliminating an integral cannot conceal its validation failures.
    pub(super) fn marginal_cap_identity(
        &self,
        cap: f64,
        count: usize,
        default_prob: f64,
        exposure: f64,
        correlation: f64,
    ) -> Option<f64> {
        if count == 0
            || !(0.0..=1.0).contains(&default_prob)
            || !cap.is_finite()
            || cap < 0.0
            || !(0.0..=1.0).contains(&exposure)
            || !(0.0..=1.0).contains(&correlation)
        {
            return None;
        }
        if cap == 0.0 || default_prob == 0.0 {
            Some(0.0)
        } else if cap >= exposure
            || count == 1
            || default_prob.to_bits() == 1.0_f64.to_bits()
            || correlation.to_bits() == 1.0_f64.to_bits()
        {
            Some(cap.min(exposure) * default_prob)
        } else {
            None
        }
    }

    /// Shared uniform-pool engine with a constant recovery rate.
    #[cfg(test)]
    pub(super) fn homogeneous_capped_expectation(
        &self,
        cap: f64,
        count: usize,
        default_prob: f64,
        base_recovery: f64,
        correlation: f64,
        exposure: PoolExposure,
    ) -> Result<f64> {
        HomogeneousPool::new(self, count, default_prob, base_recovery)?.expectation(
            self,
            PoolPayoff::Cap(cap),
            correlation,
            exposure,
        )
    }
    #[cfg(test)]
    fn homogeneous_capped_pair(
        &self,
        loss_cap: f64,
        recovery_cap: f64,
        count: usize,
        default_prob: f64,
        base_recovery: f64,
        correlation: f64,
    ) -> Result<(f64, f64)> {
        HomogeneousPool::new(self, count, default_prob, base_recovery)?.pair(
            self,
            loss_cap,
            recovery_cap,
            correlation,
        )
    }
}

pub(super) struct PreparedExpectedLoss {
    inv: ElInvariants,
    dates: Vec<Date>,
    terms: CdsTranche,
    pub(super) pools: Vec<PreparedPool>,
    // One raw attachment state only. Caps, pool data and copula are immutable;
    // the actual interpolation result is the remaining key.
    attachment: Option<Mutex<Option<AttachmentExpectations>>>,
}
struct AttachmentExpectations {
    correlation_bits: u64,
    caps: Arc<Vec<(f64, f64)>>,
}
impl PreparedExpectedLoss {
    pub(super) fn enable_attachment_cache(&mut self) {
        self.attachment = Some(Mutex::new(None));
    }

    pub(super) fn evaluate(
        &self,
        pricer: &CdsTranchePricer,
        correlation: &BaseCorrelationCurve,
    ) -> Result<Vec<ElWdPoint>> {
        self.evaluate_with_caps(pricer, correlation, |_, _, _, _| {})
    }

    /// Report strikes, first-pass and effective correlations and values for
    /// each pair used by projection. Direct-band and exhausted paths have no pairs.
    pub(super) fn evaluate_with_caps(
        &self,
        pricer: &CdsTranchePricer,
        correlation: &BaseCorrelationCurve,
        mut observe: impl FnMut([f64; 4], [f64; 2], [f64; 2], [f64; 4]),
    ) -> Result<Vec<ElWdPoint>> {
        let inv = self.inv;
        if inv.erosion.exhausted() {
            return Ok(vec![
                ElWdPoint {
                    el_fraction: inv.erosion.prior_loss,
                    wd_fraction: inv.erosion.prior_wd
                };
                self.dates.len()
            ]);
        }
        let scoped;
        let pricer = if pricer.budget.is_none() {
            scoped = pricer.for_projection(&self.terms)?;
            &scoped
        } else {
            pricer
        };
        if let Some(b) = &pricer.budget {
            let mut work = b
                .work
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            work.closes = self.dates.len();
            let discrepancy = (inv.erosion.pool_factor - self.terms.erosion()?.pool_factor).abs()
                / inv.erosion.interval.width();
            work.arithmetic_allowance += discrepancy;
            work.channel_allowance += discrepancy;
            if work.channel_allowance > self.terms.settlement.limits.normalized_tolerance {
                return Err(Error::Validation(
                    "unresolved tranche pool representation".into(),
                ));
            }
        }
        let inputs = if let Some(rho) = pricer.fixed_correlation {
            [rho; 2]
        } else {
            [
                correlation.get_correlation(inv.erosion.interval.attachment_pct())?,
                correlation.get_correlation(inv.erosion.interval.detachment_pct())?,
            ]
        };
        let effective = inputs;
        let [corr_attach, corr_detach] = effective;
        let strikes = [
            inv.erosion.eff_attach,
            1.0 - inv.erosion.eff_attach,
            inv.erosion.eff_detach,
            1.0 - inv.erosion.eff_detach,
        ];
        // Two independent cap integrals can lose the entire live width
        // inside their combined absolute quadrature budget. At a common
        // correlation integrate the normalized band instead. Different
        // correlations define different distributions, so the same shortcut
        // would silently discard the base-correlation skew.
        let direct = inv.erosion.eff_detach - inv.erosion.eff_attach <= 2.0 * INTEGRATION_TOLERANCE;
        if direct && corr_attach.to_bits() != corr_detach.to_bits() {
            return Err(Error::Validation(format!(
                "tranche [{}, {}]% cannot be resolved by separate base-correlation integrals at the requested precision",
                inv.erosion.interval.attachment_pct(),
                inv.erosion.interval.detachment_pct()
            )));
        }
        let correlation_bits = corr_attach.to_bits();
        let common = correlation_bits == corr_detach.to_bits();
        // A jointly integrated attachment is specific to both strikes. Only
        // carry independently integrated attachments across calibration trials.
        let store_attachment = !common && self.attachment.is_some();
        let cached_attachment = self.attachment.as_ref().and_then(|cache| {
            cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .as_ref()
                .filter(|entry| entry.correlation_bits == correlation_bits)
                .map(|entry| Arc::clone(&entry.caps))
        });
        let mut new_attachment =
            Vec::with_capacity(if store_attachment && cached_attachment.is_none() {
                self.dates.len()
            } else {
                0
            });
        let mut curve = Vec::with_capacity(self.dates.len());
        let mut prev_el = inv.erosion.prior_loss;
        let mut prev_wd = inv.erosion.prior_wd;
        let evaluate = |p: &CdsTranchePricer, i: usize| -> Result<_> {
            let pool = &self.pools[i];
            if direct {
                return Ok((inv.direct_band(p, pool, corr_attach)?, None));
            }
            let (attachment, detachment) = if common
                && let super::pool::PoolKind::Homogeneous(names) = &pool.kind
                && (strikes[3] >= names.amount(PoolExposure::Recovery)
                    || strikes[0] >= names.amount(PoolExposure::Loss))
            {
                // If both recovery caps or both loss caps are unrestricted,
                // that channel is the marginal mean. The two other caps can
                // share the entire finite conditional default law.
                let loss = names.amount(PoolExposure::Loss);
                let recovery = names.amount(PoolExposure::Recovery);
                let pd = names.marginal.get_probability();
                if strikes[3] >= recovery {
                    let (a, d) = names.caps(p, [strikes[0], strikes[2]], [loss; 2], corr_attach)?;
                    ((a, pd * recovery), (d, pd * recovery))
                } else {
                    let (a, d) =
                        names.caps(p, [strikes[1], strikes[3]], [recovery; 2], corr_attach)?;
                    ((pd * loss, a), (pd * loss, d))
                }
            } else if common
                && let super::pool::PoolKind::Heterogeneous(names) = &pool.kind
                && let Some([a, d]) = names.common_caps(p, strikes, corr_attach)?
            {
                (a, d)
            } else {
                let a = if let Some(cached) = &cached_attachment {
                    cached[i]
                } else {
                    pool.pair(p, strikes[0], strikes[1], corr_attach)?
                };
                (a, pool.pair(p, strikes[2], strikes[3], corr_detach)?)
            };
            // A thin tail can be smaller than the rounding error in either
            // cap even for a wide tranche. Under a common law resolve that
            // payoff directly instead of subtracting nearly equal integrals.
            let threshold = 2.0 * p.integration_tolerance();
            let near_tail = common
                && match &pool.kind {
                    super::pool::PoolKind::Homogeneous(names) => {
                        (strikes[0] > 0.0
                            && strikes[0] < names.amount(PoolExposure::Loss)
                            && (detachment.0 - attachment.0).abs() <= threshold)
                            || (strikes[3] > 0.0
                                && strikes[3] < names.amount(PoolExposure::Recovery)
                                && (attachment.1 - detachment.1).abs() <= threshold)
                    }
                    super::pool::PoolKind::Heterogeneous(_) => false,
                };
            let point = if near_tail {
                inv.direct_band(p, pool, corr_attach)?
            } else {
                p.el_wd_fraction_from_caps(&inv, self.dates[i], [attachment, detachment])?
            };
            Ok((point, Some((attachment, detachment))))
        };
        // A named pool can qualify for the binomial only on some dates.
        // Batch dates only after proving the same finite count bound on
        // every close. Reserve all four scalar calls for a named pool,
        // plus both direct channels for a possible common-law tail.
        #[cfg(not(target_arch = "wasm32"))]
        let ceiling = self.pools.first().and_then(|first| {
            let super::pool::PoolKind::Homogeneous(names) = &first.kind else {
                return None;
            };
            let count = names.count;
            let uniform = self.pools.iter().all(|pool| {
                pool.separate_pair == first.separate_pair
                && matches!(&pool.kind, super::pool::PoolKind::Homogeneous(other) if other.count == count)
            });
            let caps = if first.separate_pair { 4 } else { 2 };
            let integrals = if direct {2} else if common {caps + 2} else {caps};
            uniform.then_some((count+1, integrals))
        });
        let mut start = 0;
        while start < self.dates.len() {
            #[cfg(not(target_arch = "wasm32"))]
            let batch = if let (Some(b), Some((states, integrals))) = (&pricer.budget, ceiling)
                && start > 0
            {
                b.batch(states, integrals).min(self.dates.len() - start)
            } else {
                1
            };
            #[cfg(target_arch = "wasm32")]
            let batch = 1;
            let mut values = Vec::with_capacity(batch);
            if batch == 1 {
                values.push(evaluate(pricer, start));
            }
            #[cfg(not(target_arch = "wasm32"))]
            if batch > 1 {
                use rayon::prelude::*;
                let daily: Vec<_> = (start..start + batch)
                    .into_par_iter()
                    .map(|i| {
                        let scoped = pricer.for_projection(&self.terms)?;
                        #[cfg(test)]
                        let before = super::sensitivities::take_pmf_evaluations();
                        let point = evaluate(&scoped, i);
                        #[cfg(test)]
                        let measured = {
                            let visits = super::sensitivities::take_pmf_evaluations();
                            super::sensitivities::add_pmf_evaluations(before);
                            visits
                        };
                        let b = scoped.budget.as_ref().ok_or_else(|| {
                            Error::Internal("absent daily projection budget".into())
                        })?;
                        let work = *b
                            .work
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        Ok::<_, Error>((
                            point,
                            work,
                            #[cfg(test)]
                            measured,
                        ))
                    })
                    .collect();
                for item in daily {
                    let completed = item?;
                    #[cfg(test)]
                    super::sensitivities::add_pmf_evaluations(completed.2);
                    if let Some(b) = &pricer.budget {
                        b.merge(completed.1);
                    }
                    values.push(completed.0);
                }
            }
            for (index, point) in values.into_iter().enumerate() {
                let ((el_fraction, wd_fraction), caps) = point?;
                let date = self.dates[start + index];
                if let Some((attachment, detachment)) = caps {
                    if store_attachment && cached_attachment.is_none() {
                        new_attachment.push(attachment);
                    }
                    observe(
                        strikes,
                        inputs,
                        effective,
                        [attachment.0, attachment.1, detachment.0, detachment.1],
                    );
                }
                if !el_fraction.is_finite()
                    || !wd_fraction.is_finite()
                    || el_fraction < prev_el
                    || wd_fraction < prev_wd
                    || el_fraction + wd_fraction > 1.0
                {
                    let allowance = pricer.budget.as_ref().map_or(0.0, |b| {
                        let work = b
                            .work
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        2.0 * (work.channel_allowance
                            + 2.0 * work.grid_allowance / inv.erosion.interval.width())
                    });
                    let violation = (prev_el - el_fraction)
                        .max(prev_wd - wd_fraction)
                        .max(el_fraction + wd_fraction - 1.0);
                    let reason = if el_fraction.is_finite()
                        && wd_fraction.is_finite()
                        && violation <= allowance
                    {
                        "numerically unresolved"
                    } else {
                        "inconsistent"
                    };
                    return Err(Error::Validation(format!(
                        "{reason} tranche erosion on {date}: loss {prev_el} -> {el_fraction}, principal {prev_wd} -> {wd_fraction}, allowance {allowance}"
                    )));
                }
                curve.push(ElWdPoint {
                    el_fraction,
                    wd_fraction,
                });
                prev_el = el_fraction;
                prev_wd = wd_fraction;
            }
            start += batch;
        }
        if !direct
            && store_attachment
            && cached_attachment.is_none()
            && let Some(cache) = &self.attachment
        {
            *cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) =
                Some(AttachmentExpectations {
                    correlation_bits,
                    caps: Arc::new(new_attachment),
                });
        }
        Ok(curve)
    }
}

#[cfg(test)]
mod production_credit_audit {
    use super::*;
    use time::Month;
    #[test]
    fn dated_numeric_source_is_checked_before_pricing_or_trial_reuse() -> Result<()> {
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
        use time::macros::date;
        let trade = CdsTranche::example()?;
        let as_of = date!(2029 - 12 - 18);
        let hazard = Arc::new(
            HazardCurve::builder("IG-HAZ")
                .base_date(as_of)
                .knots([(1.0, 0.02)])
                .recovery_rate(0.4)
                .day_count(DayCount::Act365F)
                .build()?,
        );
        let discount = DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F)?;
        let curve = Arc::new(
            BaseCorrelationCurve::builder("IG-BC")
                .knots([(3.0, 0.25)])
                .build()?,
        );
        let other = BaseCorrelationCurve::builder("OTHER")
            .knots([(3.0, 0.25)])
            .build()?;
        let pool = CreditIndexData::builder()
            .homogeneous(125, 0.4)
            .index_credit_curve(Arc::clone(&hazard))
            .base_correlation_curve(Arc::clone(&curve))
            .build()?;
        let mut market = MarketContext::new()
            .insert(hazard)?
            .insert(discount)?
            .insert(Arc::clone(&curve))?
            .insert_credit_index("CDX.NA.IG.HAZARD", pool.clone())?;
        let pricer = CdsTranchePricer::gaussian();
        assert!(pricer.prepare(&trade, &market, as_of).is_err());
        assert!(pricer.price_tranche(&trade, &market, as_of).is_err());
        for (origin, spec) in [
            (date!(2029 - 12 - 19), CopulaSpec::Gaussian),
            (
                as_of,
                CopulaSpec::student_t(32.0).expect("valid degrees of freedom"),
            ),
        ] {
            let wrong = pool
                .to_builder()
                .numeric_tranche(42, 1, trade.maturity, origin, spec.fingerprint()?)
                .build()?;
            market.insert_credit_index_mut("CDX.NA.IG.HAZARD", wrong)?;
            assert!(pricer.prepare(&trade, &market, as_of).is_err());
            assert!(
                pricer
                    .calculate_expected_loss(&trade, &market, as_of)
                    .is_err()
            );
        }
        let bound = pool
            .to_builder()
            .numeric_tranche(
                42,
                1,
                trade.maturity,
                as_of,
                CopulaSpec::Gaussian.fingerprint()?,
            )
            .build()?;
        market.insert_credit_index_mut("CDX.NA.IG.HAZARD", bound)?;
        let report = pricer.project(&trade, &market, as_of)?;
        assert_eq!(report.as_of, as_of);
        assert_eq!(report.copula, CopulaSpec::Gaussian);
        assert_eq!(
            report.protection,
            crate::cds_tranche::ProtectionSettlement::CivilDay
        );
        assert_eq!(report.initial_outstanding, 1.0);
        assert_eq!(report.prior_loss, 0.0);
        assert_eq!(report.prior_writedown, 0.0);
        assert_eq!(report.closes.len(), 2);
        assert_eq!(report.closes[0].premium_payment, date!(2029 - 12 - 20));
        assert_eq!(report.closes[0].cumulative_writedown, 0.0);
        assert_eq!(report.closes[0].closing, report.closes[1].opening);
        let source = report.correlation_source.expect("active numeric source");
        assert_eq!(source.market_origin, as_of);
        assert_eq!(source.curve_id.as_str(), "IG-BC");
        assert!(source.quote_ids.is_empty());
        let prepared = pricer.prepare(&trade, &market, as_of)?;
        assert!(prepared.price(&curve).is_ok());
        assert!(prepared.price(&other).is_err());
        Ok(())
    }

    #[test]
    fn negative_erosion_distinguishes_unresolved_and_inconsistent_results() {
        let date = Date::from_calendar_date(2030, Month::January, 1).expect("date");
        let pricer = CdsTranchePricer::gaussian();
        let noise = pricer
            .resolve_tranchelet_difference(0.0099999999, 0.01, 3.0, 7.0, date)
            .expect_err("negative within the numerical budget");
        assert!(noise.to_string().contains("numerically unresolved"));
        let error = pricer
            .resolve_tranchelet_difference(0.0099999996, 0.01, 3.0, 7.0, date)
            .expect_err("materially negative loss");
        assert!(error.to_string().contains("base-correlation arbitrage"));
    }

    #[test]
    fn gaussian_nonbinding_caps_use_literal_marginal_probability() {
        let pricer = CdsTranchePricer::gaussian();
        // Uncapped Bernoulli means in pool units, rounded to nearest binary64.
        let pds = [0.0_f64, 1e-8, 0.05, 0.9, 1.0];
        for (recovery, exposure, amount, means) in [
            (0.0, PoolExposure::Loss, 1.0_f64, pds),
            (0.0, PoolExposure::Recovery, 0.0, [0.0; 5]),
            (0.4, PoolExposure::Loss, 0.6, [0.0, 6e-9, 0.03, 0.54, 0.6]),
            (
                0.4,
                PoolExposure::Recovery,
                0.4,
                [0.0, 4e-9, 0.020000000000000004, 0.36000000000000004, 0.4],
            ),
            (1.0, PoolExposure::Loss, 0.0, [0.0; 5]),
            (1.0, PoolExposure::Recovery, 1.0, pds),
        ] {
            for (pd, expected) in pds.into_iter().zip(means) {
                for count in [1, 125, 10_000] {
                    for rho in [0.01, 0.3, 0.99] {
                        for cap in [amount, amount.next_up(), 1.0] {
                            let actual = pricer
                                .homogeneous_capped_expectation(
                                    cap, count, pd, recovery, rho, exposure,
                                )
                                .expect("nonbinding cap");
                            assert_eq!(actual.to_bits(), expected.to_bits());
                        }
                        assert_eq!(
                            pricer
                                .homogeneous_capped_expectation(
                                    0.0, count, pd, recovery, rho, exposure
                                )
                                .expect("zero cap"),
                            0.0
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn gaussian_cap_seam_preserves_finite_pool_value() {
        let pricer = CdsTranchePricer::gaussian();
        // Limiting uncapped Bernoulli means at 12% default probability.
        for (recovery, exposure, amount, expected) in [
            (0.0, PoolExposure::Loss, 1.0_f64, 0.12),
            (0.4, PoolExposure::Loss, 0.6, 0.072),
            (0.4, PoolExposure::Recovery, 0.4, 0.048),
            (1.0, PoolExposure::Recovery, 1.0, 0.12),
        ] {
            let below = pricer
                .homogeneous_capped_expectation(
                    amount.next_down(),
                    125,
                    0.12,
                    recovery,
                    0.8,
                    exposure,
                )
                .expect("binding cap at seam");
            assert!((below - expected).abs() < INTEGRATION_TOLERANCE);
        }
    }

    #[test]
    fn cap_identity_validates_inputs_and_preserves_student_t_marginals() {
        let pricer = CdsTranchePricer::gaussian();
        for (cap, means) in [(0.0, [0.0, 0.0]), (1.0, [0.0006, 0.00006])] {
            assert!(
                pricer
                    .homogeneous_capped_expectation(
                        cap,
                        125,
                        0.1,
                        0.4,
                        f64::NAN,
                        PoolExposure::Loss
                    )
                    .is_err()
            );
            assert_eq!(pricer.marginal_cap_identity(cap, 0, 0.1, 0.6, 0.3), None);
            assert_eq!(
                pricer.marginal_cap_identity(cap, 125, 0.1, f64::NAN, 0.3),
                None
            );
            let student = CdsTranchePricer::with_copula(CopulaSpec::StudentT {
                degrees_of_freedom: 4.0,
            })
            .expect("copula");
            for (pd, expected) in [0.001, 0.0001].into_iter().zip(means) {
                let value = student
                    .homogeneous_capped_expectation(cap, 125, pd, 0.4, 0.3, PoolExposure::Loss)
                    .expect("full-cap identity");
                assert_eq!(value, expected);
            }
        }
    }

    #[test]
    fn paired_caps_resolve_each_component_independently() {
        let pricer = CdsTranchePricer::gaussian();
        for (loss_cap, recovery_cap, shared_nodes) in [
            (0.0, 1.0, false),
            (0.03, 1.0, false),
            (1.0, 0.03, false),
            (0.03, 0.03, true),
        ] {
            let pair = pricer
                .homogeneous_capped_pair(loss_cap, recovery_cap, 125, 0.12, 0.4, 0.3)
                .expect("pair");
            let loss = pricer
                .homogeneous_capped_expectation(loss_cap, 125, 0.12, 0.4, 0.3, PoolExposure::Loss)
                .expect("loss");
            let recovery = pricer
                .homogeneous_capped_expectation(
                    recovery_cap,
                    125,
                    0.12,
                    0.4,
                    0.3,
                    PoolExposure::Recovery,
                )
                .expect("recovery");
            if shared_nodes {
                // Neither cap has a marginal identity, so the Gaussian pair
                // integrates both components on shared adaptive nodes; each
                // keeps its scalar error budget, not the scalar result's bits.
                assert!((pair.0 - loss).abs() < 2.0 * INTEGRATION_TOLERANCE);
                assert!((pair.1 - recovery).abs() < 2.0 * INTEGRATION_TOLERANCE);
            } else {
                assert_eq!(pair.0.to_bits(), loss.to_bits());
                assert_eq!(pair.1.to_bits(), recovery.to_bits());
            }
        }
    }

    #[test]
    fn student_t_two_name_partial_tranche_matches_bivariate_t_reference() {
        let pricer = CdsTranchePricer::with_copula(CopulaSpec::student_t(32.0).expect("df"))
            .expect("Student-t pricer");
        // E[min(pool loss, 30%)] = 30% * P(at least one default).
        // Independent joint PDs integrate the conditional t(33) CDF against
        // the marginal t(32) density below t(32)^-1(0.05).
        // Joint probabilities are 0.002959043159351085 and 0.007750560667115609.
        for (rho, expected) in [(0.0, 0.029112287052194676), (0.3, 0.02767483179986532)] {
            let capped = pricer
                .homogeneous_capped_expectation(0.30, 2, 0.05, 0.40, rho, PoolExposure::Loss)
                .expect("qualified Student-t partial tranche");
            assert!((capped - expected).abs() < INTEGRATION_TOLERANCE);
        }
    }

    #[test]
    fn random_loading_splits_the_step_at_a_loading_of_one() {
        // Independent composite Gauss-Legendre over the loading and the market
        // factor, with SciPy 1.18.1 normals and exact binomial coefficients.
        // The clipped masses at loadings zero and one enter in closed form, and
        // 16- and 24-point rules agree to 2e-18.
        for (sigma, count, pd, rho, cap, expected) in [
            (0.15, 20, 0.05, 0.3, 0.03, 0.013_496_950_171_498_257),
            (0.5, 20, 0.05, 0.3, 0.03, 0.013_786_853_556_461_32),
            (0.3, 5, 0.02, 0.6, 0.15, 0.007_810_885_889_345_17),
        ] {
            let pricer = CdsTranchePricer::with_copula(CopulaSpec::RandomFactorLoading {
                loading_volatility: sigma,
            })
            .expect("random loading pricer");
            let capped = pricer
                .homogeneous_capped_expectation(cap, count, pd, 0.40, rho, PoolExposure::Loss)
                .expect("a loading clipped at one must not exhaust the integrator");
            assert!(
                (capped - expected).abs() < INTEGRATION_TOLERANCE,
                "volatility {sigma}: {capped}"
            );
        }
    }
}

#[cfg(test)]
mod paired_integration_accuracy {
    use super::*;

    #[derive(serde::Deserialize)]
    struct References {
        paired: Vec<Case>,
    }

    #[derive(serde::Deserialize)]
    struct Case {
        n: usize,
        pd: f64,
        correlation: f64,
        recovery: f64,
        lower_caps: [f64; 2],
        upper_caps: [f64; 2],
        lower: [f64; 2],
        upper: [f64; 2],
    }

    #[test]
    fn homogeneous_pair_matches_independent_loss_and_recovery_references() {
        let reference: References = serde_json::from_str(include_str!(
            "../../../tests/fixtures/tranche_distribution.json"
        ))
        .expect("independent finite-pool reference");
        let pricer = CdsTranchePricer::gaussian();
        assert_eq!(reference.paired.len(), 7);
        for case in reference.paired {
            for ([loss_cap, recovery_cap], [loss, recovery]) in
                [(case.lower_caps, case.lower), (case.upper_caps, case.upper)]
            {
                let actual = pricer
                    .homogeneous_capped_pair(
                        loss_cap,
                        recovery_cap,
                        case.n,
                        case.pd,
                        case.recovery,
                        case.correlation,
                    )
                    .expect("complementary caps");
                assert!(
                    (actual.0 - loss).abs() < 2e-10,
                    "loss with N={} at cap {loss_cap}",
                    case.n
                );
                assert!(
                    (actual.1 - recovery).abs() < 2e-10,
                    "recovery with N={} at cap {recovery_cap}",
                    case.n
                );
            }
        }
    }
}

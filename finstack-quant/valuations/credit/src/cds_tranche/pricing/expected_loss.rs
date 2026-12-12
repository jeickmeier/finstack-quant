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
    /// Tranche maturity: the horizon the base-correlation curve is quoted for
    /// and the only date at which a negative tranchelet loss is arbitrage.
    maturity: Date,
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
        let el = erosion.prior_loss + erosion.outstanding * loss.clamp(0.0, 1.0);
        let wd = erosion.prior_wd + erosion.outstanding * recovery.clamp(0.0, 1.0);
        Ok((el.min(1.0), wd))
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
        // Base correlations are quoted for the tranche maturity, so the
        // tranchelet loss is only guaranteed non-negative there. Applying the
        // same pair of correlations at an earlier date is a model
        // interpolation in time, and a steep skew dips slightly below zero at
        // short horizons (order 1e-5 of pool notional) without any arbitrage
        // in the quotes. Those interim losses are floored at zero and the
        // curve is then made monotone in time; arbitrage at maturity is still
        // an error (see `resolve_tranchelet_difference`).
        let current_portfolio_loss_fraction = if date < inv.maturity {
            let diff = el_to_detach - el_to_attach;
            if !diff.is_finite() {
                return Err(Error::Validation(
                    "non-finite base-correlation loss difference".to_owned(),
                ));
            }
            if diff < 0.0 {
                tracing::debug!(
                    attach_pct = inv.erosion.interval.attachment_pct(),
                    detach_pct = inv.erosion.interval.detachment_pct(),
                    ?date,
                    gap = diff,
                    "interim base-correlation tranchelet loss floored at zero"
                );
            }
            diff.max(0.0)
        } else {
            self.resolve_tranchelet_difference(
                el_to_detach,
                el_to_attach,
                inv.erosion.interval.attachment_pct(),
                inv.erosion.interval.detachment_pct(),
                date,
            )?
        };
        let tranche_loss_fraction = (current_portfolio_loss_fraction * inv.erosion.pool_factor)
            / inv.erosion.interval.width();
        let el_fraction = (tranche_loss_fraction + inv.erosion.prior_loss).clamp(0.0, 1.0);

        // Senior-side recovery writedown: recovered pool notional G erodes
        // the structure from the top, so the tranche [A, D] (current-pool
        // strikes) loses E[(G − (1−D))⁺] − E[(G − (1−A))⁺] of notional.
        // Using E[(G−s)⁺] = E[G] − E[min(G,s)] this is
        //     E[min(G, 1−A)] − E[min(G, 1−D)],
        // a difference of two capped recovered-notional expectations
        // evaluated with the SAME copula machinery as the loss side. The
        // base correlations are sticky to the original strikes, mirroring
        // the loss decomposition: the (1−A) cap pairs with ρ(A) and the
        // (1−D) cap with ρ(D). Any small negative residual from that
        // correlation mismatch is benign and clamped to zero (the recovery
        // leg has no arbitrage-validation contract).
        let current_portfolio_wd_fraction = (rec_to_attach_cap - rec_to_detach_cap).max(0.0);
        let tranche_wd_fraction = (current_portfolio_wd_fraction * inv.erosion.pool_factor)
            / inv.erosion.interval.width();
        let wd_fraction =
            (tranche_wd_fraction + inv.erosion.prior_wd).clamp(0.0, 1.0 - el_fraction);

        Ok((el_fraction, wd_fraction))
    }

    /// Reconcile the base-correlation tranchelet difference `EL(0,D) − EL(0,A)`.
    ///
    /// The two equity expected losses are computed at *different* correlations
    /// (`ρ(D)` and `ρ(A)` from the base-correlation curve). A well-formed,
    /// arbitrage-free base-correlation curve guarantees `EL(0,D) ≥ EL(0,A)` —
    /// a wider equity tranche must have at least as much expected loss. When
    /// the difference is negative the curve is *not* arbitrage-free at the
    /// `[A, D]` strikes.
    ///
    /// Behaviour:
    /// - A negative gap within the sum of both converged integration budgets
    ///   and floating-point subtraction error is clamped to zero.
    /// - A negative gap *beyond* the tolerance is genuine base-correlation
    ///   arbitrage and returns an explicit [`Error::Validation`] naming the
    ///   strikes and the magnitude, so the caller cannot unknowingly price a
    ///   senior tranche with zero protection.
    fn resolve_tranchelet_difference(
        &self,
        el_to_detach: f64,
        el_to_attach: f64,
        attach_pct: f64,
        detach_pct: f64,
        date: Date,
    ) -> Result<f64> {
        let diff = el_to_detach - el_to_attach;
        let error_budget = 2.0 * INTEGRATION_TOLERANCE
            + 16.0 * f64::EPSILON * (el_to_detach.abs() + el_to_attach.abs());
        if !diff.is_finite() {
            return Err(Error::Validation(
                "non-finite base-correlation loss difference".to_owned(),
            ));
        }
        if diff >= -error_budget {
            // Non-negative (up to numerical noise) — clamp the tiny residual.
            return Ok(diff.max(0.0));
        }

        // Genuine base-correlation arbitrage: EL(0,D) < EL(0,A).
        Err(Error::Validation(format!(
            "base-correlation arbitrage at strikes [{attach_pct:.4}%, {detach_pct:.4}%] \
                 on {date:?}: equity EL(0,{detach_pct:.4}%)={el_to_detach:.8} is below \
                 EL(0,{attach_pct:.4}%)={el_to_attach:.8} (gap {diff:.2e}, integration budget {error_budget:.2e}). The base-correlation \
                 curve is not arbitrage-free at these detachment points; pricing this tranche \
                 would assign it negative protection. Recalibrate with nonnegative tranche-loss constraints."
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
    /// Any computed EL or WD value that is less than the previous date's is
    /// clamped to maintain monotonicity. This prevents small arbitrage
    /// opportunities that can arise from base correlation model
    /// inconsistencies.
    #[cfg(test)]
    pub(super) fn build_el_wd_curve(
        &self,
        tranche: &CdsTranche,
        index_data: &CreditIndexData,
        dates: &[Date],
    ) -> Result<Vec<ElWdPoint>> {
        self.prepare_el_wd_curve(tranche, index_data, dates)?
            .evaluate(self, index_data.base_correlation_curve())
    }

    pub(super) fn prepare_el_wd_curve(
        &self,
        tranche: &CdsTranche,
        index_data: &CreditIndexData,
        dates: &[Date],
    ) -> Result<PreparedExpectedLoss> {
        let inv = ElInvariants {
            erosion: tranche.erosion()?,
            maturity: tranche.maturity,
        };
        let pools = if inv.erosion.exhausted() {
            Vec::new()
        } else {
            dates
                .iter()
                .map(|&date| {
                    PreparedPool::new(
                        self,
                        index_data,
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
        PreparedPool::new(self, index_data, maturity, &[], 1.0)?.expectation(
            self,
            PoolPayoff::Cap(cap_pct / 100.0),
            self.smooth_correlation_boundary(correlation),
            exposure,
        )
    }

    /// Exact capped expectations for nonbinding strikes and the shared Student-t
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
            || (correlation.to_bits() == 1.0_f64.to_bits() && self.copula_spec.is_student_t())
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

    /// Expose the actual four caps used by projection to offline numerical tests.
    ///
    /// Mirrors [`PreparedExpectedLoss::evaluate`]: both established smoothing
    /// passes and the same pool pairing at the effective attachment/detachment.
    ///
    /// # Arguments
    /// * `tranche` - Frozen contract supplying effective attachment and detachment.
    /// * `index_data` - Frozen constituent data and base-correlation curve.
    /// * `date` - Accrual-end date at which projection evaluates default exposure.
    #[cfg(test)]
    pub(super) fn paired_capped_expectations_for_test(
        &self,
        tranche: &CdsTranche,
        index_data: &CreditIndexData,
        date: Date,
    ) -> Result<[f64; 4]> {
        let inv = ElInvariants {
            erosion: tranche.erosion()?,
            maturity: tranche.maturity,
        };
        if inv.erosion.exhausted() {
            return Ok([0.0; 4]);
        }
        let curve = index_data.base_correlation_curve();
        let smoothed = |pct: f64| -> Result<f64> {
            Ok(self.smooth_correlation_boundary(
                self.smooth_correlation_boundary(
                    self.fixed_correlation
                        .unwrap_or(curve.get_correlation(pct)?),
                ),
            ))
        };
        let pool = PreparedPool::new(
            self,
            index_data,
            date,
            &tranche.credit_events,
            inv.erosion.pool_factor,
        )?;
        let attach = pool.pair(
            self,
            inv.erosion.eff_attach,
            1.0 - inv.erosion.eff_attach,
            smoothed(inv.erosion.interval.attachment_pct())?,
        )?;
        let detach = pool.pair(
            self,
            inv.erosion.eff_detach,
            1.0 - inv.erosion.eff_detach,
            smoothed(inv.erosion.interval.detachment_pct())?,
        )?;
        Ok([attach.0, attach.1, detach.0, detach.1])
    }
}

pub(super) struct PreparedExpectedLoss {
    inv: ElInvariants,
    dates: Vec<Date>,
    pools: Vec<PreparedPool>,
    // One raw attachment state only. Caps, pool data and copula are immutable;
    // the actual twice-smoothed interpolation result is the remaining key.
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
        // Preserve both established smoothing passes, including their rounding
        // near boundaries. Preparation does not change the correlation model.
        let corr_attach =
            pricer.smooth_correlation_boundary(
                pricer.smooth_correlation_boundary(pricer.fixed_correlation.unwrap_or(
                    correlation.get_correlation(inv.erosion.interval.attachment_pct())?,
                )),
            );
        let corr_detach =
            pricer.smooth_correlation_boundary(
                pricer.smooth_correlation_boundary(pricer.fixed_correlation.unwrap_or(
                    correlation.get_correlation(inv.erosion.interval.detachment_pct())?,
                )),
            );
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
        let cached_attachment = self.attachment.as_ref().and_then(|cache| {
            cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .as_ref()
                .filter(|entry| entry.correlation_bits == correlation_bits)
                .map(|entry| Arc::clone(&entry.caps))
        });
        let mut new_attachment = Vec::with_capacity(
            if self.attachment.is_some() && cached_attachment.is_none() {
                self.dates.len()
            } else {
                0
            },
        );
        let mut curve = Vec::with_capacity(self.dates.len());
        let mut prev_el = 0.0;
        let mut prev_wd = 0.0;
        for (i, (&date, pool)) in self.dates.iter().zip(&self.pools).enumerate() {
            let (mut el_fraction, mut wd_fraction) = if direct {
                inv.direct_band(pricer, pool, corr_attach)?
            } else {
                let attachment = if let Some(cached) = &cached_attachment {
                    cached[i]
                } else {
                    let caps = pool.pair(
                        pricer,
                        inv.erosion.eff_attach,
                        1.0 - inv.erosion.eff_attach,
                        corr_attach,
                    )?;
                    if self.attachment.is_some() {
                        new_attachment.push(caps);
                    }
                    caps
                };
                let detachment = pool.pair(
                    pricer,
                    inv.erosion.eff_detach,
                    1.0 - inv.erosion.eff_detach,
                    corr_detach,
                )?;
                pricer.el_wd_fraction_from_caps(&inv, date, [attachment, detachment])?
            };
            if el_fraction < prev_el - 1e-6 {
                tracing::debug!(
                    "EL decreased from {:.6} to {:.6} at {:?} (delta={:.6}) - enforcing monotonicity",
                    prev_el,
                    el_fraction,
                    date,
                    el_fraction - prev_el
                );
            }
            el_fraction = el_fraction.max(prev_el);
            wd_fraction = wd_fraction.max(prev_wd);
            wd_fraction = wd_fraction.min(1.0 - el_fraction);
            curve.push(ElWdPoint {
                el_fraction,
                wd_fraction,
            });
            prev_el = el_fraction;
            prev_wd = wd_fraction;
        }
        if !direct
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
    fn base_correlation_clamps_only_numerical_budget() {
        let date = Date::from_calendar_date(2030, Month::January, 1).expect("date");
        let tolerance = INTEGRATION_TOLERANCE;
        let pricer = CdsTranchePricer::new();
        assert_eq!(
            pricer
                .resolve_tranchelet_difference(0.01 - tolerance, 0.01, 3.0, 7.0, date)
                .expect("noise"),
            0.0
        );
        let error = pricer
            .resolve_tranchelet_difference(0.01 - 4.0 * tolerance, 0.01, 3.0, 7.0, date)
            .expect_err("materially negative loss");
        assert!(error.to_string().contains("integration budget"));
    }

    #[test]
    fn gaussian_nonbinding_caps_use_literal_marginal_probability() {
        let pricer = CdsTranchePricer::new();
        for count in [1, 125, 10_000] {
            for pd in [0.0_f64, 1e-8, 0.05, 0.9, 1.0] {
                for recovery in [0.0_f64, 0.4, 1.0] {
                    for rho in [0.01, 0.3, 0.99] {
                        for exposure in [PoolExposure::Loss, PoolExposure::Recovery] {
                            let amount = match exposure {
                                PoolExposure::Loss => 1.0 - recovery,
                                PoolExposure::Recovery => recovery,
                            };
                            let expected = amount * pd;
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
    }

    #[test]
    fn gaussian_cap_seam_preserves_finite_pool_value() {
        let pricer = CdsTranchePricer::new();
        for recovery in [0.0_f64, 0.4, 1.0] {
            for exposure in [PoolExposure::Loss, PoolExposure::Recovery] {
                let amount = match exposure {
                    PoolExposure::Loss => 1.0 - recovery,
                    PoolExposure::Recovery => recovery,
                };
                if amount > 0.0 {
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
                    assert!((below - amount * 0.12).abs() < INTEGRATION_TOLERANCE);
                }
            }
        }
    }

    #[test]
    fn cap_identity_validates_inputs_and_preserves_student_t_marginals() {
        let pricer = CdsTranchePricer::new();
        for cap in [0.0, 1.0] {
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
            for (pd, expected_dollars) in [(0.001, 60_000.0), (0.0001, 6_000.0)] {
                let value = student
                    .homogeneous_capped_expectation(cap, 125, pd, 0.4, 0.3, PoolExposure::Loss)
                    .expect("full-cap identity");
                assert_eq!(value, cap.min(0.6) * pd);
                assert!((value * 100_000_000.0 - cap * expected_dollars).abs() < 1e-8);
            }
        }
    }

    #[test]
    fn paired_caps_resolve_each_component_independently() {
        let pricer = CdsTranchePricer::new();
        for (loss_cap, recovery_cap) in [(0.0, 1.0), (0.03, 1.0), (1.0, 0.03), (0.03, 0.03)] {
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
            let shared_nodes = pricer
                .marginal_cap_identity(loss_cap, 125, 0.12, 0.6, 0.3)
                .is_none()
                && pricer
                    .marginal_cap_identity(recovery_cap, 125, 0.12, 0.4, 0.3)
                    .is_none();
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
        for (rho, joint) in [
            (0.0, 0.002_959_043_159_351_085),
            (0.3, 0.007_750_560_667_115_609),
        ] {
            let capped = pricer
                .homogeneous_capped_expectation(0.30, 2, 0.05, 0.40, rho, PoolExposure::Loss)
                .expect("qualified Student-t partial tranche");
            assert!((capped - 0.30 * (0.10 - joint)).abs() < INTEGRATION_TOLERANCE);
        }
    }
}

#[cfg(test)]
mod paired_integration_accuracy {
    use super::*;
    use crate::cds_tranche::pricing::pricer::{
        CORR_BOUNDARY_WIDTH, MAX_CORRELATION, MIN_CORRELATION,
    };

    #[test]
    fn homogeneous_pair_matches_independent_loss_and_recovery_references() {
        let reference: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/production_tranche_loss_reference.json"
        ))
        .expect("independent finite-pool reference");
        let pricer = CdsTranchePricer::new();
        let identity_band =
            (MIN_CORRELATION + CORR_BOUNDARY_WIDTH)..=(MAX_CORRELATION - CORR_BOUNDARY_WIDTH);
        let mut compared = 0;
        for row in reference["cases"].as_array().expect("reference cases") {
            let count = row["n"].as_u64().expect("pool size") as usize;
            let default_prob = row["pd"].as_f64().expect("default probability");
            let correlation = row["correlation"].as_f64().expect("correlation");
            if !identity_band.contains(&correlation) {
                continue;
            }
            let recovery = row["recovery"].as_f64().expect("recovery");
            let loss_exposure = 1.0 - recovery;
            let loss_cap = row["cap"].as_f64().expect("loss cap");
            let expected_loss = row["expected_loss"].as_f64().expect("independent loss");
            assert!(loss_cap <= loss_exposure);
            let recovery_scale = recovery / loss_exposure;
            let recovery_cap = loss_cap * recovery_scale;
            let expected_recovery = expected_loss * recovery_scale;

            // These are genuine complementary production caps. Below the
            // loss/recovery seam, recovered principal is uncapped and has
            // the analytic mean R*p. Above it, use the independent identity
            // min(R*K/N, cap*R/LGD) = (R/LGD)*min(LGD*K/N, cap).
            // This maps the independently integrated loss pin to recovery
            // without using production integration to generate its oracle.
            let lower_pair = pricer
                .homogeneous_capped_pair(
                    loss_cap,
                    1.0 - loss_cap,
                    count,
                    default_prob,
                    recovery,
                    correlation,
                )
                .expect("loss-binding complementary pair");
            let upper_pair = pricer
                .homogeneous_capped_pair(
                    1.0 - recovery_cap,
                    recovery_cap,
                    count,
                    default_prob,
                    recovery,
                    correlation,
                )
                .expect("recovery-binding complementary pair");
            for (label, actual, expected) in [
                ("lower loss", lower_pair.0, expected_loss),
                ("lower recovery", lower_pair.1, recovery * default_prob),
                ("upper loss", upper_pair.0, loss_exposure * default_prob),
                ("upper recovery", upper_pair.1, expected_recovery),
            ] {
                assert!(
                    (actual - expected).abs() < 2e-10,
                    "{label}: N={count}, PD={default_prob}, rho={correlation}, \
                     loss cap={loss_cap}: {actual:.15} vs {expected:.15}"
                );
            }
            compared += 1;
        }
        assert!(compared > 0, "no independent paired reference was checked");
    }
}

//! Copula selection, projected premium and protection schedules, discounting and
//! settlement for `CdsTranchePricer`.

use super::prepared::{PeriodTiming, PreparedProjection};
use super::pricer::{CdsTranchePricer, EffectiveStructure, ProjectedDiscountedRow};
use crate::cds_tranche::CdsTranche;
use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::units::BASIS_POINTS_PER_UNIT;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, InputError, Result};
use finstack_quant_models::correlation::{Copula, CopulaSpec, GaussianCopula};
use std::sync::Arc;

impl CdsTranchePricer {
    /// Return the copula instance constructed for this pricer.
    pub(super) fn copula(&self) -> &dyn Copula {
        self.copula.as_ref()
    }

    pub(super) fn default_threshold_for_copula(&self, default_prob: f64) -> Result<f64> {
        finstack_quant_core::validation::validate_f64_unit_interval(
            default_prob,
            "default_probability",
        )?;
        self.copula_spec.default_threshold(default_prob)
    }

    pub(super) fn conditional_default_prob_copula(
        &self,
        copula: &dyn Copula,
        default_threshold: f64,
        factor_realization: &[f64],
        correlation: f64,
    ) -> f64 {
        if default_threshold.is_infinite() && (0.0..=1.0).contains(&correlation) {
            return f64::from(default_threshold.is_sign_positive());
        }
        copula
            .conditional_default_prob(default_threshold, factor_realization, correlation)
            .clamp(0.0, 1.0)
    }
    /// Resolve the explicit dependence law and fit basis selected for this trade.
    ///
    /// # Arguments
    ///
    /// * `tranche` - Contract carrying the selected literal model or fitted df ID.
    /// * `market` - Snapshot providing the fitted law and its qualified tranche and correlation basis.
    pub fn for_tranche(tranche: &CdsTranche, market: &MarketContext) -> Result<Self> {
        let (copula, correlation) = tranche.copula.resolve(market, tranche)?;
        let mut pricer = Self::with_copula(copula)?;
        pricer.fixed_correlation = correlation;
        Ok(pricer)
    }

    /// Create a new one-factor Gaussian copula pricer.
    pub fn new() -> Self {
        Self {
            copula_spec: CopulaSpec::Gaussian,
            fixed_correlation: None,
            copula: Arc::new(GaussianCopula::new()),
            student_t_rules: Default::default(),
        }
    }

    /// Create a pricer with a validated copula specification.
    ///
    /// # Arguments
    ///
    /// * `copula_spec` - Copula model used for every valuation performed by
    ///   the pricer: Gaussian, Student-t (degrees of freedom in `(2, 1e8]`; typical
    ///   4-10 for CDX), random factor loading (loading volatility in
    ///   `[0, 0.5]`) or the global-plus-sector multi-factor copula.
    ///
    /// # Returns
    ///
    /// A pricer with an immutable validated copula.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when the Student-t
    /// degrees of freedom or the loading volatility are outside their
    /// documented ranges.
    pub fn with_copula(copula_spec: CopulaSpec) -> Result<Self> {
        let copula = copula_spec
            .build()
            .map_err(|error| Error::Validation(error.to_string()))?;
        Ok(Self {
            copula_spec,
            fixed_correlation: None,
            copula: Arc::from(copula),
            student_t_rules: Default::default(),
        })
    }

    /// Price on a single flat asset correlation for the specified copula.
    ///
    /// # Arguments
    ///
    /// * `copula_spec` - Dependence law used in both attachment and detachment loss legs.
    /// * `correlation` - Finite fixed asset correlation in [0, 1), shared by both legs.
    pub fn with_fixed_correlation(copula_spec: CopulaSpec, correlation: f64) -> Result<Self> {
        if !(0.0..1.0).contains(&correlation) {
            return Err(Error::Validation(
                "tranche correlation must be in [0,1)".into(),
            ));
        }
        let mut pricer = Self::with_copula(copula_spec)?;
        pricer.fixed_correlation = Some(correlation);
        Ok(pricer)
    }

    /// Price a CDS tranche using this pricer’s dependence model.
    ///
    /// # Arguments
    /// * `tranche` - The CDS tranche to price
    /// * `market` - Market data context containing curves and credit index data
    /// * `as_of` - Valuation date
    ///
    /// # Returns
    /// The present value of the tranche
    ///
    /// # Errors
    ///
    /// Returns an error for invalid trade or market data and when the factor
    /// integration cannot resolve a bounded expectation. Student-t partial
    /// tranche prices require the 32- and 64-point scale rules to recover each
    /// marginal PD and agree on the tranche payoff within its integration budget.
    ///
    /// # Settlement Convention
    ///
    /// The upfront specifies its own settlement date. Premium is accrued from
    /// the contractual schedule, including the running period at the valuation close.
    #[must_use = "pricing result should be used"]
    pub fn price_tranche(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<Money> {
        self.price_with_rows(tranche, market, as_of)
            .map(|(pv, _)| pv)
    }

    /// Produce the signed rows and the mark from the same loss projection.
    pub(super) fn price_with_rows(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<(Money, Vec<ProjectedDiscountedRow>)> {
        tranche.validate()?;
        if tranche.credit_events.iter().any(|event| event.date > as_of) {
            return Err(Error::Validation(
                "recognized tranche credit event follows valuation close".into(),
            ));
        }
        let discount = market.get_discounting(tranche.discount_curve_id.as_ref())?;
        let rows = self.project_discountable_rows(tranche, market, as_of)?;
        let pv = self.discount_projected_rows(&rows, discount.as_ref(), as_of)?;
        Ok((
            Money::from_model_value(pv, tranche.notional.currency())?,
            rows,
        ))
    }

    /// Build the projected premium/default schedule for the tranche.
    pub fn build_projected_schedule(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<CashFlowSchedule> {
        tranche.validate()?;
        if as_of >= tranche.maturity {
            return finstack_quant_cashflows::schedule_from_classified_flows(
                Vec::new(),
                tranche.day_count,
                finstack_quant_cashflows::ScheduleBuildOpts {
                    notional_hint: Some(tranche.notional),
                    meta: CashFlowMeta {
                        overnight_coupons: Vec::new(),
                        untracked_principal: false,
                        projected_fixings: Vec::new(),
                        representation:
                            finstack_quant_cashflows::builder::CashflowRepresentation::Projected,
                        calendar_ids: tranche
                            .calendar_id
                            .iter()
                            .map(ToString::to_string)
                            .collect(),
                        commitment: None,
                        issue_date: tranche.contractual_start_date(as_of),
                        maturity: Some(tranche.maturity),
                    },
                },
            );
        }
        let flows = self
            .project_coupon_rows(
                tranche,
                market,
                as_of,
                tranche.coupon_bp / BASIS_POINTS_PER_UNIT,
                false,
            )?
            .into_iter()
            .map(|row| row.cashflow)
            .collect();

        finstack_quant_cashflows::schedule_from_classified_flows(
            flows,
            tranche.day_count,
            finstack_quant_cashflows::ScheduleBuildOpts {
                notional_hint: Some(tranche.notional),
                meta: CashFlowMeta {
                    overnight_coupons: Vec::new(),
                    untracked_principal: false,
                    projected_fixings: Vec::new(),
                    representation:
                        finstack_quant_cashflows::builder::CashflowRepresentation::Projected,
                    calendar_ids: tranche
                        .calendar_id
                        .iter()
                        .map(ToString::to_string)
                        .collect(),
                    commitment: None,
                    issue_date: tranche.contractual_start_date(as_of),
                    maturity: Some(tranche.maturity),
                },
            },
        )
    }

    pub(super) fn project_discountable_rows(
        &self,
        tranche: &CdsTranche,
        market_ctx: &MarketContext,
        as_of: Date,
    ) -> Result<Vec<ProjectedDiscountedRow>> {
        self.project_coupon_rows(
            tranche,
            market_ctx,
            as_of,
            tranche.coupon_bp / BASIS_POINTS_PER_UNIT,
            false,
        )
    }

    pub(super) fn project_coupon_rows(
        &self,
        tranche: &CdsTranche,
        market_ctx: &MarketContext,
        as_of: Date,
        coupon: f64,
        include_tiny_premiums: bool,
    ) -> Result<Vec<ProjectedDiscountedRow>> {
        if tranche.fully_eroded() {
            return self.eroded_rows(tranche, as_of, coupon);
        }
        let inputs = self.prepare_projection_inputs(tranche, market_ctx, as_of)?;
        self.project_prepared_rows(
            &inputs,
            inputs.index.base_correlation_curve(),
            coupon,
            include_tiny_premiums,
        )
    }

    /// Discount projected rows on the DISCOUNT curve's own time axis,
    /// relative to `as_of` (`DF(as_of → t) = DF(0 → t) / DF(0 → as_of)`),
    /// mirroring the single-name CDS `df_asof_to` convention. This is exact
    /// regardless of the discount curve's base date or any day-count
    /// mismatch with the hazard curve.
    pub(super) fn discount_projected_rows(
        &self,
        rows: &[ProjectedDiscountedRow],
        discount_curve: &dyn Discounting,
        as_of: Date,
    ) -> Result<f64> {
        let mut pv = 0.0;
        for row in rows {
            let df = discount_curve.df_between_dates(as_of, row.discount_date(as_of))?;
            pv += row.cashflow.get_amount().amount() * df;
        }
        Ok(pv)
    }

    pub(crate) fn resolve_index(
        &self,
        tranche: &CdsTranche,
        market_ctx: &MarketContext,
    ) -> Result<Arc<finstack_quant_core::market_data::term_structures::CreditIndexData>> {
        let index_error = |error| match error {
            Error::Input(InputError::NotFound { id }) if id == tranche.credit_index_id.as_str() => {
                InputError::NotFound {
                    id: format!(
                        "Credit index '{id}' required for tranche '{}' pricing",
                        tranche.id
                    ),
                }
                .into()
            }
            other => other,
        };
        if self.fixed_correlation.is_some() {
            return market_ctx
                .get_credit_index(&tranche.credit_index_id)
                .map_err(index_error);
        }
        let index = market_ctx
            .get_tranche_index(
                &tranche.credit_index_id,
                tranche.series,
                tranche.index_version,
                tranche.maturity,
            )
            .map_err(index_error)?;
        if let Some(binding) = index
            .correlation_bindings()
            .iter()
            .find(|binding| binding.curve_id == *index.base_correlation_curve().id())
            && binding.copula_fingerprint
                != finstack_quant_core::canonical::content_hash(&self.copula_spec)?
        {
            return Err(Error::Validation(format!(
                "Tranche {} requests a different copula from the fit for {}",
                tranche.id, binding.curve_id,
            )));
        }
        Ok(index)
    }

    pub(super) fn prepare_projection_inputs(
        &self,
        tranche: &CdsTranche,
        market_ctx: &MarketContext,
        as_of: Date,
    ) -> Result<PreparedProjection> {
        if tranche.credit_events.iter().any(|event| event.date > as_of) {
            return Err(Error::Validation(
                "recognized tranche credit event follows valuation close".into(),
            ));
        }
        let index_data_arc = self.resolve_index(tranche, market_ctx)?;
        if as_of < tranche.maturity && index_data_arc.index_credit_curve().base_date() != as_of {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CDS tranche '{}' requires credit curve '{}' to be based on valuation date {}; got {}. Rebase the curve or provide a conditionally rebased credit index.",
                tranche.id,
                tranche.credit_index_id,
                as_of,
                index_data_arc.index_credit_curve().base_date()
            )));
        }
        if as_of < tranche.maturity
            && let Some(issuer_curves) = index_data_arc.issuer_credit_curves()
        {
            let exited = tranche.exited_issuers();
            for (issuer_id, curve) in issuer_curves {
                if !exited.contains(issuer_id.as_str()) && curve.base_date() != as_of {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "CDS tranche '{}' requires issuer credit curve '{}' to be based on valuation date {}; got {}. Rebase the curve or provide a conditionally rebased credit index.",
                        tranche.id,
                        issuer_id,
                        as_of,
                        curve.base_date()
                    )));
                }
            }
        }
        let periods: Vec<_> = self
            .generate_coupon_periods(tranche, as_of)?
            .into_iter()
            .filter(|period| period.payment_date >= as_of)
            .collect();
        let future_dates: Vec<_> = periods
            .iter()
            .map(|p| p.accrual_end)
            .filter(|date| *date > as_of)
            .collect();
        let losses = self.prepare_el_wd_curve(tranche, index_data_arc.as_ref(), &future_dates)?;
        let known_count = periods.iter().filter(|p| p.accrual_end <= as_of).count();
        let mut timing = Vec::with_capacity(periods.len());
        for period in &periods {
            let period_start = period.accrual_start;
            let protection_start = period_start.max(as_of).min(period.accrual_end);
            let prior_time = if protection_start <= as_of {
                0.0
            } else {
                self.years_from_base(index_data_arc.as_ref(), protection_start)?
            };
            let payment_time = if period.accrual_end <= as_of {
                0.0
            } else {
                self.years_from_base(index_data_arc.as_ref(), period.accrual_end)?
            };
            let remaining_accrual = tranche.day_count.year_fraction(
                protection_start,
                period.accrual_end,
                finstack_quant_core::dates::DayCountContext::default(),
            )?;

            // Survival-weighted mean within-period default fraction.
            //
            // A name that defaults at τ ∈ [t_{i-1}, t_i] pays accrued premium
            // only over [t_{i-1}, τ] and triggers the loss at τ. Both the
            // accrual-on-default adjustment (Item 5) and the mid-period
            // protection timing (Item 6) need E[(τ − t_{i-1}) / period | τ in
            // period]. Default timing is NOT uniform — it follows the index
            // hazard, so the survival-weighted mean is < 0.5 for a positive
            // hazard. `within_period_default_fraction` integrates the
            // piecewise-constant-hazard default density over the period,
            // which is the discrete-model analogue of the single-name CDS
            // pricer's analytic accrual-on-default integral. It degrades
            // gracefully to 0.5 (the uniform limit) when λΔ → 0.
            let default_fraction = self.within_period_default_fraction(
                index_data_arc.as_ref(),
                prior_time,
                payment_time,
            );

            timing.push(PeriodTiming {
                protection_start,
                remaining_accrual,
                default_fraction,
            });
        }
        Ok(PreparedProjection {
            tranche: tranche.clone(),
            index: index_data_arc,
            as_of,
            periods,
            timing,
            losses,
            known_count,
        })
    }

    /// Survival-weighted mean within-period default fraction.
    ///
    /// Returns `E[(τ − t₀) / (t₁ − t₀) | τ ∈ [t₀, t₁]]` where the default time
    /// `τ` is distributed according to the index credit curve. This is the
    /// fraction of the coupon period that a name defaulting inside the period
    /// is expected to have survived — used both to size the accrual-on-default
    /// premium reduction and to time the within-period loss for discounting.
    ///
    /// # Method
    ///
    /// Over `[t₀, t₁]` the index survival is approximated by a piecewise-
    /// constant hazard `λ = −ln(S(t₁)/S(t₀)) / (t₁ − t₀)`, exact for the
    /// hazard curves used here (piecewise-constant or log-linear survival).
    /// The default-time density is `f(t) ∝ −S'(t) = λ·S(t₀)·e^{−λ(t−t₀)}`, so
    ///
    /// ```text
    /// E[(τ−t₀)/Δ | τ∈period] = ( 1/λ − Δ·e^{−λΔ}/(1−e^{−λΔ}) ) / Δ
    /// ```
    ///
    /// which is the standard analytic accrual-on-default factor (consistent
    /// with the single-name CDS pricer's `accrual_on_default_isda_standard_model_cond`).
    /// It is bounded in `(0, 0.5]` for `λ ≥ 0` and tends to `0.5` — the
    /// uniform-default limit — as `λΔ → 0`.
    ///
    /// Degenerate inputs (non-positive period, non-finite or non-positive
    /// survival, `λ ≤ 0`) fall back to the `0.5` midpoint so the caller never
    /// sees a NaN or an out-of-range fraction.
    pub(super) fn within_period_default_fraction(
        &self,
        index_data: &finstack_quant_core::market_data::term_structures::CreditIndexData,
        t_start: f64,
        t_end: f64,
    ) -> f64 {
        const UNIFORM_MIDPOINT: f64 = 0.5;
        // `x` is a finite, strictly-positive number (NaN/∞/≤0 are rejected).
        // Used in place of negated `>` comparisons so the NaN handling is
        // explicit (and clippy-clean).
        let is_finite_positive = |x: f64| x.is_finite() && x > 0.0;

        let dt = t_end - t_start;
        if !is_finite_positive(dt) {
            return UNIFORM_MIDPOINT;
        }
        let curve = index_data.index_credit_curve();
        let Ok(s0) = curve.sp(t_start.max(0.0)) else {
            return UNIFORM_MIDPOINT;
        };
        let Ok(s1) = curve.sp(t_end) else {
            return UNIFORM_MIDPOINT;
        };
        // Need a genuine, ordered survival drop to define a hazard:
        // `s1 > s0` or NaN inputs all fall back to the uniform midpoint.
        let ordered_drop = is_finite_positive(s0) && is_finite_positive(s1) && s1 < s0;
        if !ordered_drop {
            return UNIFORM_MIDPOINT;
        }
        // Piecewise-constant hazard over the period.
        let lambda = -(s1 / s0).ln() / dt;
        if !is_finite_positive(lambda) {
            return UNIFORM_MIDPOINT;
        }
        let lambda_dt = lambda * dt;
        // Small-λΔ guard: the closed form is 0/0 as λΔ→0; the Taylor limit
        // is exactly 0.5, and for tiny λΔ the direct formula loses precision.
        if lambda_dt < 1e-8 {
            return UNIFORM_MIDPOINT;
        }
        let exp_neg = (-lambda_dt).exp();
        // E[τ−t₀] = 1/λ − Δ·e^{−λΔ}/(1−e^{−λΔ}); fraction = that / Δ.
        let mean_offset = (1.0 / lambda) - dt * exp_neg / (1.0 - exp_neg);
        let fraction = mean_offset / dt;
        // Analytically `fraction ∈ (0, 0.5)`; clamp to absorb fp residue.
        fraction.clamp(0.0, UNIFORM_MIDPOINT)
    }

    /// Calculate effective attachment/detachment points given realized
    /// defaults (losses AND recoveries).
    ///
    /// Recognized pool loss erodes tranches from the bottom, while realized
    /// recovered principal erodes them from the top. Both are dated original
    /// pool principal fractions and are independent of future recovery assumptions.
    ///
    /// Strikes are re-normalized to the surviving pool.
    ///
    /// # Invariants
    ///
    /// - Realized loss is in [0, 1]
    /// - Attachment <= Detachment (after percentage conversion)
    /// - Results are always in [0, 1]
    pub(super) fn calculate_effective_structure(&self, tranche: &CdsTranche) -> EffectiveStructure {
        let l = tranche.recognized_loss();
        let attach = tranche.attach_pct / 100.0;
        let detach = tranche.detach_pct / 100.0;

        // Debug assertions for invariants
        debug_assert!((0.0..=1.0).contains(&l), "realized_loss must be in [0, 1]");
        debug_assert!(attach <= detach, "attachment must not exceed detachment");
        debug_assert!(
            (0.0..=1.0).contains(&attach),
            "attachment must be in [0, 1]"
        );
        debug_assert!(
            (0.0..=1.0).contains(&detach),
            "detachment must be in [0, 1]"
        );

        let (defaulted, recovered) = self.realized_default_state(tranche);

        if defaulted >= 1.0 - 1e-9 {
            return EffectiveStructure {
                eff_attach: 0.0,
                eff_detach: 0.0,
                pool_factor: 0.0,
            };
        }

        let pool_factor = 1.0 - defaulted;

        // Bottom erosion by realized loss, top erosion by realized recovery.
        let eroded_top = 1.0 - recovered;
        let eff_attach = (attach.min(eroded_top) - l).max(0.0) / pool_factor;
        let eff_detach = (detach.min(eroded_top) - l).max(0.0) / pool_factor;

        let result = EffectiveStructure {
            eff_attach: eff_attach.clamp(0.0, 1.0),
            eff_detach: eff_detach.clamp(0.0, 1.0),
            pool_factor,
        };

        // Post-condition assertions
        debug_assert!(
            result.eff_attach <= result.eff_detach,
            "effective attach {} > effective detach {}",
            result.eff_attach,
            result.eff_detach
        );

        result
    }
}

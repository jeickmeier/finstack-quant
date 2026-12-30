//! Copula selection, projected premium and protection schedules, discounting and
//! settlement for `CdsTranchePricer`.

use super::prepared::{PeriodTiming, PreparedProjection};
use super::pricer::{CdsTranchePricer, ProjectedDiscountedRow};
use crate::cds_tranche::CdsTranche;
use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::elementary::{exp, expm1};
use finstack_quant_core::math::units::BASIS_POINTS_PER_UNIT;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, InputError, Result};
use finstack_quant_models::correlation::{ConditionalDefault, CopulaSpec, PreparedMarginal};
use std::sync::Arc;

impl CdsTranchePricer {
    #[cfg(test)]
    pub(super) fn copula(&self) -> finstack_quant_models::correlation::Copula {
        self.copula_spec.build().expect("validated copula")
    }

    pub(super) fn conditional_pd(
        &self,
        node: &ConditionalDefault,
        marginal: PreparedMarginal,
    ) -> Result<f64> {
        #[cfg(test)]
        if let Some(calls) = &self.conditional_pd_calls {
            calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        node.probability(marginal)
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
            #[cfg(test)]
            conditional_pd_calls: None,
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
    ///   `[0, 0.5]`) or the two-factor Gaussian copula with an explicit sector share.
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
        copula_spec
            .validate()
            .map_err(|error| Error::Validation(error.to_string()))?;
        Ok(Self {
            copula_spec,
            fixed_correlation: None,
            #[cfg(test)]
            conditional_pd_calls: None,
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
        if tranche.erosion()?.exhausted() {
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
            && let Some(issuer_curves) = index_data_arc.members()
        {
            let exited = tranche.exited_issuers();
            for (issuer_id, member) in issuer_curves {
                if member.weight == 0.0 {
                    continue;
                }
                let curve = &member.curve;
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
            let remaining_accrual = tranche.day_count.year_fraction(
                protection_start,
                period.accrual_end,
                finstack_quant_core::dates::DayCountContext::default(),
            )?;

            let default_fraction = self.within_period_default_fraction(
                index_data_arc.as_ref(),
                protection_start,
                period.accrual_end,
            )?;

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
    /// Approximate each period by its constant effective hazard, retaining the
    /// source curve's exact dated integral H = λΔ even after conditioning.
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
    /// A closed period has no remaining default exposure. The uniform limit
    /// is exact there and for zero intensity. Invalid source evaluations fail.
    pub(super) fn within_period_default_fraction(
        &self,
        index_data: &finstack_quant_core::market_data::term_structures::CreditIndexData,
        start: Date,
        end: Date,
    ) -> Result<f64> {
        if start == end {
            return Ok(0.5);
        }
        let h = index_data
            .index_credit_curve()
            .integrated_hazard_between_dates(start, end)?;
        // Conditional mean 1/H - 1/expm1(H). The Taylor branch avoids
        // cancellation and the negative exponent avoids overflow in the tail.
        if h < 0.01 {
            let h2 = h * h;
            return Ok(0.5 - h * (1.0 / 12.0 - h2 * (1.0 / 720.0 - h2 / 30240.0)));
        }
        Ok(h.recip() + exp(-h) / expm1(-h))
    }
}

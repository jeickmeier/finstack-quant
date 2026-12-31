//! Copula selection, projected premium and protection schedules, discounting and
//! settlement for `CdsTranchePricer`.

use super::prepared::{PreparedProjection, ProjectionDay};
use super::pricer::{CdsTranchePricer, ProjectedDiscountedRow};
use crate::cds_tranche::CdsTranche;
use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{
    CreditIndexData, TrancheCorrelationBinding,
};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::math::units::BASIS_POINTS_PER_UNIT;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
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
    pub fn gaussian() -> Self {
        Self {
            copula_spec: CopulaSpec::Gaussian,
            fixed_correlation: None,
            budget: None,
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
            budget: None,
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
    /// * `correlation` - Finite fixed asset correlation in [0, 1], shared by both legs.
    pub fn with_fixed_correlation(copula_spec: CopulaSpec, correlation: f64) -> Result<Self> {
        if !(0.0..=1.0).contains(&correlation) {
            return Err(Error::Validation(
                "tranche correlation must be in [0,1]".into(),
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
        self.qualified_projection(
            tranche,
            market,
            as_of,
            None,
            super::prepared::ProjectionPurpose::Price,
        )
        .map(|report| report.pv)
    }

    pub(crate) fn price_tranche_raw(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<f64> {
        tranche.validate_at(as_of)?;
        let rows = if as_of >= tranche.maturity || tranche.erosion()?.exhausted() {
            self.eroded_rows(tranche, as_of, tranche.coupon_bp / BASIS_POINTS_PER_UNIT)?
        } else {
            self.prepare_projection_inputs(tranche, market, as_of)?
                .raw_rows(&self.for_projection(tranche)?)?
        };
        self.discount_market_rows(tranche, &rows, market, as_of)
    }

    pub(super) fn discount_market_rows(
        &self,
        tranche: &CdsTranche,
        rows: &[ProjectedDiscountedRow],
        market: &MarketContext,
        as_of: Date,
    ) -> Result<f64> {
        if rows
            .iter()
            .any(|row| row.amount != 0.0 && row.cashflow.get_date() > as_of)
        {
            let discount = market.get_discounting(&tranche.discount_curve_id)?;
            return self.discount_projected_rows(rows, discount.as_ref(), as_of);
        }
        finstack_quant_core::math::summation::neumaier_sum(rows.iter().map(|row| row.amount))
    }

    /// Build the projected premium and protection schedule for the tranche.
    ///
    /// # Arguments
    /// * `tranche` - Credit terms, original notional and settlement elections.
    /// * `market` - Snapshot containing active marginal hazards and base correlation.
    /// * `as_of` - Valuation close used to select remaining signed payments.
    pub fn build_projected_schedule(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<CashFlowSchedule> {
        tranche.validate()?;
        let flows = self
            .project_coupon_rows(
                tranche,
                market,
                as_of,
                tranche.coupon_bp / BASIS_POINTS_PER_UNIT,
            )?
            .into_iter()
            .map(|row| row.cashflow)
            .collect();

        finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
            flows,
            None,
            CashFlowMeta {
                coupon_calculations: Vec::new(),
                retained_fixings: None,
                overnight_coupons: Vec::new(),
                projected_fixings: Vec::new(),
                representation:
                    finstack_quant_cashflows::builder::CashflowRepresentation::Projected,
                calendar_ids: tranche.calendar_ids(),
                commitment: None,
                issue_date: Some(tranche.first_accrual_day()?),
                maturity: Some(tranche.maturity),
            },
        )
    }

    /// Export all eligible signed payments with original component identities.
    ///
    /// # Arguments
    /// * `tranche` - Authored trade, coverage dates, claims and coupon terms.
    /// * `market_ctx` - Snapshot supplying the loss distribution for a live trade.
    /// * `as_of` - Civil valuation close. Same-day eligibility follows the contract.
    pub fn project_discountable_rows(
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
        )
    }

    pub(super) fn project_coupon_rows(
        &self,
        tranche: &CdsTranche,
        market_ctx: &MarketContext,
        as_of: Date,
        coupon: f64,
    ) -> Result<Vec<ProjectedDiscountedRow>> {
        tranche.validate_at(as_of)?;
        if as_of >= tranche.maturity || tranche.erosion()?.exhausted() {
            return self.eroded_rows(tranche, as_of, coupon);
        }
        let inputs = self.prepare_projection_inputs(tranche, market_ctx, as_of)?;
        self.project_prepared_rows(&inputs, inputs.index.base_correlation_curve(), coupon)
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
        let mut pv = NeumaierAccumulator::new();
        for row in rows {
            if row.amount == 0.0 {
                continue;
            }
            let date = row.discount_date(as_of);
            let df = if date == as_of {
                1.0
            } else {
                discount_curve.df_between_dates(as_of, date)?
            };
            if !(df.is_finite() && df > 0.0) {
                return Err(Error::Validation(format!(
                    "invalid tranche discount on {date}"
                )));
            }
            pv.add(row.amount * df)?;
        }
        pv.get_total()
    }

    pub(crate) fn resolve_index(
        &self,
        tranche: &CdsTranche,
        market_ctx: &MarketContext,
        as_of: Date,
    ) -> Result<Arc<CreditIndexData>> {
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
        if let crate::cds_tranche::TrancheCopula::FittedStudentT { fit_id } = &tranche.copula {
            let fit = market_ctx.get_student_t_fit(fit_id)?;
            let (law, fixed) = tranche.copula.resolve(market_ctx, tranche)?;
            if fit.base_date > as_of || self.copula_spec != law || self.fixed_correlation != fixed {
                return Err(Error::Validation(format!(
                    "Student-t fit {fit_id} does not match the valuation date or selected law"
                )));
            }
        }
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
        if self
            .selected_binding(&index, tranche, as_of, index.base_correlation_curve().id())?
            .is_none()
        {
            return Err(Error::Validation(format!(
                "Tranche {} has no dated binding for the selected copula and curve {}",
                tranche.id,
                index.base_correlation_curve().id(),
            )));
        }
        Ok(index)
    }

    pub(super) fn selected_binding<'a>(
        &self,
        index: &'a CreditIndexData,
        tranche: &CdsTranche,
        as_of: Date,
        source: &CurveId,
    ) -> Result<Option<&'a TrancheCorrelationBinding>> {
        let fingerprint = self.copula_spec.fingerprint()?;
        Ok(index.correlation_bindings().iter().find(|binding| {
            binding.series == tranche.series
                && binding.index_version == tranche.index_version
                && binding.maturity == tranche.maturity
                && binding.market_origin <= as_of
                && &binding.curve_id == source
                && binding.copula_fingerprint == fingerprint
        }))
    }

    pub(super) fn prepare_projection_inputs(
        &self,
        tranche: &CdsTranche,
        market_ctx: &MarketContext,
        as_of: Date,
    ) -> Result<PreparedProjection> {
        let index = self.resolve_index(tranche, market_ctx, as_of)?;
        self.prepare_on_index(tranche, index, as_of)
    }

    pub(super) fn prepare_on_index(
        &self,
        tranche: &CdsTranche,
        index_data_arc: Arc<finstack_quant_core::market_data::term_structures::CreditIndexData>,
        as_of: Date,
    ) -> Result<PreparedProjection> {
        if tranche.credit_events.iter().any(|event| event.date > as_of) {
            return Err(Error::Validation(
                "recognized tranche credit event follows valuation close".into(),
            ));
        }
        if as_of >= tranche.maturity || (tranche.maturity - as_of).whole_days() > 100_000 {
            return Err(Error::Validation(
                "active tranche must project between 1 and 100000 civil closes".into(),
            ));
        }
        let tomorrow = as_of.next_day().ok_or_else(|| {
            Error::Validation("unrepresentable tranche valuation boundary".into())
        })?;
        if tranche.first_covered_day > tomorrow {
            return Err(Error::Validation(
                "tranche forward-start coverage requires a separately qualified forward pool"
                    .into(),
            ));
        }
        let periods = tranche.coupon_periods()?;
        let mut days = Vec::new();
        for (i, period) in periods.iter().enumerate() {
            let start = period.get_accrual_start();
            let end = period.get_accrual_end();
            let mut day = start.max(tomorrow);
            if day >= end {
                continue;
            }
            let mut reconciled = NeumaierAccumulator::new();
            if day > start {
                reconciled.add(finstack_quant_cashflows::builder::period_accrual(
                    period, start, day,
                )?)?;
            }
            while day < end {
                let accrual = tranche.daily_accrual(period, day)?;
                reconciled.add(accrual)?;
                let payment = tranche.settlement.protection.payment(day)?;
                days.push(ProjectionDay {
                    date: day,
                    payment,
                    accrual,
                    period: i,
                });
                day = day.next_day().ok_or_else(|| {
                    Error::Validation("unrepresentable tranche accrual day".into())
                })?;
            }
            let full = period.get_accrual_year_fraction();
            if (reconciled.get_total()? - full).abs() > 16.0 * f64::EPSILON * full.abs() {
                return Err(Error::Validation(format!(
                    "tranche daily premium clock does not reconcile for {start}"
                )));
            }
        }
        if days.len() as i64 != (tranche.maturity - as_of).whole_days()
            || days.first().map(|d| d.date) != Some(tomorrow)
            || days.last().map(|d| d.date) != Some(tranche.maturity)
        {
            return Err(Error::Validation(
                "tranche schedule does not cover every live close".into(),
            ));
        }
        let future_dates = days.iter().map(|day| day.date).collect::<Vec<_>>();
        let losses =
            self.prepare_el_wd_curve(tranche, index_data_arc.as_ref(), as_of, &future_dates)?;
        Ok(PreparedProjection {
            tranche: tranche.clone(),
            index: index_data_arc,
            as_of,
            periods,
            days,
            losses,
        })
    }
}

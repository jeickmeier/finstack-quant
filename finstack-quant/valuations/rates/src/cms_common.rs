//! Reference-swap resolution and historical fixings shared by the CMS
//! instruments.
//!
//! A CMS fixing observes the par rate of a reference swap. [`CmsOption`],
//! [`CmsSwap`] and [`CmsSpreadOption`] all carry the same optional
//! convention overrides; [`CmsReferenceSwap`] resolves them once so the
//! Hagan, static-replication and spread pricers project the same swap.
//!
//! [`CmsOption`]: crate::cms_option::CmsOption
//! [`CmsSwap`]: crate::cms_swap::CmsSwap
//! [`CmsSpreadOption`]: crate::cms_spread_option::CmsSpreadOption
//! [`CmsReferenceSwap`]: crate::cms_common::CmsReferenceSwap

use crate::forward_swap_rate::{ForwardSwapRateInputs, calculate_forward_swap_rate};
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    Date, DateExt, DayCount, DayCountContext, StubKind, Tenor, calendar_by_id_strict,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::types::{CurveId, IndexId};

/// Whole months of a CMS reference-swap tenor.
///
/// # Arguments
///
/// * `tenor` - Tenor of the CMS reference swap (e.g. 10Y); must be month- or
///   year-based and non-zero.
/// * `label` - Wire path of the tenor field, quoted in the error message
///   (e.g. `CmsSwap cms_tenor`).
///
/// # Errors
///
/// Returns a validation error for a day- or week-based or zero tenor.
pub fn cms_tenor_months(tenor: Tenor, label: &str) -> Result<i32> {
    match tenor.months() {
        Some(months) if months > 0 => i32::try_from(months).map_err(|_| {
            finstack_quant_core::Error::Validation(format!("{label} ({tenor}) is too long"))
        }),
        _ => Err(finstack_quant_core::Error::Validation(format!(
            "{label} ({tenor}) must be a positive month- or year-based tenor"
        ))),
    }
}

/// Reference swap of a CMS fixing, with its leg conventions resolved.
///
/// Resolution order for every leg field is explicit override >
/// `index_id` > currency market convention. The USD CMS reference requires an
/// explicitly selected index: use `USD-SOFR-OIS` for SOFR or an explicit
/// legacy index for historical contracts. Omitting a USD index is an error.
#[derive(Debug, Clone, Copy)]
pub struct CmsReferenceSwap<'a> {
    /// Instrument label used in error messages (e.g. `CMS option 'ID'`).
    pub label: &'a str,
    /// Notional currency, selecting the market convention when no override is given.
    pub currency: Currency,
    /// Rate-index convention-registry key of the reference swap (e.g. `USD-SOFR-OIS`).
    pub index_id: Option<&'a IndexId>,
    /// Explicit fixed-leg payment frequency override.
    pub swap_fixed_frequency: Option<Tenor>,
    /// Explicit floating-leg payment frequency override.
    pub swap_float_frequency: Option<Tenor>,
    /// Explicit fixed-leg accrual day count override.
    pub swap_fixed_day_count: Option<DayCount>,
    /// Explicit floating-leg accrual day count override.
    pub swap_float_day_count: Option<DayCount>,
    /// Discount curve used for the reference-swap annuity.
    pub discount_curve_id: &'a CurveId,
    /// Projection curve for the reference-swap floating leg.
    pub forward_curve_id: &'a CurveId,
}

/// CMS fixings before the information date are required. On the information
/// date, only the exact benchmark's release authorizes the recorded rate.
pub(crate) fn cms_fixing_published(
    curves: &MarketContext,
    as_of: Date,
    fixing_date: Date,
    fixing_index_id: Option<&IndexId>,
) -> bool {
    let cutoff = curves.get_information_date(as_of);
    fixing_date < cutoff
        || (fixing_date == cutoff
            && fixing_index_id.is_some_and(|id| curves.get_fixing_published(id.as_str(), cutoff)))
}

impl CmsReferenceSwap<'_> {
    /// Prepare the raw reference-swap forward for an explicitly named fixing.
    /// A released observation stays in the selected exact history.
    pub(crate) fn projected_fixing(
        &self,
        market: &MarketContext,
        as_of: Date,
        fixing_date: Date,
        tenor: Tenor,
        fixing_id: Option<&IndexId>,
    ) -> Result<Option<finstack_quant_cashflows::fixings::ProjectedFixing>> {
        if cms_fixing_published(market, as_of, fixing_date, fixing_id) {
            return Ok(None);
        }
        let id = fixing_id.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "CMS roll requires an explicit fixing index".into(),
            )
        })?;
        let raw = self.settled_rate(market, as_of, fixing_date, tenor, Some(id))?;
        finstack_quant_cashflows::fixings::ProjectedFixing::new(
            id.as_str(),
            fixing_date,
            raw,
            as_of,
            self.forward_curve_id.as_str(),
        )
        .map(Some)
    }

    /// CMS rate a coupon settles on: the recorded fixing once it is observed,
    /// else the forward swap rate at `as_of`.
    ///
    /// The market's information date and benchmark release determine whether
    /// the coupon is observed, including when repricing on a later vintage.
    pub(crate) fn settled_rate(
        &self,
        curves: &MarketContext,
        as_of: Date,
        fixing_date: Date,
        tenor: Tenor,
        fixing_index_id: Option<&IndexId>,
    ) -> Result<f64> {
        if cms_fixing_published(curves, as_of, fixing_date, fixing_index_id) {
            return historical_cms_fixing(
                curves,
                fixing_index_id,
                self.forward_curve_id,
                self.index_id,
                fixing_date,
            );
        }
        let months = cms_tenor_months(tenor, self.label)?;
        Ok(self
            .forward_at_fixing(curves, as_of, fixing_date, months)?
            .1)
    }

    fn market_convention(
        &self,
    ) -> Result<&'static finstack_quant_valuations_core::market::conventions::RateIndexConventions>
    {
        use finstack_quant_valuations_core::market::conventions::ConventionRegistry;
        if let Some(index_id) = self.index_id {
            return ConventionRegistry::try_global()?.require_rate_index(index_id);
        }
        let id = match self.currency {
            Currency::USD => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{} requires explicit index_id for USD CMS (for example USD-SOFR-OIS or a legacy index)",
                    self.label
                )));
            }
            Currency::EUR => "EUR-ESTR-OIS",
            Currency::GBP => "GBP-SONIA-OIS",
            Currency::JPY => "JPY-TONAR-OIS",
            _ => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{} requires an explicit reference-swap convention for {}",
                    self.label, self.currency
                )));
            }
        };
        ConventionRegistry::try_global()?.require_rate_index(&IndexId::new(id))
    }

    /// Resolve the fixed-leg payment frequency from an explicit override or the canonical registry.
    ///
    /// # Errors
    ///
    /// Returns an error for unsupported currencies or invalid registry entries.
    pub fn resolved_fixed_frequency(&self) -> Result<Tenor> {
        match self.swap_fixed_frequency {
            Some(value) => Ok(value),
            None => Ok(self.market_convention()?.default_fixed_leg_frequency),
        }
    }

    /// Resolve the floating-leg payment frequency from an explicit override or the canonical registry.
    ///
    /// # Errors
    ///
    /// Returns an error for unsupported currencies or invalid registry entries.
    pub fn resolved_float_frequency(&self) -> Result<Tenor> {
        match self.swap_float_frequency {
            Some(value) => Ok(value),
            None => Ok(self.market_convention()?.default_payment_frequency),
        }
    }

    /// Resolve the fixed-leg accrual day count from an explicit override or the canonical registry.
    ///
    /// # Errors
    ///
    /// Returns an error for unsupported currencies or invalid registry entries.
    pub fn resolved_fixed_day_count(&self) -> Result<DayCount> {
        match self.swap_fixed_day_count {
            Some(value) => Ok(value),
            None => Ok(self.market_convention()?.default_fixed_leg_day_count),
        }
    }

    /// Resolve the floating-leg accrual day count from an explicit override or the canonical registry.
    ///
    /// # Errors
    ///
    /// Returns an error for unsupported currencies or invalid registry entries.
    pub fn resolved_float_day_count(&self) -> Result<DayCount> {
        match self.swap_float_day_count {
            Some(value) => Ok(value),
            None => Ok(self.market_convention()?.day_count),
        }
    }

    /// Fixed-leg payments per year on the resolved reference-swap convention.
    ///
    /// # Errors
    ///
    /// Returns an error when the fixed frequency cannot be resolved.
    pub fn payments_per_year(&self) -> Result<f64> {
        self.resolved_fixed_frequency()?.payments_per_year()
    }

    /// Effective date of the reference swap observed on `fixing_date`: the
    /// fixing shifted by the convention's reset lag on its calendar.
    ///
    /// # Arguments
    ///
    /// * `fixing_date` - CMS fixing (observation) date.
    ///
    /// # Errors
    ///
    /// Returns a validation error when the convention cannot be resolved, has
    /// no reference calendar, or the calendar is not registered.
    pub fn reference_swap_start(&self, fixing_date: Date) -> Result<Date> {
        let convention = self.market_convention()?;
        let calendar_id = &convention.market_calendar_id;
        let calendar = calendar_by_id_strict(calendar_id)?;
        fixing_date.add_business_days(convention.market_settlement_days, calendar)
    }

    /// Effective date and forward par rate of the reference swap fixing on
    /// `fixing_date`.
    ///
    /// The swap starts on [`Self::reference_swap_start`] (fixing date plus the
    /// market settlement lag) and runs `tenor_months` months.
    ///
    /// # Arguments
    ///
    /// * `market` - Market supplying the discount and projection curves.
    /// * `as_of` - Valuation date used for relative discount factors.
    /// * `fixing_date` - CMS fixing (observation) date.
    /// * `tenor_months` - Reference swap tenor in months, as returned by
    ///   [`cms_tenor_months`].
    ///
    /// # Errors
    ///
    /// Returns the errors of [`Self::reference_swap_start`] and
    /// [`Self::forward_rate_and_annuity`], or a date error when the swap end
    /// overflows.
    pub fn forward_at_fixing(
        &self,
        market: &MarketContext,
        as_of: Date,
        fixing_date: Date,
        tenor_months: i32,
    ) -> Result<(Date, f64)> {
        let swap_start = self.reference_swap_start(fixing_date)?;
        let swap_end = swap_start.add_months(tenor_months)?;
        let (forward_rate, _annuity) =
            self.forward_rate_and_annuity(market, as_of, swap_start, swap_end)?;
        Ok((swap_start, forward_rate))
    }

    /// Forward par swap rate and market annuity of the reference swap
    /// `[start, end]` on the resolved conventions.
    ///
    /// # Arguments
    ///
    /// * `market` - Market supplying the discount and projection curves.
    /// * `as_of` - Valuation date used for relative discount factors.
    /// * `start` - Effective date of the reference swap.
    /// * `end` - Maturity of the reference swap.
    ///
    /// # Errors
    ///
    /// Returns a validation error when the convention cannot be resolved, a
    /// curve is missing, the annuity is degenerate, or the projection curve
    /// tenor does not match the floating-leg frequency.
    pub fn forward_rate_and_annuity(
        &self,
        market: &MarketContext,
        as_of: Date,
        start: Date,
        end: Date,
    ) -> Result<(f64, f64)> {
        let convention = self.market_convention()?;
        let calendar_id = &convention.market_calendar_id;
        calculate_forward_swap_rate(ForwardSwapRateInputs {
            market,
            discount_curve_id: self.discount_curve_id,
            forward_curve_id: self.forward_curve_id,
            as_of,
            start,
            end,
            fixed_frequency: self.resolved_fixed_frequency()?,
            fixed_day_count: self.resolved_fixed_day_count()?,
            float_frequency: self.resolved_float_frequency()?,
            float_day_count: self.resolved_float_day_count()?,
            calendar_id,
            business_day_convention: convention.market_business_day_convention,
            stub: StubKind::ShortFront,
            end_of_month: start.end_of_month() == start && end.end_of_month() == end,
            payment_lag_days: convention.default_payment_lag_days,
            enforce_forward_tenor: convention.ois_compounding.is_none(),
        })
    }

    /// Dated fixed-leg cash schedule `[(alpha_j, u_j), ...]` for the resolved
    /// reference swap starting from `fixing_date`, where `alpha_j` is the
    /// contractual accrual fraction and `u_j` is ACT/365F years from reference
    /// swap start to the actual fixed payment date.
    ///
    /// Preserves stubs and payment lags for the dated flat-yield proxy.
    pub(crate) fn fixed_schedule_times(
        &self,
        fixing_date: Date,
        tenor_months: i32,
    ) -> Result<(Date, Vec<(f64, f64)>)> {
        let convention = self.market_convention()?;
        let start = self.reference_swap_start(fixing_date)?;
        let end = start.add_months(tenor_months)?;
        let periods = finstack_quant_cashflows::builder::build_periods(
            finstack_quant_cashflows::builder::BuildPeriodsParams {
                start,
                end,
                frequency: self.resolved_fixed_frequency()?,
                stub: StubKind::ShortFront,
                business_day_convention: convention.market_business_day_convention,
                calendar_id: Some(convention.market_calendar_id.as_str()),
                grid: if start.end_of_month() == start && end.end_of_month() == end {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                day_count: self.resolved_fixed_day_count()?,
                payment_lag_days: convention.default_payment_lag_days,
                end_is_termination_date: Some(true),
                fixing_calendar_id: None,
                reset_lag_days: None,
                adjust_accrual_dates: true,
            },
        )?;
        let mut schedule = Vec::with_capacity(periods.len());
        for period in &periods {
            let alpha = period.get_accrual_year_fraction();
            let u = signed_act365f_year_fraction(start, period.get_payment_date())?;
            schedule.push((alpha, u));
        }
        Ok((start, schedule))
    }
}

/// CMS instruments whose PV can be re-run with the convexity adjustment
/// scaled (0 = linear, 1 = full).
pub(crate) trait CmsConvexityPricing {
    /// Raw signed PV (in instrument currency units, without `Money` rounding)
    /// with the Hagan convexity adjustment multiplied by `convexity_scale`.
    fn pv_with_convexity_scale_raw(
        &self,
        market: &MarketContext,
        as_of: Date,
        convexity_scale: f64,
    ) -> Result<f64>;
}

/// Dollar value of the convexity adjustment: `PV(full) - PV(linear)`.
///
/// Only valid for the adjusted-forward approximation (`ModelKey::Black76`).
/// Returns `MetricNotApplicable` when the active pricing model is
/// `StaticReplication` or any other model so two distinct pricing laws are
/// never mixed.
pub(crate) struct ConvexityAdjustmentRiskCalculator<I>(pub(crate) std::marker::PhantomData<I>);

impl<I: CmsConvexityPricing + Send + Sync + 'static>
    finstack_quant_valuations_core::metrics::MetricCalculator
    for ConvexityAdjustmentRiskCalculator<I>
{
    fn calculate(
        &self,
        context: &mut finstack_quant_valuations_core::metrics::MetricContext,
    ) -> Result<f64> {
        use finstack_quant_valuations_core::pricer::ModelKey;
        if let Some(model) = context.pricing_model()
            && model != ModelKey::Black76
        {
            return Err(finstack_quant_core::Error::MetricNotApplicable {
                metric_id:
                    finstack_quant_valuations_core::metrics::MetricId::ConvexityAdjustmentRisk
                        .as_str()
                        .to_string(),
                instrument_type: context.instrument.key().to_string(),
            });
        }
        let inst: &I = context.instrument_as()?;
        let full_pv = inst.pv_with_convexity_scale_raw(&context.curves, context.as_of, 1.0)?;
        let linear_pv = inst.pv_with_convexity_scale_raw(&context.curves, context.as_of, 0.0)?;
        Ok(full_pv - linear_pv)
    }
}

/// Instrument metadata needed for four-corner rates-by-vol cross-gamma.
pub trait CmsCrossGammaTarget {
    /// Projection curve identifier driving the CMS forward swap rate.
    fn projection_curve_id(&self) -> &CurveId;
    /// Black swaption volatility surface identifier.
    fn vol_surface_id(&self) -> &CurveId;
    /// Whether at least one period remains live (unfixed and unpaid) as of `as_of`.
    fn has_live_option_period(&self, market: &MarketContext, as_of: Date) -> Result<bool>;
}

/// Four-corner central mixed derivative `d^2 PV / (dr_proj dsigma)` in native
/// currency per positive bp times `0.01` Black sigma.
///
/// Reprices the active model at all four corners `(r +/- dr, sigma +/- dsigma)`,
/// preserving any shared role of the bumped projection curve (for example,
/// single-curve discounting). Registered under [`MetricId::CrossGammaRatesVol`](finstack_quant_valuations_core::metrics::MetricId::CrossGammaRatesVol).
pub struct CrossGammaRatesVolCalculator<I>(pub std::marker::PhantomData<I>);

impl<I: CmsCrossGammaTarget + Send + Sync + 'static>
    finstack_quant_valuations_core::metrics::MetricCalculator for CrossGammaRatesVolCalculator<I>
{
    fn calculate(
        &self,
        context: &mut finstack_quant_valuations_core::metrics::MetricContext,
    ) -> Result<f64> {
        use finstack_quant_core::market_data::bumps::BumpSpec;
        use finstack_quant_valuations_core::metrics::{
            VOL_POINTS_PER_ABSOLUTE_VOL, bump_surface_vol_absolute, sensitivities::bump_config,
        };
        let as_of = context.as_of;
        let (forward_curve_id, vol_surface_id) = {
            let inst: &I = context.instrument_as()?;
            if !inst.has_live_option_period(&context.curves, as_of)? {
                return Ok(0.0);
            }
            (
                inst.projection_curve_id().clone(),
                inst.vol_surface_id().clone(),
            )
        };
        let cfg = bump_config::resolve(context)?;
        let rate_bump_bp = cfg.rate_bump_bp;
        let vol_bump = cfg.vol_bump_decimal;
        if !rate_bump_bp.is_finite() || rate_bump_bp <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "cross_gamma_rates_vol requires positive finite rate_bump_bp, got {rate_bump_bp}"
            )));
        }
        if !vol_bump.is_finite() || vol_bump <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "cross_gamma_rates_vol requires positive finite vol_bump_decimal, got {vol_bump}"
            )));
        }
        let target = context.curves.curve_target(&forward_curve_id)?;
        let curves_ru = context.curves.bump([target
            .clone()
            .into_bump(BumpSpec::parallel_bp(rate_bump_bp))])?;
        let curves_rd = context
            .curves
            .bump([target.into_bump(BumpSpec::parallel_bp(-rate_bump_bp))])?;
        let curves_uu = bump_surface_vol_absolute(&curves_ru, vol_surface_id.as_str(), vol_bump)?;
        let curves_ud = bump_surface_vol_absolute(&curves_ru, vol_surface_id.as_str(), -vol_bump)?;
        let curves_du = bump_surface_vol_absolute(&curves_rd, vol_surface_id.as_str(), vol_bump)?;
        let curves_dd = bump_surface_vol_absolute(&curves_rd, vol_surface_id.as_str(), -vol_bump)?;
        let pv_uu = context.reprice_raw(&curves_uu, as_of)?;
        let pv_ud = context.reprice_raw(&curves_ud, as_of)?;
        let pv_du = context.reprice_raw(&curves_du, as_of)?;
        let pv_dd = context.reprice_raw(&curves_dd, as_of)?;
        let vol_step = vol_bump * VOL_POINTS_PER_ABSOLUTE_VOL;
        let mixed = (pv_uu - pv_ud - pv_du + pv_dd) / (4.0 * rate_bump_bp * vol_step);
        if !mixed.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "cross_gamma_rates_vol produced a non-finite value".into(),
            ));
        }
        Ok(mixed)
    }
}

/// Dated flat-yield cash schedule evaluation for a CMS reference fixed leg.
///
/// With `q = 1 + r/m > 0`, `A_flat(r) = sum_j alpha_j * q^(-m * u_j)` and
/// `w(r) = q^(-m * delta) / A_flat(r)`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DatedFlatAnnuity {
    /// Natural log of `A_flat(r)`, evaluated without overflow or underflow.
    pub(crate) log_annuity: f64,
    /// Natural log of `w(r) = q^(-m * delta) / A_flat(r)`.
    pub(crate) log_weight: f64,
    /// Logarithmic derivative `l(r) = w'(r) / w(r) = m * (u_bar - delta) / (m + r)`.
    pub(crate) log_deriv: f64,
}

/// Evaluate the dated flat-yield annuity and payment-weight log ratio for an
/// arbitrary fixed-leg schedule `[(alpha_j, u_j), ...]` (stubs and lags
/// included) using scaled logarithms and ordered Neumaier summation.
///
/// # Arguments
///
/// * `rate` - Flat decimal par swap rate `r`; requires `1 + r / m > 0`.
/// * `m` - Positive finite compounding frequency (fixed payments per year).
/// * `schedule` - Non-empty slice of `(alpha_j, u_j)` pairs where `alpha_j` is
///   positive contractual accrual and `u_j` is finite ACT/365F time from
///   reference-swap start to the fixed payment date.
/// * `delay` - Signed ACT/365F years from reference-swap start to CMS payment.
///
/// # Errors
///
/// Returns a validation error if any input is non-finite, `m <= 0`,
/// `schedule` is empty, any `alpha_j <= 0`, or `1 + rate / m <= 0`.
pub(crate) fn dated_flat_annuity(
    rate: f64,
    m: f64,
    schedule: &[(f64, f64)],
    delay: f64,
) -> Result<DatedFlatAnnuity> {
    if !rate.is_finite() || !m.is_finite() || m <= 0.0 || !delay.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "dated_flat_annuity requires finite inputs and m > 0, got rate={rate}, m={m}, delay={delay}"
        )));
    }
    if schedule.is_empty() {
        return Err(finstack_quant_core::Error::Validation(
            "dated_flat_annuity requires a non-empty fixed-leg schedule".into(),
        ));
    }
    let x = rate / m;
    let q = 1.0 + x;
    if !q.is_finite() || q <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "dated_flat_annuity requires 1 + rate / m > 0, got rate={rate}, m={m}"
        )));
    }
    let ln_q = x.ln_1p();
    let mut max_exp = f64::NEG_INFINITY;
    for &(alpha, u) in schedule {
        if !alpha.is_finite() || alpha <= 0.0 || !u.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "dated_flat_annuity requires positive finite alpha and finite u, got ({alpha}, {u})"
            )));
        }
        let e = -m * u * ln_q;
        if !e.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "dated_flat_annuity exponent overflow".into(),
            ));
        }
        if e > max_exp {
            max_exp = e;
        }
    }
    let mut sum_scaled = finstack_quant_core::math::summation::NeumaierAccumulator::new();
    let mut sum_u_scaled = finstack_quant_core::math::summation::NeumaierAccumulator::new();
    for &(alpha, u) in schedule {
        let term = alpha * (-m * u * ln_q - max_exp).exp();
        sum_scaled.add(term)?;
        sum_u_scaled.add(term * u)?;
    }
    let total_scaled = sum_scaled.get_total()?;
    if !total_scaled.is_finite() || total_scaled <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "dated_flat_annuity produced non-positive annuity".into(),
        ));
    }
    let u_bar = sum_u_scaled.get_total()? / total_scaled;
    let log_annuity = max_exp + total_scaled.ln();
    let log_weight = -m * delay * ln_q - log_annuity;
    let log_deriv = m * (u_bar - delay) / (m + rate);
    if !log_annuity.is_finite() || !log_weight.is_finite() || !log_deriv.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "dated_flat_annuity produced non-finite output".into(),
        ));
    }
    Ok(DatedFlatAnnuity {
        log_annuity,
        log_weight,
        log_deriv,
    })
}

/// Dated flat-yield par annuity `A_flat(r) = sum_j alpha_j * (1 + r/m)^(-m * u_j)`.
///
/// # Arguments
///
/// * `rate` - Flat decimal par swap rate `r`; requires `1 + r / m > 0`.
/// * `m` - Positive finite compounding frequency (fixed payments per year).
/// * `schedule` - Non-empty slice of `(alpha_j, u_j)` pairs in decimal accrual
///   and ACT/365F years from reference-swap start to payment date.
///
/// # Errors
///
/// Returns a validation error if any input is invalid or the annuity overflows.
pub fn dated_par_annuity(rate: f64, m: f64, schedule: &[(f64, f64)]) -> Result<f64> {
    let val = dated_flat_annuity(rate, m, schedule, 0.0)?;
    let annuity = val.log_annuity.exp();
    if !annuity.is_finite() || annuity <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "dated_par_annuity result is not finite and positive".into(),
        ));
    }
    Ok(annuity)
}

/// Payment-measure weight ratio `h(r) = w(r) / w(ref_rate)` on a dated
/// flat-yield fixed-leg schedule, computed in log space for numerical stability.
///
/// # Arguments
///
/// * `rate` - Evaluation swap rate `r`; requires `1 + r / m > 0`.
/// * `ref_rate` - Normalization forward swap rate `F`; requires `1 + F / m > 0`.
/// * `m` - Positive finite compounding frequency (fixed payments per year).
/// * `schedule` - Non-empty slice of `(alpha_j, u_j)` pairs.
/// * `delay` - Signed ACT/365F years from reference-swap start to CMS payment.
///
/// # Errors
///
/// Returns a validation error if any input is invalid or the ratio is not
/// finite and positive.
pub fn dated_weight_ratio(
    rate: f64,
    ref_rate: f64,
    m: f64,
    schedule: &[(f64, f64)],
    delay: f64,
) -> Result<f64> {
    let num = dated_flat_annuity(rate, m, schedule, delay)?;
    let den = dated_flat_annuity(ref_rate, m, schedule, delay)?;
    let ratio = (num.log_weight - den.log_weight).exp();
    if !ratio.is_finite() || ratio <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "dated_weight_ratio is not finite and positive".into(),
        ));
    }
    Ok(ratio)
}

/// Regular-grid fixed-leg schedule `[(1/m, j/m) for j = 1..=round(tenor*m)]`
/// for callers without explicit dated payment dates.
pub(crate) fn regular_fixed_schedule(tenor_years: f64, m: f64) -> Result<Vec<(f64, f64)>> {
    if !tenor_years.is_finite() || tenor_years <= 0.0 || !m.is_finite() || m <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "regular_fixed_schedule requires positive finite tenor and m, got tenor={tenor_years}, m={m}"
        )));
    }
    let count_f = (tenor_years * m).round();
    if count_f < 1.0 || !count_f.is_finite() || count_f > 10_000.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "regular_fixed_schedule period count out of range: {count_f}"
        )));
    }
    let n = count_f as usize;
    let alpha = 1.0 / m;
    Ok((1..=n).map(|j| (alpha, j as f64 / m)).collect())
}

/// Closed-form par annuity of a bullet fixed-rate swap discounted at its own rate.
///
/// ```text
/// A_par(k) = (1 - (1 + k/m)^(-n·m)) / k      k != 0
/// A_par(0) = n                                (L'Hôpital limit)
/// ```
///
/// # Arguments
///
/// * `rate` - Flat discount/par rate `k` as a decimal.
/// * `tenor_years` - Swap tenor `n` in years.
/// * `m` - Fixed-leg payments per year (see [`Tenor::payments_per_year`]).
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] if any input is
/// non-finite, `m <= 0`, or `1 + rate / m <= 0`.
pub fn par_annuity(rate: f64, tenor_years: f64, m: f64) -> Result<f64> {
    if !rate.is_finite() || !tenor_years.is_finite() || !m.is_finite() || m <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "par_annuity requires finite inputs and positive payment frequency m, got rate={rate}, tenor={tenor_years}, m={m}"
        )));
    }
    let compounding_factor = 1.0 + rate / m;
    if compounding_factor <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "par_annuity requires 1 + rate / m > 0, got rate={rate}, m={m}"
        )));
    }
    let n = tenor_years * m;
    let x = rate / m;
    // Match `annuity_weight`: fourth-order series avoids cancellation and the
    // discontinuity of a hard cutoff near zero.
    if x.abs() < 1e-3 && (n * x).abs() < 1e-3 {
        let c1 = -(n + 1.0) / 2.0;
        let c2 = (n + 1.0) * (n + 2.0) / 6.0;
        let c3 = -(n + 1.0) * (n + 2.0) * (n + 3.0) / 24.0;
        let c4 = (n + 1.0) * (n + 2.0) * (n + 3.0) * (n + 4.0) / 120.0;
        return Ok(tenor_years * (1.0 + x * (c1 + x * (c2 + x * (c3 + x * c4)))));
    }
    let one_minus_discount = -(-n * x.ln_1p()).exp_m1();
    Ok(one_minus_discount / rate)
}

/// ACT/365F year fraction from `start` to `end`, signed when payment precedes swap start.
///
/// Hagan's payment delay is measured from reference-swap start to the coupon
/// payment. A floorlet paid on the fixing date can settle *before* a T+2 swap
/// start, so the delay is a small negative number rather than an invalid range.
///
/// # Arguments
///
/// * `start` - Reference-swap effective date.
/// * `end` - Coupon payment date; may precede `start`.
pub(crate) fn signed_act365f_year_fraction(start: Date, end: Date) -> Result<f64> {
    if end >= start {
        DayCount::Act365F.year_fraction(start, end, DayCountContext::default())
    } else {
        Ok(-DayCount::Act365F.year_fraction(end, start, DayCountContext::default())?)
    }
}

/// Value and first two rate derivatives of the payment-to-annuity mapping.
///
/// # Arguments
///
/// * `rate` - Decimal par swap rate, with `1 + rate / m` strictly positive.
/// * `tenor` - Positive reference-swap maturity in years.
/// * `m` - Positive fixed-leg payment frequency in payments per year.
/// * `delay` - Signed ACT/365F years from reference-swap start to coupon payment.
pub(crate) fn annuity_weight(rate: f64, tenor: f64, m: f64, delay: f64) -> (f64, f64, f64) {
    let n = tenor * m;
    let x = rate / m;
    // Series avoids cancellation in A, A' and A'' near zero. Keep fourth
    // order so the second derivative remains accurate across the branch.
    let (a, ap, app) = if x.abs() < 1e-3 && (n * x).abs() < 1e-3 {
        let c1 = -(n + 1.0) / 2.0;
        let c2 = (n + 1.0) * (n + 2.0) / 6.0;
        let c3 = -(n + 1.0) * (n + 2.0) * (n + 3.0) / 24.0;
        let c4 = (n + 1.0) * (n + 2.0) * (n + 3.0) * (n + 4.0) / 120.0;
        (
            tenor * (1.0 + x * (c1 + x * (c2 + x * (c3 + x * c4)))),
            tenor / m * (c1 + x * (2.0 * c2 + x * (3.0 * c3 + x * 4.0 * c4))),
            tenor / (m * m) * (2.0 * c2 + x * (6.0 * c3 + x * 12.0 * c4)),
        )
    } else {
        let q = (-n * x.ln_1p()).exp();
        let b = -(-n * x.ln_1p()).exp_m1();
        let bp = n * q / (m + rate);
        let bpp = -n * (n + 1.0) * q / (m + rate).powi(2);
        (
            b / rate,
            bp / rate - b / rate.powi(2),
            bpp / rate - 2.0 * bp / rate.powi(2) + 2.0 * b / rate.powi(3),
        )
    };
    let delta = m * delay;
    let weight = (-delta * x.ln_1p()).exp() / a;
    let log_prime = -delta / (m + rate) - ap / a;
    let log_second = delta / (m + rate).powi(2) - app / a + (ap / a).powi(2);
    (
        weight,
        weight * log_prime,
        weight * (log_prime.powi(2) + log_second),
    )
}

// Historical CMS (par swap rate) fixing lookups for seasoned CMS trades.
//
// Mirrors the cap/floor seasoned-fixing pattern: a coupon whose fixing date
// lies before the valuation date must be valued off the recorded fixing, not
// re-projected from the live curve (which produces phantom P&L every time
// the curve moves). CMS fixings are resolved exclusively through the explicitly
// configured benchmark `cms_fixing_index_id`.

/// Validate that a CMS fixing index identifier is well-formed and distinct
/// from the instrument's forward projection curve and underlying rate index.
///
/// # Arguments
///
/// * `cms_fixing_index_id` - Explicit benchmark CMS fixing identifier (without `FIXING:`).
/// * `forward_curve_id` - Projection curve ID used for forward swap estimation.
/// * `index_id` - Optional underlying rate-index convention identifier.
/// * `field_label` - Field name reported in validation errors.
///
/// # Errors
///
/// Returns a validation error when `cms_fixing_index_id` is blank, has leading
/// or trailing whitespace, includes the `"FIXING:"` prefix, or matches
/// `forward_curve_id` or `index_id`.
pub(crate) fn validate_cms_fixing_index_id(
    cms_fixing_index_id: &IndexId,
    forward_curve_id: &CurveId,
    index_id: Option<&IndexId>,
    field_label: &str,
) -> Result<()> {
    let raw = cms_fixing_index_id.as_str();
    if raw.is_empty() || raw.trim() != raw {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{field_label} must be nonempty and without leading or trailing whitespace, got {raw:?}"
        )));
    }
    if raw.starts_with("FIXING:") {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{field_label} must name a CMS benchmark index without the 'FIXING:' prefix, got {raw:?}"
        )));
    }
    if raw == forward_curve_id.as_str() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{field_label} ({raw}) must be distinct from forward_curve_id ({})",
            forward_curve_id.as_str()
        )));
    }
    if let Some(rate_index_id) = index_id
        && raw == rate_index_id.as_str()
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{field_label} ({raw}) must be distinct from index_id ({})",
            rate_index_id.as_str()
        )));
    }
    Ok(())
}

/// Look up the recorded CMS (par swap) rate fixed on `fixing_date`.
///
/// # Arguments
///
/// * `curves` - Market context supplying the historical fixing series.
/// * `cms_fixing_index_id` - Explicit CMS benchmark fixing identifier.
/// * `forward_curve_id` - Projection curve identifier for distinctness checking.
/// * `index_id` - Optional underlying rate-index identifier for distinctness checking.
/// * `fixing_date` - Historical fixing observation date.
///
/// # Errors
///
/// Returns a validation error when `cms_fixing_index_id` is omitted or invalid,
/// or when `FIXING:<cms_fixing_index_id>` is absent from `curves` or lacks an
/// exact observation on `fixing_date`. Seasoned CMS coupons must never silently
/// fall back to live-curve projection.
pub(crate) fn historical_cms_fixing(
    curves: &MarketContext,
    cms_fixing_index_id: Option<&IndexId>,
    forward_curve_id: &CurveId,
    index_id: Option<&IndexId>,
    fixing_date: Date,
) -> Result<f64> {
    let Some(fixing_id) = cms_fixing_index_id else {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Seasoned CMS coupon requires explicit cms_fixing_index_id for fixing date {}. \
             Fixed-but-unpaid CMS coupons must be valued off an explicit benchmark fixing series \
             FIXING:<cms_fixing_index_id>, not the live forward curve.",
            fixing_date
        )));
    };
    validate_cms_fixing_index_id(fixing_id, forward_curve_id, index_id, "cms_fixing_index_id")?;
    let series =
        finstack_quant_core::market_data::fixings::get_fixing_series(curves, fixing_id.as_str())?;
    finstack_quant_core::market_data::fixings::require_fixing_value_exact(
        Some(series),
        fixing_id.as_str(),
        fixing_date,
    )
}

#[cfg(test)]
mod cms_fixings_tests {
    use super::*;
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    use time::macros::date;

    #[test]
    fn missing_fixing_index_id_is_a_hard_error() {
        let ctx = MarketContext::new();
        let err = historical_cms_fixing(
            &ctx,
            None,
            &CurveId::new("USD-SOFR"),
            None,
            date!(2025 - 01 - 02),
        )
        .expect_err("omitted cms_fixing_index_id must error");
        assert!(err.to_string().contains("cms_fixing_index_id"), "{err}");
    }

    #[test]
    fn colliding_or_prefixed_fixing_index_id_errors() {
        let ctx = MarketContext::new();
        let err_fwd = historical_cms_fixing(
            &ctx,
            Some(&IndexId::new("USD-SOFR")),
            &CurveId::new("USD-SOFR"),
            Some(&IndexId::new("USD-SOFR-OIS")),
            date!(2025 - 01 - 02),
        )
        .expect_err("colliding with forward_curve_id must error");
        assert!(
            err_fwd.to_string().contains("forward_curve_id"),
            "{err_fwd}"
        );

        let err_idx = historical_cms_fixing(
            &ctx,
            Some(&IndexId::new("USD-SOFR-OIS")),
            &CurveId::new("USD-SOFR"),
            Some(&IndexId::new("USD-SOFR-OIS")),
            date!(2025 - 01 - 02),
        )
        .expect_err("colliding with index_id must error");
        assert!(err_idx.to_string().contains("index_id"), "{err_idx}");

        let err_prefix = historical_cms_fixing(
            &ctx,
            Some(&IndexId::new("FIXING:USD-SOFR-CMS-10Y")),
            &CurveId::new("USD-SOFR"),
            None,
            date!(2025 - 01 - 02),
        )
        .expect_err("FIXING:-prefixed ID must error");
        assert!(err_prefix.to_string().contains("FIXING:"), "{err_prefix}");
    }

    #[test]
    fn missing_series_is_a_hard_error() {
        let ctx = MarketContext::new();
        let fixing_id = IndexId::new("USD-SOFR-CMS-10Y");
        let err = historical_cms_fixing(
            &ctx,
            Some(&fixing_id),
            &CurveId::new("USD-SOFR"),
            Some(&IndexId::new("USD-SOFR-OIS")),
            date!(2025 - 01 - 02),
        )
        .expect_err("missing series must error");
        let msg = err.to_string();
        assert!(msg.contains("FIXING:USD-SOFR-CMS-10Y"), "{msg}");
    }

    #[test]
    fn exact_date_lookup_returns_recorded_rate() {
        let series = ScalarTimeSeries::new(
            "FIXING:USD-SOFR-CMS-10Y",
            vec![(date!(2025 - 01 - 02), 0.0412)],
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .expect("series");
        let ctx = MarketContext::new().insert_series(series);
        let fixing_id = IndexId::new("USD-SOFR-CMS-10Y");
        let rate = historical_cms_fixing(
            &ctx,
            Some(&fixing_id),
            &CurveId::new("USD-SOFR"),
            Some(&IndexId::new("USD-SOFR-OIS")),
            date!(2025 - 01 - 02),
        )
        .expect("fixing");
        assert!((rate - 0.0412).abs() < 1e-12);

        let err = historical_cms_fixing(
            &ctx,
            Some(&fixing_id),
            &CurveId::new("USD-SOFR"),
            Some(&IndexId::new("USD-SOFR-OIS")),
            date!(2025 - 01 - 03),
        )
        .expect_err("unobserved date must error");
        assert!(err.to_string().contains("2025-01-03"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn par_annuity_limit_and_formula() {
        assert_eq!(par_annuity(0.0, 10.0, 2.0).expect("zero rate"), 10.0);
        let a = par_annuity(0.05, 10.0, 2.0).expect("5% rate");
        // Twenty semiannual unit payments at 5%, in years.
        let expected = 7.794_581_142_823_394;
        assert!((a - expected).abs() < 1e-12);
        assert!(par_annuity(-2.0, 10.0, 2.0).is_err());
    }

    #[test]
    fn short_tenor_large_rate_uses_closed_form_not_series() {
        // Offline 50-digit Decimal references where |n * x| < 1e-3 but |x| >= 1e-3.
        let a_pos = par_annuity(0.9, 0.001, 1.0).expect("positive short tenor");
        assert!(
            (a_pos - 0.000_712_942_157_812_411).abs() < 1e-15,
            "par_annuity(0.9, 0.001, 1.0) = {a_pos}"
        );
        let a_neg = par_annuity(-0.5, 0.001, 1.0).expect("negative short tenor");
        assert!(
            (a_neg - 0.001_386_774_925_161_265).abs() < 1e-15,
            "par_annuity(-0.5, 0.001, 1.0) = {a_neg}"
        );

        let check_rel = |label: &str, actual: (f64, f64, f64), expected: (f64, f64, f64)| {
            for (comp, got, exp) in [
                ("w", actual.0, expected.0),
                ("w'", actual.1, expected.1),
                ("w''", actual.2, expected.2),
            ] {
                let rel = (got - exp).abs() / exp.abs();
                assert!(
                    rel < 1e-12,
                    "{label} {comp}: got {got}, expected {exp}, rel={rel}"
                );
            }
        };
        check_rel(
            "annuity_weight(0.9, 0.001, 1.0, 0.0)",
            annuity_weight(0.9, 0.001, 1.0, 0.0),
            (
                1_402.638_333_337_442_3,
                408.702_288_709_652_74,
                -64.296_052_773_029_23,
            ),
        );
        check_rel(
            "annuity_weight(0.9, 0.001, 1.0, 0.25)",
            annuity_weight(0.9, 0.001, 1.0, 0.25),
            (
                1_194.695_708_122_391_1,
                190.914_935_880_777_3,
                -42.953_497_261_944_25,
            ),
        );
    }

    fn registry_index(
        id: &str,
    ) -> &'static finstack_quant_valuations_core::market::conventions::RateIndexConventions {
        finstack_quant_valuations_core::market::conventions::ConventionRegistry::try_global()
            .expect("registry")
            .require_rate_index(&IndexId::new(id))
            .expect("registered index")
    }

    #[test]
    fn resolution_prefers_explicit_then_convention_then_currency() {
        let disc = CurveId::new("EUR-OIS");
        let base = CmsReferenceSwap {
            label: "test",
            currency: Currency::EUR,
            index_id: None,
            swap_fixed_frequency: None,
            swap_float_frequency: None,
            swap_fixed_day_count: None,
            swap_float_day_count: None,
            discount_curve_id: &disc,
            forward_curve_id: &disc,
        };
        assert_eq!(
            base.resolved_fixed_frequency().expect("registry"),
            registry_index("EUR-ESTR-OIS").default_fixed_leg_frequency
        );
        // An explicit registry index selects conventions the currency default
        // cannot reach (CHF had no CMS reference swap before `index_id`).
        let saron = IndexId::new("CHF-SARON-OIS");
        let chf = CmsReferenceSwap {
            currency: Currency::CHF,
            index_id: Some(&saron),
            ..base
        };
        assert_eq!(
            chf.resolved_fixed_day_count().expect("registry"),
            registry_index("CHF-SARON-OIS").default_fixed_leg_day_count
        );
        let explicit = CmsReferenceSwap {
            swap_fixed_frequency: Some(Tenor::quarterly()),
            ..base
        };
        assert_eq!(
            explicit.resolved_fixed_frequency().expect("registry"),
            Tenor::quarterly()
        );
        let usd = CmsReferenceSwap {
            currency: Currency::USD,
            ..base
        };
        assert!(usd.resolved_fixed_frequency().is_err());
        let sofr = IndexId::new("USD-SOFR-OIS");
        let explicit_sofr = CmsReferenceSwap {
            index_id: Some(&sofr),
            ..usd
        };
        assert_eq!(
            explicit_sofr.resolved_fixed_frequency().expect("SOFR"),
            Tenor::annual()
        );
        let libor = IndexId::new("USD-LIBOR-3M");
        let explicit_legacy = CmsReferenceSwap {
            index_id: Some(&libor),
            ..usd
        };
        assert_eq!(
            explicit_legacy.resolved_fixed_frequency().expect("legacy"),
            Tenor::semi_annual()
        );
        assert_eq!(
            explicit_legacy.resolved_fixed_day_count().expect("legacy"),
            DayCount::Thirty360
        );
    }

    #[test]
    fn signed_act365f_year_fraction_is_negative_when_payment_precedes_start() {
        let start = Date::from_calendar_date(2027, time::Month::May, 20).expect("date");
        let payment = Date::from_calendar_date(2027, time::Month::May, 18).expect("date");
        let delay = signed_act365f_year_fraction(start, payment).expect("delay");
        assert!(delay < 0.0);
        let forward = signed_act365f_year_fraction(payment, start).expect("forward");
        assert!((delay + forward).abs() < 1e-18);
    }

    #[test]
    fn dated_flat_annuity_matches_rec11_regular_negative_delay_and_stub_references() {
        // Rec 11 independent review evidence:
        // Regular 10Y semiannual, F=0.04, sigma_ATM=0.20, T=2.0.
        let reg = regular_fixed_schedule(10.0, 2.0).expect("regular schedule");
        let a_reg = dated_par_annuity(0.04, 2.0, &reg).expect("regular annuity");
        assert!((a_reg - 8.175_716_672_299).abs() < 1e-12, "a_reg={a_reg}");

        let w_pos_delay = dated_flat_annuity(0.04, 2.0, &reg, 0.25).expect("delay 0.25");
        let ca_pos = w_pos_delay.log_deriv * 0.04_f64.powi(2) * 0.20_f64.powi(2) * 2.0;
        assert!(
            (ca_pos * 1e4 - 5.862_451_372_367).abs() < 1e-9,
            "ca_pos bp={}",
            ca_pos * 1e4
        );

        let w_neg_delay = dated_flat_annuity(0.04, 2.0, &reg, -2.0 / 365.0).expect("delay -2/365");
        let ca_neg = w_neg_delay.log_deriv * 0.04_f64.powi(2) * 0.20_f64.powi(2) * 2.0;
        assert!(
            (ca_neg * 1e4 - 6.183_053_037_690).abs() < 1e-9,
            "ca_neg bp={}",
            ca_neg * 1e4
        );

        let w_long_delay = dated_flat_annuity(0.04, 2.0, &reg, 20.0).expect("delay 20");
        assert!(w_long_delay.log_deriv < 0.0);

        // Stub schedule: accruals [0.25, 0.5, 0.5], payment times [0.25, 0.75, 1.25], delay 0.25.
        let stub = vec![(0.25, 0.25), (0.5, 0.75), (0.5, 1.25)];
        let a_stub = dated_par_annuity(0.04, 2.0, &stub).expect("stub annuity");
        assert!(
            (a_stub - 1.208_752_781_944).abs() < 1e-12,
            "a_stub={a_stub}"
        );
        let w_stub = dated_flat_annuity(0.04, 2.0, &stub, 0.25).expect("stub weight");
        let ca_stub = w_stub.log_deriv * 0.04_f64.powi(2) * 0.20_f64.powi(2) * 2.0;
        assert!(
            (ca_stub * 1e4 - 0.745_965_656_556).abs() < 1e-9,
            "ca_stub bp={}",
            ca_stub * 1e4
        );

        // Zero-yield limit is exact sum of accruals.
        let a_zero = dated_par_annuity(0.0, 2.0, &stub).expect("zero yield");
        assert_eq!(a_zero, 1.25);

        // Weight ratio at reference rate is exact 1.0.
        assert_eq!(
            dated_weight_ratio(0.04, 0.04, 2.0, &stub, 0.25).expect("unit ratio"),
            1.0
        );
    }

    #[test]
    fn cross_gamma_rates_vol_calculator_evaluates_four_matched_corners() {
        use finstack_quant_core::market_data::surfaces::{
            VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
        };
        use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
        use finstack_quant_valuations_core::instruments::Instrument;
        use finstack_quant_valuations_core::metrics::MetricContext;
        use std::sync::Arc;

        let as_of = Date::from_calendar_date(2025, time::Month::January, 1).expect("date");
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([
                (0.0, 1.0),
                (1.0, 0.970_445_533_548_508_2),
                (5.0, 0.860_707_976_425_057_8),
                (10.0, 0.740_818_220_681_717_9),
                (30.0, 0.406_569_659_740_599_1),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("disc");
        let fwd = ForwardCurve::flat("USD-LIBOR-3M", as_of, 0.035, DayCount::Act365F).expect("fwd");
        let mut vb = VolSurface::builder("USD-CMS10Y-VOL")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.001, 1.0, 5.0, 10.0, 20.0])
            .secondary_values(&[0.01, 0.02, 0.03, 0.04, 0.05]);
        for _ in 0..5 {
            vb = vb.row(&[0.20; 5]);
        }
        let market = Arc::new(
            MarketContext::new()
                .insert(disc)
                .expect("disc")
                .insert(fwd)
                .expect("fwd")
                .insert_surface(vb.build().expect("vol")),
        );
        let inst: Arc<dyn Instrument> =
            Arc::new(crate::cms_option::CmsOption::example().expect("example"));
        let base_value = inst.value(&market, as_of).expect("base");
        let mut ctx = MetricContext::new(
            inst,
            market,
            as_of,
            base_value,
            MetricContext::default_config(),
        );
        let val = crate::RATES
            .metrics()
            .compute(
                &[finstack_quant_valuations_core::metrics::MetricId::CrossGammaRatesVol],
                &mut ctx,
            )
            .expect("cross gamma rates vol via registry")
            [&finstack_quant_valuations_core::metrics::MetricId::CrossGammaRatesVol];
        // Offline 4-corner central FD reference (USD per +1 bp x 0.01 Black sigma):
        // matches CMS option Vanna scaled by 1e-4 bp/decimal.
        let expected = -2.112_908_416_f64;
        assert!(
            (val - expected).abs() < 1e-4 * expected.abs(),
            "got {val} vs offline reference {expected}"
        );
        assert!(crate::RATES.metrics().is_applicable(
            &finstack_quant_valuations_core::metrics::MetricId::CrossGammaRatesVol,
            finstack_quant_valuations_core::pricer::InstrumentType::CmsSwap,
        ));
    }
}

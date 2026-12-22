//! Contractual coupon of a loan facility or note: fixed all-in rate or floating index plus spread.

use super::coupon::FloatingRateSpec;
use finstack_quant_core::dates::Date;
use finstack_quant_core::types::Rate;

/// Contractual coupon of a loan facility or note: a fixed all-in rate or a
/// floating index plus spread.
///
/// Shared by the valuations term loan, revolving credit facility, asset-backed
/// facility and structured-credit tranche coupons.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_cashflows::builder::RateSpec;
///
/// let fixed = RateSpec::Fixed { rate: 0.06 }; // 6% all-in
/// assert!(matches!(fixed, RateSpec::Fixed { .. }));
/// ```
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[allow(clippy::large_enum_variant)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum RateSpec {
    /// Fixed all-in annual rate.
    Fixed {
        /// Annual rate as a decimal (`0.06` = 6%).
        rate: f64,
    },
    /// Floating index plus spread, with the canonical floor, cap, gearing and
    /// reset conventions of [`FloatingRateSpec`].
    ///
    /// Single-observation term coupons share the builder's benchmark projection
    /// and fixing selection; without a fixing calendar they count weekdays.
    Floating(FloatingRateSpec),
}

impl RateSpec {
    /// Fixed-rate spec from a typed rate.
    ///
    /// # Arguments
    ///
    /// * `rate` - All-in annual rate; stored as its decimal value.
    pub fn fixed_rate(rate: Rate) -> Self {
        Self::Fixed {
            rate: rate.as_decimal(),
        }
    }

    /// Contractual rate for an explicit accrual period, as a decimal.
    ///
    /// The selected snapshot supplies eligible exact-date fixings. Pending
    /// term observations project over their own index value dates and basis.
    /// Overnight coupons require the schedule-based observation engine.
    ///
    /// # Arguments
    ///
    /// * `accrual_start` - Start of the coupon. The fixing lag and registered benchmark
    ///   business-day convention determine its observation date.
    /// * `accrual_end` - Exclusive end of the full contractual coupon period.
    /// * `accrual_year_fraction` - Positive finite contractual coupon accrual,
    ///   used by an explicitly variable-term custom index.
    /// * `as_of` - Valuation date separating observed fixings from projections. A
    ///   market whose fixings are declared complete through a later date
    ///   (`MarketContext::with_fixings_known_through`) moves that cutoff there.
    /// * `market` - Market holding the forward curve and fixings.
    ///
    /// # Errors
    ///
    /// Returns an error if a fixed rate is not finite, `reset_lag_days` is
    /// negative, an overnight `compounding` method is set, `index_id` is a
    /// registered overnight index, `index_tenor`
    /// disagrees with the benchmark or projection curve tenor, the
    /// fixing calendar is unknown, a required observation in a supplied fixing
    /// series is missing, or curve projection fails.
    pub fn rate_for_period(
        &self,
        accrual_start: Date,
        accrual_end: Date,
        accrual_year_fraction: f64,
        as_of: Date,
        market: &finstack_quant_core::market_data::context::MarketContext,
    ) -> finstack_quant_core::Result<f64> {
        match self {
            Self::Fixed { rate } => {
                if !rate.is_finite() {
                    return Err(finstack_quant_core::Error::Validation(
                        "fixed rate must be finite".into(),
                    ));
                }
                Ok(*rate)
            }
            Self::Floating(spec) => {
                require_term_coupon(spec, "rate_for_period")?;
                let params = crate::builder::FloatingRateParams::try_from(spec)?;
                let calendar_id = spec.get_fixing_calendar_id()?;
                let calendar = finstack_quant_core::dates::calendar_by_id_strict(calendar_id)?;
                let reset_date = crate::builder::term_reset_date(
                    spec.index_id.as_str(),
                    accrual_start,
                    spec.reset_lag_days,
                    None,
                    Some(calendar_id),
                )?;
                let index_id = spec.index_id.as_str();
                let cutoff = crate::builder::rate_helpers::fixing_cutoff(market, as_of);
                let fixings = market
                    .get_series(finstack_quant_core::market_data::fixings::fixing_series_id(
                        index_id,
                    ))
                    .ok();
                let publication = crate::builder::rate_publication_date(index_id, reset_date)?;
                let observed = crate::builder::observed_published_fixing(
                    reset_date,
                    publication,
                    fixings,
                    index_id,
                    cutoff,
                    market.get_fixing_published(index_id, cutoff),
                )?;
                let raw = match observed {
                    Some(rate) => rate,
                    None => {
                        let curve = market.get_forward(spec.forward_curve_id.as_str())?;
                        crate::builder::index_conventions::validate_projection_tenor(
                            spec.index_id.as_str(),
                            spec.index_tenor,
                            curve.as_ref(),
                        )?;
                        let (start, end, alpha) =
                            crate::builder::index_conventions::term_index_interval(
                                spec.index_id.as_str(),
                                spec.index_tenor,
                                spec.index_day_count,
                                reset_date,
                                (accrual_start, accrual_end, accrual_year_fraction),
                                calendar,
                            )?;
                        crate::builder::project_index_rate(curve.as_ref(), start, end, alpha)?
                    }
                };
                Ok(crate::builder::calculate_floating_rate(raw, &params))
            }
        }
    }

    /// Project the raw benchmark fixing for one term-rate accrual period, if
    /// the reset is not already observed as a published fixing at `as_of`.
    ///
    /// # Arguments
    ///
    /// * `accrual_start` - Accrual period start date determining the fixing date.
    /// * `accrual_end` - Accrual period end date used when the index interval falls back to the period.
    /// * `accrual_year_fraction` - Year fraction of the accrual period.
    /// * `as_of` - Opening valuation date defining the fixing publication cutoff. A
    ///   market whose fixings are declared complete through a later date
    ///   (`MarketContext::with_fixings_known_through`) moves that cutoff there.
    /// * `market` - Market context supplying historical fixing series and the forward curve.
    ///
    /// # Returns
    ///
    /// `Some(ProjectedFixing)` for a floating term-rate reset projected from the
    /// forward curve, or `None` for fixed rates or resets already observed at `as_of`.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the reset lag is negative, the coupon is
    /// overnight (by `compounding` method or registered index), or index
    /// metadata or curve lookup fails.
    pub fn projected_fixing_for_period(
        &self,
        accrual_start: Date,
        accrual_end: Date,
        accrual_year_fraction: f64,
        as_of: Date,
        market: &finstack_quant_core::market_data::context::MarketContext,
    ) -> finstack_quant_core::Result<Option<crate::fixings::ProjectedFixing>> {
        let Self::Floating(spec) = self else {
            return Ok(None);
        };
        require_term_coupon(spec, "projected_fixing_for_period")?;
        let calendar_id = spec.get_fixing_calendar_id()?;
        let calendar = finstack_quant_core::dates::calendar_by_id_strict(calendar_id)?;
        let reset_date = crate::builder::term_reset_date(
            spec.index_id.as_str(),
            accrual_start,
            spec.reset_lag_days,
            None,
            Some(calendar_id),
        )?;
        let index_id = spec.index_id.as_str();
        let cutoff = crate::builder::rate_helpers::fixing_cutoff(market, as_of);
        let series_id = finstack_quant_core::market_data::fixings::fixing_series_id(index_id);
        let fixings = market.get_series(&series_id).ok();
        let publication = crate::builder::rate_publication_date(index_id, reset_date)?;
        let observed = crate::builder::observed_published_fixing(
            reset_date,
            publication,
            fixings,
            index_id,
            cutoff,
            market.get_fixing_published(index_id, cutoff),
        )?;
        if observed.is_some() {
            return Ok(None);
        }
        let curve = market.get_forward(spec.forward_curve_id.as_str())?;
        crate::builder::index_conventions::validate_projection_tenor(
            index_id,
            spec.index_tenor,
            curve.as_ref(),
        )?;
        let (start, end, alpha) = crate::builder::index_conventions::term_index_interval(
            index_id,
            spec.index_tenor,
            spec.index_day_count,
            reset_date,
            (accrual_start, accrual_end, accrual_year_fraction),
            calendar,
        )?;
        let raw = crate::builder::project_index_rate(curve.as_ref(), start, end, alpha)?;
        Ok(Some(crate::fixings::ProjectedFixing {
            series_id,
            date: reset_date,
            value: Some(raw),
        }))
    }
}

/// One period rate reads one term fixing. An overnight coupon needs the daily
/// observation schedule, whether its method or its registered index says so.
fn require_term_coupon(
    spec: &FloatingRateSpec,
    operation: &str,
) -> finstack_quant_core::Result<()> {
    if spec.reset_lag_days < 0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "reset_lag_days must be non-negative; got {}",
            spec.reset_lag_days
        )));
    }
    if let Some(compounding) = spec.compounding.filter(|c| c.is_overnight()) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "RateSpec::{operation} supports only term-rate coupons \
             (`compounding` unset or `Simple`); got {compounding:?}"
        )));
    }
    let index_id = spec.index_id.as_str();
    if crate::builder::index_conventions::is_overnight_index(index_id)? {
        return Err(finstack_quant_core::Error::Validation(format!(
            "RateSpec::{operation} supports only term-rate coupons; \
             {index_id} is an overnight index that fixes daily"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::{FloatingLegCompounding, FloatingRateSpec};
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_core::types::CurveId;
    use rust_decimal::Decimal;
    use time::Month;

    #[test]
    fn past_coupon_uses_the_contractual_index_after_projection_curve_replacement() {
        use finstack_quant_core::market_data::scalars::{
            ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
        };
        let start = Date::from_calendar_date(2025, Month::January, 2).expect("reset");
        let end = Date::from_calendar_date(2025, Month::April, 2).expect("payment");
        let observed = |index, rate| {
            ScalarTimeSeries::new(
                index,
                vec![(start, rate)],
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .expect("observed series")
        };
        let proxy_only = MarketContext::new().insert_series(observed("FIXING:PROXY", 0.05));
        let market = proxy_only
            .clone()
            .insert_series(observed("FIXING:EUR-EURIBOR-3M", 0.04));
        let mut spec = FloatingRateSpec::euribor_3m(Decimal::ZERO);
        spec.index_id = "EUR-EURIBOR-3M".into();
        spec.reset_lag_days = 0;
        for projection in ["EUR-EURIBOR-3M", "PROXY"] {
            spec.forward_curve_id = projection.into();
            let coupon = RateSpec::Floating(spec.clone());
            let rate = coupon
                .rate_for_period(start, end, 0.25, end, &market)
                .expect("historical rate");
            assert_eq!(rate, 0.04);
            assert!(
                coupon
                    .rate_for_period(start, end, 0.25, end, &proxy_only)
                    .is_err()
            );
        }
    }

    #[test]
    fn try_rate_for_period_validates_inputs_and_enforces_reset_date_cutoff() {
        let base = Date::from_calendar_date(2025, Month::April, 4).expect("valid date");
        let start = Date::from_calendar_date(2025, Month::April, 7).expect("valid date");
        let end = Date::from_calendar_date(2025, Month::July, 7).expect("valid date");
        let fwd = ForwardCurve::from_zero_rates(
            "USD-SOFR-3M",
            base,
            &[(0.0, 0.03), (0.25, 0.05), (1.0, 0.08)],
            finstack_quant_core::math::Compounding::Continuous,
            DayCount::Act360,
            finstack_quant_core::math::interp::InterpStyle::LogLinear,
            finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
        )
        .expect("valid curve");
        // Offline Decimal log-linear discount factors on ACT/360 days
        // 5 and 96 (Apr 9 / Jul 9). Allow binary interpolation rounding.
        let expected_proj = 0.05298910562779234;
        let market = MarketContext::new()
            .insert(fwd)
            .expect("insert market curve");

        assert!(
            RateSpec::Fixed { rate: f64::NAN }
                .rate_for_period(start, end, 0.25, base, &market)
                .is_err()
        );

        let base_float = FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: CurveId::new("USD-SOFR-3M"),
            spread_bp: Decimal::ZERO,
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            index_cap_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            overnight_index_constraints: Default::default(),
            reset_frequency: Tenor::quarterly(),
            index_tenor: None,
            reset_lag_days: 2,
            fixing_calendar_id: None,
            compounding: None,
            overnight_basis: None,
            index_day_count: None,
        };

        let mut neg_lag = base_float.clone();
        neg_lag.reset_lag_days = -2;
        assert!(
            RateSpec::Floating(neg_lag)
                .rate_for_period(start, end, 0.25, base, &market)
                .is_err()
        );

        let mut compounded = base_float.clone();
        compounded.compounding =
            Some(FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 });
        assert!(
            RateSpec::Floating(compounded)
                .rate_for_period(start, end, 0.25, base, &market)
                .is_err()
        );

        let mut zero_lag = base_float.clone();
        zero_lag.reset_lag_days = 0;

        // The two-day lag moves publication before the valuation date (April 4).
        assert!(
            RateSpec::Floating(base_float)
                .rate_for_period(start, end, 0.25277777777777777, base, &market)
                .is_err(),
            "the already published reset requires an observed fixing"
        );

        let r_lag0 = RateSpec::Floating(zero_lag)
            .rate_for_period(start, end, 0.25277777777777777, base, &market)
            .expect("lag 0 projection");
        assert!((r_lag0 - expected_proj).abs() < 1e-14);
    }
}

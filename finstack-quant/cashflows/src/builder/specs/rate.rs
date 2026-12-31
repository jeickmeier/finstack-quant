//! Contractual annual rates and the resolved term observation shared by builder and products.

use crate::builder::rate_helpers::term_rate;
use crate::builder::{
    FloatingRateSpec, RateControls, SchedulePeriod, rate_publication_date, term_index_interval,
    term_reset_date, validate_projection_tenor,
};
use crate::fixings::ProjectedFixing;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, calendar_by_id_strict};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::fixings::{fixing_series_id, require_fixing_value_exact};
use finstack_quant_core::types::{CurveId, IndexId};
use finstack_quant_core::{Error, Result};
use rust_decimal::Decimal;

/// A fixed all-in coupon or a floating benchmark plus contractual controls.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[allow(clippy::large_enum_variant)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum RateSpec {
    /// Fixed all-in annual rate.
    Fixed {
        /// Annual decimal rate, e.g. 0.06 for 6%.
        #[serde(with = "finstack_quant_core::wire::decimal")]
        #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
        rate: Decimal,
    },
    /// Floating quote. Period evaluation supports one term observation.
    Floating(FloatingRateSpec),
}

/// Parent coupon boundaries and selected publication snapshot for a term reset.
#[derive(Clone, Copy)]
pub struct TermRequest<'a> {
    /// Currency of the parent principal.
    pub currency: Currency,
    /// Product-selected publication adjustment after the contractual lag.
    /// None leaves the reset unchanged and rejects unavailable publication dates.
    pub fixing_convention: Option<finstack_quant_core::dates::BusinessDayConvention>,
    /// Actual accrual start determining the contractual reset.
    pub start: Date,
    /// Exclusive end of the parent coupon.
    pub end: Date,
    /// Valuation date at the selected information phase.
    pub as_of: Date,
    /// Immutable selected fixing vintage, release markers and projection factors.
    pub market: &'a MarketContext,
}

impl RateSpec {
    /// Evaluate a fixed rate or one explicitly selected term reset.
    ///
    /// # Arguments
    ///
    /// * `request` - Parent and information snapshot, required for floating and forbidden for fixed.
    pub fn get_rate(&self, request: Option<TermRequest<'_>>) -> Result<Decimal> {
        match (self, request) {
            (Self::Fixed { rate }, None) => Ok(*rate),
            (Self::Floating(spec), Some(request)) => {
                Ok(TermObservation::select(spec, request, None)?.rate)
            }
            _ => Err(Error::Validation(
                "only floating rates require a term request".into(),
            )),
        }
    }

    /// Return the raw projected fixing, excluding already published observations.
    ///
    /// # Arguments
    ///
    /// * `request` - Parent and information snapshot for the floating coupon.
    pub fn projected_fixing(&self, request: TermRequest<'_>) -> Result<Option<ProjectedFixing>> {
        let Self::Floating(spec) = self else {
            return Ok(None);
        };
        TermObservation::select(spec, request, None)?.projected_fixing()
    }
}

/// One admitted quote for one contractual reset, before and after exact controls.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TermObservation {
    /// Contractual index independent of projection source.
    pub index_id: IndexId,
    /// Principal denomination.
    pub currency: Currency,
    /// Exact series observation key.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub fixing_date: Date,
    /// Effective date of the underlying index deposit.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub start: Date,
    /// Exclusive end of the underlying index deposit.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub end: Date,
    /// Positive year fraction in the index convention.
    pub alpha: f64,
    /// Information date of the selected snapshot.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub as_of: Date,
    /// True only when this quote was taken from published history.
    pub published: bool,
    /// Selected projection curve, absent for observed values or external model quotes.
    pub source: Option<CurveId>,
    /// Prior projection explicitly retained as a scenario observation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<ProjectedFixing>,
    /// Annual decimal benchmark quote before controls.
    pub raw_rate: f64,
    /// Final contractual annual decimal rate.
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub rate: Decimal,
}

pub(in crate::builder) fn interval(
    spec: &FloatingRateSpec,
    currency: Currency,
    start: Date,
    end: Date,
    reset: Option<Date>,
    fixing_convention: Option<finstack_quant_core::dates::BusinessDayConvention>,
) -> Result<(Date, Date, Date, f64)> {
    spec.validate()?;
    spec.validate_currency(currency)?;
    if spec.compounding.is_overnight() || start >= end {
        return Err(Error::Validation(
            "one term observation requires an ordered coupon and explicit Simple compounding"
                .into(),
        ));
    }
    let id = spec.index_id.as_str();
    let cal = spec.get_fixing_calendar_id()?;
    let fixing = term_reset_date(id, start, spec.reset_lag_days, fixing_convention, Some(cal))?;
    if reset.is_some_and(|date| date != fixing) {
        return Err(Error::Validation(format!(
            "supplied fixing date differs from contractual fixing {fixing} for {id}"
        )));
    }
    if crate::builder::index_conventions::index(id)?.is_none() && spec.index_day_count.is_none() {
        return Err(Error::Validation(format!(
            "custom variable-term index {id} requires an explicit index_day_count"
        )));
    }
    let (effective, maturity, alpha) = term_index_interval(
        id,
        None,
        spec.index_day_count,
        fixing,
        (start, end, 0.0),
        calendar_by_id_strict(cal)?,
    )?;
    if maturity <= effective || !alpha.is_finite() || alpha <= 0.0 {
        return Err(Error::Validation(
            "invalid term index interval or accrual".into(),
        ));
    }
    Ok((fixing, effective, maturity, alpha))
}

impl TermObservation {
    /// Select the exact published observation or project an unpublished reset.
    ///
    /// # Arguments
    ///
    /// * `spec` - Explicit simple index and contractual controls.
    /// * `currency` - Denomination of the coupon principal.
    /// * `period` - Original parent period, including any precomputed fixing date.
    /// * `as_of` - Owner-selected valuation date.
    /// * `market` - Selected fixing vintage, same-day releases and projection factors.
    pub fn resolve(
        spec: &FloatingRateSpec,
        currency: Currency,
        period: &SchedulePeriod,
        as_of: Date,
        market: &MarketContext,
    ) -> Result<Self> {
        Self::select(
            spec,
            TermRequest {
                fixing_convention: None,
                currency,
                start: period.accrual_start,
                end: period.accrual_end,
                as_of,
                market,
            },
            period.reset_date,
        )
    }

    pub(in crate::builder) fn select(
        spec: &FloatingRateSpec,
        request: TermRequest<'_>,
        reset: Option<Date>,
    ) -> Result<Self> {
        let (fixing_date, start, end, alpha) = interval(
            spec,
            request.currency,
            request.start,
            request.end,
            reset,
            request.fixing_convention,
        )?;
        let id = spec.index_id.as_str();
        let market = request.market;
        let as_of = market.get_information_date(request.as_of);
        let release = rate_publication_date(id, fixing_date)?;
        let published =
            release < as_of || (release == as_of && market.get_fixing_published(id, as_of));
        let (raw_rate, source, model) = if published {
            let series = market.get_series(fixing_series_id(id)).map_err(|cause| {
                Error::Validation(format!(
                    "seasoned term coupon requires fixings on {fixing_date} in \
                     ScalarTimeSeries FIXING:{id} (valuation date: {as_of}): {cause}"
                ))
            })?;
            if series.currency().is_some_and(|c| c != request.currency) {
                return Err(Error::Validation(format!("wrong fixing currency for {id}")));
            }
            (
                require_fixing_value_exact(Some(series), id, fixing_date)?,
                None,
                series.model_fixing(fixing_date).cloned(),
            )
        } else {
            let curve = market.get_forward(spec.get_forward_curve_id()?)?;
            validate_projection_tenor(id, None, &curve)?;
            (
                curve.rate_between_dates(start, end, alpha)?,
                Some(curve.id().clone()),
                None,
            )
        };
        let rate = term_rate(raw_rate, alpha, &RateControls::from_spec(spec))?;
        Ok(Self {
            currency: request.currency,
            index_id: spec.index_id.clone(),
            fixing_date,
            start,
            end,
            alpha,
            as_of,
            published: published && model.is_none(),
            source,
            model,
            raw_rate,
            rate,
        })
    }

    /// Admit a model quote against a contract resolved by its model owner.
    ///
    /// # Arguments
    ///
    /// * `spec` - Explicit simple index and contractual controls.
    /// * `currency` - Denomination of the coupon principal.
    /// * `period` - Original parent coupon with the contractual reset.
    /// * `as_of` - Model information date.
    /// * `raw_rate` - Annual decimal model index before contractual controls.
    pub fn from_model(
        spec: &FloatingRateSpec,
        currency: Currency,
        period: &SchedulePeriod,
        as_of: Date,
        raw_rate: f64,
    ) -> Result<Self> {
        let bounds = interval(
            spec,
            currency,
            period.accrual_start,
            period.accrual_end,
            period.reset_date,
            None,
        )?;
        Self::admit(spec, currency, bounds, as_of, raw_rate)
    }

    pub(in crate::builder) fn admit(
        spec: &FloatingRateSpec,
        currency: Currency,
        bounds: (Date, Date, Date, f64),
        as_of: Date,
        raw_rate: f64,
    ) -> Result<Self> {
        let (fixing_date, start, end, alpha) = bounds;
        let rate = term_rate(raw_rate, alpha, &RateControls::from_spec(spec))?;
        Ok(Self {
            currency,
            index_id: spec.index_id.clone(),
            fixing_date,
            start,
            end,
            alpha,
            as_of,
            published: false,
            source: None,
            model: None,
            raw_rate,
            rate,
        })
    }

    /// Verify the contractual clock, identity, source and bounded quote of a locked observation.
    ///
    /// # Arguments
    ///
    /// * `spec` - Contract whose controls and benchmark must match the lock.
    /// * `currency` - Principal currency of the replay.
    /// * `period` - Original parent coupon used to resolve the reset.
    pub fn validate_for(
        &self,
        spec: &FloatingRateSpec,
        currency: Currency,
        period: &SchedulePeriod,
    ) -> Result<()> {
        self.validate_contract(
            spec,
            Self::from_model(spec, currency, period, self.as_of, self.raw_rate)?,
        )
    }

    pub(crate) fn validate_for_dates(
        &self,
        spec: &FloatingRateSpec,
        currency: Currency,
        start: Date,
        end: Date,
        fixing_convention: Option<finstack_quant_core::dates::BusinessDayConvention>,
    ) -> Result<()> {
        let bounds = interval(spec, currency, start, end, None, fixing_convention)?;
        self.validate_contract(
            spec,
            Self::admit(spec, currency, bounds, self.as_of, self.raw_rate)?,
        )
    }

    pub(in crate::builder) fn validate_contract(
        &self,
        spec: &FloatingRateSpec,
        mut expected: Self,
    ) -> Result<()> {
        let release = rate_publication_date(spec.index_id.as_str(), self.fixing_date)?;
        if self.published {
            if release > self.as_of {
                return Err(Error::Validation("fixing was not yet published".into()));
            }
            expected.published = true;
        } else if let Some(model) = &self.model {
            if model.index_id() != spec.index_id.as_str()
                || model.date() != self.fixing_date
                || model.value().to_bits() != self.raw_rate.to_bits()
                || model.as_of() > self.as_of
                || release > self.as_of
            {
                return Err(Error::Validation(
                    "retained term observation conflicts with its model source".into(),
                ));
            }
            expected.model = Some(model.clone());
        } else if self.source.is_some() {
            if release < self.as_of {
                return Err(Error::Validation(
                    "required published fixing was projected".into(),
                ));
            }
            expected.source = Some(spec.get_forward_curve_id()?.clone());
        }
        if self != &expected {
            return Err(Error::Validation(
                "term observation does not match its contract".into(),
            ));
        }
        Ok(())
    }

    /// Materialize only projections actually sourced from a factor curve.
    pub fn projected_fixing(&self) -> Result<Option<ProjectedFixing>> {
        if self.model.is_some() || self.published {
            return Ok(None);
        }
        self.source
            .as_ref()
            .map(|source| {
                ProjectedFixing::new(
                    self.index_id.as_str(),
                    self.fixing_date,
                    self.raw_rate,
                    self.as_of,
                    source.as_str(),
                )
            })
            .transpose()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::{FloatingLegCompounding, FloatingRateSpec};
    use finstack_quant_core::dates::DayCount;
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
        let mut spec = FloatingRateSpec {
            index_id: "EUR-EURIBOR-3M".into(),
            forward_curve_id: Some("EUR-EURIBOR-3M".into()),
            spread_bp: Decimal::ZERO,
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 0,
            fixing_calendar_id: Some("target2".into()),
            compounding: FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: None,
        };
        for projection in [None, Some("EUR-EURIBOR-3M"), Some("PROXY")] {
            spec.forward_curve_id = projection.map(CurveId::from);
            let coupon = RateSpec::Floating(spec.clone());
            let rate = coupon
                .get_rate(Some(crate::builder::TermRequest {
                    fixing_convention: None,
                    currency: finstack_quant_core::currency::Currency::EUR,
                    start,
                    end,
                    as_of: end,
                    market: &market,
                }))
                .expect("historical rate");
            assert_eq!(rate, Decimal::new(4, 2));
            assert!(
                coupon
                    .get_rate(Some(crate::builder::TermRequest {
                        fixing_convention: None,
                        currency: finstack_quant_core::currency::Currency::EUR,
                        start,
                        end,
                        as_of: end,
                        market: &proxy_only
                    }))
                    .is_err()
            );
        }
    }

    #[test]
    fn get_rate_validates_inputs_and_enforces_publication_cutoff() {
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

        let request = TermRequest {
            fixing_convention: None,
            currency: Currency::USD,
            start,
            end,
            as_of: base,
            market: &market,
        };
        assert!(
            RateSpec::Fixed { rate: Decimal::ONE }
                .get_rate(Some(request))
                .is_err()
        );

        let base_float = FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: Some(CurveId::new("USD-SOFR-3M")),
            spread_bp: Decimal::ZERO,
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            index_cap_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 2,
            fixing_calendar_id: None,
            compounding: FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: None,
        };

        let mut neg_lag = base_float.clone();
        neg_lag.reset_lag_days = -2;
        assert!(RateSpec::Floating(neg_lag).get_rate(Some(request)).is_err());

        let mut compounded = base_float.clone();
        compounded.compounding = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
        assert!(
            RateSpec::Floating(compounded)
                .get_rate(Some(request))
                .is_err()
        );

        let mut zero_lag = base_float.clone();
        zero_lag.reset_lag_days = 0;

        // The two-day lag moves publication before the valuation date (April 4).
        assert!(
            RateSpec::Floating(base_float)
                .get_rate(Some(request))
                .is_err(),
            "the already published reset requires an observed fixing"
        );

        let r_lag0 = RateSpec::Floating(zero_lag)
            .get_rate(Some(request))
            .expect("lag 0 projection");
        assert!((r_lag0.as_f64() - expected_proj).abs() < 1e-14);
    }
}

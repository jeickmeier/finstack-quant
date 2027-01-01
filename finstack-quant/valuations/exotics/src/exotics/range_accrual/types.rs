//! Range accrual instrument definition.

use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::scalars::SeriesAuthority;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, IndexId, InstrumentId, PriceId};
use finstack_quant_core::validation;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::{Position, QuantoSpec};

/// Specifies how the range bounds are interpreted.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum BoundsType {
    /// Bounds are absolute levels (e.g., 4500.0 for SPX, or an absolute rate
    /// band for a rate-linked note priced via
    /// [`CallableRangeAccrual`](crate::exotics::callable_range_accrual)).
    #[default]
    Absolute,
    /// Bounds are multiples of the underlying level fixed at trade inception
    /// (e.g., 0.95 = 95% of [`RangeAccrualTerms::initial_level`], which is
    /// required). Common for equity-linked range accruals.
    RelativeToInitialSpot,
}

/// Range accrual instrument.
///
/// Range accrual notes pay coupons that accrue only when a reference rate or asset
/// stays within a specified range. The accrual is proportional to the number of
/// observation dates where the underlying is within [lower_bound, upper_bound].
///
/// # Bounds Interpretation
///
/// The `bounds_type` field controls how `lower_bound` and `upper_bound` are interpreted:
/// - `Absolute`: Bounds are absolute price levels (e.g., 4500.0 for SPX at 4700)
/// - `RelativeToInitialSpot`: Bounds are multipliers of `initial_level`, the underlying
///   level fixed at inception (e.g., 0.95 = 95%). The band stays fixed as spot moves.
///
/// # Historical Fixings
///
/// For mid-life valuations, use `past_observations_in_range` to specify how many past
/// observations were in range. The pricer will add this to expected future fixings.
///
/// # Rate-Linked Underlyings: Pricing Routing
///
/// The rate-linked fields (`index_id`, `forward_curve_id`,
/// `index_tenor`) describe the contract but are **not priceable by the
/// standalone `RangeAccrual` pricers**, which support equity/FX (GBM)
/// underlyings only and return a validation error when these fields are set.
/// Price rate-linked range accrual notes through
/// [`CallableRangeAccrual`](crate::exotics::callable_range_accrual)
/// (whose `range_accrual` field carries these [`RangeAccrualTerms`]), which
/// models the reference rate under HW1F and reconstructs the term rate per
/// observation.
#[derive(
    Clone,
    Debug,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[schemars(deny_unknown_fields)]
#[serde(remote = "Self")]
pub struct RangeAccrual {
    /// Unique instrument identifier
    pub id: InstrumentId,
    /// Holder position direction (`long` receives the conditional coupon; `short` pays it).
    pub position: Position,
    /// Contract terms of the range accrual, serialized flat at this level.
    #[serde(flatten)]
    pub terms: RangeAccrualTerms,
    /// Explicit relative outer call-spread bandwidth `0 < b < 1` for static replication
    /// (`K_0 = L(1 - b)`, `K_3 = U(1 + b)`). Required by `ModelKey::StaticReplication`
    /// when live stochastic observations remain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub static_replication_bandwidth: Option<f64>,
    /// Publication authority and adjustment basis for certified historical observation tallies.
    /// Required whenever historical observations have elapsed or `past_observations_in_range` is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observation_authority: Option<SeriesAuthority>,
    /// Evidence for the single coupon. Required on and after its due date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_status: Option<finstack_quant_valuations_core::instruments::PaymentDisposition>,
    /// Instrument-owned pricing inputs.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::is_empty"
    )]
    pub instrument_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides,
    /// Metric-time pricing configuration.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides::is_empty"
    )]
    pub metric_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides,
    /// Scenario-only pricing adjustments.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides::is_empty"
    )]
    pub scenario_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides,
    /// Attributes for scenario selection and grouping
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(RangeAccrual);

/// Contract terms of a range accrual note, without identity or pricing overrides.
///
/// [`RangeAccrual`] flattens these terms into its own payload, and
/// [`CallableRangeAccrual`](crate::exotics::callable_range_accrual::CallableRangeAccrual)
/// nests them under `range_accrual`, so the callable note has exactly one
/// `id`, one `attributes` map and one set of pricing overrides.
#[derive(
    Clone,
    Debug,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[schemars(deny_unknown_fields)]
#[serde(remote = "Self")]
#[builder(validate = RangeAccrualTerms::validate)]
pub struct RangeAccrualTerms {
    /// Underlying asset ticker symbol
    pub underlying_ticker: String,
    /// Observation dates for range checking (must be sorted ascending)
    #[schemars(with = "Vec<finstack_quant_core::wire::DateWire>")]
    pub observation_dates: Vec<Date>,
    /// Lower bound of accrual range (interpretation depends on bounds_type)
    pub lower_bound: f64,
    /// Upper bound of accrual range (must be > lower_bound)
    pub upper_bound: f64,
    /// How to interpret the range bounds (default: Absolute)
    #[builder(default)]
    #[serde(default)]
    pub bounds_type: BoundsType,
    /// Underlying level fixed at trade inception that scales relative bounds.
    ///
    /// Positive price in the units of `spot_id`, or a decimal rate for a
    /// rate-linked note. Required when `bounds_type` is
    /// `relative_to_initial_spot`, and rejected when it is `absolute`. It never
    /// defaults to the current spot, which would move the contractual band.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial_level: Option<f64>,
    /// Coupon rate earned when in range (must be >= 0)
    pub coupon_rate: f64,
    /// Notional amount
    pub notional: Money,
    /// Day count convention
    pub day_count: finstack_quant_core::dates::DayCount,
    /// Contractual accrual-period start date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub start_date: Date,
    /// Rate-index identity (e.g. `USD-SOFR`) of a rate-linked range accrual.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index_id: Option<IndexId>,
    /// Rates forward curve that projects the observed index of a rate-linked range accrual.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forward_curve_id: Option<CurveId>,
    /// Contractual tenor of the observed rate index.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index_tenor: Option<finstack_quant_core::dates::Tenor>,
    /// Discount curve ID for present value calculations
    pub discount_curve_id: CurveId,
    /// Spot price identifier
    pub spot_id: PriceId,
    /// Volatility surface ID
    pub vol_surface_id: CurveId,
    /// Optional dividend-yield scalar ID
    pub div_yield_id: Option<PriceId>,
    /// Optional quanto adjustment parameters. When provided, applies a drift
    /// correction for instruments whose payoff currency differs from the
    /// underlying asset currency.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quanto: Option<QuantoSpec>,
    /// Optional payment date (defaults to last observation date)
    #[serde(default)]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub payment_date: Option<Date>,
    /// Number of past observations that were in range (for mid-life valuations).
    /// If None, past observations are not included in the accrual calculation.
    pub past_observations_in_range: Option<usize>,
    /// Total number of past observations (for mid-life valuations).
    /// Must be provided if `past_observations_in_range` is set.
    pub total_past_observations: Option<usize>,
    /// Rejects unknown JSON fields (restores `deny_unknown_fields` despite the
    /// `#[serde(flatten)]` of these terms into [`RangeAccrual`]).
    #[serde(flatten)]
    #[schemars(skip)]
    #[builder(default)]
    pub(crate) unknown_fields: finstack_quant_core::serde_guard::UnknownFieldGuard,
}

finstack_quant_valuations_core::validate_on_deserialize!(
    RangeAccrualTerms,
    RangeAccrualTerms::validate
);

impl RangeAccrual {
    /// Create a canonical example range accrual (monthly observations).
    ///
    /// This example uses relative bounds (95%-105% of initial spot) which is
    /// typical for equity-linked range accruals.
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::dates::DayCount;
        let observation_dates = vec![
            time::macros::date!(2024 - 01 - 31),
            time::macros::date!(2024 - 02 - 29),
            time::macros::date!(2024 - 03 - 31),
            time::macros::date!(2024 - 04 - 30),
            time::macros::date!(2024 - 05 - 31),
            time::macros::date!(2024 - 06 - 30),
            time::macros::date!(2024 - 07 - 31),
            time::macros::date!(2024 - 08 - 31),
            time::macros::date!(2024 - 09 - 30),
            time::macros::date!(2024 - 10 - 31),
            time::macros::date!(2024 - 11 - 30),
            time::macros::date!(2024 - 12 - 31),
        ];
        RangeAccrual::builder()
            .id(InstrumentId::new("RANGE-SPX-1Y"))
            .position(Position::Long)
            .static_replication_bandwidth_opt(Some(0.01))
            .observation_authority_opt(Some(SeriesAuthority {
                source: "official".into(),
                version: "final".into(),
                basis: "close".into(),
            }))
            .terms(
                RangeAccrualTerms::builder()
                    .underlying_ticker("SPX".to_string())
                    .observation_dates(observation_dates)
                    .start_date(time::macros::date!(2023 - 12 - 31))
                    .lower_bound(0.95) // 95% of initial spot
                    .upper_bound(1.05) // 105% of initial spot
                    .bounds_type(BoundsType::RelativeToInitialSpot)
                    .initial_level_opt(Some(100.0))
                    .coupon_rate(0.08) // 8% annual if inside range
                    .notional(Money::from((100_000_i64, Currency::USD)))
                    .day_count(DayCount::Act365F)
                    .discount_curve_id(CurveId::new("USD-OIS"))
                    .spot_id("SPX-SPOT".into())
                    .vol_surface_id(CurveId::new("SPX-VOL"))
                    .div_yield_id_opt(Some(PriceId::new("SPX-DIV")))
                    .payment_date_opt(None)
                    .past_observations_in_range_opt(None)
                    .total_past_observations_opt(None)
                    .build()?,
            )
            .attributes(Attributes::new())
            .build()
    }

    /// Create an example with absolute bounds (typical for rate-linked range accruals).
    #[cfg(test)]
    pub(crate) fn example_absolute_bounds() -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::dates::DayCount;
        let observation_dates = vec![
            time::macros::date!(2024 - 01 - 31),
            time::macros::date!(2024 - 02 - 29),
            time::macros::date!(2024 - 03 - 31),
        ];
        RangeAccrual::builder()
            .id(InstrumentId::new("RANGE-SOFR-3M"))
            .position(Position::Long)
            .observation_authority_opt(Some(SeriesAuthority {
                source: "official".into(),
                version: "final".into(),
                basis: "close".into(),
            }))
            .terms(
                RangeAccrualTerms::builder()
                    .underlying_ticker("SOFR".to_string())
                    .observation_dates(observation_dates)
                    .start_date(time::macros::date!(2023 - 12 - 31))
                    .lower_bound(0.04) // 4% lower bound
                    .upper_bound(0.06) // 6% upper bound
                    .bounds_type(BoundsType::Absolute)
                    .coupon_rate(0.05) // 5% annual if inside range
                    .notional(Money::from((1_000_000_i64, Currency::USD)))
                    .day_count(DayCount::Act360)
                    .discount_curve_id(CurveId::new("USD-OIS"))
                    .spot_id("SOFR-RATE".into())
                    .vol_surface_id(CurveId::new("SOFR-VOL"))
                    .div_yield_id_opt(None)
                    .payment_date_opt(None)
                    .past_observations_in_range_opt(None)
                    .total_past_observations_opt(None)
                    .build()?,
            )
            .attributes(Attributes::new())
            .build()
    }

    /// Validate the range accrual parameters.
    ///
    /// Checks optional outer call-spread bandwidth `0 < b < 1`, observation
    /// authority provenance, and [`RangeAccrualTerms::validate`]. Non-positive
    /// lower bounds on positive-asset contracts are admitted and priced via
    /// exact positive-asset support `[max(L, 0), U]` (`ASSET-RANGE-ACCRUAL` Cl. 4).
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        self.terms.validate()?;
        if let Some(bandwidth) = self.static_replication_bandwidth
            && (!bandwidth.is_finite() || !(bandwidth > 0.0 && bandwidth < 1.0))
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RangeAccrual '{}' static_replication_bandwidth must be finite and in (0, 1), got {bandwidth}",
                self.id
            )));
        }
        if let Some(authority) = &self.observation_authority {
            authority.validate()?;
        } else if self.terms.past_observations_in_range.is_some()
            || self.terms.total_past_observations.is_some()
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RangeAccrual '{}' supplies certified historical observation tallies without observation_authority provenance",
                self.id
            )));
        }
        Ok(())
    }

    /// Check that historical observation counts and publication-cut authority
    /// cover every observation dated on or before the effective information date.
    ///
    /// # Arguments
    ///
    /// * `known` - Effective publication cutoff date (typically from
    ///   `market.get_information_date(as_of)`).
    ///
    /// # Errors
    ///
    /// Returns a validation error when historical counts do not match the
    /// elapsed observations through `known`, or when `observation_authority`
    /// is missing for elapsed observations.
    pub(crate) fn validate_historical_observations_at(
        &self,
        known: Date,
    ) -> finstack_quant_core::Result<()> {
        self.terms
            .validate_historical_observations("RangeAccrual", &self.id, known)?;
        let has_elapsed = self.terms.observation_dates.iter().any(|&d| d <= known);
        if has_elapsed && self.observation_authority.is_none() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RangeAccrual '{}' requires observation_authority provenance for elapsed observations through {known}",
                self.id
            )));
        }
        Ok(())
    }
}

impl RangeAccrualTerms {
    /// Check that the supplied historical fixing counts cover every
    /// observation dated on or before `as_of`.
    ///
    /// # Arguments
    ///
    /// * `label` - Instrument type named in error messages.
    /// * `id` - Instrument identifier named in error messages.
    /// * `as_of` - Valuation date; observations on or before it are historical.
    ///
    /// # Errors
    ///
    /// Returns a validation error when historical observations exist and
    /// `past_observations_in_range` or `total_past_observations` is missing,
    /// the total does not match the historical observation count, or the
    /// in-range count exceeds the total.
    pub(crate) fn validate_historical_observations(
        &self,
        label: &str,
        id: &InstrumentId,
        as_of: Date,
    ) -> finstack_quant_core::Result<()> {
        let expected = self
            .observation_dates
            .iter()
            .filter(|&&date| date <= as_of)
            .count();
        if expected == 0 {
            if self.past_observations_in_range.unwrap_or(0) > 0
                || self.total_past_observations.unwrap_or(0) > 0
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{label} '{id}' supplies historical observations when no observation date is on or before {as_of}"
                )));
            }
            return Ok(());
        }
        let in_range = self.past_observations_in_range.ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "{label} '{id}' requires past_observations_in_range for {expected} historical observations"
            ))
        })?;
        let total = self.total_past_observations.ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "{label} '{id}' requires total_past_observations for {expected} historical observations"
            ))
        })?;
        if total != expected {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{label} '{id}' historical observation count mismatch: supplied {total}, expected {expected}"
            )));
        }
        if in_range > total {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{label} '{id}' past_observations_in_range ({in_range}) exceeds total historical observations ({total})"
            )));
        }
        Ok(())
    }

    /// Return the contractual accrual factor applied to the annual coupon.
    pub fn accrual_year_fraction(&self) -> finstack_quant_core::Result<f64> {
        let accrual_end = self.observation_dates.last().copied().ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "RangeAccrual requires at least one observation date".to_string(),
            )
        })?;
        let accrual_start = self.start_date;
        if accrual_start >= accrual_end {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RangeAccrual start_date ({accrual_start}) must precede final observation ({accrual_end})"
            )));
        }
        self.day_count.year_fraction(
            accrual_start,
            accrual_end,
            finstack_quant_core::dates::DayCountContext::default(),
        )
    }

    /// Validate the range accrual parameters.
    ///
    /// Checks:
    /// - At least one observation date exists
    /// - Observation dates are sorted in ascending order
    /// - Lower bound is strictly less than upper bound
    /// - `initial_level` is positive with relative bounds and absent with absolute ones
    /// - Coupon rate is non-negative
    /// - Quanto fields are consistent (if correlation is set, fx_vol_surface must be set)
    /// - Past fixing fields are consistent
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        validation::require_with(!self.observation_dates.is_empty(), || {
            "RangeAccrual requires at least one observation date".to_string()
        })?;

        validation::validate_sorted_strict(
            &self.observation_dates,
            "RangeAccrual observation_dates",
        )?;

        validation::validate_f64_finite(self.lower_bound, "RangeAccrual lower_bound")?;
        validation::validate_f64_finite(self.upper_bound, "RangeAccrual upper_bound")?;
        validation::validate_f64_finite(self.coupon_rate, "RangeAccrual coupon_rate")?;
        validation::require_with(self.notional.amount() > 0.0, || {
            format!(
                "RangeAccrual notional must be positive, got {}",
                self.notional.amount()
            )
        })?;

        validation::require_with(self.lower_bound < self.upper_bound, || {
            format!(
                "RangeAccrual lower_bound ({}) must be strictly less than upper_bound ({})",
                self.lower_bound, self.upper_bound
            )
        })?;

        self.effective_bounds()?;

        validation::require_with(self.coupon_rate >= 0.0, || {
            format!(
                "RangeAccrual coupon_rate ({}) must be non-negative",
                self.coupon_rate
            )
        })?;

        if let Some(quanto) = &self.quanto {
            quanto.validate()?;
            validation::validate_distinct_currencies(
                quanto.asset_currency,
                self.notional.currency(),
                "RangeAccrual quanto",
            )?;
        }

        match (
            self.past_observations_in_range,
            self.total_past_observations,
        ) {
            (Some(in_range), Some(total)) => {
                if in_range > total {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "RangeAccrual past_observations_in_range ({}) cannot exceed total_past_observations ({})",
                        in_range, total
                    )));
                }
            }
            (Some(_), None) => {
                return Err(finstack_quant_core::Error::Validation(
                    "RangeAccrual past_observations_in_range requires total_past_observations to be set"
                        .to_string(),
                ));
            }
            (None, Some(_)) => {
                return Err(finstack_quant_core::Error::Validation(
                    "RangeAccrual total_past_observations requires past_observations_in_range to be set"
                        .to_string(),
                ));
            }
            (None, None) => {} // Both unset is valid
        }

        if let (Some(payment_date), Some(last_observation)) =
            (self.payment_date, self.observation_dates.last().copied())
        {
            validation::require_with(payment_date >= last_observation, || {
                format!(
                    "RangeAccrual payment_date ({payment_date}) must be on or after the final observation date ({last_observation})"
                )
            })?;
        }
        let accrual_factor = self.accrual_year_fraction()?;
        validation::require_with(accrual_factor.is_finite() && accrual_factor > 0.0, || {
            format!("RangeAccrual accrual factor must be finite and positive, got {accrual_factor}")
        })?;
        let rate_field_count = usize::from(self.index_id.is_some())
            + usize::from(self.forward_curve_id.is_some())
            + usize::from(self.index_tenor.is_some());
        validation::require_with(rate_field_count == 0 || rate_field_count == 3, || {
            "RangeAccrual index_id, forward_curve_id, and index_tenor must be supplied together"
                .to_string()
        })?;

        Ok(())
    }

    /// Market data required to price these terms.
    ///
    /// Lists the discount curve, the optional projection curve, the spot and
    /// dividend-yield scalars, one volatility dependency per range bound, and
    /// the quanto FX inputs when present.
    ///
    /// # Errors
    ///
    /// Returns a validation error when [`Self::effective_bounds`] cannot
    /// resolve the range.
    pub fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        if let Some(projection_curve) = &self.forward_curve_id {
            deps.add_forward_curve(projection_curve.clone());
        }
        deps.add_market_scalar_id(self.spot_id.as_str());
        let (lower, upper) = self.effective_bounds()?;
        for strike in [lower, upper] {
            deps.add_volatility_dependency(
                finstack_quant_valuations_core::instruments::VolatilityDependency::new(
                    self.vol_surface_id.clone(),
                    Some(self.spot_id.clone()),
                    Some(strike),
                ),
            );
        }
        if let Some(quanto) = &self.quanto {
            deps.add_discount_curve(quanto.asset_discount_curve_id.clone());
            deps.add_market_scalar_id(quanto.fx_spot_id.as_str());
            deps.add_volatility_dependency(
                finstack_quant_valuations_core::instruments::VolatilityDependency::new(
                    quanto.fx_vol_surface_id.clone(),
                    Some(quanto.fx_spot_id.clone()),
                    None,
                ),
            );
        }
        if let Some(dividend_yield) = &self.div_yield_id {
            deps.add_market_scalar_id(dividend_yield.as_str());
        }
        Ok(deps)
    }

    /// Resolve the contractual range as `(lower, upper)` underlying levels.
    ///
    /// `Absolute` bounds are returned as booked. `RelativeToInitialSpot` bounds
    /// are multiplied by `initial_level`, so the range does not depend on the
    /// current spot.
    ///
    /// # Errors
    ///
    /// Returns a validation error when relative bounds lack a finite positive
    /// `initial_level`, when absolute bounds carry one, or when the resolved
    /// levels are not finite and strictly increasing.
    pub fn effective_bounds(&self) -> finstack_quant_core::Result<(f64, f64)> {
        let (lower, upper) = match (self.bounds_type, self.initial_level) {
            (BoundsType::Absolute, None) => (self.lower_bound, self.upper_bound),
            (BoundsType::Absolute, Some(level)) => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "RangeAccrual initial_level ({level}) applies only to relative_to_initial_spot bounds"
                )));
            }
            (BoundsType::RelativeToInitialSpot, None) => {
                return Err(finstack_quant_core::Error::Validation(
                    "RangeAccrual with relative_to_initial_spot bounds requires initial_level, \
                     the underlying level fixed at trade inception"
                        .to_string(),
                ));
            }
            (BoundsType::RelativeToInitialSpot, Some(level)) => {
                validation::validate_f64_positive(level, "RangeAccrual initial_level")?;
                (level * self.lower_bound, level * self.upper_bound)
            }
        };
        validation::require_with(
            lower.is_finite() && upper.is_finite() && lower < upper,
            || {
                format!(
                    "RangeAccrual effective bounds must be finite and strictly increasing, got [{lower}, {upper}]"
                )
            },
        )?;
        Ok((lower, upper))
    }

    /// Undiscounted coupon once the counts cover every observation.
    pub(super) fn fixed_coupon(
        &self,
        label: &str,
        id: &InstrumentId,
    ) -> finstack_quant_core::Result<Money> {
        match (
            self.past_observations_in_range,
            self.total_past_observations,
        ) {
            (Some(in_range), Some(total))
                if total == self.observation_dates.len() && in_range <= total =>
            {
                let rate = finstack_quant_core::decimal::f64_to_decimal(
                    self.coupon_rate * self.accrual_year_fraction()?,
                )?;
                self.notional.checked_mul_fraction(rate, in_range, total)
            }
            _ => Err(finstack_quant_core::Error::Validation(format!(
                "{label} '{id}' is fully observed but historical fixing counts are missing or invalid"
            ))),
        }
    }

    /// Coupon paid across `(start, end]` (or `[start, end]` when `include_start`
    /// is true for a same-day `PaymentDisposition::Pending` claim) as period cash,
    /// zero when none is due.
    ///
    /// A market that knows the payment date uses the recorded counts. Otherwise
    /// the opening market counts the observations still to come.
    pub(crate) fn paid_coupon(
        &self,
        label: &str,
        id: &InstrumentId,
        market: &finstack_quant_core::market_data::context::MarketContext,
        (start, end): (Date, Date),
        include_start: bool,
        base_currency: finstack_quant_core::currency::Currency,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::metrics::PeriodCash> {
        use finstack_quant_valuations_core::metrics::PeriodCash;
        if end <= start {
            return Ok(PeriodCash::zero(base_currency));
        }
        let Some(due) = self
            .payment_date
            .or_else(|| self.observation_dates.last().copied())
            .filter(|due| (*due > start || (include_start && *due == start)) && *due <= end)
        else {
            return Ok(PeriodCash::zero(base_currency));
        };
        let known = due == start
            || market
                .get_fixings_known_through()
                .is_some_and(|known| known >= due);
        let rolled = if known {
            None
        } else {
            self.rolled_for_theta(market, start, due, label, id)?
        };
        let paid = rolled.as_ref().unwrap_or(self).fixed_coupon(label, id)?;
        PeriodCash::paid_on(paid, true, market, due, base_currency)
    }

    /// Advance historical observation counters across `(as_of, rolled_date]`
    /// using the held opening underlying level from `market`.
    pub(crate) fn rolled_for_theta(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
        rolled_date: Date,
        label: &str,
        id: &InstrumentId,
    ) -> finstack_quant_core::Result<Option<Self>> {
        self.validate_historical_observations(label, id, as_of)?;
        let obs_le_rolled = self
            .observation_dates
            .iter()
            .filter(|&&d| d <= rolled_date)
            .count();
        let existing_total = self.total_past_observations.unwrap_or(0);
        if obs_le_rolled <= existing_total {
            return Ok(None);
        }
        let delta = obs_le_rolled - existing_total;
        let level = if self.index_id.is_none() {
            let expected = self
                .quanto
                .as_ref()
                .map_or(self.notional.currency(), |q| q.asset_currency);
            let spot = finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
                market.get_price(&self.spot_id)?,
                expected,
            )?;
            finstack_quant_core::validation::validate_f64_positive(spot, label)?;
            spot
        } else {
            finstack_quant_valuations_core::instruments::pricing::market_inputs::get_unitless_scalar_strict(
                market,
                self.spot_id.as_str(),
                label,
            )?
        };
        let (lower, upper) = self.effective_bounds()?;
        let in_range = (lower..=upper).contains(&level);
        let mut rolled = self.clone();
        rolled.total_past_observations = Some(existing_total + delta);
        rolled.past_observations_in_range =
            Some(self.past_observations_in_range.unwrap_or(0) + if in_range { delta } else { 0 });
        Ok(Some(rolled))
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for RangeAccrual {
    fn cashflow_discount_curve(&self) -> Option<&CurveId> {
        Some(&self.terms.discount_curve_id)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        self.payment_status
            == Some(finstack_quant_valuations_core::instruments::PaymentDisposition::Pending)
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::RangeAccrual,
        crate::EXOTICS
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        RangeAccrual::validate(self)
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::StaticReplication
    }

    // The last fixing ends optionality. The resulting receivable can settle later.
    fn expiry(&self) -> Option<Date> {
        self.terms.observation_dates.last().copied()
    }

    fn last_payment_date(
        &self,
        _curves: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<Option<Date>> {
        Ok(self.terms.payment_date.or_else(|| self.expiry()))
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        self.terms.market_dependencies()
    }

    fn base_value(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        self.validate()?;
        crate::exotics::range_accrual::pricer::compute_pv(self, market, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        self.validate()?;
        Ok((
            crate::exotics::range_accrual::pricer::compute_pv_raw(self, market, as_of)?,
            self.terms.notional.currency(),
        ))
    }

    fn paired_mc_spot_greek(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        model: finstack_quant_valuations_core::pricer::ModelKey,
        bump_fraction: f64,
        unit: finstack_quant_models::monte_carlo::greeks::finite_diff::FiniteDiffUnit,
    ) -> finstack_quant_core::Result<
        Option<finstack_quant_models::monte_carlo::greeks::finite_diff::FiniteDiffEstimate>,
    > {
        if model != finstack_quant_valuations_core::pricer::ModelKey::MonteCarloGBM {
            return Ok(None);
        }
        crate::exotics::range_accrual::pricer::RangeAccrualMcPricer::new().paired_spot_greek(
            self,
            market,
            as_of,
            bump_fraction,
            unit,
        )
    }

    fn theta_observed_state(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
        rolled_date: Date,
        _model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        let terms =
            self.terms
                .rolled_for_theta(market, as_of, rolled_date, "RangeAccrual", &self.id)?;
        let include_start = self.includes_cashflows_on(as_of)?;
        let paid = self
            .terms
            .payment_date
            .or_else(|| self.terms.observation_dates.last().copied())
            .is_some_and(|due| {
                (due > as_of || (include_start && due == as_of)) && due <= rolled_date
            });
        if terms.is_none() && !paid {
            return Ok(None);
        }
        let mut observed = self.clone();
        if let Some(terms) = terms {
            observed.terms = terms;
            if observed.observation_authority.is_none() {
                observed.observation_authority = Some(SeriesAuthority {
                    source: "theta_held_spot".into(),
                    version: "hypothetical".into(),
                    basis: "spot".into(),
                });
            }
        }
        if paid {
            observed.payment_status =
                Some(finstack_quant_valuations_core::instruments::PaymentDisposition::Discharged);
        }
        Ok(Some(Box::new(observed)))
    }

    fn period_cash_override(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        start_date: Date,
        end_date: Date,
        base_currency: finstack_quant_core::currency::Currency,
    ) -> finstack_quant_core::Result<Option<finstack_quant_valuations_core::metrics::PeriodCash>>
    {
        let include_start = self.includes_cashflows_on(start_date)?;
        let mut period_cash = self.terms.paid_coupon(
            "RangeAccrual",
            &self.id,
            market,
            (start_date, end_date),
            include_start,
            base_currency,
        )?;
        if self.position == Position::Short {
            period_cash.total = period_cash.total.checked_mul_f64(-1.0)?;
            period_cash.income = period_cash.income.checked_mul_f64(-1.0)?;
        }
        Ok(Some(period_cash))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for RangeAccrual {
    fn raw_cashflow_schedule(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        use finstack_quant_cashflows::builder::{
            CashFlowMeta, CashFlowSchedule, CashflowRepresentation,
        };
        use finstack_quant_core::cashflow::{CFKind, CashFlowAccrual, CashFlowParams};
        use finstack_quant_core::dates::DayCountContextState;
        use finstack_quant_valuations_core::instruments::{Instrument, PaymentDisposition};

        self.validate()?;
        let final_date = self.last_payment_date(market, as_of)?.unwrap_or(as_of);
        if !PaymentDisposition::payable(self.payment_status, final_date, as_of)? {
            return CashFlowSchedule::from_flows(
                Vec::new(),
                None,
                CashFlowMeta::new(CashflowRepresentation::NoResidual),
            );
        }
        let known = market.get_information_date(as_of);
        self.validate_historical_observations_at(known)?;
        if self
            .terms
            .observation_dates
            .iter()
            .any(|&date| date > known)
        {
            return Err(finstack_quant_core::Error::Validation(
                "RangeAccrual complete contractual cashflow schedule is unavailable while future observations remain"
                    .into(),
            ));
        }
        let coupon = self.terms.fixed_coupon("RangeAccrual", &self.id)?;
        if coupon.amount() == 0.0 {
            return CashFlowSchedule::from_flows(
                Vec::new(),
                None,
                CashFlowMeta::new(CashflowRepresentation::NoResidual),
            );
        }
        let signed_coupon = if self.position == Position::Short {
            coupon.checked_mul_f64(-1.0)?
        } else {
            coupon
        };
        let rate = self.terms.coupon_rate
            * self.terms.past_observations_in_range.unwrap_or(0) as f64
            / self.terms.observation_dates.len() as f64;
        let accrual_fraction = self.terms.accrual_year_fraction()?;
        let accrual_end = *self.terms.observation_dates.last().ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "RangeAccrual requires at least one observation date".into(),
            )
        })?;
        let accrual = CashFlowAccrual::new(
            self.terms.start_date,
            accrual_end,
            self.terms.day_count,
            None,
            DayCountContextState::new(None, None, None, None, Some(true))?,
        )?;
        CashFlowSchedule::from_flows(
            vec![
                CashFlowParams::new(
                    final_date,
                    None,
                    signed_coupon,
                    CFKind::Floating,
                    accrual_fraction,
                    Some(rate),
                )
                .with_accrual(accrual)
                .build()?,
            ],
            None,
            CashFlowMeta::new(CashflowRepresentation::Contractual),
        )
    }
}

#[cfg(test)]
mod audit_regression_tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn accrual_factor_uses_explicit_contractual_period() {
        let mut range = RangeAccrual::example().expect("example").terms;
        range.day_count = finstack_quant_core::dates::DayCount::Act360;
        range.start_date = date!(2024 - 01 - 01);
        range.observation_dates = vec![date!(2024 - 01 - 31), date!(2024 - 04 - 01)];
        range.payment_date = Some(date!(2024 - 04 - 03));
        let factor = range.accrual_year_fraction().expect("accrual factor");
        assert!((factor - 91.0 / 360.0).abs() < 1e-12);
        range.validate().expect("valid contractual period");
    }

    #[test]
    fn rate_contract_fields_are_all_or_none() {
        let mut range = RangeAccrual::example().expect("example").terms;
        range.index_id = Some(IndexId::new("SOFR"));
        let err = range.validate().expect_err("partial rate spec must fail");
        assert!(err.to_string().contains("must be supplied together"));
    }

    #[test]
    fn relative_bounds_require_a_positive_initial_level() {
        let range = RangeAccrual::example().expect("example");
        assert_eq!(
            range.terms.effective_bounds().expect("bounds"),
            (95.0, 105.0)
        );

        let mut missing = range.terms.clone();
        missing.initial_level = None;
        let err = missing.validate().expect_err("no inception level");
        assert!(err.to_string().contains("requires initial_level"), "{err}");
        for level in [0.0, -100.0, f64::NAN, f64::INFINITY] {
            let mut invalid = range.terms.clone();
            invalid.initial_level = Some(level);
            assert!(invalid.validate().is_err(), "{level}");
        }

        let mut json = serde_json::to_value(&range).expect("serialize");
        json.as_object_mut()
            .expect("object")
            .remove("initial_level");
        let err = serde_json::from_value::<RangeAccrual>(json).expect_err("no inception level");
        assert!(err.to_string().contains("requires initial_level"), "{err}");
    }

    #[test]
    fn absolute_bounds_reject_an_initial_level() {
        let mut range = RangeAccrual::example_absolute_bounds()
            .expect("example")
            .terms;
        assert_eq!(range.effective_bounds().expect("bounds"), (0.04, 0.06));
        range.initial_level = Some(0.05);
        let err = range.validate().expect_err("unused inception level");
        assert!(
            err.to_string()
                .contains("only to relative_to_initial_spot bounds"),
            "{err}"
        );
    }

    #[test]
    fn payment_cannot_precede_final_observation() {
        let mut range = RangeAccrual::example().expect("example").terms;
        range.payment_date = Some(date!(2024 - 06 - 01));
        let err = range.validate().expect_err("early payment must fail");
        assert!(err.to_string().contains("final observation"));
    }

    #[test]
    fn canonical_dependencies_keep_both_range_strikes() {
        let range = RangeAccrual::example().expect("example");
        let deps =
            finstack_quant_valuations_core::instruments::Instrument::market_dependencies(&range)
                .expect("dependencies");

        assert_eq!(deps.volatility_dependencies.len(), 2);
        assert_eq!(
            deps.volatility_dependencies
                .iter()
                .map(|dependency| dependency.reference_strike)
                .collect::<Vec<_>>(),
            vec![Some(95.0), Some(105.0)]
        );
        assert_eq!(
            deps.unique_vol_surface_ids(),
            vec![range.terms.vol_surface_id]
        );
        let mut expected_spots = vec![range.terms.spot_id.as_str().to_string()];
        expected_spots.extend(
            range
                .terms
                .div_yield_id
                .iter()
                .map(|id| id.as_str().to_string()),
        );
        assert_eq!(deps.market_scalar_ids, expected_spots);
        assert!(deps.series_ids.is_empty());
    }

    #[test]
    fn flattened_terms_keep_flat_wire_shape_and_reject_unknown_keys() {
        let range = RangeAccrual::example().expect("example");
        let value = serde_json::to_value(&range).expect("serialize");
        assert_eq!(value["id"], "RANGE-SPX-1Y");
        assert_eq!(value["underlying_ticker"], "SPX");
        assert!(value.get("terms").is_none(), "terms must serialize flat");
        let back: RangeAccrual = serde_json::from_value(value.clone()).expect("roundtrip");
        assert_eq!(back.terms.observation_dates, range.terms.observation_dates);

        let mut unknown = value;
        unknown["not_a_field"] = serde_json::json!(1);
        let error = serde_json::from_value::<RangeAccrual>(unknown)
            .expect_err("unknown key must be rejected");
        assert!(
            error.to_string().contains("unknown field `not_a_field`"),
            "{error}"
        );
    }
}

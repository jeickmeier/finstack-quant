//! Coupon specification types for fixed and floating rate coupons.

use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::types::CurveId;
use rust_decimal::Decimal;

use super::schedule::ScheduleParams;

/// Coupon cashflow type for fixed/floating coupons.
///
/// - `Cash`: 100% paid in cash.
/// - `PIK`: 100% capitalized into principal.
/// - `Split { cash_fraction, pik_fraction }`: decimal shares (summing to 1) of
///   the coupon amount paid in cash and capitalized.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "snake_case")]
pub enum CouponType {
    /// Entire coupon paid in cash.
    #[default]
    Cash,
    /// Entire coupon capitalized into principal.
    Pik,
    /// Coupon split between cash and PIK.
    Split {
        /// Fraction of the coupon paid in cash, expressed as a decimal share in
        /// `[0, 1]`.
        #[serde(with = "finstack_quant_core::wire::decimal")]
        #[cfg_attr(
            feature = "json-schema",
            schemars(with = "finstack_quant_core::wire::DecimalWire")
        )]
        cash_fraction: Decimal,
        /// Fraction of the coupon capitalized as PIK, expressed as a decimal
        /// share in `[0, 1]`.
        #[serde(with = "finstack_quant_core::wire::decimal")]
        #[cfg_attr(
            feature = "json-schema",
            schemars(with = "finstack_quant_core::wire::DecimalWire")
        )]
        pik_fraction: Decimal,
    },
}

impl CouponType {
    /// Return the decimal share paid in cash: one for cash, zero for PIK, and
    /// the quoted cash share for a split. Reading a quote does not validate it.
    pub fn get_cash_fraction(self) -> Decimal {
        self.fractions().0
    }

    /// Return the decimal share capitalized as principal: zero for cash, one
    /// for PIK, and the quoted PIK share for a split. Reading a quote does not validate it.
    pub fn get_pik_fraction(self) -> Decimal {
        self.fractions().1
    }

    fn fractions(self) -> (Decimal, Decimal) {
        match self {
            Self::Cash => (Decimal::ONE, Decimal::ZERO),
            Self::Pik => (Decimal::ZERO, Decimal::ONE),
            Self::Split {
                cash_fraction,
                pik_fraction,
            } => (cash_fraction, pik_fraction),
        }
    }

    /// Returns the validated decimal cash and PIK shares for schedule generation.
    pub(crate) fn split_parts(self) -> finstack_quant_core::Result<(Decimal, Decimal)> {
        let (cash_fraction, pik_fraction) = self.fractions();
        if cash_fraction < Decimal::ZERO
            || cash_fraction > Decimal::ONE
            || pik_fraction < Decimal::ZERO
            || pik_fraction > Decimal::ONE
        {
            return Err(finstack_quant_core::Error::Validation(
                "cash and PIK fractions must lie in [0, 1]".to_string(),
            ));
        }
        if cash_fraction + pik_fraction != Decimal::ONE {
            return Err(finstack_quant_core::Error::Validation(
                "cash and PIK fractions must sum to one".to_string(),
            ));
        }
        Ok((cash_fraction, pik_fraction))
    }
}

/// Fixed-rate coupon specification.
///
/// This type combines the coupon quote, payment behavior, and schedule
/// conventions required to emit a fixed-rate leg.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(from = "RawFixedCouponSpec")]
#[cfg_attr(feature = "json-schema", schemars(!from))]
#[cfg_attr(feature = "json-schema", schemars(deny_unknown_fields))]
pub struct FixedCouponSpec {
    /// Coupon settlement behavior: cash, PIK, or an explicit split of the
    /// coupon amount.
    #[serde(default)]
    pub coupon_type: CouponType,
    /// Coupon rate as a decimal (e.g., 0.05 for 5%). Uses Decimal for exact representation.
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DecimalWire")
    )]
    pub rate: Decimal,
    /// Accrual and payment schedule conventions.
    #[serde(flatten)]
    pub schedule: ScheduleParams,
}

#[derive(serde::Deserialize)]
struct RawFixedCouponSpec {
    #[serde(default)]
    coupon_type: CouponType,
    rate: Decimal,
    #[serde(flatten)]
    schedule: ScheduleParams,
    #[serde(flatten)]
    _unknown_fields: finstack_quant_core::serde_guard::UnknownFieldGuard,
}

impl From<RawFixedCouponSpec> for FixedCouponSpec {
    fn from(raw: RawFixedCouponSpec) -> Self {
        let RawFixedCouponSpec {
            coupon_type,
            rate,
            schedule,
            _unknown_fields: _,
        } = raw;
        Self {
            coupon_type,
            rate,
            schedule,
        }
    }
}

/// How the fixings of one accrual period combine into the period rate.
///
/// One canonical enum for every floating leg and coupon: swaps, basis and
/// cross-currency legs, TRS financing, IR futures, FRN / loan / structured
/// credit coupons.
///
/// | Variant | Period rate | Typical use |
/// |---------|-------------|-------------|
/// | `simple` | One term fixing / forward over the period | EURIBOR, Term SOFR, legacy IBOR |
/// | `simple_average` | `(Σ rᵢ·dᵢ) / D` of daily overnight fixings | Averaged overnight loans, Fed-Funds futures |
/// | `compounded_in_arrears` | `[∏(1 + rᵢ·dᵢ/B) − 1]·B/D` | SOFR / SONIA / €STR / TONA OIS (lookback 0) |
/// | `compounded_with_observation_shift` | as above, observations and weights shifted | ISDA 2021 observation shift |
/// | `compounded_with_rate_cutoff` | as above, last fixings frozen | ARRC lockout / SWPM "Rate Cut-Off Days" |
///
/// Day counts are business days and must be non-negative.
///
/// # References
///
/// - ISDA 2021 Definitions, compounded RFR conventions `docs/REFERENCES.md#isda-2021-definitions`
/// - ARRC (2020). "SOFR: A User's Guide." `docs/REFERENCES.md#arrc-sofr-users-guide`
/// - BoE SONIA conventions `docs/REFERENCES.md#boe-sonia-key-features`
///
/// # Examples
///
/// ```
/// use finstack_quant_cashflows::builder::FloatingLegCompounding;
///
/// assert_eq!(FloatingLegCompounding::default(), FloatingLegCompounding::Simple);
/// assert_eq!(
///     FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
///     FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }
/// );
/// ```
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "snake_case")]
pub enum FloatingLegCompounding {
    /// Simple term-rate projection: one fixing or forward over the period.
    ///
    /// `Coupon = Notional × (Forward_Rate + Spread) × DCF`. This is the
    /// default; a registered overnight RFR index rejects it.
    #[default]
    Simple,

    /// Arithmetic average of daily overnight fixings weighted by accrual days,
    /// `Rate = (Σ rᵢ·dᵢ) / D`, for instruments that contractually specify a
    /// simple-average overnight index.
    SimpleAverage,

    /// Compounded in arrears (overnight RFR rates).
    ///
    /// `Coupon = Notional × [∏(1 + rᵢ·dᵢ/B) − 1]` over the daily observations
    /// of the accrual period.
    CompoundedInArrears {
        /// Business days by which observation dates move backward while the
        /// day-count weights stay on the original accrual dates ("lookback
        /// without observation shift", ISDA 2021 / ARRC). `0` is plain
        /// in-arrears, the cleared-OIS convention.
        #[cfg_attr(feature = "json-schema", schemars(range(min = 0, max = 31)))]
        lookback_days: u32,
    },

    /// Compounded in arrears with ISDA 2021 observation shift: both the
    /// observation dates and their day-count weights move back
    /// (ISDA 2021 Definitions Section 4.5(c)).
    CompoundedWithObservationShift {
        /// Business days to shift both observation dates and weights.
        #[cfg_attr(feature = "json-schema", schemars(range(min = 0, max = 31)))]
        shift_days: u32,
    },

    /// Compounded in arrears with a rate cut-off near the period end.
    ///
    /// The last `cutoff_days` business-day observations are frozen at the
    /// fixing immediately preceding them: for fixings `b_1..b_n` the source is
    /// `b_{n-cutoff}`, so a positive cut-off must leave a preceding fixing.
    /// Reference: ARRC, December 3, 2021 Statement, Appendix A ("Lockout").
    CompoundedWithRateCutoff {
        /// Business days before period end over which the rate is frozen.
        #[cfg_attr(feature = "json-schema", schemars(range(min = 0, max = 31)))]
        cutoff_days: u32,
    },
}

/// Overnight compounding conventions with explicit observation mechanics.
impl FloatingLegCompounding {
    /// USD SOFR with ISDA 2021 observation shift (2-day shift).
    pub fn sofr_observation_shift() -> Self {
        Self::CompoundedWithObservationShift { shift_days: 2 }
    }

    /// GBP SONIA with ISDA 2021 observation shift (5-day shift).
    pub fn sonia_observation_shift() -> Self {
        Self::CompoundedWithObservationShift { shift_days: 5 }
    }

    /// Compounded RFR with an end-of-period rate cut-off.
    ///
    /// # Arguments
    ///
    /// * `cutoff_days` - Business days before period end over which the
    ///   overnight rate is frozen.
    pub fn rate_cutoff(cutoff_days: u32) -> Self {
        Self::CompoundedWithRateCutoff { cutoff_days }
    }

    /// Whether the period rate is built from daily overnight fixings (every
    /// variant except [`Self::Simple`]).
    pub fn is_overnight(&self) -> bool {
        !matches!(self, Self::Simple)
    }
}

fn default_gearing() -> Decimal {
    FloatingRateSpec::DEFAULT_GEARING
}

fn default_reset_lag() -> i32 {
    FloatingRateSpec::DEFAULT_RESET_LAG_DAYS
}

/// Policy for handling floating rate projection failures.
///
/// The cashflow builder consults it whenever projecting a floating coupon
/// fails: a missing forward curve, a pre-cutoff observation with no
/// `FIXING:{index_id}` series supplied, a reset before the curve base
/// date, or an overnight or day-count projection error. It never fills a gap
/// in recorded history: when a curve and a fixing series are both supplied, a
/// missing pre-cutoff observation is an error under every policy.
///
/// A non-`Error` policy replaces the index for the whole coupon (every
/// overnight observation of the period, not only a failing one), logs
/// `warn!`, and the coupon still records the substituted index as its
/// `projected_index_rate`. The default (`Error`) surfaces failures
/// explicitly; the other variants are explicit opt-in degradation modes. The
/// bond LSMC pricer applies the policy per overnight observation instead.
///
/// # References
///
/// - `docs/REFERENCES.md#andersen-piterbarg-interest-rate-modeling`
/// - `docs/REFERENCES.md#hull-options-futures`
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "snake_case")]
pub enum FloatingRateFallback {
    /// Return an error with curve ID and reset date (strictest, safest).
    #[default]
    Error,
    /// Treat the index component as zero, so the coupon rate is the spread
    /// (plus any floors/caps/gearing). An explicit opt-in for spread-only
    /// projection when no forward curve is available; emits `warn!`.
    SpreadOnly,
    /// Use a fixed rate as the index component; emits `warn!`.
    ///
    /// The value is a **decimal annual rate**, not basis points: `0.045`
    /// means 4.5%. This differs from the bp-denominated spread/floor/cap
    /// fields on [`FloatingRateSpec`] because it substitutes directly for
    /// the projected index rate.
    FixedRate(
        #[serde(with = "finstack_quant_core::wire::decimal")]
        #[cfg_attr(
            feature = "json-schema",
            schemars(with = "finstack_quant_core::wire::DecimalWire")
        )]
        rust_decimal::Decimal,
    ),
}

impl FloatingRateFallback {
    /// Returns `true` when the variant is the default (`Error`).
    ///
    /// Used by serde `skip_serializing_if` to omit the field from JSON
    /// when it carries the default value.
    fn is_default(&self) -> bool {
        matches!(self, Self::Error)
    }

    /// Index rate to use when the floating rate cannot be observed or projected.
    ///
    /// # Arguments
    ///
    /// * `error` - Why the rate is unavailable; returned unchanged under
    ///   [`Self::Error`].
    ///
    /// # Errors
    ///
    /// Returns `error` when the policy is [`Self::Error`].
    pub fn index_rate(
        &self,
        error: finstack_quant_core::Error,
    ) -> finstack_quant_core::Result<f64> {
        match self {
            Self::Error => Err(error),
            Self::SpreadOnly => Ok(0.0),
            Self::FixedRate(rate) => Ok(rate.as_f64()),
        }
    }

    pub(crate) fn resolve_with_warning(
        &self,
        error: finstack_quant_core::Error,
        reset_date: Date,
        spread_bp: f64,
        message: &'static str,
    ) -> finstack_quant_core::Result<f64> {
        if !matches!(self, Self::Error) {
            tracing::warn!(
                reset_date = %reset_date,
                spread_bp = %spread_bp,
                fallback = ?self,
                error = %error,
                "{message}"
            );
        }
        self.index_rate(error)
    }
}

/// Where overnight index floors/caps are applied for daily-compounded rates.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "snake_case")]
pub enum OvernightIndexConstraintApplication {
    /// Apply index floors/caps to each sampled daily fixing before compounding.
    ///
    /// This matches common floored SOFR loan conventions.
    #[default]
    Daily,
    /// Apply index floors/caps once to the compounded period index rate.
    ///
    /// This preserves the historical period-level behavior for contracts that
    /// explicitly define floors/caps on the period index rate.
    Period,
}

impl OvernightIndexConstraintApplication {
    /// Returns true for the default daily application mode.
    fn is_default(&self) -> bool {
        matches!(self, Self::Daily)
    }
}

/// Canonical floating rate specification for all instruments.
///
/// Used by bonds, swaps, credit facilities, and structured products.
/// All instruments should compose this type rather than defining their own
/// floating rate specifications.
///
/// # Rate Calculation
///
/// The all-in rate is computed as:
/// 1. Look up forward rate from `forward_curve_id` curve for the accrual period
/// 2. Apply `index_floor_bp` / `index_cap_bp` to the index rate (if specified),
///    BEFORE adding spread
/// 3. Combine with `spread_bp` and `gearing`: `(index + spread) * gearing` by
///    default, `index * gearing + spread` when `gearing_includes_spread` is false
/// 4. Apply `all_in_floor_bp` / `all_in_cap_bp` to the result (if specified),
///    AFTER spread and gearing
///
/// Default formula: `all_in_bounds(gearing * (index_bounds(index) + spread))`
///
/// # Negative Rate Handling
///
/// Negative index rates are supported and will flow through calculations
/// unless constrained by floors. For markets with negative rates (EUR, JPY, CHF):
///
/// - Set `index_floor_bp: Some(0.0)` to floor the index at zero
/// - Set `all_in_floor_bp: Some(0.0)` to floor the total coupon at zero
/// - Omit floors to allow negative coupons (rare but valid in some structures)
///
/// The implementation does not reject negative rates; the policy is controlled
/// by the floor configuration.
///
/// # Seasoned Instruments (Historical Fixings)
///
/// Historical fixings **are supported** via the `MarketContext`: store a
/// `ScalarTimeSeries` under the canonical id `FIXING:{index_id}` (see
/// `finstack_quant_core::market_data::fixings`) containing realized index
/// observations. Observation dates strictly before the valuation cutoff then
/// resolve from that series instead of the curve. The cutoff is the forward
/// curve base date under `build` and the valuation date under `build_as_of`:
///
/// - **Overnight observations** (compounded/averaged paths) use exact-date
///   lookup on the index's fixing business days. Weekend and holiday carry
///   comes from each observation's accrual-day weight, so a missing required
///   business-day fixing is an error rather than reuse of an older fixing.
///   A partially seasoned compounding window mixes realized fixings and
///   curve-projected forwards with identical `(rate, days)` weighting.
/// - **Term-rate resets** use exact-date lookup on the (business-day
///   adjusted) reset date — a term rate fixes on a specific published date.
///   The fixing is the index rate only; gearing/spread/floors/caps apply on
///   top exactly as for projected rates.
///
/// An observation exactly on the cutoff prefers a published same-day fixing
/// when the series has one, otherwise projects on the curve clock.
///
/// The [`FloatingRateFallback`] policy applies when projection fails and never
/// fills a gap in a supplied fixing series (see its doc): `Error` (the
/// default) fails the build with a descriptive message naming the date,
/// index, and expected series id; `FixedRate(r)` uses `r` as the index rate
/// for the whole coupon; `SpreadOnly` projects spread-only.
///
/// # Example
///
/// ```rust
/// use finstack_quant_core::dates::Tenor;
/// use finstack_quant_cashflows::builder::{FloatingRateSpec, OvernightIndexConstraintApplication};
/// use rust_decimal_macros::dec;
///
/// // 3M SOFR + 200bps with 0% floor
/// let spec = FloatingRateSpec {
///     index_id: "USD-SOFR-3M".into(),
///     forward_curve_id: "USD-SOFR-3M".into(),
///     spread_bp: dec!(200.0),
///     gearing: dec!(1.0),
///     gearing_includes_spread: true,
///     index_floor_bp: Some(dec!(0.0)),
///     all_in_floor_bp: None,
///     all_in_cap_bp: None,
///     index_cap_bp: None,
///     overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
///     reset_frequency: Tenor::quarterly(),
///     index_tenor: None,
///     reset_lag_days: 2,
///     fixing_calendar_id: None,
///     compounding: None,
///     overnight_basis: None,
///     fallback: Default::default(),
/// };
/// ```
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct FloatingRateSpec {
    /// Contractual rate index used for historical observations in FIXING series.
    pub index_id: finstack_quant_core::types::IndexId,
    /// Forward curve identifier (e.g., "USD-SOFR-3M", "EUR-EURIBOR-6M").
    pub forward_curve_id: CurveId,

    /// Spread/margin over index in basis points. Uses Decimal for exact representation.
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DecimalWire")
    )]
    pub spread_bp: Decimal,

    /// Gearing/leverage multiplier (default: 1.0), applied before the all-in
    /// floor and cap; [`Self::gearing_includes_spread`] sets whether it also
    /// scales the spread.
    ///
    /// Example: gearing = 2.0 with the default `gearing_includes_spread`
    /// doubles `index + spread`.
    ///
    /// **Restriction:** gearing must be strictly positive (`gearing > 0`);
    /// projection rejects zero or negative gearing, so inverse floaters
    /// (negative gearing) are not currently expressible with this field.
    #[serde(default = "default_gearing")]
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DecimalWire")
    )]
    pub gearing: Decimal,

    /// Whether gearing includes the spread (default: true).
    ///
    /// - `true`: `rate = (index + spread) * gearing`
    /// - `false`: `rate = (index * gearing) + spread` (Affine model)
    #[serde(default = "default_gearing_includes_spread")]
    pub gearing_includes_spread: bool,

    /// Floor on index rate in basis points (applied to index component).
    ///
    /// Example: index_floor_bp = Some(0.0) ensures index rate >= 0%.
    #[serde(default)]
    #[serde(with = "finstack_quant_core::wire::optional_decimal")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "Option<finstack_quant_core::wire::DecimalWire>")
    )]
    pub index_floor_bp: Option<Decimal>,

    /// Floor on all-in rate in basis points (Min Coupon).
    ///
    /// Applied to the final calculated rate after gearing and spread.
    #[serde(default)]
    #[serde(with = "finstack_quant_core::wire::optional_decimal")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "Option<finstack_quant_core::wire::DecimalWire>")
    )]
    pub all_in_floor_bp: Option<Decimal>,

    /// Cap on all-in rate in basis points (applied after spread and gearing).
    ///
    /// Example: all_in_cap_bp = Some(1000.0) ensures all-in rate <= 10%.
    #[serde(default)]
    #[serde(with = "finstack_quant_core::wire::optional_decimal")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "Option<finstack_quant_core::wire::DecimalWire>")
    )]
    pub all_in_cap_bp: Option<Decimal>,

    /// Cap on index rate in basis points (applied to index component).
    #[serde(default)]
    #[serde(with = "finstack_quant_core::wire::optional_decimal")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "Option<finstack_quant_core::wire::DecimalWire>")
    )]
    pub index_cap_bp: Option<Decimal>,

    /// Index floor/cap application policy for overnight-compounded coupons.
    ///
    /// With changing principal, the builder retains daily compounded-rate
    /// increments. Any bound applied to the final period index or all-in
    /// rate contributes a uniform annual-rate adjustment over the coupon's
    /// contractual accrual time; interim cumulative prefixes are not bounded.
    #[serde(
        default,
        skip_serializing_if = "OvernightIndexConstraintApplication::is_default"
    )]
    pub overnight_index_constraints: OvernightIndexConstraintApplication,

    /// Index reset cadence, for instruments that reset inside a payment period.
    ///
    /// The bare cashflow builder does not read it: it observes one term fixing
    /// at each coupon period's accrual start, with the configured reset lag,
    /// and overnight methods observe their compiled daily fixing schedule. The
    /// revolving credit facility builds its intra-period reset grid from it.
    pub reset_frequency: Tenor,

    /// Expected term-index tenor, checked against the resolved forward curve.
    ///
    /// The named forward curve is already the term index (for example a 3M
    /// EURIBOR curve) and owns the quoted tenor. Projection is
    /// `fwd.rate(reset_date)`, not a FRA-style average over
    /// `[reset, reset + tenor]`. The builder and
    /// [`RateSpec::try_rate_for_period`](crate::builder::RateSpec::try_rate_for_period)
    /// reject schedules when it disagrees with the resolved curve's tenor by
    /// more than 10%; the curve remains authoritative. Ignored for
    /// overnight-compounded legs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index_tenor: Option<Tenor>,

    /// Reset lag in business days (e.g., 2 for T-2 SOFR convention).
    #[serde(default = "default_reset_lag")]
    pub reset_lag_days: i32,

    /// Optional calendar for rate fixing (reset lag).
    ///
    /// If not provided, defaults to the coupon schedule calendar.
    #[serde(default)]
    pub fixing_calendar_id: Option<finstack_quant_core::types::CalendarId>,

    /// How each accrual period's fixings combine into the period rate.
    ///
    /// An overnight variant (anything but `simple`) computes the period rate
    /// from daily overnight fixings. `simple` projects one term forward over
    /// the period. `None` leaves the choice to the instrument: pricers that
    /// know the index resolve it from the rate-index convention registry, and
    /// the bare cashflow builder treats it as `simple`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compounding: Option<FloatingLegCompounding>,

    /// Day-count basis for the overnight compounding denominator.
    ///
    /// This controls the annualization factor used when compounding daily
    /// overnight fixings (e.g., 360 for SOFR/€STR/TONA, 365 for SONIA).
    /// It is independent of the leg's accrual day count when set explicitly.
    ///
    /// When `None` and `compounding` is an overnight variant, the coupon
    /// `schedule.day_count` is used if it is `Act360` or `Act365F`. Other
    /// coupon day counts (for example `Thirty360`) error unless an explicit
    /// `Act360` or `Act365F` basis is supplied. Ignored when
    /// `compounding` is not an overnight variant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overnight_basis: Option<DayCount>,

    /// Policy when projecting a coupon fails; see [`FloatingRateFallback`]
    /// for when it applies and what it replaces.
    ///
    /// Defaults to `Error`, which surfaces projection failures.
    /// Set to `SpreadOnly` for spread-only projection, or `FixedRate(r)`
    /// to use a fixed index rate.
    #[serde(default, skip_serializing_if = "FloatingRateFallback::is_default")]
    pub fallback: FloatingRateFallback,
}

impl FloatingRateSpec {
    /// Whether the index floor/cap applies to each overnight observation.
    ///
    /// True for overnight compounding with
    /// [`OvernightIndexConstraintApplication::Daily`]; the period-level rate
    /// composition must then drop the index bounds, which the observation
    /// replay has already applied.
    #[must_use]
    pub fn applies_daily_index_bounds(&self) -> bool {
        self.compounding.is_some_and(|method| method.is_overnight())
            && self.overnight_index_constraints == OvernightIndexConstraintApplication::Daily
    }

    /// Validates the floating rate specification.
    ///
    /// # Validation Rules
    ///
    /// - `reset_lag_days` must be non-negative (fixing before accrual start)
    /// - Index floor must not exceed index cap (if both specified)
    /// - All-in floor must not exceed all-in cap (if both specified)
    ///
    /// # Errors
    ///
    /// Returns an error if the reset lag is negative, an index floor exceeds
    /// its index cap, or an all-in floor exceeds its all-in cap. Rates and
    /// spreads are quoted in basis points where the field name ends in `_bp`.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        finstack_quant_core::market_data::fixings::validate_fixing_index_id(
            self.index_id.as_str(),
        )?;
        if self.reset_lag_days < 0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "reset_lag_days must be non-negative; got {}",
                self.reset_lag_days
            )));
        }

        if let (Some(floor), Some(cap)) = (self.index_floor_bp, self.index_cap_bp)
            && floor > cap
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "index_floor_bp ({}) must not exceed index_cap_bp ({})",
                floor, cap
            )));
        }

        if let (Some(floor), Some(cap)) = (self.all_in_floor_bp, self.all_in_cap_bp)
            && floor > cap
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "all_in_floor_bp ({}) must not exceed all_in_cap_bp ({})",
                floor, cap
            )));
        }

        Ok(())
    }
}

fn default_gearing_includes_spread() -> bool {
    FloatingRateSpec::DEFAULT_GEARING_INCLUDES_SPREAD
}

impl FloatingRateSpec {
    /// Gearing applied when a spec omits it: `1` (the index passes through).
    pub(crate) const DEFAULT_GEARING: Decimal = Decimal::ONE;

    /// Whether gearing scales the spread when a spec omits it: `true`.
    pub(crate) const DEFAULT_GEARING_INCLUDES_SPREAD: bool = true;

    /// Reset lag in business days when a spec omits it: `2` (T-2).
    pub(crate) const DEFAULT_RESET_LAG_DAYS: i32 = 2;

    /// Shared preset skeleton: unit gearing, no floors/caps, `Error` fallback.
    fn preset(
        benchmark: &str,
        spread_bp: Decimal,
        reset_frequency: Tenor,
        index_tenor: Option<Tenor>,
        reset_lag_days: i32,
        fixing_calendar_id: &str,
    ) -> Self {
        Self {
            index_id: benchmark.into(),
            forward_curve_id: CurveId::from(benchmark),
            spread_bp,
            gearing: default_gearing(),
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
            reset_frequency,
            index_tenor,
            reset_lag_days,
            fixing_calendar_id: Some(fixing_calendar_id.into()),
            compounding: None,
            overnight_basis: None,
            fallback: FloatingRateFallback::Error,
        }
    }

    /// USD SOFR compounded in arrears (ARRC / ISDA 2021 conventions).
    ///
    /// Index id `USD-SOFR`, daily compounding in arrears on
    /// an Act/360 basis, no reset lag (the ARRC convention places the lag on
    /// payment, see [`super::ScheduleParams::usd_sofr_swap`]), `sofr` fixing
    /// calendar, unit gearing, no floors or caps, `Error` fallback. The fixing
    /// calendar follows Treasury repo value dates, including Good Friday
    /// closures, independently of the schedule's payment calendar.
    ///
    /// # Arguments
    ///
    /// * `spread_bp` - Spread over compounded SOFR in basis points
    ///   (`dec!(50)` means +50 bp per annum).
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_cashflows::builder::{FloatingLegCompounding, FloatingRateSpec};
    /// use rust_decimal_macros::dec;
    ///
    /// let spec = FloatingRateSpec::sofr(dec!(50));
    /// assert_eq!(spec.forward_curve_id.as_str(), "USD-SOFR");
    /// assert_eq!(spec.compounding, Some(FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }));
    /// assert!(spec.validate().is_ok());
    /// ```
    ///
    /// # References
    ///
    /// - `docs/REFERENCES.md#arrc-sofr-users-guide`
    pub fn sofr(spread_bp: Decimal) -> Self {
        Self {
            compounding: Some(FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }),
            overnight_basis: Some(DayCount::Act360),
            ..Self::preset("USD-SOFR", spread_bp, Tenor::quarterly(), None, 0, "sofr")
        }
    }

    /// GBP SONIA compounded in arrears (BoE / ISDA 2021 conventions).
    ///
    /// Index id `GBP-SONIA`, daily compounding in arrears on an
    /// Act/365F basis, no reset lag, GBLO fixing calendar, unit gearing, no
    /// floors or caps, `Error` fallback. Pair with
    /// [`super::ScheduleParams::gbp_sonia_swap`].
    ///
    /// # Arguments
    ///
    /// * `spread_bp` - Spread over compounded SONIA in basis points
    ///   (`dec!(25)` means +25 bp per annum).
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_cashflows::builder::FloatingRateSpec;
    /// use finstack_quant_core::dates::DayCount;
    /// use rust_decimal_macros::dec;
    ///
    /// let spec = FloatingRateSpec::sonia(dec!(25));
    /// assert_eq!(spec.forward_curve_id.as_str(), "GBP-SONIA");
    /// assert_eq!(spec.overnight_basis, Some(DayCount::Act365F));
    /// ```
    pub fn sonia(spread_bp: Decimal) -> Self {
        Self {
            compounding: Some(FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }),
            overnight_basis: Some(DayCount::Act365F),
            ..Self::preset("GBP-SONIA", spread_bp, Tenor::annual(), None, 0, "gblo")
        }
    }

    /// EUR 3-month EURIBOR term rate (ISDA 2006 EUR conventions).
    ///
    /// Index id `EUR-EURIBOR-3M`, one fixing per coupon period at its lagged
    /// accrual start, with a two-business-day reset lag on the TARGET2
    /// calendar, explicit 3M index
    /// tenor, unit gearing, no floors or caps, `Error` fallback.
    ///
    /// # Arguments
    ///
    /// * `spread_bp` - Spread over 3M EURIBOR in basis points
    ///   (`dec!(100)` means +100 bp per annum).
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_cashflows::builder::FloatingRateSpec;
    /// use finstack_quant_core::dates::Tenor;
    /// use rust_decimal_macros::dec;
    ///
    /// let spec = FloatingRateSpec::euribor_3m(dec!(100));
    /// assert_eq!(spec.forward_curve_id.as_str(), "EUR-EURIBOR-3M");
    /// assert_eq!(spec.index_tenor, Some(Tenor::quarterly()));
    /// assert_eq!(spec.reset_lag_days, 2);
    /// ```
    pub fn euribor_3m(spread_bp: Decimal) -> Self {
        Self::preset(
            "EUR-EURIBOR-3M",
            spread_bp,
            Tenor::quarterly(),
            Some(Tenor::quarterly()),
            2,
            "target2",
        )
    }
}

/// Floating coupon specification (composes FloatingRateSpec).
///
/// Used by the cashflow builder for instruments with floating rate coupons.
/// Embeds the canonical `FloatingRateSpec` for rate projection and adds
/// coupon-specific settings like payment frequency and PIK behavior.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(from = "RawFloatingCouponSpec")]
#[cfg_attr(feature = "json-schema", schemars(!from))]
#[cfg_attr(feature = "json-schema", schemars(deny_unknown_fields))]
pub struct FloatingCouponSpec {
    /// Floating rate specification (contains index, spread, floor, cap, etc).
    pub rate_spec: FloatingRateSpec,

    /// Coupon type (Cash/PIK/Split).
    #[serde(default)]
    pub coupon_type: CouponType,

    /// Accrual and payment schedule conventions.
    #[serde(flatten)]
    pub schedule: ScheduleParams,
}

#[derive(serde::Deserialize)]
struct RawFloatingCouponSpec {
    rate_spec: FloatingRateSpec,
    #[serde(default)]
    coupon_type: CouponType,
    #[serde(flatten)]
    schedule: ScheduleParams,
    #[serde(flatten)]
    _unknown_fields: finstack_quant_core::serde_guard::UnknownFieldGuard,
}

impl From<RawFloatingCouponSpec> for FloatingCouponSpec {
    fn from(raw: RawFloatingCouponSpec) -> Self {
        let RawFloatingCouponSpec {
            rate_spec,
            coupon_type,
            schedule,
            _unknown_fields: _,
        } = raw;
        Self {
            rate_spec,
            coupon_type,
            schedule,
        }
    }
}

/// Step-up/step-down coupon specification.
///
/// Defines a coupon that changes rate at specified dates, commonly used
/// in bank capital instruments (AT1/Tier 2) and some agency bonds.
///
/// The rate for each coupon period is determined by the last step date
/// that falls on or before the period start date. If no step has occurred,
/// the initial rate is used.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::dates::{Date, DayCount, Tenor, BusinessDayConvention, StubKind};
/// use finstack_quant_cashflows::builder::{CouponType, ScheduleParams, StepUpCouponSpec};
/// use rust_decimal_macros::dec;
/// use time::Month;
///
/// let spec = StepUpCouponSpec {
///     coupon_type: CouponType::Cash,
///     initial_rate: dec!(0.03),
///     step_schedule: vec![
///         (Date::from_calendar_date(2027, Month::January, 1).unwrap(), dec!(0.04)),
///         (Date::from_calendar_date(2029, Month::January, 1).unwrap(), dec!(0.05)),
///     ],
///     schedule: ScheduleParams {
///         frequency: Tenor::semi_annual(),
///         day_count: DayCount::Thirty360,
///         business_day_convention: BusinessDayConvention::Following,
///         calendar_id: "weekends_only".into(),
///         stub: StubKind::None,
///         end_of_month: false,
///         payment_lag_days: 0,
///         adjust_accrual_dates: false,
///         roll_rule: finstack_quant_cashflows::builder::RollRule::None,
///     },
/// };
/// ```
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(from = "RawStepUpCouponSpec")]
#[cfg_attr(feature = "json-schema", schemars(!from))]
#[cfg_attr(feature = "json-schema", schemars(deny_unknown_fields))]
pub struct StepUpCouponSpec {
    /// Coupon type (Cash/PIK/Split).
    #[serde(default)]
    pub coupon_type: CouponType,
    /// Initial coupon rate (annual, decimal). Used until the first step date.
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DecimalWire")
    )]
    pub initial_rate: Decimal,
    /// Step schedule: (effective_date, new_rate). Must be sorted by date.
    /// Each entry sets the rate from that date forward until the next step.
    ///
    /// **Date convention:** `effective_date` is compared against each
    /// accrual period's *unadjusted* `accrual_start`. Specify dates as
    /// unadjusted accrual-period boundaries (typically the issue date plus
    /// integer multiples of `frequency`); business-day adjustment is not
    /// applied here. The rate is set at accrual start (per market
    /// convention for step-up bonds).
    #[cfg_attr(
        feature = "json-schema",
        schemars(
            with = "Vec<(finstack_quant_core::wire::DateWire, finstack_quant_core::wire::DecimalWire)>"
        )
    )]
    pub step_schedule: Vec<(Date, Decimal)>,
    /// Accrual and payment schedule conventions.
    #[serde(flatten)]
    pub schedule: ScheduleParams,
}

#[derive(serde::Deserialize)]
struct RawStepUpCouponSpec {
    #[serde(default)]
    coupon_type: CouponType,
    initial_rate: Decimal,
    step_schedule: Vec<(Date, Decimal)>,
    #[serde(flatten)]
    schedule: ScheduleParams,
    #[serde(flatten)]
    _unknown_fields: finstack_quant_core::serde_guard::UnknownFieldGuard,
}

impl From<RawStepUpCouponSpec> for StepUpCouponSpec {
    fn from(raw: RawStepUpCouponSpec) -> Self {
        let RawStepUpCouponSpec {
            coupon_type,
            initial_rate,
            step_schedule,
            schedule,
            _unknown_fields: _,
        } = raw;
        Self {
            coupon_type,
            initial_rate,
            step_schedule,
            schedule,
        }
    }
}

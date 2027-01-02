//! Native price and volatility-index level curves.
//!
//! A source interpolates its quoted price or index levels in the original
//! curve clock. The market or contract identifies the asset, units and
//! delivery convention. An origin pillar is optional. Observed spot and
//! historical settlement fixings are separate market data.
//!
//! # Examples
//!
//! ```rust
//! use finstack_quant_core::market_data::term_structures::PriceCurve;
//! use finstack_quant_core::math::interp::InterpStyle;
//! use finstack_quant_core::dates::Date;
//! use time::Month;
//!
//! let base = Date::from_calendar_date(2025, Month::January, 1).expect("Valid date");
//! let curve = PriceCurve::builder("WTI-FORWARD")
//!     .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
//!     .day_count(finstack_quant_core::dates::DayCount::Act365F)
//!     .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
//!     .base_date(base)
//!     .knots([(0.0, 75.0), (0.25, 76.5), (0.5, 77.2), (1.0, 78.0)])
//!     .interp(InterpStyle::Linear)
//!     .build()
//!     .expect("PriceCurve builder should succeed");
//! assert!(curve.price(0.25).expect("valid pillar") > 0.0);
//! ```
//!
//! # References
//!
//! - Black, F. (1976). "The Pricing of Commodity Contracts." Journal of
//!   Financial Economics, 3(1-2), 167-179. `docs/REFERENCES.md#black-1976`
//! - Schwartz, E. S. (1997). "The Stochastic Behavior of Commodity Prices."
//!   Journal of Finance, 52(3), 923-973.
//! - Whaley, R. E. (2009). "Understanding the VIX." *Journal of Portfolio Management*,
//!   35(3), 98-105. `docs/REFERENCES.md#whaley-2009-vix`
//! - CBOE (2019). "VIX White Paper." CBOE Global Markets. `docs/REFERENCES.md#cboe-vix-white-paper`

use crate::math::interp::exact_f64_eq;

use super::common::factor::dated_points_to_knots;
use super::common::{CurveCalendar, signed_curve_year_fraction, validate_curve_clock};
use crate::market_data::bumps::{BumpMode, BumpSpec, BumpType, BumpUnits, Bumpable};
use crate::math::interp::{ExtrapolationPolicy, InterpStyle};
use crate::{
    dates::{Date, DayCount},
    error::InputError,
    math::interp::Interpolator,
    types::CurveId,
};

/// Level family a [`PriceCurve`] represents.
///
/// The kind determines level validation and the typed market-context lookup.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PriceCurveKind {
    /// Signed, finite forward prices, for example in USD per barrel.
    Price,
    /// Nonnegative volatility-index levels in index points.
    VolIndex,
}

impl PriceCurveKind {
    /// Canonical label: `"price"` or `"vol_index"`.
    ///
    /// This label is shared by the wire format and both host bindings.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Price => "price",
            Self::VolIndex => "vol_index",
        }
    }
}

impl std::fmt::Display for PriceCurveKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for PriceCurveKind {
    type Err = crate::Error;

    /// Parse the canonical label `"price"` or `"vol_index"` (exact match).
    fn from_str(s: &str) -> crate::Result<Self> {
        match s {
            "price" => Ok(Self::Price),
            "vol_index" => Ok(Self::VolIndex),
            other => Err(crate::Error::Validation(format!(
                "Invalid price curve kind {other:?}: expected \"price\" or \"vol_index\""
            ))),
        }
    }
}

/// Forward price curve for commodities, other price-based assets and
/// volatility indices.
///
/// Interpolates native quoted levels on an explicit time grid. Price levels
/// can be signed. Volatility-index levels are nonnegative index points.
///
/// # Thread Safety
///
/// Immutable after construction; safe to share via `Arc<PriceCurve>`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RawPriceCurve", into = "RawPriceCurve")]
pub struct PriceCurve {
    id: CurveId,
    kind: PriceCurveKind,
    base: Date,
    /// Day-count basis used for time calculations.
    day_count: DayCount,
    /// Resolved business-day calendar when required by the clock.
    calendar: Option<CurveCalendar>,
    /// Underlying interpolator.
    interp: Interpolator,
}

/// Raw serializable state of PriceCurve.
#[derive(Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawPriceCurve {
    /// Curve identifier
    pub id: String,
    /// Base date
    #[schemars(with = "crate::wire::DateWire")]
    #[serde(deserialize_with = "crate::wire::DateWire::deserialize_date")]
    pub base: Date,
    /// Day count convention
    pub day_count: DayCount,
    /// Native level family.
    pub level_kind: PriceCurveKind,
    /// Registered holiday calendar for the source clock.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calendar_id: Option<String>,
    /// Time/value pairs used to construct the curve
    pub knot_points: Vec<(f64, f64)>,
    /// Interpolation style
    pub interp_style: InterpStyle,
    /// Extrapolation policy
    pub extrapolation: ExtrapolationPolicy,
}

impl From<PriceCurve> for RawPriceCurve {
    fn from(curve: PriceCurve) -> Self {
        let knot_points: Vec<(f64, f64)> = curve
            .knots()
            .iter()
            .zip(curve.prices().iter())
            .map(|(&t, &price)| (t, price))
            .collect();

        RawPriceCurve {
            id: curve.id.to_string(),
            base: curve.base,
            day_count: curve.day_count,
            level_kind: curve.kind,
            calendar_id: curve.calendar.map(|cal| cal.id),
            knot_points,
            interp_style: curve.interp.style(),
            extrapolation: curve.interp.extrapolation(),
        }
    }
}

impl TryFrom<RawPriceCurve> for PriceCurve {
    type Error = crate::Error;

    fn try_from(state: RawPriceCurve) -> crate::Result<Self> {
        PriceCurve::builder(state.id)
            .kind(state.level_kind)
            .base_date(state.base)
            .day_count(state.day_count)
            .calendar_id_opt(state.calendar_id)
            .knots(state.knot_points)
            .interp(state.interp_style)
            .extrapolation(state.extrapolation)
            .build()
    }
}

/// Source conventions for converting dated price or volatility-index pillars.
#[derive(Clone, Debug)]
pub struct PriceCurveConventions {
    /// Signed prices or nonnegative volatility-index points.
    pub kind: PriceCurveKind,
    /// Day count measuring pillar times from the base date.
    pub day_count: DayCount,
    /// Interpolation of native levels. Log-linear requires positive levels.
    pub interp: InterpStyle,
    /// Policy outside the pillar range.
    pub extrapolation: ExtrapolationPolicy,
    /// Registered calendar or joint identifier, required for Bus/252.
    pub calendar_id: Option<String>,
}

impl PriceCurve {
    /// Return a copy of the curve with a uniform relative shift to its levels.
    ///
    /// # Arguments
    /// * `pct` - Signed percentage change applied to every knot. A value of
    ///   `2.5` increases each level by 2.5 percent.
    ///
    /// # Errors
    /// Returns a validation error if the bump is not finite, exceeds the
    /// representable levels, or would reverse a volatility-index curve.
    pub fn bump_parallel_pct(&self, pct: f64) -> crate::Result<Self> {
        self.apply_bump(BumpSpec {
            mode: BumpMode::Multiplicative,
            units: BumpUnits::Percent,
            value: pct,
            bump_type: BumpType::Parallel,
        })
    }

    /// Start building a price curve for the given `id`.
    ///
    /// # Arguments
    ///
    /// * `id` - Source identifier for typed price or volatility-index lookup.
    #[must_use]
    pub fn builder(id: impl Into<CurveId>) -> PriceCurveBuilder {
        PriceCurveBuilder {
            id: id.into(),
            kind: None,
            base: None,
            day_count: None,
            calendar_id: None,
            points: Vec::new(),
            style: None,
            extrapolation: None,
        }
    }

    /// Construct a flat price curve: one level for every delivery date.
    ///
    /// Two knots at `t = 0` and `t = 1` hold `level`, linearly interpolated
    /// with [`ExtrapolationPolicy::Flat`] tails, so `price(t) = level` at every
    /// nonnegative time.
    ///
    /// # Arguments
    ///
    /// * `id` - Market identifier of the price or volatility-index curve
    ///   (for example `"WTI-FORWARD"`).
    /// * `base_date` - Date at the origin of the curve's time axis.
    /// * `level` - The one forward price or index level, in the curve's native
    ///   quote unit; finite, and nonnegative for [`PriceCurveKind::VolIndex`].
    /// * `kind` - Quote family: [`PriceCurveKind::Price`] for commodity or
    ///   equity forwards, [`PriceCurveKind::VolIndex`] for volatility indices.
    /// * `day_count` - Explicit supported curve clock; it does not change the
    ///   level but is stored for the curve's time axis.
    ///
    /// # Errors
    ///
    /// Returns an error when `level` is not finite, is negative on a
    /// volatility-index curve, or `day_count` is not supported as a standalone
    /// curve clock.
    pub fn flat(
        id: impl Into<CurveId>,
        base_date: Date,
        level: f64,
        kind: PriceCurveKind,
        day_count: DayCount,
    ) -> crate::Result<Self> {
        Self::builder(id)
            .kind(kind)
            .base_date(base_date)
            .day_count(day_count)
            .knots([(0.0, level), (1.0, level)])
            .interp(InterpStyle::Linear)
            .extrapolation(ExtrapolationPolicy::Flat)
            .build()
    }

    /// Net convenience yield the curve implies against a discount curve at time `t`.
    ///
    /// Cost of carry prices a forward as `F(t) = F(0) * exp((r - y) * t)`, with
    /// `r` the continuously compounded zero rate of `discount` to `t` and `y`
    /// the convenience yield net of storage cost, so
    ///
    /// ```text
    /// y = -ln(DF(t) * F(t) / F(0)) / t
    /// ```
    ///
    /// as a decimal per year (`0.05` is 5%). `F(0)` is the curve's level at its
    /// base date, the spot it carries forward. A curve in backwardation has a
    /// net convenience yield above the rate.
    ///
    /// # Arguments
    ///
    /// * `discount` - Discount curve of the curve's currency; it must share the
    ///   price curve's base date and day count, so one `t` is one date on both.
    /// * `t` - Positive finite time in years from the base date.
    ///
    /// # Errors
    ///
    /// Returns a validation error when `t` is not positive and finite, the two
    /// curves have different base dates or day counts, or a level or discount
    /// factor is not positive.
    pub fn net_convenience_yield(
        &self,
        discount: &super::DiscountCurve,
        t: f64,
    ) -> crate::Result<f64> {
        if !t.is_finite() || t <= 0.0 {
            return Err(crate::Error::Validation(format!(
                "net convenience yield of PriceCurve '{}' needs a positive finite time, got {t}",
                self.id
            )));
        }
        if discount.base_date() != self.base || discount.day_count() != self.day_count {
            return Err(crate::Error::Validation(format!(
                "net convenience yield of PriceCurve '{}' needs a discount curve on its base date \
                 {} and day count {}; '{}' has {} and {}",
                self.id,
                self.base,
                self.day_count,
                discount.id(),
                discount.base_date(),
                discount.day_count()
            )));
        }
        let (spot, forward, df) = (self.price(0.0)?, self.price(t)?, discount.df(t)?);
        if spot <= 0.0 || forward <= 0.0 || df <= 0.0 {
            return Err(crate::Error::Validation(format!(
                "net convenience yield of PriceCurve '{}' needs positive levels and discount \
                 factor, got F(0) {spot}, F({t}) {forward}, DF {df}",
                self.id
            )));
        }
        Ok(-(df * forward / spot).ln() / t)
    }

    /// Construct a price curve from dated forward prices or index levels.
    ///
    /// # Arguments
    /// * `id` - Market identifier of the price or volatility-index curve.
    /// * `base_date` - Date at the origin of the curve's time axis.
    /// * `points` - Dated pillars ordered by increasing curve time, beginning
    ///   on or after the base date. Levels are in the curve's native quote unit.
    /// * `conventions` - Quote family, clock, interpolation and extrapolation.
    ///
    /// # Errors
    /// Rejects an unsupported clock, a malformed grid, or levels outside the
    /// domain of the selected source or interpolation.
    pub fn from_dates(
        id: impl Into<CurveId>,
        base_date: Date,
        points: &[(Date, f64)],
        conventions: PriceCurveConventions,
    ) -> crate::Result<Self> {
        let id = id.into();
        let calendar = validate_curve_clock(
            "PriceCurve",
            id.as_str(),
            conventions.day_count,
            conventions.calendar_id.as_deref(),
        )?;
        let knots = dated_points_to_knots(
            "PriceCurve",
            base_date,
            points,
            conventions.day_count,
            calendar.as_ref(),
        )?;
        Self::from_knots(id, base_date, conventions, calendar, knots)
    }

    /// Forward price at time `t` (in years from base date).
    ///
    /// An exact pillar returns its stored level. Between and beyond pillars,
    /// the explicit interpolation and tail policy govern the result.
    ///
    /// # Arguments
    /// * `t` - Finite nonnegative time in years from the source base date under its day count.
    ///
    /// # Returns
    /// The interpolated forward price at time `t`.
    ///
    /// # Errors
    /// Rejects negative or non-finite times, non-finite levels, unsupported extrapolation and
    /// negative volatility-index levels.
    #[inline]
    pub fn price(&self, t: f64) -> crate::Result<f64> {
        if !t.is_finite() || t < 0.0 {
            return Err(crate::Error::Validation(format!(
                "PriceCurve '{}' requires a finite nonnegative time, got {t}",
                self.id
            )));
        }
        let price = self.interp.interp(t)?;
        if !price.is_finite()
            || (self.kind == PriceCurveKind::VolIndex && price < 0.0)
            || (self.interp.style() == InterpStyle::LogLinear && price <= 0.0)
        {
            return Err(crate::Error::Validation(format!(
                "Invalid {} level {price} at time {t} on curve '{}'",
                self.kind, self.id
            )));
        }
        Ok(price)
    }

    /// Forward price on a specific calendar date.
    ///
    /// # Arguments
    /// * `date` - Target calendar date evaluated under [`Self::day_count`].
    ///
    /// # Errors
    /// Returns an error if `date` precedes the source base or if evaluation fails under [`Self::price`].
    pub fn price_on_date(&self, date: Date) -> crate::Result<f64> {
        self.price(self.source_time(date)?)
    }

    /// Map a supported date to original source time without evaluating a level.
    ///
    /// # Arguments
    ///
    /// * `date` - Delivery date on or after the original base. Uses this
    ///   curve's stored day count and calendar without adjusting the date.
    ///
    /// # Errors
    ///
    /// Returns an error for pre-base dates or failures of the source clock.
    pub fn source_time(&self, date: Date) -> crate::Result<f64> {
        if date < self.base {
            return Err(crate::Error::Validation(format!(
                "PriceCurve '{}' cannot evaluate {date} before its base {}",
                self.id, self.base
            )));
        }
        signed_curve_year_fraction(self.base, date, self.day_count, self.calendar.as_ref())
    }

    /// Registered calendar identifier used for dated curve queries.
    pub fn calendar_id(&self) -> Option<&str> {
        self.calendar.as_ref().map(|calendar| calendar.id.as_str())
    }

    /// Level family of this curve.
    #[must_use]
    #[inline]
    pub fn kind(&self) -> PriceCurveKind {
        self.kind
    }

    /// Day-count convention used for this curve.
    #[inline]
    pub fn day_count(&self) -> DayCount {
        self.day_count
    }

    /// Raw knot times used to construct the curve.
    #[inline]
    pub fn knots(&self) -> &[f64] {
        self.interp.knots()
    }

    /// Forward prices at each knot.
    #[inline]
    pub fn prices(&self) -> &[f64] {
        self.interp.values()
    }

    /// Curve identifier.
    #[inline]
    pub fn id(&self) -> &CurveId {
        &self.id
    }

    /// Valuation **base date**.
    #[inline]
    pub fn base_date(&self) -> Date {
        self.base
    }

    /// Interpolation style used by this curve.
    #[inline]
    pub fn interp_style(&self) -> InterpStyle {
        self.interp.style()
    }

    /// Extrapolation policy used by this curve.
    #[inline]
    pub fn extrapolation(&self) -> ExtrapolationPolicy {
        self.interp.extrapolation()
    }

    /// Number of knot points in the curve.
    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        self.knots().len()
    }

    /// Returns `true` if the curve has no knot points.
    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.knots().is_empty()
    }

    /// Builder pre-populated with this curve's metadata (kind, base date,
    /// day count, interpolation, extrapolation) without knots.
    /// Shared by every rebuild-style operation so no field is dropped.
    fn metadata_builder(&self, new_id: impl Into<CurveId>) -> PriceCurveBuilder {
        PriceCurve::builder(new_id)
            .kind(self.kind)
            .base_date(self.base)
            .day_count(self.day_count)
            .calendar_id_opt(self.calendar_id().map(str::to_owned))
            .interp(self.interp.style())
            .extrapolation(self.interp.extrapolation())
    }

    /// Rebuild this curve with replacement knots while preserving
    /// its id, kind, base date, day count, interpolation and extrapolation.
    ///
    /// # Arguments
    ///
    /// * `knots` - Replacement `(time, price)` pillars: times in year
    ///   fractions from the base date under the curve's day count, prices in
    ///   the curve's native price unit.
    ///
    /// # Errors
    ///
    /// Returns an error when the replacement knots violate the
    /// curve's validation or interpolation constraints.
    pub fn rebuild_with_knots<I>(&self, knots: I) -> crate::Result<Self>
    where
        I: IntoIterator<Item = (f64, f64)>,
    {
        self.metadata_builder(self.id.clone()).knots(knots).build()
    }
}

/// Fluent builder for [`PriceCurve`].
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::market_data::term_structures::PriceCurve;
/// use finstack_quant_core::dates::Date;
/// use time::Month;
///
/// let base = Date::from_calendar_date(2025, Month::January, 1).expect("Valid date");
/// let curve = PriceCurve::builder("WTI-FORWARD")
///     .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
///     .day_count(finstack_quant_core::dates::DayCount::Act365F)
///     .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
///     .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
///     .base_date(base)
///     .knots([(0.0, 75.0), (0.25, 76.5), (0.5, 77.2), (1.0, 78.0)])
///     .build()
///     .expect("PriceCurve builder should succeed");
/// assert!(curve.price(0.5).expect("valid pillar") > 75.0);
/// ```
pub struct PriceCurveBuilder {
    id: CurveId,
    kind: Option<PriceCurveKind>,
    base: Option<Date>,
    day_count: Option<DayCount>,
    calendar_id: Option<String>,
    points: Vec<(f64, f64)>,
    style: Option<InterpStyle>,
    extrapolation: Option<ExtrapolationPolicy>,
}

impl PriceCurveBuilder {
    /// Select the level family (signed prices or non-negative vol-index levels).
    ///
    /// # Arguments
    ///
    /// * `kind` - Quote family controlling whether negative levels are accepted when the curve is built.
    pub fn kind(mut self, kind: PriceCurveKind) -> Self {
        self.kind = Some(kind);
        self
    }

    /// Set the source valuation base date.
    ///
    /// # Arguments
    ///
    /// * `d` - First admissible query date, corresponding to zero on the source clock.
    pub fn base_date(mut self, d: Date) -> Self {
        self.base = Some(d);
        self
    }

    /// Choose the day-count convention for dated level queries.
    ///
    /// # Arguments
    ///
    /// * `day_count` - Source clock for mapping dates to year fractions. Bus/252 also requires a registered calendar.
    pub fn day_count(mut self, day_count: DayCount) -> Self {
        self.day_count = Some(day_count);
        self
    }

    /// Set the holiday calendar for the source day count.
    ///
    /// # Arguments
    ///
    /// * `calendar_id` - Registered calendar id or joint id required for Bus/252.
    pub fn calendar_id(mut self, calendar_id: impl Into<String>) -> Self {
        self.calendar_id = Some(calendar_id.into());
        self
    }

    /// Set an optional holiday calendar for the source day count.
    ///
    /// # Arguments
    ///
    /// * `calendar_id` - Registered calendar id, or `None` for a clock independent of holidays.
    pub fn calendar_id_opt(mut self, calendar_id: Option<String>) -> Self {
        self.calendar_id = calendar_id;
        self
    }

    /// Supply knot points `(t, forward_price)`.
    ///
    /// # Arguments
    ///
    /// * `pts` - `(time, price)` pillars appended to any already supplied:
    ///   times in years from the base date under the curve day count, prices
    ///   in the curve's native unit.
    pub fn knots<I>(mut self, pts: I) -> Self
    where
        I: IntoIterator<Item = (f64, f64)>,
    {
        self.points.extend(pts);
        self
    }

    /// Select interpolation style for this curve.
    ///
    /// # Arguments
    ///
    /// * `style` - Native level interpolation, one of linear, cubic Hermite or log-linear. Log-linear requires positive quotes.
    pub fn interp(mut self, style: InterpStyle) -> Self {
        self.style = Some(style);
        self
    }

    /// Set the extrapolation policy for out-of-bounds evaluation.
    ///
    /// # Arguments
    ///
    /// * `policy` - Hold the boundary level, extend the interpolant or reject queries outside the source pillars.
    pub fn extrapolation(mut self, policy: ExtrapolationPolicy) -> Self {
        self.extrapolation = Some(policy);
        self
    }

    /// Validate input and build the [`PriceCurve`].
    ///
    /// The kind, base date, clock, scalar interpolation style and tail
    /// policy must all be supplied. At least two strictly increasing
    /// nonnegative times with finite levels are required.
    ///
    /// # Errors
    ///
    /// Returns an error for missing source metadata, an incomplete clock,
    /// invalid pillars, a factor-only interpolation style or negative
    /// volatility-index levels.
    pub fn build(self) -> crate::Result<PriceCurve> {
        let missing =
            |field: &str| crate::Error::Validation(format!("PriceCurve requires {field}"));
        let kind = self.kind.ok_or_else(|| missing("kind"))?;
        let day_count = self.day_count.ok_or_else(|| missing("day_count"))?;
        let style = self.style.ok_or_else(|| missing("interp"))?;
        let extrapolation = self.extrapolation.ok_or_else(|| missing("extrapolation"))?;
        let calendar = validate_curve_clock(
            "PriceCurve",
            self.id.as_str(),
            day_count,
            self.calendar_id.as_deref(),
        )?;
        let base = self
            .base
            .ok_or_else(|| crate::Error::Validation("PriceCurve requires base_date".to_string()))?;
        PriceCurve::from_knots(
            self.id,
            base,
            PriceCurveConventions {
                kind,
                day_count,
                interp: style,
                extrapolation,
                calendar_id: self.calendar_id,
            },
            calendar,
            self.points,
        )
    }
}

impl PriceCurve {
    fn from_knots(
        id: CurveId,
        base: Date,
        conventions: PriceCurveConventions,
        calendar: Option<CurveCalendar>,
        raw_points: Vec<(f64, f64)>,
    ) -> crate::Result<Self> {
        let PriceCurveConventions {
            kind,
            day_count,
            interp: style,
            extrapolation,
            ..
        } = conventions;
        let (kvec, pvec): (Vec<f64>, Vec<f64>) = raw_points.into_iter().unzip();
        crate::math::interp::validate_knots(&kvec)?;

        if pvec.iter().any(|price| !price.is_finite()) {
            return Err(crate::Error::Validation(
                "price curve pillar values must be finite".to_string(),
            ));
        }

        if kvec[0] < 0.0 {
            return Err(crate::Error::Validation(
                "price curve pillar times must be nonnegative".into(),
            ));
        }
        if kind == PriceCurveKind::VolIndex {
            validate_non_negative_knots(&kvec, &pvec, "Volatility index level")?;
        }
        let knots = kvec.into_boxed_slice();
        let prices = pvec.into_boxed_slice();

        if matches!(
            style,
            InterpStyle::MonotoneConvex | InterpStyle::PiecewiseQuadraticForward
        ) {
            return Err(crate::Error::Validation(
                "Discount-factor forward interpolation does not apply to price levels".to_string(),
            ));
        }
        let interp = Interpolator::new(style, knots, prices, extrapolation)?;

        Ok(PriceCurve {
            id,
            kind,
            base,
            day_count,
            calendar,
            interp,
        })
    }
}

/// Direct parameter shocks change original source pillars in native units.
impl Bumpable for PriceCurve {
    fn apply_bump(&self, spec: BumpSpec) -> crate::Result<Self> {
        spec.validate()?;
        let relative = match (spec.mode, spec.units) {
            (BumpMode::Additive, BumpUnits::Fraction) => false,
            (BumpMode::Multiplicative, BumpUnits::Percent | BumpUnits::Factor) => true,
            _ => {
                return Err(InputError::UnsupportedBump {
                    reason: format!(
                        "unsupported price-curve shock {:?}/{:?}",
                        spec.mode, spec.units
                    ),
                }
                .into());
            }
        };
        if self.kind == PriceCurveKind::VolIndex
            && relative
            && ((spec.units == BumpUnits::Factor && spec.value < 0.0)
                || (spec.units == BumpUnits::Percent && spec.value < -100.0))
        {
            return Err(crate::Error::Validation(
                "relative shock would reverse volatility-index levels".into(),
            ));
        }
        if let BumpType::TriangularKeyRate {
            prev_bucket,
            target_bucket,
            next_bucket,
        } = spec.bump_type
            && (prev_bucket.is_some_and(|t| t < 0.0)
                || target_bucket < 0.0
                || next_bucket.is_some_and(|t| t < 0.0))
        {
            return Err(crate::Error::Validation(
                "price shock bucket times must be nonnegative".into(),
            ));
        }
        let mut supported = false;
        let mut points = Vec::with_capacity(self.len());
        let magnitude = if spec.units == BumpUnits::Percent {
            let normalized = spec.value / 100.0;
            if normalized == 0.0 && spec.value != 0.0 {
                return Err(crate::Error::Validation(
                    "relative price shock underflow".into(),
                ));
            }
            normalized
        } else {
            spec.value
        };
        let identity = if spec.units == BumpUnits::Factor {
            1.0
        } else {
            0.0
        };
        for (&time, &price) in self.knots().iter().zip(self.prices()) {
            let w = spec.bump_type.weight(time);
            supported |= w > 0.0;
            let candidate = if w == 0.0 || exact_f64_eq(spec.value, identity) {
                price
            } else if !relative {
                magnitude.mul_add(w, price)
            } else {
                let multiplier = if spec.units == BumpUnits::Factor {
                    if exact_f64_eq(w, 1.0) {
                        magnitude
                    } else {
                        magnitude.mul_add(w, 1.0 - w)
                    }
                } else {
                    spec.value.mul_add(w, 100.0) / 100.0
                };
                let value = if spec.units == BumpUnits::Percent && magnitude.abs() < 0.5 {
                    price.mul_add(magnitude * w, price)
                } else {
                    price * multiplier
                };
                if value == 0.0 && price != 0.0 && multiplier != 0.0 {
                    return Err(crate::Error::Validation(format!(
                        "price shock underflow at {time}"
                    )));
                }
                value
            };
            points.push((time, candidate));
        }
        if !supported {
            return Err(crate::Error::Validation(
                "price shock has no support on any source pillar".into(),
            ));
        }
        self.rebuild_with_knots(points)
    }
}

// Knot helpers specific to signed price pillars.

/// Validate that all values in a knot slice are non-negative.
///
/// Returns a descriptive error that includes the tenor and value for quick diagnosis.
fn validate_non_negative_knots(
    knots: &[f64],
    values: &[f64],
    value_label: &str,
) -> crate::Result<()> {
    for (i, (&t, &v)) in knots.iter().zip(values.iter()).enumerate() {
        if v < 0.0 {
            return Err(crate::Error::Validation(format!(
                "{value_label} must be non-negative at t={t:.6}: value={v:.8} (index {i})"
            )));
        }
    }
    Ok(())
}

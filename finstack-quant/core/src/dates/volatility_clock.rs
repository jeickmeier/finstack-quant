//! Volatility clock tying option expiry year fractions to a valuation reference date and day-count convention.

use crate::dates::{Date, DayCount, DayCountContext, DayCountContextState, HolidayCalendar};

/// Explicit day-count clock translating calendar expiry dates into year fractions
/// relative to a surface or cube reference date.
///
/// Market data objects such as [`FxDeltaVolSurface`](crate::market_data::surfaces::FxDeltaVolSurface)
/// attach an optional `VolatilityClock` so downstream pricers can validate that
/// the surface anchor matches `as_of` and bridge between instrument day-counts
/// and surface variance time without silently assuming a day-count convention.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::dates::{DayCount, DayCountContextState, VolatilityClock};
/// use time::macros::date;
///
/// let clock = VolatilityClock::new(
///     date!(2025 - 01 - 15),
///     DayCount::Act365F,
///     DayCountContextState::default(),
/// )?;
/// let t = clock.expiry_time(date!(2026 - 01 - 15))?;
/// assert!((t - 1.0).abs() < 1e-12);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields, try_from = "VolatilityClockFields")]
#[derive(schemars::JsonSchema)]
#[schemars(!try_from, deny_unknown_fields)]
pub struct VolatilityClock {
    /// Valuation reference date anchored to year fraction `0.0`.
    #[schemars(with = "crate::wire::DateWire")]
    reference_date: Date,
    /// Day-count convention used to measure expiry times from `reference_date`.
    day_count: DayCount,
    /// Owned, canonicalized day-count context parameters.
    #[serde(default)]
    context: DayCountContextState,
    /// Cached calendar handle resolved once during [`VolatilityClock::new`]
    /// (which also backs `Deserialize` via `TryFrom<VolatilityClockFields>`).
    #[serde(skip)]
    #[schemars(skip)]
    resolved_calendar: Option<&'static dyn HolidayCalendar>,
}

impl core::fmt::Debug for VolatilityClock {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("VolatilityClock")
            .field("reference_date", &self.reference_date)
            .field("day_count", &self.day_count)
            .field("context", &self.context)
            .finish()
    }
}

impl PartialEq for VolatilityClock {
    fn eq(&self, other: &Self) -> bool {
        self.reference_date == other.reference_date
            && self.day_count == other.day_count
            && self.context == other.context
    }
}

impl Eq for VolatilityClock {}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct VolatilityClockFields {
    #[serde(deserialize_with = "crate::wire::DateWire::deserialize_date")]
    reference_date: Date,
    day_count: DayCount,
    #[serde(default)]
    context: DayCountContextState,
}

impl TryFrom<VolatilityClockFields> for VolatilityClock {
    type Error = crate::Error;

    fn try_from(fields: VolatilityClockFields) -> Result<Self, Self::Error> {
        Self::new(fields.reference_date, fields.day_count, fields.context)
    }
}

impl VolatilityClock {
    /// Construct and validate a [`VolatilityClock`].
    ///
    /// Resolves `context` against the calendar registry, verifies that `context`
    /// satisfies `day_count` requirements, and stores the re-canonicalized context
    /// (for example canonical composite calendar ordering such as `"TARGET2+USNY"`).
    ///
    /// # Arguments
    ///
    /// * `reference_date` - Valuation anchor date corresponding to expiry time `0.0`.
    /// * `day_count` - Day-count convention used to translate expiry dates into
    ///   annualized year fractions.
    /// * `context` - Owned day-count context parameters such as calendar identifier,
    ///   frequency, or business-day basis required by `day_count`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error`] when `context` references an unknown calendar,
    /// fails structural validation, or cannot evaluate the day count at the reference date.
    pub fn new(
        reference_date: Date,
        day_count: DayCount,
        context: DayCountContextState,
    ) -> crate::Result<Self> {
        day_count.validate_annualized_clock()?;
        let ctx = context.to_ctx()?;
        day_count.year_fraction(reference_date, reference_date, ctx)?;
        let canonical_context = DayCountContextState::try_from(ctx)?;
        Ok(Self {
            reference_date,
            day_count,
            context: canonical_context,
            resolved_calendar: ctx.calendar,
        })
    }

    /// Return the clock's valuation reference date (`t = 0.0`).
    #[must_use]
    pub const fn get_reference_date(&self) -> Date {
        self.reference_date
    }

    /// Return the day-count convention used by this clock.
    #[must_use]
    pub const fn get_day_count(&self) -> DayCount {
        self.day_count
    }

    /// Return the canonicalized day-count context state stored by this clock.
    #[must_use]
    pub const fn get_context(&self) -> &DayCountContextState {
        &self.context
    }

    /// Compute the annualized year fraction from `reference_date` to `expiry_date`.
    ///
    /// # Arguments
    ///
    /// * `expiry_date` - Option expiration calendar date on or after `reference_date`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Input`] with [`crate::InputError::InvalidDateRange`]
    /// when `expiry_date < self.get_reference_date()`, or a validation error when
    /// the stored context cannot evaluate `day_count.year_fraction`.
    pub fn expiry_time(&self, expiry_date: Date) -> crate::Result<f64> {
        let ctx = DayCountContext {
            calendar: self.resolved_calendar,
            frequency: self.context.get_frequency(),
            bus_basis: self.context.get_bus_basis(),
            coupon_period: self.context.get_coupon_period(),
            end_is_termination_date: self.context.get_end_is_termination_date(),
        };
        self.day_count
            .year_fraction(self.reference_date, expiry_date, ctx)
    }
}

#[cfg(test)]
mod tests {
    use super::VolatilityClock;
    use crate::dates::{DayCount, DayCountContextState};
    use time::macros::date;

    #[test]
    fn one_one_volatility_clock_is_rejected_on_restore() {
        let base = time::macros::date!(2025 - 01 - 01);
        let tomorrow = time::macros::date!(2025 - 01 - 02);
        assert!(
            crate::market_data::term_structures::DiscountCurve::flat(
                "USD",
                base,
                0.05,
                DayCount::OneOne
            )
            .is_err()
        );
        let discount = crate::market_data::term_structures::DiscountCurve::flat(
            "USD",
            base,
            0.05,
            DayCount::Act365F,
        )
        .unwrap();
        // ACT/365F with 1, 365 and 3652 days, calculated offline with
        // 60-digit Decimal. The tolerance covers curve interpolation.
        for (date, expected) in [
            (tomorrow, 0.999_863_023_080_825_1),
            (date!(2026 - 01 - 01), 0.951_229_424_500_714),
            (date!(2035 - 01 - 01), 0.606_364_509_690_466_8),
        ] {
            assert!((discount.df_on_date(date).unwrap() - expected).abs() < 1e-12);
        }
        assert_eq!(
            DayCount::OneOne
                .year_fraction(base, tomorrow, crate::dates::DayCountContext::default())
                .unwrap(),
            1.0
        );
        let clock = serde_json::json!({"reference_date": "2025-01-01", "day_count": "one_one", "context": {}});
        let err = serde_json::from_value::<VolatilityClock>(clock).unwrap_err();
        assert!(err.to_string().contains("annualized"), "{err}");
    }

    #[test]
    fn try_new_canonicalizes_composite_calendar_and_validates_day_count() {
        let state = DayCountContextState::new(
            Some(" usny + TARGET2+usny ".to_string()),
            None,
            None,
            None,
            None,
        )
        .expect("valid composite calendar");
        let clock = VolatilityClock::new(date!(2025 - 01 - 15), DayCount::Bus252, state)
            .expect("valid Bus252 clock");
        assert_eq!(clock.get_reference_date(), date!(2025 - 01 - 15));
        assert_eq!(clock.get_day_count(), DayCount::Bus252);
        assert_eq!(clock.get_context().get_calendar_id(), Some("target2+usny"));
        assert!(
            clock
                .expiry_time(date!(2025 - 07 - 15))
                .expect("expiry_time")
                > 0.0
        );
        assert!(clock.expiry_time(date!(2025 - 01 - 14)).is_err());

        let missing_cal = VolatilityClock::new(
            date!(2025 - 01 - 15),
            DayCount::Bus252,
            DayCountContextState::default(),
        );
        assert!(missing_cal.is_err());
    }

    #[test]
    fn serde_round_trip_and_rejects_invalid_or_unknown_fields() {
        let clock = VolatilityClock::new(
            date!(2025 - 01 - 15),
            DayCount::Act365F,
            DayCountContextState::default(),
        )
        .expect("valid clock");
        let json = serde_json::to_value(&clock).expect("serialize");
        let roundtrip: VolatilityClock = serde_json::from_value(json).expect("deserialize");
        assert_eq!(roundtrip, clock);

        let minimal = serde_json::json!({
            "reference_date": "2025-01-15",
            "day_count": "act_365f"
        });
        assert!(serde_json::from_value::<VolatilityClock>(minimal).is_ok());

        let invalid_bus252 = serde_json::json!({
            "reference_date": "2025-01-15",
            "day_count": "bus_252"
        });
        assert!(serde_json::from_value::<VolatilityClock>(invalid_bus252).is_err());

        let unknown_field = serde_json::json!({
            "reference_date": "2025-01-15",
            "day_count": "act_365f",
            "extra": true
        });
        assert!(serde_json::from_value::<VolatilityClock>(unknown_field).is_err());
    }

    #[test]
    fn deserialized_bus252_joint_clock_populates_cached_calendar_and_preserves_wire() {
        let state =
            DayCountContextState::new(Some("nyse+gblo".to_string()), None, None, None, None)
                .expect("valid joint calendar");
        let original = VolatilityClock::new(date!(2025 - 01 - 15), DayCount::Bus252, state)
            .expect("valid clock");
        let serialized = serde_json::to_string(&original).expect("serialize");
        let restored: VolatilityClock = serde_json::from_str(&serialized).expect("deserialize");
        assert!(restored.resolved_calendar.is_some());
        assert_eq!(restored, original);
        assert_eq!(
            serde_json::to_string(&restored).expect("reserialize"),
            serialized
        );
        let expiry = date!(2026 - 01 - 15);
        assert_eq!(
            restored.expiry_time(expiry).expect("restored").to_bits(),
            original.expiry_time(expiry).expect("original").to_bits()
        );
    }

    #[test]
    fn coupon_clock_must_be_defined_at_its_reference_date() {
        let start = date!(2025 - 03 - 19);
        let end = date!(2025 - 06 - 18);
        let context =
            DayCountContextState::new(None, None, None, Some((start, end)), None).unwrap();
        let clock = VolatilityClock::new(start, DayCount::Act365L, context.clone()).unwrap();
        assert_eq!(clock.expiry_time(start).unwrap(), 0.0);

        let outside = date!(2026 - 01 - 01);
        assert!(VolatilityClock::new(outside, DayCount::Act365L, context).is_err());
        let mut state = serde_json::to_value(clock).unwrap();
        state["reference_date"] = serde_json::json!("2026-01-01");
        assert!(serde_json::from_value::<VolatilityClock>(state).is_err());
    }
}

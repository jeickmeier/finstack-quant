//! Position types for holding instruments in a portfolio.

use crate::book::BookId;
use crate::error::{Error, Result};
use crate::types::{AttributeValue, EntityId, PositionId};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
use finstack_quant_valuations::instruments::json_loader::instrument_json_of;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Unit of position measurement.
///
/// The unit describes how the `quantity` on a [`Position`] should be interpreted.
/// Callers should treat it as part of the valuation contract, not display-only
/// metadata.
///
/// # Scaling contract
///
/// Position value is ``scale_factor(unit) * instrument.value()``. The instrument
/// is already built with its deal notional (or face, or one share). Each variant
/// defines the scale factor explicitly:
///
/// | Variant       | Scale factor              | Quantity interpretation              |
/// |---------------|---------------------------|--------------------------------------|
/// | `Units`       | `quantity`                | Number of instrument units/shares    |
/// | `Notional(_)` | `quantity`                | Lot multiplier (`1` = one deal)      |
/// | `FaceValue`   | `quantity`                | Held face-value multiplier           |
/// | `Percentage`  | `quantity / 100`          | Percentage points of the instrument  |
///
/// ## `Notional` semantics
///
/// `Notional(ccy)` means the instrument stores the deal notional and
/// `quantity` is a lot multiplier: `1` is one deal, `2` is two deals.
/// Position PV is ``quantity × instrument.value()``. Do not build the
/// instrument with unit notional of 1 and put the dollar notional in
/// `quantity`.
///
/// Optional `Notional(Some(ccy))` validates currency against the
/// instrument's native PV currency. It does not change the scale factor.
/// [`Position::scale_value`] returns a currency-mismatch error when it
/// disagrees with the monetary amount's currency.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PositionUnit {
    /// Number of units/shares (for equities, baskets). Scale factor = `quantity`.
    #[default]
    Units,

    /// Lot multiplier for a notional-quoted instrument, optionally tagged
    /// with a currency (for derivatives, FX).
    ///
    /// Scale factor = `quantity`. The instrument already carries deal
    /// notional; `1` is one deal and `2` is two deals. The optional
    /// [`Currency`] is a validation tag and does not alter scaling.
    Notional(Option<Currency>),

    /// Face value of debt instruments (for bonds, loans). Scale factor = `quantity`.
    FaceValue,

    /// Percentage of ownership where the value represents percentage points.
    ///
    /// For example, 50.0 means 50%, not 0.50. The scaling logic always divides
    /// by 100 to convert to a decimal multiplier.
    Percentage,
}

impl PositionUnit {
    /// Instrument-value multiplier for `quantity` held in this unit: a
    /// `Percentage` holding of `50.0` scales by `0.5`; every other unit scales
    /// by the quantity itself.
    pub(crate) fn scale_of(self, quantity: f64) -> f64 {
        match self {
            Self::Units | Self::Notional(_) | Self::FaceValue => quantity,
            Self::Percentage => quantity / 100.0,
        }
    }

    /// Inverse of [`Self::scale_of`]: the quantity in this unit that gives `scale`.
    pub(crate) fn quantity_of(self, scale: f64) -> f64 {
        match self {
            Self::Units | Self::Notional(_) | Self::FaceValue => scale,
            Self::Percentage => scale * 100.0,
        }
    }
}

impl std::str::FromStr for PositionUnit {
    type Err = crate::Error;

    /// Parse a unit-only position unit from its serde name.
    ///
    /// Accepts the snake_case serde names of the unit variants: `units`,
    /// `face_value` and `percentage`. `Notional` carries an optional currency
    /// and has no bare-string form; supply it in its serde mapping form
    /// (`{"notional": "USD"}` or `{"notional": null}`) instead.
    ///
    /// # Arguments
    ///
    /// * `s` - Unit name; matching is exact (no trimming, no case folding).
    ///
    /// # Errors
    ///
    /// Returns an invalid-input error naming the unrecognised text, including
    /// a bare `notional`.
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s {
            "units" => Ok(Self::Units),
            "face_value" => Ok(Self::FaceValue),
            "percentage" => Ok(Self::Percentage),
            other => Err(crate::Error::invalid_input(format!(
                "unknown position unit {other:?}; expected one of units, face_value, \
                 percentage, or the mapping {{\"notional\": <currency or null>}}"
            ))),
        }
    }
}

/// A position in an instrument.
///
/// Represents a holding of a specific quantity of an instrument,
/// belonging to an entity. Positions track the instrument reference,
/// quantity, and metadata for aggregation and analysis.
#[derive(Clone)]
pub struct Position {
    /// Unique identifier for this position
    pub position_id: PositionId,

    /// Entity that owns this position
    pub entity_id: EntityId,

    /// Instrument identifier (for reference/lookup)
    pub instrument_id: String,

    /// The actual instrument being held
    pub instrument: Arc<dyn Instrument>,

    /// Signed quantity (positive=long, negative=short).
    ///
    /// For [`PositionUnit::Notional`], this is a lot multiplier (`1` = one
    /// deal), not a dollar notional.
    pub quantity: f64,

    /// Unit of measurement for the quantity
    pub unit: PositionUnit,

    /// Optional book identifier for hierarchical organization
    pub book_id: Option<BookId>,

    /// Position-level attributes for grouping, filtering, and constraints
    pub attributes: IndexMap<String, AttributeValue>,

    /// Additional metadata
    pub meta: IndexMap<String, serde_json::Value>,
}

/// Serializable position specification (without `Arc<dyn Instrument>`).
///
/// This struct allows positions to be serialized and deserialized by storing
/// the instrument definition as JSON rather than a trait object.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PositionSpec {
    /// Position identifier
    pub position_id: PositionId,
    /// Entity identifier
    pub entity_id: EntityId,
    /// Instrument identifier (for reference/lookup)
    pub instrument_id: String,
    /// Instrument definition for full serialization (optional)
    ///
    /// If `None`, the position can still be serialized but cannot be
    /// reconstructed without an external instrument registry.
    pub instrument_spec: Option<InstrumentJson>,
    /// Signed quantity. For [`PositionUnit::Notional`], a lot multiplier.
    pub quantity: f64,
    /// Unit of measurement
    pub unit: PositionUnit,
    /// Optional book identifier
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub book_id: Option<BookId>,
    /// Position-level attributes for grouping, filtering, and constraints
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub attributes: IndexMap<String, AttributeValue>,
    /// Additional metadata
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub meta: IndexMap<String, serde_json::Value>,
}

impl Position {
    /// Create a new position.
    ///
    /// # Arguments
    ///
    /// * `position_id` - Unique identifier for the position.
    /// * `entity_id` - Owning entity identifier.
    /// * `instrument_id` - Identifier of the underlying instrument.
    /// * `instrument` - Shared pointer to the instrument implementation.
    /// * `quantity` - Signed quantity of the instrument (must be finite).
    /// * `unit` - Interpretation of the quantity.
    ///
    /// # Returns
    ///
    /// A fully constructed position with empty tags and metadata.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidInput`] if `quantity` is NaN or infinite, or if
    /// `unit` is [`PositionUnit::Percentage`] and `quantity` is outside
    /// `[-100.0, 100.0]`.
    ///
    /// # Examples
    ///
    /// ```
    /// use finstack_quant_portfolio::position::{Position, PositionUnit};
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_valuations::instruments::rates::deposit::Deposit;
    /// use std::sync::Arc;
    /// use time::macros::date;
    ///
    /// # fn main() -> finstack_quant_portfolio::Result<()> {
    /// let instrument = Deposit::builder()
    ///     .id("DEP_1M".into())
    ///     .notional(Money::from((1_000_000_i64, Currency::USD)))
    ///     .start_date(date!(2024-01-01))
    ///     .maturity(date!(2024-02-01))
    ///     .day_count(finstack_quant_core::dates::DayCount::Act360)
    ///     .discount_curve_id("USD".into())
    ///         .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing)
    ///     .build()
    ///     .expect("example deposit should build");
    ///
    /// let position = Position::new(
    ///     "POS_001",
    ///     "ENTITY_A",
    ///     "DEP_1M",
    ///     Arc::new(instrument),
    ///     1.0,
    ///     PositionUnit::Units,
    /// )?;
    ///
    /// assert_eq!(position.instrument_id, "DEP_1M");
    /// # Ok(())
    /// # }
    /// ```
    pub fn new(
        position_id: impl Into<PositionId>,
        entity_id: impl Into<EntityId>,
        instrument_id: impl Into<String>,
        instrument: Arc<dyn Instrument>,
        quantity: f64,
        unit: PositionUnit,
    ) -> Result<Self> {
        let pos_id: PositionId = position_id.into();

        validate_position_quantity(quantity, unit).map_err(|err| match err {
            Error::InvalidInput(message) => {
                Error::invalid_input(format!("{message} (position_id: {pos_id})"))
            }
            other => other,
        })?;

        if quantity.abs() > 1e15 {
            tracing::warn!(
                position_id = %pos_id,
                quantity,
                "Unusually large position quantity"
            );
        }

        Ok(Self {
            position_id: pos_id,
            entity_id: entity_id.into(),
            instrument_id: instrument_id.into(),
            instrument,
            quantity,
            unit,
            book_id: None,
            attributes: IndexMap::new(),
            meta: IndexMap::new(),
        })
    }

    /// Assign this position to a book.
    ///
    /// # Arguments
    ///
    /// * `book_id` - Book identifier for hierarchical organization.
    ///
    /// # Returns
    ///
    /// The updated position for fluent chaining.
    #[must_use]
    pub fn with_book(mut self, book_id: impl Into<BookId>) -> Self {
        self.book_id = Some(book_id.into());
        self
    }

    /// Add an attribute to the position.
    ///
    /// # Arguments
    ///
    /// * `key` - Attribute key.
    /// * `value` - Attribute value (text or numeric).
    ///
    /// # Returns
    ///
    /// The updated position for fluent chaining.
    pub fn with_attribute(
        mut self,
        key: impl Into<String>,
        value: impl Into<AttributeValue>,
    ) -> Self {
        self.attributes.insert(key.into(), value.into());
        self
    }

    /// Add metadata.
    ///
    /// # Arguments
    ///
    /// * `key` - Metadata key.
    /// * `value` - Arbitrary JSON value.
    ///
    /// # Returns
    ///
    /// The updated position for fluent chaining.
    #[must_use]
    pub fn with_meta(mut self, key: impl Into<String>, value: serde_json::Value) -> Self {
        self.meta.insert(key.into(), value);
        self
    }

    /// Scale native money once using the signed Decimal holding multiplier.
    ///
    /// Percentage quantities are in percentage points and are divided by
    /// 100 before scaling. The monetary amount never passes through a float.
    ///
    /// # Arguments
    ///
    /// * `value` - Monetary value to scale, typically from `instrument.value()`.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::CurrencyMismatch`] if `self.unit` is
    /// [`PositionUnit::Notional`] with a specified currency that disagrees with
    /// `value.currency()`, or a core input/overflow error if the scaled amount
    /// cannot be represented as [`Money`].
    ///
    /// # Examples
    ///
    /// ```
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_portfolio::position::{Position, PositionUnit};
    /// use finstack_quant_valuations::instruments::rates::deposit::Deposit;
    /// use std::sync::Arc;
    /// use time::macros::date;
    ///
    /// # fn main() -> finstack_quant_portfolio::Result<()> {
    /// let instrument = Deposit::builder()
    ///     .id("DEP_1M".into())
    ///     .notional(Money::from((1_000_000_i64, Currency::USD)))
    ///     .start_date(date!(2024-01-01))
    ///     .maturity(date!(2024-02-01))
    ///     .day_count(finstack_quant_core::dates::DayCount::Act360)
    ///     .discount_curve_id("USD".into())
    ///         .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing)
    ///     .build()
    ///     .expect("example deposit should build");
    ///
    /// let position = Position::new(
    ///     "POS_001",
    ///     "ENTITY_A",
    ///     "DEP_1M",
    ///     Arc::new(instrument),
    ///     50.0,
    ///     PositionUnit::Percentage,
    /// )?;
    ///
    /// let scaled = position.scale_value(Money::from((200_i64, Currency::USD))).expect("valid scale_value fixture");
    /// assert_eq!(scaled.amount(), 100.0);
    /// # Ok(())
    /// # }
    /// ```
    pub fn scale_value(&self, value: Money) -> crate::Result<Money> {
        if let PositionUnit::Notional(Some(notional_currency)) = self.unit
            && notional_currency != value.currency()
        {
            return Err(finstack_quant_core::Error::CurrencyMismatch {
                expected: notional_currency,
                actual: value.currency(),
            }
            .into());
        }
        Ok(value.checked_mul(self.signed_scale()?)?)
    }

    pub(crate) fn signed_scale(&self) -> crate::Result<rust_decimal::Decimal> {
        validate_position_quantity(self.quantity, self.unit)?;
        if self.unit == PositionUnit::Percentage {
            // Move the decimal point before admission, so the percentage
            // cannot lose digits to either a float or Decimal division.
            let text = self.quantity.to_string();
            Ok(finstack_quant_core::decimal::parse_decimal(&format!(
                "{text}e-2"
            ))?)
        } else {
            Ok(finstack_quant_core::decimal::f64_to_decimal(self.quantity)?)
        }
    }

    /// Exact signed sizing of a portfolio roll, before any monetary multiplication.
    pub(crate) fn carry_position(&self) -> crate::Result<finstack_quant_scenarios::CarryPosition> {
        if self.instrument_id != self.instrument.id() {
            return Err(crate::Error::invalid_input(
                "scenario carry instrument identifier differs from the holding",
            ));
        }
        if !matches!(self.unit, PositionUnit::Units | PositionUnit::Percentage) {
            return Err(crate::Error::invalid_input(
                "scenario carry requires signed units or percentage points",
            ));
        }
        Ok(finstack_quant_scenarios::CarryPosition {
            position_id: self.position_id.to_string(),
            instrument_id: self.instrument.id().to_owned(),
            scale: self.signed_scale()?.into(),
        })
    }

    /// Unit-aware scale factor applied to instrument P&L or PV.
    ///
    /// Returns the multiplier defined by [`PositionUnit`]: `quantity` for
    /// `Units`, `Notional` (lot count), and `FaceValue`; `quantity / 100`
    /// for `Percentage`. Callers that compute raw P&L (not `Money`) should
    /// multiply by this factor to honor the scaling contract.
    ///
    /// This complements [`Self::scale_value`] for callers that work in
    /// `f64` rather than [`Money`] (e.g. factor-model stress engines that
    /// return currency-less P&L deltas).
    #[inline]
    pub fn scale_factor(&self) -> f64 {
        self.unit.scale_of(self.quantity)
    }

    /// Convert this position to a serializable specification.
    ///
    /// Attempts to extract the instrument JSON representation if the instrument
    /// implements the conversion. Returns `None` for `instrument_spec` if conversion
    /// is not supported.
    ///
    /// # Returns
    ///
    /// A serializable `PositionSpec` carrying tags, metadata, and an optional
    /// instrument payload.
    pub fn to_spec(&self) -> PositionSpec {
        let instrument_spec = instrument_json_of(self.instrument.as_ref());

        PositionSpec {
            position_id: self.position_id.clone(),
            entity_id: self.entity_id.clone(),
            instrument_id: self.instrument_id.clone(),
            instrument_spec,
            quantity: self.quantity,
            unit: self.unit,
            book_id: self.book_id.clone(),
            attributes: self.attributes.clone(),
            meta: self.meta.clone(),
        }
    }

    /// Reconstruct a Position from a specification.
    ///
    /// # Arguments
    ///
    /// * `spec` - The position specification to reconstruct
    ///
    /// # Returns
    ///
    /// Reconstructed runtime position with a live instrument trait object.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] if:
    /// - The quantity is invalid (NaN/Inf)
    /// - The instrument specification cannot be converted to an instrument
    pub fn from_spec(spec: PositionSpec) -> Result<Self> {
        let PositionSpec {
            position_id,
            entity_id,
            instrument_id,
            instrument_spec,
            quantity,
            unit,
            book_id,
            attributes,
            meta,
        } = spec;

        let instrument = if let Some(instr_json) = instrument_spec {
            Arc::from(instr_json.into_boxed().map_err(|e| {
                Error::invalid_input(format!("Failed to convert instrument JSON: {}", e))
            })?)
        } else {
            return Err(Error::invalid_input(
                "Cannot reconstruct position without instrument_spec".to_string(),
            ));
        };

        let mut position = Self::new(
            position_id,
            entity_id,
            instrument_id,
            instrument,
            quantity,
            unit,
        )?;
        position.book_id = book_id;
        position.attributes = attributes;
        position.meta = meta;
        Ok(position)
    }
}

/// Validate that a position quantity is finite and within unit bounds.
pub(crate) fn validate_position_quantity(quantity: f64, unit: PositionUnit) -> Result<()> {
    if !quantity.is_finite() {
        return Err(Error::invalid_input(format!(
            "Position quantity must be finite, got: {quantity}"
        )));
    }
    if matches!(unit, PositionUnit::Percentage) && quantity.abs() > 100.0 {
        return Err(Error::invalid_input(format!(
            "Percentage quantity must be between -100.0 and 100.0, got: {quantity}"
        )));
    }
    Ok(())
}

impl std::fmt::Debug for Position {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Position")
            .field("position_id", &self.position_id)
            .field("entity_id", &self.entity_id)
            .field("instrument_id", &self.instrument_id)
            .field("quantity", &self.quantity)
            .field("unit", &self.unit)
            .field("book_id", &self.book_id)
            .field("attributes", &self.attributes)
            .field("meta", &self.meta)
            .finish_non_exhaustive()
    }
}

/// Compares all structural holding fields (`position_id`, `entity_id`,
/// `instrument_id`, `quantity`, `unit`, `book_id`, `attributes`, and `meta`).
///
/// The opaque `instrument` trait object is not compared because [`Instrument`]
/// does not implement `PartialEq`; callers comparing full instrument payloads
/// should compare [`Position::to_spec`].
impl PartialEq for Position {
    fn eq(&self, other: &Self) -> bool {
        self.position_id == other.position_id
            && self.entity_id == other.entity_id
            && self.instrument_id == other.instrument_id
            && self.quantity == other.quantity
            && self.unit == other.unit
            && self.book_id == other.book_id
            && self.attributes == other.attributes
            && self.meta == other.meta
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_valuations::instruments::rates::deposit::Deposit;
    use time::macros::date;

    #[test]
    fn position_unit_from_str_agrees_with_serde() {
        use std::str::FromStr;
        for name in ["units", "face_value", "percentage"] {
            let parsed = PositionUnit::from_str(name).expect("unit variant");
            let via_serde: PositionUnit =
                serde_json::from_value(serde_json::Value::String(name.to_string()))
                    .expect("serde unit variant");
            assert_eq!(parsed, via_serde);
        }
        // `Notional` has no bare-string form in serde, so `from_str` rejects
        // it too and both input paths accept the same vocabulary.
        assert!(PositionUnit::from_str("notional").is_err());
        assert!(serde_json::from_value::<PositionUnit>(serde_json::json!("notional")).is_err());
        let err = PositionUnit::from_str("bogus").expect_err("unknown unit");
        assert!(err.to_string().contains("\"bogus\""), "{err}");
    }

    #[test]
    fn test_position_creation() {
        let deposit = Deposit::builder()
            .id("DEP_1M".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .start_date(date!(2024 - 01 - 01))
            .maturity(date!(2024 - 02 - 01))
            .day_count(finstack_quant_core::dates::DayCount::Act360)
            .discount_curve_id("USD".into())
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .expect("test should succeed");

        let position = Position::new(
            "POS_001",
            "FUND_A",
            "DEP_1M",
            Arc::new(deposit),
            1.0,
            PositionUnit::Units,
        )
        .expect("test should succeed")
        .with_attribute("type", "cash")
        .with_attribute("rating", "AAA");

        assert_eq!(position.position_id, "POS_001");
        assert_eq!(position.entity_id, "FUND_A");
        assert_eq!(position.instrument_id, "DEP_1M");
        assert!(position.quantity > 0.0);
        assert_eq!(
            position.attributes.get("type"),
            Some(&AttributeValue::Text("cash".to_string()))
        );
    }

    #[test]
    fn test_position_unit_serialization() {
        let unit = PositionUnit::Notional(Some(Currency::USD));
        let json = serde_json::to_string(&unit).expect("test should succeed");
        assert!(json.contains("notional"));
    }

    #[test]
    fn percentage_quantity_above_one_hundred_is_rejected() {
        let deposit = Deposit::builder()
            .id("DEP_1M".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .start_date(date!(2024 - 01 - 01))
            .maturity(date!(2024 - 02 - 01))
            .day_count(finstack_quant_core::dates::DayCount::Act360)
            .discount_curve_id("USD".into())
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .expect("test should succeed");

        let err = Position::new(
            "POS_001",
            "FUND_A",
            "DEP_1M",
            Arc::new(deposit),
            100.0001,
            PositionUnit::Percentage,
        )
        .expect_err("percentage quantities above 100 should be invalid");

        assert!(err.to_string().contains("Percentage quantity"));
    }

    #[test]
    fn minor1_percentage_quantity_below_negative_one_hundred_is_rejected() {
        let deposit = Deposit::builder()
            .id("DEP_1M".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .start_date(date!(2024 - 01 - 01))
            .maturity(date!(2024 - 02 - 01))
            .day_count(finstack_quant_core::dates::DayCount::Act360)
            .discount_curve_id("USD".into())
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .expect("test should succeed");

        let err = Position::new(
            "POS_001",
            "FUND_A",
            "DEP_1M",
            Arc::new(deposit),
            -100.0001,
            PositionUnit::Percentage,
        )
        .expect_err("minor 1: percentage quantities below -100 should be invalid");

        assert!(err.to_string().contains("Percentage quantity"));
    }

    #[test]
    fn notional_two_lots_scales_deal_pv_not_unit_notional() {
        let deposit = Deposit::builder()
            .id("DEP_1M".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .start_date(date!(2024 - 01 - 01))
            .maturity(date!(2024 - 02 - 01))
            .day_count(finstack_quant_core::dates::DayCount::Act360)
            .discount_curve_id("USD".into())
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .expect("test should succeed");

        let position = Position::new(
            "POS_2LOT",
            "FUND_A",
            "DEP_1M",
            Arc::new(deposit),
            2.0,
            PositionUnit::Notional(Some(Currency::USD)),
        )
        .expect("two-lot notional position should build");

        assert_eq!(position.scale_factor(), 2.0);
        let deal_pv = Money::from((1_000_000_i64, Currency::USD));
        let scaled = position
            .scale_value(deal_pv)
            .expect("valid scale_value fixture");
        assert_eq!(scaled.amount(), 2_000_000.0);
    }

    #[test]
    fn scale_value_enforces_notional_currency_match() {
        let deposit = Deposit::builder()
            .id("DEP_1M".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .start_date(date!(2024 - 01 - 01))
            .maturity(date!(2024 - 02 - 01))
            .day_count(finstack_quant_core::dates::DayCount::Act360)
            .discount_curve_id("USD".into())
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .expect("deposit");
        let deposit: Arc<dyn Instrument> = Arc::new(deposit);

        let eur_notional = Position::new(
            "POS_EUR",
            "FUND_A",
            "DEP_1M",
            Arc::clone(&deposit),
            2.0,
            PositionUnit::Notional(Some(Currency::EUR)),
        )
        .expect("position");

        let mismatch = eur_notional
            .scale_value(Money::from((1_000_i64, Currency::USD)))
            .expect_err("Notional(Some(EUR)) must reject USD value");
        assert!(matches!(
            mismatch,
            crate::Error::Core(finstack_quant_core::Error::CurrencyMismatch {
                expected: Currency::EUR,
                actual: Currency::USD
            })
        ));

        let matched = eur_notional
            .scale_value(Money::from((1_000_i64, Currency::EUR)))
            .expect("matching EUR currency should scale");
        assert_eq!(matched, Money::from((2_000_i64, Currency::EUR)));

        let untagged = Position::new(
            "POS_UNTAGGED",
            "FUND_A",
            "DEP_1M",
            deposit,
            2.0,
            PositionUnit::Notional(None),
        )
        .expect("untagged notional position");
        assert_eq!(
            untagged
                .scale_value(Money::from((1_000_i64, Currency::USD)))
                .expect("Notional(None) accepts any currency"),
            Money::from((2_000_i64, Currency::USD))
        );
    }

    #[test]
    fn partial_eq_compares_all_structural_fields_and_debug_includes_book_id() {
        let deposit = Deposit::builder()
            .id("DEP_1M".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .start_date(date!(2024 - 01 - 01))
            .maturity(date!(2024 - 02 - 01))
            .day_count(finstack_quant_core::dates::DayCount::Act360)
            .discount_curve_id("USD".into())
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .expect("deposit");

        let base = Position::new(
            "POS_001",
            "FUND_A",
            "DEP_1M",
            Arc::new(deposit),
            10.0,
            PositionUnit::Units,
        )
        .expect("base position")
        .with_book("RATES")
        .with_attribute("desk", "core")
        .with_meta("owner", serde_json::json!("alpha"));

        let equal_copy = base.clone();
        assert_eq!(base, equal_copy);

        let debug_text = format!("{base:?}");
        assert!(
            debug_text.contains("book_id") && debug_text.contains("RATES"),
            "Debug output must include book_id: {debug_text}"
        );

        let mut diff_position_id = base.clone();
        diff_position_id.position_id = PositionId::new("POS_002");
        assert_ne!(base, diff_position_id);

        let mut diff_entity = base.clone();
        diff_entity.entity_id = EntityId::new("FUND_B");
        assert_ne!(base, diff_entity);

        let mut diff_instrument_id = base.clone();
        diff_instrument_id.instrument_id = "DEP_2M".to_string();
        assert_ne!(base, diff_instrument_id);

        let mut diff_quantity = base.clone();
        diff_quantity.quantity = 11.0;
        assert_ne!(base, diff_quantity);

        let mut diff_unit = base.clone();
        diff_unit.unit = PositionUnit::FaceValue;
        assert_ne!(base, diff_unit);

        let mut diff_book = base.clone();
        diff_book.book_id = Some(BookId::new("CREDIT"));
        assert_ne!(base, diff_book);

        let mut no_book = base.clone();
        no_book.book_id = None;
        assert_ne!(base, no_book);

        let mut diff_attr = base.clone();
        diff_attr.attributes.insert(
            "desk".to_string(),
            AttributeValue::Text("macro".to_string()),
        );
        assert_ne!(base, diff_attr);

        let mut diff_meta = base.clone();
        diff_meta
            .meta
            .insert("owner".to_string(), serde_json::json!("beta"));
        assert_ne!(base, diff_meta);
    }
}

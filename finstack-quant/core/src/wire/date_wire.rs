//! Checked calendar-date strings for persisted data.

use serde::{Deserialize, Deserializer, Serialize};
use time::Date;

/// A proleptic Gregorian calendar date in canonical YYYY-MM-DD or -YYYY-MM-DD
/// form, including year 0000. Years range from -9999 to 9999. Runtime admission
/// checks the exact day of the month and leap years.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(transparent)]
#[schemars(transparent)]
pub struct DateWire(
    #[schemars(
        with = "String",
        regex(
            pattern = r"^(?:[0-9]{4}|-(?:[1-9][0-9]{3}|0[1-9][0-9]{2}|00[1-9][0-9]|000[1-9]))-(?:0[1-9]|1[0-2])-(?:0[1-9]|[12][0-9]|3[01])$"
        )
    )]
    pub Date,
);

impl<'de> Deserialize<'de> for DateWire {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::deserialize_date(deserializer).map(Self)
    }
}

impl DateWire {
    /// Require the exact calendar string emitted by the date writer.
    ///
    /// # Arguments
    ///
    /// * `deserializer` - Input for a calendar date. Ordinal arrays, alternate
    ///   spellings and impossible dates are rejected.
    pub fn deserialize_date<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Date, D::Error> {
        let text = String::deserialize(deserializer)?;
        let date = Date::deserialize(serde::de::value::StrDeserializer::<D::Error>::new(&text))?;
        if date.to_string() != text {
            return Err(serde::de::Error::custom(
                "expected a canonical calendar date",
            ));
        }
        Ok(date)
    }

    /// Restore a nullable calendar date.
    ///
    /// # Arguments
    ///
    /// * `deserializer` - A canonical date string or JSON null for an absent date.
    pub fn deserialize_optional<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<Date>, D::Error> {
        Ok(Option::<Self>::deserialize(deserializer)?.map(|date| date.0))
    }

    /// Restore an ordered list of calendar dates.
    ///
    /// # Arguments
    ///
    /// * `deserializer` - Array of canonical date strings, preserving order and multiplicity.
    pub fn deserialize_dates<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Vec<Date>, D::Error> {
        Ok(Vec::<Self>::deserialize(deserializer)?
            .into_iter()
            .map(|date| date.0)
            .collect())
    }

    pub(crate) fn nullable_dates<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Vec<Option<Date>>, D::Error> {
        Ok(Vec::<Option<Self>>::deserialize(deserializer)?
            .into_iter()
            .map(|item| item.map(|date| date.0))
            .collect())
    }

    pub(crate) fn period<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<(Date, Date)>, D::Error> {
        Ok(Option::<(Self, Self)>::deserialize(deserializer)?.map(|(a, b)| (a.0, b.0)))
    }

    pub(crate) fn observations<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Vec<(Date, f64)>, D::Error> {
        Ok(Vec::<(Self, f64)>::deserialize(deserializer)?
            .into_iter()
            .map(|(date, value)| (date.0, value))
            .collect())
    }

    pub(crate) fn date_map<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<std::collections::BTreeMap<String, Date>, D::Error> {
        Ok(
            std::collections::BTreeMap::<String, Self>::deserialize(deserializer)?
                .into_iter()
                .map(|(key, date)| (key, date.0))
                .collect(),
        )
    }
}

//! Covenant operating metric identifiers and metric lookup sources.

use crate::engine::value::CovenantValue;
use finstack_quant_core::FxHashMap;
use finstack_quant_core::contract::{LoadLimits, deserialize_json_value, parse_json_value};
use finstack_quant_core::decimal::parse_decimal;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, InputError, Result};
use std::collections::BTreeSet;

mod metric_id {
    /// Marker for [`CovenantMetricId`].
    #[derive(Debug, Clone, Copy, Default, schemars::JsonSchema)]
    pub struct CovenantMetricTag;

    /// String-backed identifier for a covenant operating metric.
    ///
    /// These identifiers are conventionally aligned with `finstack-quant-statements`
    /// node IDs such as `debt_to_ebitda`, `ebitda`, `interest_coverage`, and
    /// `dscr`, but this crate intentionally has no compile-time dependency on
    /// `finstack-quant-statements`.
    ///
    /// Alias of [`finstack_quant_core::types::Id`].
    pub type CovenantMetricId = finstack_quant_core::types::Id<CovenantMetricTag>;
}

pub use metric_id::CovenantMetricId;

/// Source of typed covenant operating metric values.
pub trait CovenantMetricSource: Send + Sync {
    /// Return the typed metric value for the requested covenant operating metric.
    ///
    /// # Arguments
    ///
    /// * `metric` - Exact covenant metric identifier to look up.
    ///
    /// # Errors
    ///
    /// Returns [`InputError::NotFound`] when the metric is unavailable, or a
    /// validation error if the source value cannot be represented in its type.
    fn get_metric(&self, metric: &CovenantMetricId) -> Result<CovenantValue>;
}

/// Map-backed metric source for tests, bindings, and simple callers.
///
/// Hosts pass a plain `{metric_id: value}` map where each value is a finite
/// JSON number (`Scalar`), exact decimal string (`Decimal`), or `Money` object.
#[derive(Debug, Clone, Default)]
pub struct HashMapMetricSource {
    metrics: FxHashMap<CovenantMetricId, CovenantValue>,
}

impl HashMapMetricSource {
    /// Create a metric source from `(metric_id, value)` pairs, rejecting blank
    /// and duplicate keys before storing values.
    ///
    /// Values are validated when read by an applicable covenant test so unused
    /// metrics do not fail unrelated evaluations.
    ///
    /// # Arguments
    ///
    /// * `metrics` - `(metric_id, value)` pairs; each id converts into a
    ///   [`CovenantMetricId`] and each value converts into a [`CovenantValue`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if any metric identifier is blank or appears
    /// more than once.
    pub fn from_pairs<I, K, V>(metrics: I) -> Result<Self>
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<CovenantMetricId>,
        V: Into<CovenantValue>,
    {
        let mut seen = BTreeSet::new();
        let mut map = FxHashMap::default();
        for (raw_key, raw_value) in metrics {
            let key: CovenantMetricId = raw_key.into();
            if key.as_str().trim().is_empty() {
                return Err(Error::Validation("Metric key must not be empty".into()));
            }
            if !seen.insert(key.as_str().to_owned()) {
                return Err(Error::Validation(format!(
                    "Duplicate metric key '{}'",
                    key.as_str()
                )));
            }
            map.insert(key, raw_value.into());
        }
        Ok(Self { metrics: map })
    }

    /// Parse a JSON object mapping metric IDs to typed [`CovenantValue`]s.
    ///
    /// Duplicate object keys at any depth and blank metric keys are rejected.
    /// Each value must be a finite JSON number (`Scalar`), an exact decimal
    /// string (`Decimal`), or a strict `Money` object (`Money`).
    ///
    /// # Arguments
    ///
    /// * `json` - UTF-8 JSON object keyed by exact covenant metric identifiers.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when `json` is malformed, contains duplicate
    /// object keys, is not a JSON object, has a blank key, or contains an invalid
    /// metric value.
    pub fn from_json(json: &str) -> Result<Self> {
        let limits = LoadLimits::default();
        let value = parse_json_value(json.as_bytes(), &limits)
            .map_err(|e| Error::Validation(format!("Invalid metric map JSON: {e}")))?;
        let serde_json::Value::Object(map) = value else {
            return Err(Error::Validation(
                "Invalid metric map JSON: expected a JSON object".into(),
            ));
        };
        let mut metrics = FxHashMap::with_capacity_and_hasher(map.len(), Default::default());
        for (key, raw_val) in map {
            if key.trim().is_empty() {
                return Err(Error::Validation("Metric key must not be empty".into()));
            }
            let parsed = decode_metric_value(&key, raw_val, &limits)?;
            metrics.insert(CovenantMetricId::from(key), parsed);
        }
        Ok(Self { metrics })
    }
}

pub(crate) fn decode_metric_value(
    key: &str,
    raw_val: serde_json::Value,
    limits: &LoadLimits,
) -> Result<CovenantValue> {
    match raw_val {
        serde_json::Value::Number(num) => match num.as_f64() {
            Some(number) if number.is_finite() => Ok(CovenantValue::Scalar(number)),
            _ => Err(Error::Validation(format!(
                "Metric '{key}' must be a finite JSON number"
            ))),
        },
        serde_json::Value::String(text) => parse_decimal(&text)
            .map(CovenantValue::Decimal)
            .map_err(|e| Error::Validation(format!("Metric '{key}' is not a valid decimal: {e}"))),
        serde_json::Value::Object(_) => deserialize_json_value::<Money>(raw_val, limits)
            .map(CovenantValue::Money)
            .map_err(|e| Error::Validation(format!("Metric '{key}' is not a valid Money: {e}"))),
        _ => Err(Error::Validation(format!(
            "Metric '{key}' must be a JSON number, exact decimal string, or Money object"
        ))),
    }
}

impl CovenantMetricSource for HashMapMetricSource {
    fn get_metric(&self, metric: &CovenantMetricId) -> Result<CovenantValue> {
        self.metrics
            .get(metric)
            .copied()
            .ok_or_else(|| InputError::NotFound {
                id: format!("metric:{}", metric.as_str()),
            })
            .map_err(Into::into)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use rust_decimal_macros::dec;

    #[test]
    fn from_json_reads_typed_metric_values() {
        let source = HashMapMetricSource::from_json(
            r#"{"debt_to_ebitda": 3.5, "capex": "12500000.25", "liquidity": {"amount": "100.50", "currency": "USD"}}"#,
        )
        .expect("typed map parses");
        assert_eq!(
            source
                .get_metric(&CovenantMetricId::from("debt_to_ebitda"))
                .expect("ratio"),
            CovenantValue::Scalar(3.5)
        );
        assert_eq!(
            source
                .get_metric(&CovenantMetricId::from("capex"))
                .expect("decimal"),
            CovenantValue::Decimal(dec!(12500000.25))
        );
        assert_eq!(
            source
                .get_metric(&CovenantMetricId::from("liquidity"))
                .expect("money"),
            CovenantValue::Money(Money::from_decimal(dec!(100.50), Currency::USD))
        );
    }

    #[test]
    fn from_pairs_rejects_blank_and_duplicate_keys() {
        let blank = HashMapMetricSource::from_pairs([("  ", 1.0)]).expect_err("blank rejected");
        assert_eq!(
            blank.to_string(),
            "Validation error: Metric key must not be empty"
        );
        let dup = HashMapMetricSource::from_pairs([("dscr", 1.5), ("dscr", 2.0)])
            .expect_err("duplicate rejected");
        assert_eq!(
            dup.to_string(),
            "Validation error: Duplicate metric key 'dscr'"
        );
    }

    #[test]
    fn from_json_rejects_invalid_values_duplicates_and_non_objects() {
        let error = HashMapMetricSource::from_json(r#"{"debt_to_ebitda": true}"#)
            .expect_err("bool metric must be rejected");
        assert!(
            error
                .to_string()
                .contains("must be a JSON number, exact decimal string, or Money object")
        );
        let overflow = HashMapMetricSource::from_json(r#"{"debt_to_ebitda": 1e400}"#)
            .expect_err("overflow number must be rejected");
        assert!(
            overflow.to_string().contains("Invalid metric map JSON:")
                || overflow.to_string().contains("finite JSON number")
        );
        let dup =
            HashMapMetricSource::from_json(r#"{"debt_to_ebitda": 3.0, "debt_to_ebitda": 4.0}"#)
                .expect_err("duplicate key must be rejected");
        assert!(dup.to_string().contains("duplicate"), "unexpected: {dup}");
        let blank = HashMapMetricSource::from_json(r#"{"   ": 1.0}"#).expect_err("blank rejected");
        assert_eq!(
            blank.to_string(),
            "Validation error: Metric key must not be empty"
        );
        let array = HashMapMetricSource::from_json("[1,2]").expect_err("array rejected");
        assert_eq!(
            array.to_string(),
            "Validation error: Invalid metric map JSON: expected a JSON object"
        );
    }
}

//! Explicit, dated calibration data for rating-based calculations.

use finstack_quant_core::{
    Error, InputError, Result, dates::Date, math::stats::exact::rational, types::CreditRating,
};
use serde::{Deserialize, Serialize};

/// Caller-selected immutable calibration identity and intended use.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CalibrationSnapshot {
    /// Scale or table identifier, trimmed and normalized to ASCII lowercase on admission.
    pub id: String,
    /// Explicit source revision.
    pub version: String,
    /// Citation or provenance of the supplied data.
    pub source: String,
    /// Effective date of this version.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub effective_date: Date,
    /// Population, purpose and restrictions on use.
    pub applicability: String,
}

impl CalibrationSnapshot {
    pub(super) fn checked(mut self) -> Result<Self> {
        self.id = self.id.trim().to_ascii_lowercase();
        if [&self.id, &self.version, &self.source, &self.applicability]
            .iter()
            .any(|field| field.trim().is_empty())
        {
            return Err(Error::Validation(
                "calibration snapshot requires nonblank ID, version, source and applicability"
                    .into(),
            ));
        }
        Ok(self)
    }
}

/// One supplied source-to-canonical mapping and dimensionless factor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RatingFactorRow {
    /// Source symbol mapped explicitly to the canonical rating.
    pub source_symbol: String,
    /// Rated, non-default grade.
    pub rating: CreditRating,
    /// Finite nonnegative factor, in the selected methodology's units.
    pub factor: f64,
}

/// Ordered factors for one explicitly selected methodology.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "TableWire")]
#[schemars(!try_from,deny_unknown_fields)]
pub struct RatingFactorTable {
    snapshot: CalibrationSnapshot,
    methodology: String,
    units: String,
    rows: Vec<RatingFactorRow>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TableWire {
    snapshot: CalibrationSnapshot,
    methodology: String,
    units: String,
    rows: Vec<RatingFactorRow>,
}

impl TryFrom<TableWire> for RatingFactorTable {
    type Error = Error;
    fn try_from(value: TableWire) -> Result<Self> {
        Self::new(value.snapshot, value.methodology, value.units, value.rows)
    }
}

impl RatingFactorTable {
    /// Validate one complete supplied snapshot without sorting or filling gaps.
    ///
    /// # Arguments
    ///
    /// * `snapshot` - Versioned source, effective date and declared applicability.
    /// * `methodology` - Name and definition of the factor methodology.
    /// * `units` - Required literal `dimensionless` for the supplied factors.
    /// * `rows` - Nonempty ordered non-default ratings with nondecreasing finite factors.
    pub fn new(
        snapshot: CalibrationSnapshot,
        methodology: String,
        units: String,
        rows: Vec<RatingFactorRow>,
    ) -> Result<Self> {
        let snapshot = snapshot.checked()?;
        if rows.is_empty() || methodology.trim().is_empty() || units != "dimensionless" {
            return Err(Error::Validation(
                "rating factors require a nonempty table, methodology and dimensionless units"
                    .into(),
            ));
        }
        let mut symbols = std::collections::HashSet::new();
        for (i, row) in rows.iter().enumerate() {
            if matches!(row.rating, CreditRating::D | CreditRating::NR)
                || !row.factor.is_finite()
                || row.factor < 0.0
                || row.source_symbol.trim().is_empty()
                || !symbols.insert(row.source_symbol.trim().to_ascii_lowercase())
                || (i > 0
                    && (rows[i - 1].rating.ladder_position() >= row.rating.ladder_position()
                        || rows[i - 1].factor > row.factor))
            {
                return Err(Error::Validation(format!(
                    "invalid or unordered rating factor at row {i}"
                )));
            }
        }
        Ok(Self {
            snapshot,
            methodology,
            units,
            rows,
        })
    }

    /// Source metadata for the selected factor rows.
    #[must_use]
    pub fn snapshot(&self) -> &CalibrationSnapshot {
        &self.snapshot
    }

    /// Identifier of the dated calibration snapshot supplied by the caller.
    #[must_use]
    pub fn get_snapshot_id(&self) -> &str {
        &self.snapshot.id
    }
    /// Factor definition supplied with this table.
    #[must_use]
    pub fn methodology(&self) -> &str {
        &self.methodology
    }
    /// Original ordered rows and explicit symbol mappings.
    #[must_use]
    pub fn rows(&self) -> &[RatingFactorRow] {
        &self.rows
    }

    /// Look up a canonical rating in this snapshot.
    ///
    /// # Arguments
    ///
    /// * `rating` - Exact non-default grade. Missing coverage returns a not-found error.
    pub fn get_factor(&self, rating: CreditRating) -> Result<f64> {
        self.rows
            .iter()
            .find(|row| row.rating == rating)
            .map(|row| row.factor)
            .ok_or_else(|| {
                Error::Input(InputError::NotFound {
                    id: format!("rating factor for {rating} in {}", self.snapshot.id),
                })
            })
    }

    /// Invert a weighted average factor by exact nearest distance, breaking a midpoint toward the larger factor.
    ///
    /// # Arguments
    ///
    /// * `warf` - Finite dimensionless average inside this table's observed range. A tied grade at the selected factor is ambiguous.
    pub fn rating_from_warf(&self, warf: f64) -> Result<CreditRating> {
        use num_traits::Signed;
        if !(self.rows[0].factor..=self.rows[self.rows.len() - 1].factor).contains(&warf) {
            return Err(Error::Validation(
                "WARF outside the selected table range".into(),
            ));
        }
        let input = rational(warf)?;
        let mut chosen = &self.rows[0];
        let mut distance = (&input - rational(chosen.factor)?).abs();
        for row in self.rows.iter().skip(1) {
            let candidate = (&input - rational(row.factor)?).abs();
            if candidate <= distance {
                chosen = row;
                distance = candidate;
            }
        }
        if self
            .rows
            .iter()
            .filter(|row| row.factor.partial_cmp(&chosen.factor) == Some(std::cmp::Ordering::Equal))
            .count()
            != 1
        {
            return Err(Error::Validation(
                "ambiguous grade at selected factor".into(),
            ));
        }
        Ok(chosen.rating)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn table() -> RatingFactorTable {
        serde_json::from_str(include_str!("../../tests/data/rating_factors.json")).unwrap()
    }

    #[test]
    fn exact_lookup_and_inverse_depend_on_the_selected_rows() {
        let table = table();
        for (rating, factor) in [
            (CreditRating::AAA, 1.0),
            (CreditRating::AAPlus, 10.0),
            (CreditRating::BBB, 360.0),
            (CreditRating::BBBMinus, 610.0),
            (CreditRating::BPlus, 2220.0),
            (CreditRating::B, 2720.0),
            (CreditRating::CCCMinus, 8070.0),
        ] {
            assert_eq!(table.get_factor(rating).unwrap(), factor);
            assert_eq!(table.rating_from_warf(factor).unwrap(), rating);
        }
        for absent in [CreditRating::NR, CreditRating::D] {
            assert!(matches!(
                table.get_factor(absent),
                Err(Error::Input(InputError::NotFound { .. }))
            ));
        }
        assert_eq!(
            table.rating_from_warf(485.0).unwrap(),
            CreditRating::BBBMinus
        );
        assert_eq!(
            table.rating_from_warf(484.99999999999994).unwrap(),
            CreditRating::BBB
        );
        for invalid in [
            0.0,
            10001.0,
            10000.0,
            f64::NAN,
            f64::NEG_INFINITY,
            f64::INFINITY,
        ] {
            assert!(table.rating_from_warf(invalid).is_err());
        }
    }

    #[test]
    fn exact_distances_distinguish_rounded_midpoints() {
        let mut raw = serde_json::to_value(table()).unwrap();
        raw["rows"] = serde_json::json!([
            {"rating":"AAA","source_symbol":"first","factor":8.673617379884035e-19},
            {"rating":"B","source_symbol":"last","factor":1.0}
        ]);
        let selected: RatingFactorTable = serde_json::from_value(raw.clone()).unwrap();
        assert_eq!(selected.rating_from_warf(0.5).unwrap(), CreditRating::AAA);
        for bad in ["AAA", "NR", "D"] {
            raw["rows"][1]["rating"] = bad.into();
            assert!(serde_json::from_value::<RatingFactorTable>(raw.clone()).is_err());
        }
    }
}

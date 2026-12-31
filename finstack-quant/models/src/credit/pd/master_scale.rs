//! Master scale mapping: continuous scores/PDs to discrete rating grades.
//!
//! A master scale defines a set of rating grades ordered from best to worst,
//! each with a PD upper boundary and a central (representative) PD. Any
//! continuous PD can be mapped to the corresponding grade.

use crate::credit::CalibrationSnapshot;
use serde::{Deserialize, Serialize};

use finstack_quant_core::{Error, Result};

/// A master scale mapping continuous PDs to discrete rating grades.
///
/// Each grade has an upper bound, a label, and an associated central PD.
/// Grades are ordered from best (lowest PD) to worst (highest PD).
/// A PD is mapped to the first grade whose **inclusive** `upper_pd` it does
/// not exceed (`pd <= upper_pd`).
///
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "MasterScaleWire")]
pub struct MasterScale {
    snapshot: CalibrationSnapshot,
    probability_basis: String,
    grades: Vec<MasterScaleGrade>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct MasterScaleWire {
    snapshot: CalibrationSnapshot,
    probability_basis: String,
    grades: Vec<MasterScaleGrade>,
}

impl TryFrom<MasterScaleWire> for MasterScale {
    type Error = Error;

    fn try_from(wire: MasterScaleWire) -> Result<Self> {
        MasterScale::new(wire.snapshot, wire.probability_basis, wire.grades)
    }
}

/// A single grade in a master scale.
#[derive(Debug, Clone, PartialEq, schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct MasterScaleGrade {
    /// Grade label (e.g., "AAA", "Aaa", "1", etc.).
    pub label: String,
    /// Upper PD boundary for this grade (**inclusive**).
    ///
    /// A PD <= this value maps to this grade (checked in order), so a PD
    /// exactly on the boundary maps to the better grade.
    pub upper_pd: f64,
    /// Central (representative) PD for the grade.
    ///
    /// Typically the geometric mean of the grade's PD range.
    pub central_pd: f64,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(remote = "MasterScaleGrade", deny_unknown_fields)]
struct MasterScaleGradeWire {
    label: String,
    upper_pd: f64,
    central_pd: f64,
}

crate::credit::input::finite_credit_input!(
    MasterScaleGrade,
    MasterScaleGradeWire,
    [upper_pd, central_pd]
);

/// Result of mapping a PD to a master scale grade.
#[derive(Debug, Clone, PartialEq, schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct MasterScaleResult {
    /// Complete dated scale, probability basis and ordered rows used for this assignment.
    pub scale: MasterScale,
    /// The assigned rating grade label.
    pub grade: String,
    /// The central PD for the assigned grade.
    pub central_pd: f64,
    /// The input PD that was mapped.
    pub input_pd: f64,
    /// Index of the grade in the scale (0 = best).
    pub grade_index: usize,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "MasterScaleResult", deny_unknown_fields)]
struct MappingWire {
    scale: MasterScale,
    grade: String,
    central_pd: f64,
    input_pd: f64,
    grade_index: usize,
}

impl MasterScaleResult {
    pub(crate) fn validate(&self) -> Result<()> {
        if *self
            != self
                .scale
                .map_pd(self.input_pd, self.scale.probability_basis())?
        {
            return Err(Error::Validation(
                "master scale mapping disagrees with its source rows".into(),
            ));
        }
        Ok(())
    }
}
finstack_quant_core::checked_wire!(MasterScaleResult, MappingWire, MasterScaleResult::validate);

impl MasterScale {
    /// Dated source identity and scope.
    #[must_use]
    pub fn snapshot(&self) -> &CalibrationSnapshot {
        &self.snapshot
    }

    /// Identifier of the dated calibration snapshot supplied by the caller.
    #[must_use]
    pub fn get_snapshot_id(&self) -> &str {
        &self.snapshot.id
    }

    /// Exact qualification key for horizon, default event, population, measure and conditioning.
    #[must_use]
    pub fn probability_basis(&self) -> &str {
        &self.probability_basis
    }

    /// Construct a custom master scale.
    ///
    /// Grades must be ordered by `upper_pd` (ascending). Each `upper_pd`
    /// must be in (0, 1], ending exactly at 1. Each representative must
    /// classify in its own band. Trimmed labels must be unique ignoring ASCII case.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if grades are empty, not ordered by
    /// strictly ascending `upper_pd`, or contain any out-of-range PD value.
    ///
    /// # Arguments
    ///
    /// * `snapshot` - Explicit source identity, version, date and applicable population.
    /// * `probability_basis` - Nonblank qualification key identifying horizon, event, population, measure and conditioning.
    /// * `grades` - Ordered credit grades from strongest to weakest.
    pub fn new(
        snapshot: CalibrationSnapshot,
        probability_basis: String,
        mut grades: Vec<MasterScaleGrade>,
    ) -> Result<Self> {
        let snapshot = snapshot.checked()?;
        if probability_basis.trim().is_empty() {
            return Err(Error::Validation(
                "probability basis must be specified".into(),
            ));
        }
        if grades.is_empty() {
            return Err(Error::Validation(
                "empty input: at least one value is required".into(),
            ));
        }

        let mut seen = std::collections::HashSet::new();
        let mut previous = 0.0;
        for (i, grade) in grades.iter_mut().enumerate() {
            grade.label = grade.label.trim().to_owned();
            let key = grade.label.to_ascii_lowercase();
            if matches!(key.as_str(), "" | "nr" | "n/r" | "unrated" | "not rated")
                || !seen.insert(key)
            {
                return Err(Error::Validation(format!(
                    "invalid or duplicate scale label at row {i}"
                )));
            }
            if !grade.upper_pd.is_finite() || grade.upper_pd <= previous || grade.upper_pd > 1.0 {
                return Err(Error::Validation(
                    "master scale grades must have ascending upper_pd values in (0, 1]".into(),
                ));
            }
            if !(previous..=grade.upper_pd).contains(&grade.central_pd)
                || (i > 0
                    && grade.central_pd.partial_cmp(&previous) == Some(std::cmp::Ordering::Equal))
            {
                return Err(Error::Validation(format!(
                    "central PD outside band at row {i}"
                )));
            }
            previous = grade.upper_pd;
        }
        if previous.to_bits() != 1.0f64.to_bits() {
            return Err(Error::Validation("final upper_pd must equal 1".into()));
        }

        Ok(Self {
            snapshot,
            probability_basis,
            grades,
        })
    }

    /// Map a batch of PDs to their grades, in input order.
    ///
    /// # Arguments
    ///
    /// * `basis` - Exact probability qualification key shared by all rows and the selected scale.
    /// * `pds` - Default probabilities as decimals in the closed unit
    ///   interval; an empty slice returns an empty vector.
    ///
    /// # Errors
    ///
    /// Returns the [`Self::map_pd`] error of the first PD that is non-finite
    /// or outside `[0, 1]`.
    pub fn map_pds(&self, pds: &[f64], basis: &str) -> Result<Vec<MasterScaleResult>> {
        self.check_basis(basis)?;
        pds.iter().map(|pd| self.map_pd(*pd, basis)).collect()
    }

    /// Map a PD to the corresponding grade.
    ///
    /// Returns the first grade whose inclusive `upper_pd >= input_pd`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `pd` is NaN, infinite, or outside
    /// `[0, 1]` (a sign error or a percent/decimal mix-up such as `5.0` for
    /// 5% is rejected instead of silently clamping to an end band).
    ///
    /// # Arguments
    ///
    /// * `basis` - Exact qualification key of the input PD. Must match this scale.
    /// * `pd` - Default probability represented as a decimal in the closed unit interval.
    pub fn map_pd(&self, pd: f64, basis: &str) -> Result<MasterScaleResult> {
        self.check_basis(basis)?;
        if !pd.is_finite() {
            return Err(Error::Validation(format!(
                "non-finite value encountered: {pd}"
            )));
        }
        if !(0.0..=1.0).contains(&pd) {
            return Err(Error::Validation(format!("value {pd} is outside [0, 1]")));
        }
        for (i, grade) in self.grades.iter().enumerate() {
            if pd <= grade.upper_pd {
                return Ok(MasterScaleResult {
                    scale: self.clone(),
                    grade: grade.label.clone(),
                    central_pd: grade.central_pd,
                    input_pd: pd,
                    grade_index: i,
                });
            }
        }

        Err(Error::Computation(
            "validated master scale has an uncovered PD".into(),
        ))
    }

    fn check_basis(&self, basis: &str) -> Result<()> {
        if basis != self.probability_basis {
            return Err(Error::Validation(
                "PD basis does not match the selected scale".into(),
            ));
        }
        Ok(())
    }

    /// Number of grades in the scale.
    #[must_use]
    pub fn n_grades(&self) -> usize {
        self.grades.len()
    }

    /// All grades in order (best to worst).
    #[must_use]
    pub fn grades(&self) -> &[MasterScaleGrade] {
        &self.grades
    }
}

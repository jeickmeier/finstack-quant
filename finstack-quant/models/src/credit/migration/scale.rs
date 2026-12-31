//! Ordered state set defining transition matrix dimensions and label mapping.

use serde::{Deserialize, Serialize};

use finstack_quant_core::{Error, FxHashMap, InputError, Result};

/// An ordered set of states defining a transition matrix's row/column layout.
///
/// States are identified by string labels for flexibility across rating
/// granularities (coarse, notched, with/without NR, or custom). The scale
/// defines which index is the absorbing default state (if any).
///
/// # Examples
///
/// ```
/// use finstack_quant_models::credit::migration::RatingScale;
///
/// let scale = RatingScale::standard();
/// assert_eq!(scale.n_states(), 10);
/// assert_eq!(scale.index_of("BBB"), Some(3));
/// assert_eq!(scale.default_state(), Some(9)); // D
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RatingScaleWire", into = "RatingScaleWire")]
pub struct RatingScale {
    labels: Vec<String>,
    index_map: FxHashMap<String, usize>,
    default_state: Option<usize>,
}

#[derive(Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("required"=["labels","default_label"]))]
struct RatingScaleWire {
    labels: Vec<String>,
    #[serde(deserialize_with = "Option::<String>::deserialize")]
    default_label: Option<String>,
}

impl From<RatingScale> for RatingScaleWire {
    fn from(scale: RatingScale) -> Self {
        Self {
            default_label: scale.default_state.map(|i| scale.labels[i].clone()),
            labels: scale.labels,
        }
    }
}

impl TryFrom<RatingScaleWire> for RatingScale {
    type Error = Error;

    fn try_from(wire: RatingScaleWire) -> Result<Self> {
        RatingScale::build(wire.labels, wire.default_label)
    }
}

impl RatingScale {
    /// Standard 10-state S&P/Fitch rating scale: AAA, AA, A, BBB, BB, B, CCC, CC, C, D.
    ///
    /// Default (absorbing) state is D at index 9.
    #[must_use]
    pub fn standard() -> Self {
        let labels = vec!["AAA", "AA", "A", "BBB", "BB", "B", "CCC", "CC", "C", "D"];
        Self::from_static_labels(&labels, Some("D"))
    }

    /// 11-state scale with NR (not rated): AAA, AA, A, BBB, BB, B, CCC, CC, C, NR, D.
    ///
    /// Default (absorbing) state is D at index 10.
    #[must_use]
    pub fn standard_with_nr() -> Self {
        let labels = vec![
            "AAA", "AA", "A", "BBB", "BB", "B", "CCC", "CC", "C", "NR", "D",
        ];
        Self::from_static_labels(&labels, Some("D"))
    }

    /// 22-state notched scale: AAA, AA+, AA, AA-, A+, A, A-, BBB+, BBB, BBB-, BB+, BB,
    /// BB-, B+, B, B-, CCC+, CCC, CCC-, CC, C, D.
    ///
    /// Default (absorbing) state is D at index 21.
    #[must_use]
    pub fn notched() -> Self {
        let labels = vec![
            "AAA", "AA+", "AA", "AA-", "A+", "A", "A-", "BBB+", "BBB", "BBB-", "BB+", "BB", "BB-",
            "B+", "B", "B-", "CCC+", "CCC", "CCC-", "CC", "C", "D",
        ];
        Self::from_static_labels(&labels, Some("D"))
    }

    /// Create a custom rating scale with an explicit default designation.
    ///
    /// # Arguments
    ///
    /// * `labels` - At least two distinct rating labels, in matrix order.
    /// * `default_label` - Exact absorbing default label or `None` for no designated default.
    ///
    /// # Errors
    ///
    /// - Validation error if fewer than 2 labels are provided or any label appears more than once.
    /// - Not-found error if `default_label` is not in `labels`.
    pub fn custom(labels: Vec<String>, default_label: Option<&str>) -> Result<Self> {
        Self::build(labels, default_label.map(str::to_owned))
    }

    /// Number of states in the scale.
    #[must_use]
    pub fn n_states(&self) -> usize {
        self.labels.len()
    }

    /// Returns the index of a label, or `None` if not found.
    ///
    /// # Arguments
    ///
    /// * `label` - Exact, case-sensitive state label on this scale.
    #[must_use]
    pub fn index_of(&self, label: &str) -> Option<usize> {
        self.index_map.get(label).copied()
    }

    /// Returns the index of a label.
    ///
    /// # Arguments
    ///
    /// * `label` - Exact, case-sensitive state label on this scale.
    ///
    /// # Errors
    ///
    /// Returns a not-found error if the label is not in the scale.
    pub fn index_of_required(&self, label: &str) -> Result<usize> {
        self.index_map.get(label).copied().ok_or_else(|| {
            Error::Input(InputError::NotFound {
                id: format!("state '{label}' in rating scale"),
            })
        })
    }

    /// Returns the label for a given state index.
    ///
    /// Returns `None` if the index is out of range.
    ///
    /// # Arguments
    ///
    /// * `index` - Zero-based state position in the selected order.
    #[must_use]
    pub fn label_of(&self, index: usize) -> Option<&str> {
        self.labels.get(index).map(String::as_str)
    }

    /// Returns the index of the absorbing default state, if one is defined.
    #[must_use]
    pub fn default_state(&self) -> Option<usize> {
        self.default_state
    }

    /// Returns all state labels in order.
    #[must_use]
    pub fn labels(&self) -> &[String] {
        &self.labels
    }

    /// Builds a `RatingScale` from `&[&str]` labels for hardcoded presets.
    fn from_static_labels(labels: &[&str], default_label: Option<&str>) -> Self {
        let labels: Vec<String> = labels.iter().map(|s| (*s).to_owned()).collect();
        let mut index_map: FxHashMap<String, usize> =
            FxHashMap::with_capacity_and_hasher(labels.len(), Default::default());
        for (i, label) in labels.iter().enumerate() {
            index_map.insert(label.clone(), i);
        }
        let default_state = default_label.and_then(|label| index_map.get(label).copied());
        Self {
            labels,
            index_map,
            default_state,
        }
    }

    fn build(labels: Vec<String>, default_label: Option<String>) -> Result<Self> {
        if labels.len() < 2 {
            return Err(Error::Validation(
                "rating scale must have at least 2 states".to_string(),
            ));
        }

        let mut index_map: FxHashMap<String, usize> =
            FxHashMap::with_capacity_and_hasher(labels.len(), Default::default());
        for (i, label) in labels.iter().enumerate() {
            if label.trim().is_empty() {
                return Err(Error::Validation("rating labels must not be blank".into()));
            }
            if index_map.insert(label.clone(), i).is_some() {
                return Err(Error::Validation(format!(
                    "duplicate state label '{label}'"
                )));
            }
        }

        let default_state = match default_label {
            None => None,
            Some(ref lbl) => Some(*index_map.get(lbl.as_str()).ok_or_else(|| {
                Error::Input(InputError::NotFound {
                    id: format!("state '{lbl}' in rating scale"),
                })
            })?),
        };

        Ok(Self {
            labels,
            index_map,
            default_state,
        })
    }
}

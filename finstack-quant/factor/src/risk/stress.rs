//! Historical tail-scenario stress attribution for position P&L matrices.

use std::sync::Arc;

use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};

use super::{PreparedHistoricalScenarios, kernel::validate_position_ids};

finstack_quant_core::wire_fields! {
    /// Per-position attribution of portfolio losses in tail scenarios.
    ///
    /// For each scenario that breaches the VaR threshold, reports which
    /// positions contributed the most to the portfolio loss.
    #[derive(Debug, Clone, schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct StressAttribution {
        /// Portfolio VaR threshold (scenarios with P&L at or below this are
        /// "tail events"). Loss convention: reported as a negative number.
        pub var_threshold: f64,

        /// Number of tail scenarios analyzed: every scenario carrying tail
        /// weight. The tail holds exactly `(1 − confidence)·n` of probability
        /// mass, as historical expected shortfall does, so scenarios tied at the
        /// boundary P&L share a fractional weight.
        pub n_tail_scenarios: usize,

        /// Sum of the scenario weights, in observation equivalents.
        #[schemars(range(min = 0.0))]
        pub tail_mass: f64,

        /// Canonical position ordering shared by every [`tail_scenarios`] entry.
        ///
        /// `tail_scenarios[k].position_pnls[i]` is the P&L for `position_ids[i]`.
        /// Storing the id list once here (rather than re-attaching it to every tail
        /// scenario) avoids duplicating it `n_tail_scenarios` times.
        ///
        /// [`tail_scenarios`]: Self::tail_scenarios
        #[schemars(extend("uniqueItems" = true), inner(regex(pattern = r"\S")))]
        pub position_ids: Vec<String>,

        /// Per-position average contribution to tail losses.
        ///
        /// Sorted by absolute contribution (largest risk driver first).
        pub position_contributions: Vec<StressPositionEntry>,

        /// Individual tail scenario breakdowns.
        ///
        /// Contains `n_tail_scenarios` entries, each with per-position P&L
        /// index-aligned to [`position_ids`](Self::position_ids).
        /// Sorted by portfolio loss (worst first).
        pub tail_scenarios: Vec<TailScenarioBreakdown>,
    }

    #[serde(remote = "StressAttribution", deny_unknown_fields)]
    struct StressAttributionWire;
}

impl Serialize for StressAttribution {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        self.validate().map_err(serde::ser::Error::custom)?;
        StressAttributionWire::serialize(self, serializer)
    }
}

impl<'de> Deserialize<'de> for StressAttribution {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let mut attribution = StressAttributionWire::deserialize(deserializer)?;
        attribution.validate().map_err(serde::de::Error::custom)?;
        for scenario in &mut attribution.tail_scenarios {
            scenario.position_ids = None;
        }
        Ok(attribution)
    }
}

impl StressAttribution {
    /// Check the tail count, weights, scenario identities and position order.
    ///
    /// # Errors
    ///
    /// Returns a validation error for blank, repeated or inconsistent identifiers, invalid mass or weights,
    /// or a mismatched count, P&L row length or position order.
    pub fn validate(&self) -> Result<()> {
        let actual = self.tail_scenarios.len();
        if self.n_tail_scenarios != actual {
            return Err(Error::Validation(format!(
                "n_tail_scenarios ({}) does not match {actual} tail scenario rows",
                self.n_tail_scenarios,
            )));
        }
        let ids = validate_position_ids(&self.position_ids)?;
        let contributions = validate_position_ids(
            self.position_contributions
                .iter()
                .map(|row| &row.position_id),
        )?;
        if contributions != ids {
            return Err(Error::Validation(
                "stress contributions must cover exactly the position_ids".into(),
            ));
        }
        if !self.tail_mass.is_finite()
            || (actual == 0 && self.tail_mass != 0.0)
            || (actual > 0 && (self.tail_mass < 2.0 || self.tail_mass > actual as f64))
        {
            return Err(Error::Validation(
                "invalid tail_mass for scenario count".into(),
            ));
        }
        let Some(boundary) = self.tail_scenarios.last() else {
            return Ok(());
        };
        let mut seen = std::collections::BTreeSet::new();
        let n_positions = self.position_ids.len();
        let mut mass = 0.0;
        for scenario in &self.tail_scenarios {
            if !seen.insert(scenario.scenario_index) {
                return Err(Error::Validation("duplicate tail scenario index".into()));
            }
            scenario.validate_weight()?;
            // The final row is the least adverse observation. Every row
            // before its tie group must carry one full observation.
            let expected = if scenario.portfolio_pnl < boundary.portfolio_pnl {
                1.0
            } else {
                boundary.weight
            };
            if scenario.portfolio_pnl > boundary.portfolio_pnl
                || scenario.weight.to_bits() != expected.to_bits()
            {
                return Err(Error::Validation(
                    "scenario weight disagrees with the tail boundary".into(),
                ));
            }
            mass += scenario.weight;
            if scenario.position_pnls.len() != n_positions {
                return Err(Error::Validation(format!(
                    "tail scenario {} has {} position P&Ls but {n_positions} position ids",
                    scenario.scenario_index,
                    scenario.position_pnls.len(),
                )));
            }
            if let Some(ids) = scenario.get_position_ids()
                && ids != self.position_ids.as_slice()
            {
                return Err(Error::Validation(format!(
                    "tail scenario {} position_ids must match the parent position order",
                    scenario.scenario_index,
                )));
            }
        }
        if (mass - self.tail_mass).abs() > actual as f64 * f64::EPSILON * self.tail_mass {
            return Err(Error::Validation(
                "scenario weights must sum to tail_mass".into(),
            ));
        }
        Ok(())
    }

    /// Return owned breakdowns that share the parent position ordering.
    ///
    /// Attached ordering is available through
    /// [`TailScenarioBreakdown::get_position_ids`] and survives standalone
    /// serialization. The parent's canonical payload stores the order once.
    #[must_use]
    pub fn tail_scenarios_with_position_ids(&self) -> Vec<TailScenarioBreakdown> {
        let ids: Arc<[String]> = self.position_ids.clone().into();
        self.tail_scenarios
            .iter()
            .cloned()
            .map(|mut scenario| {
                scenario.position_ids = Some(Arc::clone(&ids));
                scenario
            })
            .collect()
    }

    /// Return the position contribution table in decreasing risk-driver order.
    ///
    /// Exposes position ID, average tail P&L, tail-loss fraction and worst
    /// scenario P&L. P&L columns use the input P&L's monetary units.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        self.validate()?;
        stress_position_table(&self.position_contributions)
    }

    /// Return one row per tail scenario and one P&L column per position.
    ///
    /// The leading columns are the original scenario index, its label
    /// (`scenario_id`, null when the source carried no labels), its tail
    /// weight and the portfolio P&L. Subsequent columns keep the parent
    /// position order. P&L values use the input P&L's monetary units. Rows
    /// run worst first.
    ///
    /// # Errors
    ///
    /// Returns an error if validation fails, a position ID is not a unique
    /// table column name, or a scenario index does not fit in signed 64 bits.
    pub fn to_scenario_table(&self) -> Result<TableEnvelope> {
        self.validate()?;
        let scenario_indices = self
            .tail_scenarios
            .iter()
            .map(|scenario| {
                i64::try_from(scenario.scenario_index)
                    .map_err(|error| Error::Validation(format!("scenario_index overflow: {error}")))
            })
            .collect::<Result<Vec<_>>>()?;
        let mut columns = Vec::with_capacity(self.position_ids.len() + 4);
        columns.push(TableColumn::new(
            "scenario_index",
            TableColumnData::Int64(scenario_indices),
        ));
        columns.push(TableColumn::new(
            "scenario_id",
            TableColumnData::NullableString(
                self.tail_scenarios
                    .iter()
                    .map(|row| row.scenario_id.clone())
                    .collect(),
            ),
        ));
        columns.push(TableColumn::new(
            "weight",
            TableColumnData::Float64(self.tail_scenarios.iter().map(|row| row.weight).collect()),
        ));
        columns.push(TableColumn::new(
            "portfolio_pnl",
            TableColumnData::Float64(
                self.tail_scenarios
                    .iter()
                    .map(|row| row.portfolio_pnl)
                    .collect(),
            ),
        ));
        for (i, position_id) in self.position_ids.iter().enumerate() {
            let data = self
                .tail_scenarios
                .iter()
                .map(|scenario| scenario.position_pnls[i])
                .collect();
            columns.push(TableColumn::new(
                position_id,
                TableColumnData::Float64(data),
            ));
        }
        TableEnvelope::new(columns, Default::default())
    }
}

/// Single position's contribution to tail stress.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StressPositionEntry {
    /// Position identifier.
    pub position_id: String,

    /// Average P&L contribution in tail scenarios, weighted by tail mass
    /// (boundary ties at a fractional weight), so it equals the position's
    /// historical expected-shortfall contribution.
    pub avg_tail_pnl: f64,

    /// Fraction of total portfolio tail loss attributable to this position.
    pub tail_loss_share: f64,

    /// Worst single-scenario P&L for this position.
    pub worst_scenario_pnl: f64,
}

impl StressPositionEntry {
    /// Return this position contribution as a one-row stress table.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        stress_position_table(std::slice::from_ref(self))
    }
}

fn stress_position_table(rows: &[StressPositionEntry]) -> Result<TableEnvelope> {
    TableEnvelope::new(
        vec![
            TableColumn::new(
                "position_id",
                TableColumnData::String(rows.iter().map(|row| row.position_id.clone()).collect()),
            ),
            TableColumn::new(
                "avg_tail_pnl",
                TableColumnData::Float64(rows.iter().map(|row| row.avg_tail_pnl).collect()),
            ),
            TableColumn::new(
                "tail_loss_share",
                TableColumnData::Float64(rows.iter().map(|row| row.tail_loss_share).collect()),
            ),
            TableColumn::new(
                "worst_scenario_pnl",
                TableColumnData::Float64(rows.iter().map(|row| row.worst_scenario_pnl).collect()),
            ),
        ],
        Default::default(),
    )
}

/// Breakdown of a single tail scenario.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[schemars(!try_from)]
#[serde(try_from = "TailScenarioBreakdownWire", deny_unknown_fields)]
pub struct TailScenarioBreakdown {
    /// Scenario index in the original history.
    pub scenario_index: usize,

    /// Label of the scenario in the original history (for example its date),
    /// when the historical source carried scenario labels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scenario_id: Option<String>,

    /// Observation weight in `(0, 1]`. Ties at the boundary share the remaining mass.
    #[schemars(range(max = 1.0), extend("exclusiveMinimum" = 0.0))]
    pub weight: f64,

    /// Total portfolio P&L for this scenario.
    pub portfolio_pnl: f64,

    /// Per-position P&L contributions, index-aligned to
    /// [`StressAttribution::position_ids`]. Entry `i` is the P&L for
    /// `StressAttribution::position_ids[i]`.
    pub position_pnls: Vec<f64>,

    /// Optional position order aligned with the per-position P&L. Standalone
    /// breakdowns preserve it when it was supplied or attached by the parent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<Vec<String>>")]
    position_ids: Option<Arc<[String]>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TailScenarioBreakdownWire {
    scenario_index: usize,
    #[serde(default)]
    scenario_id: Option<String>,
    weight: f64,
    portfolio_pnl: f64,
    position_pnls: Vec<f64>,
    position_ids: Option<Vec<String>>,
}

impl TryFrom<TailScenarioBreakdownWire> for TailScenarioBreakdown {
    type Error = Error;

    fn try_from(wire: TailScenarioBreakdownWire) -> Result<Self> {
        let scenario = Self {
            scenario_index: wire.scenario_index,
            scenario_id: wire.scenario_id,
            weight: wire.weight,
            portfolio_pnl: wire.portfolio_pnl,
            position_pnls: wire.position_pnls,
            position_ids: wire.position_ids.map(Arc::from),
        };
        scenario.validate_weight()?;
        if let Some(ids) = scenario.get_position_ids() {
            scenario.validate_position_ids(ids)?;
        }
        Ok(scenario)
    }
}

impl TailScenarioBreakdown {
    fn validate_weight(&self) -> Result<()> {
        if !(0.0 < self.weight && self.weight <= 1.0) {
            return Err(Error::Validation(
                "scenario weight must lie in (0, 1]".into(),
            ));
        }
        Ok(())
    }

    /// Borrow the position order carried by this breakdown.
    #[must_use]
    pub fn get_position_ids(&self) -> Option<&[String]> {
        self.position_ids.as_deref()
    }

    /// Return the position P&L table in scenario column order.
    ///
    /// # Arguments
    ///
    /// * `position_ids` - Optional position identifiers indexed by
    ///   `position_pnls`. `None` uses ordering carried by the breakdown.
    ///
    /// # Errors
    ///
    /// Returns a validation error if no position order was supplied or its
    /// length differs from the number of P&L values.
    pub fn to_table(&self, position_ids: Option<&[String]>) -> Result<TableEnvelope> {
        let position_ids = position_ids.or_else(|| self.get_position_ids()).ok_or_else(|| {
            Error::Validation(
                "position_ids is required: this TailScenarioBreakdown carries no parent StressAttribution ordering".into(),
            )
        })?;
        self.validate_position_ids(position_ids)?;
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "position_id",
                    TableColumnData::String(position_ids.to_vec()),
                ),
                TableColumn::new("pnl", TableColumnData::Float64(self.position_pnls.clone())),
            ],
            Default::default(),
        )
    }

    fn validate_position_ids(&self, position_ids: &[String]) -> Result<()> {
        let expected = self.position_pnls.len();
        if position_ids.len() != expected {
            return Err(Error::Validation(format!(
                "position_ids length ({}) does not match position_pnls length ({expected})",
                position_ids.len(),
            )));
        }
        validate_position_ids(position_ids)?;
        Ok(())
    }
}

/// Build tail-scenario stress attribution from position-level historical P&Ls.
///
/// The `position_pnls` buffer is row-major with shape
/// `n_scenarios × position_ids.len()`: for scenario `s` and position `i`, the
/// P&L is stored at `position_pnls[s * n_positions + i]`. Tail scenarios are
/// selected using the same boundary convention as the historical VaR/ES
/// decomposition of [`super::position_risk_report`]: sort portfolio P&Ls
/// ascending, share fractional tail mass equally across boundary ties and set
/// `var_threshold` to the signed P&L of the least-bad tail scenario
/// (losses-negative convention).
///
/// # Errors
///
/// Returns a validation error when dimensions do not match, confidence is not
/// in `(0.5, 1)`, a nonempty portfolio has less than two observations of tail mass, or any P&L is
/// non-finite.
///
/// # Arguments
///
/// * `position_ids` - Position identifiers in the same column order as each
///   scenario row in `position_pnls`.
/// * `position_pnls` - Scenario-major flat P&L buffer with shape
///   `n_scenarios * position_ids.len()`; entries are reporting-currency P&L
///   amounts.
/// * `n_scenarios` - Number of scenario rows encoded in `position_pnls`.
/// * `confidence` - Tail confidence level strictly between 0.5 and 1.0, such
///   as `0.99` for a 99% stress-tail attribution.
pub fn build_stress_attribution(
    position_ids: &[String],
    position_pnls: &[f64],
    n_scenarios: usize,
    confidence: f64,
) -> finstack_quant_core::Result<StressAttribution> {
    let prepared =
        PreparedHistoricalScenarios::prepare(position_ids, position_pnls, n_scenarios, confidence)?;
    Ok(build_stress_attribution_prepared(&prepared, None))
}

pub(super) fn build_stress_attribution_prepared(
    prepared: &PreparedHistoricalScenarios<'_>,
    scenario_ids: Option<&[String]>,
) -> StressAttribution {
    let position_ids = prepared.position_ids;
    let position_pnls = prepared.position_pnls;
    let n_scenarios = prepared.n_scenarios;
    let n_positions = position_ids.len();

    if n_positions == 0 || n_scenarios == 0 {
        return StressAttribution {
            var_threshold: 0.0,
            n_tail_scenarios: 0,
            tail_mass: 0.0,
            position_ids: Vec::new(),
            position_contributions: Vec::new(),
            tail_scenarios: Vec::new(),
        };
    }

    let weights = &prepared.tail;
    let portfolio_pnls = &prepared.portfolio_pnls;
    let var_threshold = portfolio_pnls[weights.before_boundary].1.min(0.0);
    let tail = &portfolio_pnls[..weights.after_boundary];
    let avg_tail_loss = -prepared.portfolio_tail_mean;
    let mut worst_pnls = vec![f64::INFINITY; n_positions];
    let mut tail_scenarios = Vec::with_capacity(tail.len());

    for (rank, &(scenario_index, portfolio_pnl)) in tail.iter().enumerate() {
        let weight = weights.weight(rank);
        let row_start = scenario_index * n_positions;
        let row = &position_pnls[row_start..row_start + n_positions];
        for (idx, pnl) in row.iter().copied().enumerate() {
            worst_pnls[idx] = worst_pnls[idx].min(pnl);
        }
        // Store only the `f64` row; the position id for column `i` is
        // `StressAttribution::position_ids[i]`, carried once on the parent
        // result instead of cloned into every tail scenario.
        tail_scenarios.push(TailScenarioBreakdown {
            scenario_index,
            scenario_id: scenario_ids.and_then(|ids| ids.get(scenario_index).cloned()),
            weight,
            portfolio_pnl,
            position_pnls: row.to_vec(),
            position_ids: None,
        });
    }

    let mut position_contributions: Vec<StressPositionEntry> = position_ids
        .iter()
        .enumerate()
        .map(|(idx, position_id)| {
            let avg_tail_pnl = prepared.position_tail_means[idx];
            let tail_loss_share = if avg_tail_loss != 0.0 {
                -avg_tail_pnl / avg_tail_loss
            } else {
                0.0
            };
            StressPositionEntry {
                position_id: position_id.clone(),
                avg_tail_pnl,
                tail_loss_share,
                worst_scenario_pnl: worst_pnls[idx],
            }
        })
        .collect();

    position_contributions.sort_by(|a, b| {
        b.avg_tail_pnl
            .abs()
            .total_cmp(&a.avg_tail_pnl.abs())
            .then_with(|| a.position_id.as_str().cmp(b.position_id.as_str()))
    });

    StressAttribution {
        var_threshold,
        n_tail_scenarios: tail_scenarios.len(),
        tail_mass: weights.tail_mass,
        position_ids: position_ids.to_vec(),
        position_contributions,
        tail_scenarios,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{from_str, from_value, json, to_value};

    type TestResult = finstack_quant_core::Result<()>;

    #[test]
    fn position_order_is_validated_and_encoded_once_on_the_parent() {
        let attribution: StressAttribution = from_str(
            r#"{"var_threshold":-5.0,"n_tail_scenarios":2,"tail_mass":2.0,"position_ids":["P2","P1"],
                "position_contributions":[
                {"position_id":"P2","avg_tail_pnl":-3.0,"tail_loss_share":0.6,"worst_scenario_pnl":-3.0},
                {"position_id":"P1","avg_tail_pnl":-2.0,"tail_loss_share":0.4,"worst_scenario_pnl":-2.0}],
                "tail_scenarios":[
                {"scenario_index":1,"weight":1.0,"portfolio_pnl":-5.0,"position_pnls":[-3.0,-2.0]},
                {"scenario_index":0,"weight":1.0,"portfolio_pnl":-5.0,"position_pnls":[-3.0,-2.0],
                 "position_ids":["P2","P1"]}]}"#,
        )
        .expect("child axis matches the parent");

        let mut parent_wire = to_value(&attribution).expect("serialize attribution");
        assert!(
            parent_wire["tail_scenarios"][0]
                .get("position_ids")
                .is_none()
        );
        let mut breakdowns = attribution.tail_scenarios_with_position_ids();
        let breakdown = breakdowns.pop().expect("one enriched breakdown");
        let mut child_wire = to_value(&breakdown).expect("serialize breakdown");
        assert_eq!(child_wire["position_ids"], json!(["P2", "P1"]));

        parent_wire["tail_scenarios"][0]["position_ids"] = json!(["P1", "P2"]);
        let parent_error =
            from_value::<StressAttribution>(parent_wire).expect_err("child axis order differs");
        assert!(
            parent_error
                .to_string()
                .contains("must match the parent position order")
        );

        child_wire["position_ids"] = json!(["P1"]);
        let child_error =
            from_value::<TailScenarioBreakdown>(child_wire).expect_err("child axis length differs");
        assert!(
            child_error
                .to_string()
                .contains("position_ids length (1) does not match position_pnls length (2)")
        );
    }

    #[test]
    fn stress_attribution_rejects_one_observation_of_mass() {
        let ids = ["A".into(), "B".into()];
        let pnls = vec![1.0; 40];
        assert!(build_stress_attribution(&ids, &pnls, 20, 0.95).is_err());
    }

    #[test]
    fn stress_attribution_averages_multiple_tail_scenarios() -> TestResult {
        let ids = [String::from("A"), String::from("B")];
        let n_scenarios = 40;
        let mut pnls = Vec::with_capacity(n_scenarios * ids.len());
        for scenario in 0..n_scenarios {
            match scenario {
                0 => {
                    pnls.push(-8.0);
                    pnls.push(-2.0);
                }
                1 => {
                    pnls.push(-2.0);
                    pnls.push(-4.0);
                }
                _ => {
                    pnls.push(0.5);
                    pnls.push(0.5);
                }
            }
        }

        let attr = build_stress_attribution(&ids, &pnls, n_scenarios, 0.95)?;

        assert_eq!(attr.n_tail_scenarios, 2);
        assert!((attr.var_threshold - (-6.0)).abs() < 1e-12);
        assert_eq!(attr.tail_scenarios[0].scenario_index, 0);
        assert_eq!(attr.tail_scenarios[1].scenario_index, 1);

        let contrib_a = attr
            .position_contributions
            .iter()
            .find(|entry| entry.position_id == "A")
            .expect("A contribution should exist");
        let contrib_b = attr
            .position_contributions
            .iter()
            .find(|entry| entry.position_id == "B")
            .expect("B contribution should exist");

        assert!((contrib_a.avg_tail_pnl + 5.0).abs() < 1e-12);
        assert!((contrib_b.avg_tail_pnl + 3.0).abs() < 1e-12);
        assert!((contrib_a.tail_loss_share - 0.625).abs() < 1e-12);
        assert!((contrib_b.tail_loss_share - 0.375).abs() < 1e-12);

        Ok(())
    }

    #[test]
    fn stress_attribution_rejects_underspecified_tail() {
        let ids = [String::from("A")];
        let pnls = vec![0.0; 50];
        let result = build_stress_attribution(&ids, &pnls, 50, 0.99);
        assert!(result.is_err());
    }

    #[test]
    fn stress_attribution_tail_count_is_exact_at_rational_boundaries() -> TestResult {
        // Same exact-rational boundary as the historical engine: the tail
        // at 90% of 1000 scenarios is exactly 100 scenarios.
        let n_scenarios = 1000;
        let pnls: Vec<f64> = (0..n_scenarios).map(|s| s as f64 - 500.0).collect();
        let ids = [String::from("A")];

        let attr = build_stress_attribution(&ids, &pnls, n_scenarios, 0.90)?;
        assert_eq!(attr.n_tail_scenarios, 100);
        Ok(())
    }

    #[test]
    fn stress_reports_boundary_tie_weights_and_actual_mass() -> TestResult {
        let mut pnl = vec![1.0; 500];
        pnl[..8].copy_from_slice(&[-6.0, -4.0, -8.0, 0.0, 0.0, -2.0, -2.0, 0.0]);
        let ids = ["A".into(), "B".into()];
        let result = build_stress_attribution(&ids, &pnl, 250, 0.99)?;
        assert_eq!(result.tail_mass, 2.5);
        assert_eq!(result.n_tail_scenarios, 4);
        for (row, weight) in result.tail_scenarios.iter().zip([1.0, 1.0, 0.25, 0.25]) {
            assert_eq!(row.weight, weight);
        }
        assert_eq!(result.position_contributions[0].avg_tail_pnl, -5.8);
        assert_eq!(result.position_contributions[1].avg_tail_pnl, -1.8);
        let mut unequal = to_value(&result).expect("serializable stress");
        unequal["tail_scenarios"][2]["weight"] = json!(0.125);
        unequal["tail_scenarios"][3]["weight"] = json!(0.375);
        assert!(from_value::<StressAttribution>(unequal).is_err());
        let mut wire = to_value(&result).expect("serializable stress");
        wire["tail_scenarios"][3]["weight"] = json!(0.5);
        assert!(from_value::<StressAttribution>(wire).is_err());
        assert!(build_stress_attribution(&ids, &pnl, 250, 0.993).is_err());
        Ok(())
    }

    /// S18 (F4-6). Stress attribution averages the same fractional tail
    /// mass as historical ES. n = 250, c = 0.99: tail mass 2.5, so the two
    /// worst scenarios weigh 1 and the third 0.5.
    /// - s0: A −6, B −4 (portfolio −10); s1: A −8, B 0 (−8); s2: A 0, B −2
    ///   (−2); every other scenario A +1, B +1.
    /// - Average tail loss (10 + 8 + 0.5·2) / 2.5 = 7.6 (= −ES).
    /// - A: (−6 − 8 + 0) / 2.5 = −5.6; B: (−4 + 0 − 0.5·2) / 2.5 = −2.0.
    ///
    /// (Three whole scenarios: A −14/3, B −2, tail loss 20/3.)
    #[test]
    fn stress_attribution_uses_the_fractional_tail_mass_of_expected_shortfall() -> TestResult {
        let n_scenarios = 250;
        let mut pnls = vec![1.0; 2 * n_scenarios];
        for (scenario, (a, b)) in [(-6.0, -4.0), (-8.0, 0.0), (0.0, -2.0)]
            .into_iter()
            .enumerate()
        {
            pnls[2 * scenario] = a;
            pnls[2 * scenario + 1] = b;
        }
        let ids = [String::from("A"), String::from("B")];

        let attr = build_stress_attribution(&ids, &pnls, n_scenarios, 0.99)?;
        let avg = |id: &str| {
            attr.position_contributions
                .iter()
                .find(|entry| entry.position_id == id)
                .map(|entry| (entry.avg_tail_pnl, entry.tail_loss_share))
                .expect("position")
        };
        let (a_avg, a_pct) = avg("A");
        let (b_avg, b_pct) = avg("B");
        assert!((a_avg + 5.6).abs() < 1e-12, "A {a_avg}");
        assert!((b_avg + 2.0).abs() < 1e-12, "B {b_avg}");
        assert!((a_pct - 0.7368421052631579).abs() < 1e-12, "A pct {a_pct}");
        assert!((b_pct - 0.2631578947368421).abs() < 1e-12, "B pct {b_pct}");
        Ok(())
    }

    #[test]
    fn stress_attribution_validates_confidence_on_empty_inputs() {
        let result = build_stress_attribution(&[], &[], 0, 1.5);
        assert!(
            result.is_err(),
            "invalid confidence must fail even when empty"
        );
    }

    #[test]
    fn stress_attribution_rejects_scenario_size_overflow() {
        let ids = [String::from("A"), String::from("B")];
        let result = build_stress_attribution(&ids, &[], usize::MAX, 0.95);
        assert!(
            result.is_err(),
            "n_scenarios * n_positions overflow must fail"
        );
    }
}

//! One-call Merton report: the model, its term structure and CDS terms.
//!
//! Equity calibration takes a caller-selected debt barrier. A risk-neutral
//! default probability carries no empirical credit grade.

use std::collections::BTreeMap;

use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};

use super::{
    MertonModel,
    equity::{MertonEquityControls, MertonEquityDiagnostics},
    hazard_curve::SurvivalBasis,
};

/// Where a [`merton_report`] takes its model from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum MertonReportSource {
    /// A model already specified; it is used as supplied.
    Model {
        /// The canonical model.
        model: MertonModel,
    },
    /// A model calibrated from equity with [`MertonModel::from_equity`], using
    /// the explicitly selected debt barrier.
    Equity {
        /// Market value of equity, in the firm's monetary unit.
        equity_value: f64,
        /// Annualized equity-return volatility, as a decimal.
        equity_vol: f64,
        /// Explicit positive debt barrier in the equity value's monetary unit.
        debt_barrier: f64,
        /// Continuously compounded risk-free rate, as a decimal.
        risk_free_rate: f64,
        /// Continuous payout yield on assets, as a decimal.
        payout_rate: f64,
        /// Required iteration and repricing limits.
        controls: MertonEquityControls,
        /// Calibration horizon in years.
        maturity: f64,
    },
}

/// Inputs of one [`merton_report`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MertonReportRequest {
    /// Where the model comes from.
    pub source: MertonReportSource,
    /// Horizons in years for the term structure, in display order; each must be
    /// finite and strictly positive.
    pub horizons: Vec<f64>,
    /// CDS and implied-equity maturity in years.
    pub maturity: f64,
    /// Recovery at default as a decimal fraction of par, for the implied and
    /// CDS spreads.
    pub recovery: f64,
    /// Number of ACT/365F proxy intervals with ACT/360 premium.
    pub cds_intervals: usize,
    /// Selected survival interpretation for the CDS proxy.
    pub survival_basis: SurvivalBasis,
}

/// Implied equity of a Merton model at the report's maturity.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MertonImpliedEquity {
    /// Implied market value of equity, in the firm's monetary unit.
    pub value: f64,
    /// Implied annualized equity volatility, as a decimal.
    pub vol: f64,
}

/// A [`MertonReport`] measure that Rust can reject for a model, keyed in
/// [`MertonReport::errors`] by its field name.
/// Declaration order matches the canonical wire names so traversal of
/// the ordered error map is alphabetical across hosts.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum MertonReportMeasure {
    /// [`MertonReport::cds_proxy_spread`].
    CdsProxySpread,
    /// [`MertonReport::debt_spread`].
    DebtSpread,
    /// Standardized distance for terminal GBM only.
    DistanceToDefault,
    /// [`MertonReport::implied_equity`].
    ImpliedEquity,
    /// [`MertonReport::implied_spread`].
    ImpliedSpread,
}

impl MertonReportMeasure {
    /// Return the canonical snake-case serde value, the report field's name.
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::CdsProxySpread => "cds_proxy_spread",
            Self::DebtSpread => "debt_spread",
            Self::DistanceToDefault => "distance_to_default",
            Self::ImpliedEquity => "implied_equity",
            Self::ImpliedSpread => "implied_spread",
        }
    }
}

/// Probability measure used by the report's default probabilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MertonReportBasis {
    /// Risk-neutral terminal or first-passage probabilities.
    RiskNeutral,
    /// Native driftless CreditGrades survival approximation.
    CreditGrades,
}

impl MertonReportBasis {
    /// Canonical wire label.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RiskNeutral => "risk_neutral",
            Self::CreditGrades => "credit_grades",
        }
    }
}

/// A failed measure with the first failed horizon in request order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MertonReportIssue {
    /// Failed model horizon or scalar maturity in years.
    pub horizon: f64,
    /// Original error with its category and reason.
    pub message: String,
}

/// The result of one [`merton_report`].
///
/// Every per-horizon field aligns with `horizons`. A first-passage model has no
/// endogenous debt spread, and CreditGrades with origin default mass has no
/// selected CDS proxy. A rejected measure is `None`, with its message
/// in `errors`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MertonReport {
    /// The model the report was computed from.
    pub model: MertonModel,
    /// Selected barrier of an equity source; `None` for a supplied model.
    pub default_point: Option<f64>,
    /// Attempt count and relative errors for a fitted equity source.
    pub equity_diagnostics: Option<MertonEquityDiagnostics>,
    /// The requested horizons in years, in request order.
    pub horizons: Vec<f64>,
    /// Default probability per horizon, as a decimal.
    pub default_probabilities: Vec<f64>,
    /// Explicit probability interpretation for the reported PDs.
    pub probability_basis: MertonReportBasis,
    /// Retained counts and log omitted Poisson probabilities in horizon order for active jumps.
    pub jump_truncation: Option<Vec<(usize, f64)>>,
    /// Distance to default per horizon, in standard deviations.
    pub distance_to_default: Option<Vec<f64>>,
    /// [`MertonModel::implied_spread`] per horizon, decimal per year.
    pub implied_spread: Option<Vec<f64>>,
    /// [`MertonModel::debt_spread`] per horizon, decimal per year.
    pub debt_spread: Option<Vec<f64>>,
    /// The requested CDS and implied-equity maturity in years.
    pub maturity: f64,
    /// The requested recovery, as a decimal fraction of par.
    pub recovery: f64,
    /// Number of ACT/365F proxy intervals with ACT/360 premium.
    pub cds_intervals: usize,
    /// Selected survival interpretation for the CDS proxy.
    pub survival_basis: SurvivalBasis,
    /// [`MertonModel::cds_proxy_spread`] at `maturity`, decimal per year.
    pub cds_proxy_spread: Option<f64>,
    /// Raw model default probability at time zero, before conditioning.
    pub origin_pd: f64,
    /// [`MertonModel::implied_equity`] at `maturity`.
    pub implied_equity: Option<MertonImpliedEquity>,
    /// Message of each rejected measure, keyed by the measure's field name
    /// (`implied_spread`, `debt_spread`, `cds_proxy_spread`, `implied_equity`);
    /// empty when all computed.
    pub errors: BTreeMap<MertonReportMeasure, MertonReportIssue>,
}

impl MertonReport {
    /// Export the horizon-indexed Merton credit term structure as a columnar [`finstack_quant_core::table::TableEnvelope`].
    ///
    /// Columns are `horizon` (years), `default_probability`, `distance_to_default`,
    /// nullable `implied_spread` and `debt_spread`.
    ///
    /// # Errors
    ///
    /// Returns a validation error if horizon-aligned vectors disagree in length.
    pub fn to_table(&self) -> Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        let per_horizon = |measure: &Option<Vec<f64>>| -> Vec<Option<f64>> {
            match measure {
                Some(values) => values.iter().copied().map(Some).collect(),
                None => vec![None; self.horizons.len()],
            }
        };
        TableEnvelope::new(
            vec![
                TableColumn::float64("horizon", self.horizons.clone()),
                TableColumn::float64("default_probability", self.default_probabilities.clone()),
                TableColumn::new(
                    "distance_to_default",
                    TableColumnData::NullableFloat64(per_horizon(&self.distance_to_default)),
                ),
                TableColumn::new(
                    "implied_spread",
                    TableColumnData::NullableFloat64(per_horizon(&self.implied_spread)),
                ),
                TableColumn::new(
                    "debt_spread",
                    TableColumnData::NullableFloat64(per_horizon(&self.debt_spread)),
                ),
            ],
            Default::default(),
        )
    }
}

/// The measure's value, or `None` with its message recorded under `measure`.
fn recorded<T>(
    errors: &mut BTreeMap<MertonReportMeasure, MertonReportIssue>,
    measure: MertonReportMeasure,
    result: std::result::Result<T, (f64, Error)>,
) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err((horizon, error)) => {
            errors.insert(
                measure,
                MertonReportIssue {
                    horizon,
                    message: error.to_string(),
                },
            );
            None
        }
    }
}

/// Compute a Merton report from a supplied model or an equity calibration.
///
/// Equity sources require a selected debt barrier in the equity value's units.
///
/// # Arguments
///
/// * `request` - The model source, the horizons in years, the CDS and
///   implied-equity maturity in years, and the recovery as a decimal fraction
///   of par.
///
/// # Returns
///
/// The full report. A spread or implied-equity measure Rust rejects for this
/// model is `None`, with its message under its [`MertonReportMeasure`] in
/// [`MertonReport::errors`].
///
/// # Errors
///
/// Rejects empty or invalid horizons, invalid maturity or recovery, and invalid source inputs.
///
/// # Examples
///
/// ```
/// use finstack_quant_models::credit::{
///     merton_report, MertonModel, MertonReportRequest, MertonReportSource,
/// };
///
/// let report = merton_report(&MertonReportRequest {
///     source: MertonReportSource::Model {
///         model: MertonModel::new(100.0, 0.25, 60.0, 0.03, 0.0, finstack_quant_models::credit::MertonBarrierType::Terminal, finstack_quant_models::credit::AssetDynamics::GeometricBrownian)?,
///     },
///     horizons: vec![1.0, 5.0],
///     maturity: 5.0,
///     recovery: 0.4, cds_intervals: 20, survival_basis: finstack_quant_models::credit::SurvivalBasis::TerminalProxy,
/// })?;
/// assert_eq!(report.default_probabilities.len(), 2);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn merton_report(request: &MertonReportRequest) -> Result<MertonReport> {
    if request.horizons.is_empty()
        || request.cds_intervals == 0
        || !request.maturity.is_finite()
        || request.maturity <= 0.0
        || !(0.0..=1.0).contains(&request.recovery)
    {
        return Err(Error::Validation(
            "merton_report requires horizons, positive CDS interval count, positive finite maturity and recovery in [0,1]"
                .into(),
        ));
    }
    if let Some(horizon) = request
        .horizons
        .iter()
        .find(|horizon| !(horizon.is_finite() && **horizon > 0.0))
    {
        return Err(Error::Validation(format!(
            "merton_report: horizons must be finite and > 0, got {horizon}"
        )));
    }
    let (model, default_point, equity_diagnostics) = match &request.source {
        MertonReportSource::Model { model } => (model.clone(), None, None),
        MertonReportSource::Equity {
            equity_value,
            equity_vol,
            debt_barrier,
            risk_free_rate,
            payout_rate,
            maturity,
            controls,
        } => {
            let default_point = *debt_barrier;
            let (model, diagnostics) = MertonModel::from_equity(
                *equity_value,
                *equity_vol,
                default_point,
                *risk_free_rate,
                *payout_rate,
                *maturity,
                *controls,
            )?;
            (model, Some(default_point), Some(diagnostics))
        }
    };
    let horizons = &request.horizons;
    let default_probabilities = model.default_probabilities(horizons)?;
    let (maturity, recovery) = (request.maturity, request.recovery);
    let mut errors = BTreeMap::new();
    let implied_spread = recorded(
        &mut errors,
        MertonReportMeasure::ImpliedSpread,
        horizons
            .iter()
            .map(|&horizon| {
                model
                    .implied_spread(horizon, recovery)
                    .map_err(|err| (horizon, err))
            })
            .collect(),
    );
    let debt_spread = recorded(
        &mut errors,
        MertonReportMeasure::DebtSpread,
        horizons
            .iter()
            .map(|&horizon| model.debt_spread(horizon).map_err(|err| (horizon, err)))
            .collect(),
    );
    let cds_proxy_spread = recorded(
        &mut errors,
        MertonReportMeasure::CdsProxySpread,
        model
            .cds_proxy_spread(
                maturity,
                recovery,
                request.cds_intervals,
                request.survival_basis,
            )
            .map_err(|err| (maturity, err)),
    );
    let implied_equity = recorded(
        &mut errors,
        MertonReportMeasure::ImpliedEquity,
        model
            .implied_equity(maturity)
            .map_err(|err| (maturity, err))
            .map(|(value, vol)| MertonImpliedEquity { value, vol }),
    );
    Ok(MertonReport {
        default_point,
        equity_diagnostics,
        horizons: horizons.clone(),
        default_probabilities,
        probability_basis: if matches!(model.dynamics, super::AssetDynamics::CreditGrades { .. }) {
            MertonReportBasis::CreditGrades
        } else {
            MertonReportBasis::RiskNeutral
        },
        jump_truncation: horizons
            .iter()
            .map(|&horizon| model.jump_truncation(horizon))
            .collect::<Result<Option<Vec<_>>>>()?,
        distance_to_default: recorded(
            &mut errors,
            MertonReportMeasure::DistanceToDefault,
            horizons
                .iter()
                .map(|&horizon| {
                    model
                        .distance_to_default(horizon)
                        .map_err(|err| (horizon, err))
                })
                .collect(),
        ),
        implied_spread,
        debt_spread,
        maturity,
        recovery,
        cds_proxy_spread,
        cds_intervals: request.cds_intervals,
        survival_basis: request.survival_basis,
        origin_pd: model.default_probability(0.0)?,
        implied_equity,
        errors,
        model,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::credit::{AssetDynamics, MertonBarrierType};

    fn terms(source: MertonReportSource) -> MertonReportRequest {
        MertonReportRequest {
            source,
            horizons: vec![1.0, 5.0],
            maturity: 5.0,
            recovery: 0.4,
            cds_intervals: 20,
            survival_basis: SurvivalBasis::TerminalProxy,
        }
    }

    fn firm() -> MertonModel {
        MertonModel::new(
            100.0,
            0.25,
            60.0,
            0.03,
            0.0,
            crate::credit::MertonBarrierType::Terminal,
            crate::credit::AssetDynamics::GeometricBrownian,
        )
        .expect("valid model")
    }

    const EQUITY: MertonEquityControls = MertonEquityControls {
        max_iterations: 100,
        value_rel_tol: 1e-11,
        vol_rel_tol: 1e-11,
    };
    fn equity() -> MertonReportSource {
        MertonReportSource::Equity {
            controls: EQUITY,
            equity_value: 50.0,
            equity_vol: 0.4,
            debt_barrier: 50.0,
            risk_free_rate: 0.03,
            payout_rate: 0.0,
            maturity: 1.0,
        }
    }

    #[test]
    fn equity_source_uses_explicit_barrier() {
        let report = merton_report(&terms(equity())).expect("report");
        assert_eq!(report.default_point, Some(50.0));
        assert_eq!(report.model.debt_barrier(), 50.0);
        let direct = MertonModel::from_equity(50.0, 0.4, 50.0, 0.03, 0.0, 1.0, EQUITY)
            .expect("model")
            .0;
        assert_eq!(report.model, direct);
    }

    #[test]
    fn supplied_model_has_no_default_point_and_matches_the_model_measures() {
        let model = firm();
        let report = merton_report(&terms(MertonReportSource::Model {
            model: model.clone(),
        }))
        .expect("report");
        assert_eq!(report.default_point, None);
        assert_eq!(report.model, model);
        assert_eq!(
            report.default_probabilities,
            model
                .default_probabilities(&[1.0, 5.0])
                .expect("valid model horizon")
        );
        assert_eq!(
            report.distance_to_default,
            Some(vec![
                model.distance_to_default(1.0).unwrap(),
                model.distance_to_default(5.0).unwrap()
            ])
        );
        assert_eq!(
            report.cds_proxy_spread,
            Some(
                model
                    .cds_proxy_spread(5.0, 0.4, 20, SurvivalBasis::TerminalProxy)
                    .expect("spread")
            )
        );
    }

    #[test]
    fn report_probabilities_are_ungraded() {
        let report = merton_report(&terms(equity())).expect("report");
        // Independent QuantLib equity/delta inversion and terminal Gaussian tails.
        // The input tolerance allows the 1e-8 equity calibration residual.
        assert_eq!(report.default_probabilities.len(), 2);
        for (pd, expected_pd) in report
            .default_probabilities
            .iter()
            .zip([0.00035356472191770596, 0.055094992591546973])
        {
            assert!((pd - expected_pd).abs() < 1e-8);
        }
        assert!(
            serde_json::to_value(report)
                .unwrap()
                .get("grades")
                .is_none()
        );
    }

    #[test]
    fn a_measure_rejected_for_the_model_keeps_its_error_beside_the_rest() {
        let model = MertonModel::new(
            100.0,
            0.25,
            60.0,
            0.03,
            0.0,
            MertonBarrierType::FirstPassage {
                barrier_growth_rate: 0.0,
            },
            AssetDynamics::GeometricBrownian,
        )
        .expect("model");
        let mut request = terms(MertonReportSource::Model { model });
        request.survival_basis = SurvivalBasis::Unconditional;
        let report = merton_report(&request).expect("report");
        assert_eq!(report.debt_spread, None);
        assert!(
            report.errors[&MertonReportMeasure::DebtSpread]
                .message
                .contains("Terminal only")
        );
        assert!(report.implied_equity.is_none());
        assert!(
            report.errors[&MertonReportMeasure::ImpliedEquity]
                .message
                .contains("terminal default barrier")
        );
        assert_eq!(report.distance_to_default, None);
        assert!(
            report.errors[&MertonReportMeasure::DistanceToDefault]
                .message
                .contains("terminal GBM")
        );
        assert_eq!(report.errors.len(), 3);
        assert!(report.implied_spread.is_some());
        assert!(report.cds_proxy_spread.is_some());
    }

    #[test]
    fn rejects_a_non_positive_horizon_and_a_rejected_equity_source() {
        let mut request = terms(equity());
        request.horizons = vec![1.0, 0.0];
        assert!(merton_report(&request).is_err());
        let bad = MertonReportSource::Equity {
            controls: EQUITY,
            equity_value: 50.0,
            equity_vol: 0.4,
            debt_barrier: 0.0,
            risk_free_rate: 0.03,
            payout_rate: 0.0,
            maturity: 1.0,
        };
        assert!(merton_report(&terms(bad)).is_err());
    }

    #[test]
    fn report_round_trips_and_request_rejects_unknown_fields() {
        let report = merton_report(&terms(equity())).expect("report");
        let json = serde_json::to_string(&report).expect("serialize");
        let back: MertonReport = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, report);
        let mut request = serde_json::to_value(terms(equity())).expect("serialize");
        request["source"]["extra"] = serde_json::json!(1);
        assert!(serde_json::from_value::<MertonReportRequest>(request).is_err());
    }
}

use std::borrow::Cow;
use std::collections::BTreeMap;

use finstack_quant_core::Result;
use finstack_quant_core::types::IssuerId;

use super::assemble::{
    AssembleFactorModelInput, anchor_levels, assemble_factor_model_config, build_diagnostics,
    build_factor_histories, build_factor_id_order, build_vol_state,
};
use super::config::CreditCalibrationConfig;
use super::inputs::CreditCalibrationInputs;
use super::inventory::{BucketInventory, apply_fold_up, build_bucket_inventory};
use super::panel::{build_working_panel, classify_mode, issuer_bucket_weight_series};
use super::peel_fit::{PeelOutcome, run_peel};
use super::statistics::{AlignedFactorChanges, factor_variances, residual_volatilities};
use super::validation::{validate_calibration_config, validate_calibration_inputs};
use crate::credit::hierarchy::{
    CreditFactorModel, CreditFactorModelSchema, CreditModelData, DateRange, FoldUpRecord,
    IssuerBetaMode, IssuerBetaRow,
};
use crate::credit::units::decimal_to_bp;

/// Deterministic calibrator that produces a [`CreditFactorModel`].
///
/// Construct with [`CreditCalibrator::new`], then run [`Self::calibrate`].
#[derive(Debug, Clone)]
pub struct CreditCalibrator {
    config: CreditCalibrationConfig,
}

/// A complete panel after fitting, with the inventory and weights used by the anchor.
pub(super) struct PeeledPanel {
    pub(super) outcome: PeelOutcome,
    modes: BTreeMap<IssuerId, IssuerBetaMode>,
    inventory: BucketInventory,
    folded: BTreeMap<IssuerId, Vec<bool>>,
    fold_ups: Vec<FoldUpRecord>,
    as_of_spreads: BTreeMap<IssuerId, f64>,
    anchor_weights: BTreeMap<IssuerId, f64>,
}

fn to_bp(spreads: &BTreeMap<IssuerId, f64>) -> BTreeMap<IssuerId, f64> {
    spreads
        .iter()
        .map(|(id, value)| (id.clone(), decimal_to_bp(*value)))
        .collect()
}

impl CreditCalibrator {
    /// Wrap a configuration into a calibrator.
    ///
    /// # Arguments
    ///
    /// * `config` - Configuration object controlling validation, rounding, or solver behavior
    #[must_use]
    pub fn new(config: CreditCalibrationConfig) -> Self {
        Self { config }
    }

    /// The configuration this calibrator runs under.
    #[must_use]
    pub fn config(&self) -> &CreditCalibrationConfig {
        &self.config
    }

    /// Validate one observed panel before resolving issuer modes, folds and loadings.
    pub(super) fn peel(&self, inputs: &CreditCalibrationInputs) -> Result<PeeledPanel> {
        validate_calibration_config(&self.config)?;
        validate_calibration_inputs(inputs, &self.config)?;
        let as_of_spreads = to_bp(&inputs.as_of_spreads);

        // As-of cross-section weights, used only for the anchor peel (step 7).
        // The historical peel uses per-date weights built below so DTS
        // weighting stays contemporaneous instead of leaking the as-of
        // cross-section into every historical bucket mean.
        let anchor_weights = crate::credit::peel::issuer_bucket_weights(
            self.config.bucket_weighting,
            inputs.history_panel.spreads.keys(),
            &inputs.spread_durations,
            &as_of_spreads,
        )?;

        // -- 1. Mode classification. ----------------------------------------
        let mut modes: BTreeMap<IssuerId, IssuerBetaMode> = BTreeMap::new();
        for issuer in inputs.history_panel.spreads.keys() {
            let mode = classify_mode(
                &self.config.policy,
                issuer,
                &inputs.history_panel.spreads,
                &self.config.use_returns_or_levels,
            );
            modes.insert(issuer.clone(), mode);
        }

        // -- 2. Returns or levels. ------------------------------------------
        let panel = build_working_panel(
            &self.config.use_returns_or_levels,
            &inputs.history_panel.spreads,
            &inputs.generic_factor.values,
        )?;

        // Per-date peel weights aligned to the working panel: equal `1.0`
        // everywhere, or contemporaneous DTS (`SD × begin-of-period spread`
        // under Returns, `SD × same-date spread` under Levels).
        let peel_weights = issuer_bucket_weight_series(
            self.config.bucket_weighting,
            &self.config.use_returns_or_levels,
            &inputs.history_panel.spreads,
            &inputs.spread_durations,
        )?;

        // -- 3. Bucket inventory + fold-up. ---------------------------------
        let inventory = build_bucket_inventory(
            &self.config.hierarchy,
            &inputs.issuer_tags.tags,
            inputs.history_panel.spreads.keys(),
        )?;
        let (folded, fold_ups) = apply_fold_up(&inventory, &self.config.min_bucket_size_per_level);

        // -- 4 + 5. PC peel + per-level peel. -------------------------------
        let outcome = run_peel(
            &self.config,
            panel,
            &modes,
            &inventory.bucket_paths,
            &folded,
            &peel_weights,
        )?;

        Ok(PeeledPanel {
            outcome,
            modes,
            inventory,
            folded,
            fold_ups,
            as_of_spreads,
            anchor_weights,
        })
    }

    /// Run the full calibration pipeline.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when:
    /// - the calibration config fails validation (e.g. an out-of-range
    ///   [`VolModelChoice::Ewma`][super::super::calibration::VolModelChoice] `lambda`),
    /// - the inputs are structurally malformed (length mismatches, missing
    ///   `as_of` in the date grid, missing tags),
    /// - the assembled [`CreditFactorModel::validate`] check fails.
    ///
    /// # Arguments
    ///
    /// * `inputs` - History panel, tags, generic series, `as_of` cross-section,
    ///   and optional idiosyncratic-vol overrides. Spreads and the generic
    ///   series are **decimal** (`0.01` = 100 bp), and volatility overrides
    ///   are decimal spread per square-root year. All are converted to bp
    ///   immediately after validation. The panel must be a complete regular
    ///   grid of `config.panel_frequency` with no `None` issuer observations.
    ///   Both sources must name the same observation cut. The selected Daily
    ///   calendar admits exactly one observation per session. The anchor
    ///   must equal the complete panel's final cross-section.
    pub fn calibrate(&self, inputs: CreditCalibrationInputs) -> Result<CreditFactorModel> {
        let PeeledPanel {
            outcome: mut peel_outcome,
            modes,
            inventory,
            folded,
            fold_ups,
            as_of_spreads,
            anchor_weights,
        } = self.peel(&inputs)?;
        // Keep the authoritative decimal source intact. Only derived working
        // rows and anchor inputs are expressed in basis points.
        let source = crate::credit::hierarchy::CreditModelSource::calibrated(&self.config, inputs)?;
        let crate::credit::hierarchy::CreditModelSource::CalibratedV1 { inputs, .. } = &source
        else {
            return Err(finstack_quant_core::Error::Internal(
                "missing calibration source".into(),
            ));
        };
        let dates = &inputs.history_panel.dates;
        let asof_idx = dates.len() - 1;

        // All variance/correlation estimation operates on factor and adder
        // *moves*. In `Returns` space the peeled series already are moves; a
        // `Levels` panel is first-differenced here. Estimating dispersion on
        // raw levels and multiplying by the annualization factor is
        // dimensionally meaningless (a flat 150bp spread would report a huge
        // "variance" with zero actual change-vol), and it is the differencing
        // that keeps the covariance in the canonical
        // annualized-variance-of-moves units documented on
        // [`crate::FactorCovarianceMatrix`].
        let stat_factor_returns = match self.config.use_returns_or_levels {
            super::config::PanelSpace::Returns => Cow::Borrowed(&peel_outcome.factor_returns),
            super::config::PanelSpace::Levels => {
                // Every residual is present on the same grid. Difference the
                // dense series in place before choosing any residual source.
                for series in peel_outcome.adder_series.values_mut() {
                    super::panel::changes_in_place(series)?;
                }
                Cow::Owned(
                    peel_outcome
                        .factor_returns
                        .iter()
                        .map(|(fid, series)| (fid.clone(), super::panel::diff_sparse(series)))
                        .collect(),
                )
            }
        };

        // -- 6. Adder series → idiosyncratic vol. ---------------------------
        let mut residual_vols = residual_volatilities(
            &peel_outcome.adder_series,
            &peel_outcome.structural_singletons,
            &inventory.bucket_paths,
            &to_bp(&inputs.idiosyncratic_overrides),
            &self.config,
        )?;

        // -- 7. Anchor levels at as_of. -------------------------------------
        let generic_at_asof = decimal_to_bp(inputs.generic_factor.values[asof_idx]);
        let anchor = anchor_levels(
            &self.config.hierarchy,
            &as_of_spreads,
            &inventory.bucket_paths,
            generic_at_asof,
            &peel_outcome.betas,
            &folded,
            &anchor_weights,
        )?;

        // -- 8. Aligned factor moves and marginal variance forecasts. --------
        let factor_id_order = build_factor_id_order(&peel_outcome.factor_returns);
        let aligned_changes =
            AlignedFactorChanges::from_factor_returns(&factor_id_order, &stat_factor_returns)?;
        let factor_variances = factor_variances(
            &aligned_changes,
            self.config.vol_model,
            self.config.panel_frequency.annualization_factor(),
        )?;

        // -- Build issuer beta rows. ----------------------------------------
        let mut issuer_betas = Vec::with_capacity(inputs.history_panel.spreads.len());
        for issuer_id in inputs.history_panel.spreads.keys() {
            let missing = |field: &str| {
                finstack_quant_core::Error::Validation(format!(
                    "CreditCalibrator: missing {field} for issuer {:?}",
                    issuer_id.as_str()
                ))
            };
            let mode = *modes.get(issuer_id).ok_or_else(|| missing("mode"))?;
            let tags = match inputs.issuer_tags.tags.get(issuer_id) {
                Some(tags) => tags.clone(),
                None if self.config.hierarchy.levels.is_empty() => Default::default(),
                None => return Err(missing("tags")),
            };
            let betas = peel_outcome
                .betas
                .remove(issuer_id)
                .ok_or_else(|| missing("betas"))?;
            let loadings = peel_outcome
                .loadings
                .remove(issuer_id)
                .ok_or_else(|| missing("loading decisions"))?;
            let adder_at_anchor = *anchor
                .adder
                .get(issuer_id)
                .ok_or_else(|| missing("anchor adder"))?;
            let (adder_vol, adder_vol_source) = residual_vols
                .remove(issuer_id)
                .ok_or_else(|| missing("residual volatility"))?;
            let fit_quality = peel_outcome.fit_quality.get(issuer_id).cloned();
            let level_fit_quality = match mode {
                IssuerBetaMode::BucketOnly => Vec::new(),
                IssuerBetaMode::IssuerBeta => peel_outcome
                    .level_fit_quality
                    .remove(issuer_id)
                    .ok_or_else(|| missing("level diagnostics"))?,
            };
            let spread_duration = inputs.spread_durations.get(issuer_id).copied();
            issuer_betas.push(IssuerBetaRow {
                issuer_id: issuer_id.clone(),
                tags,
                mode,
                betas,
                loadings,
                adder_at_anchor,
                adder_vol_annualized: adder_vol,
                adder_vol_source,
                fit_quality,
                level_fit_quality,
                spread_duration,
            });
        }

        // -- 9 & 10. Correlation, covariance & config assembly. -------------
        let observation_span = Some(DateRange {
            start: dates[1],
            end: dates[asof_idx],
        });
        let (static_correlation, config, cov_diagnostics) =
            assemble_factor_model_config(AssembleFactorModelInput {
                aligned: &aligned_changes,
                factor_variances: &factor_variances,
                observation_span,
                vol_model: self.config.vol_model,
                hierarchy: &self.config.hierarchy,
                issuer_betas: &issuer_betas,
                strategy: self.config.covariance_strategy,
                correlation_repair: self.config.correlation_repair,
                annualization_factor: self.config.panel_frequency.annualization_factor(),
            })?;

        // -- 11. Diagnostics. -----------------------------------------------
        let diagnostics = build_diagnostics(
            &modes,
            inventory.bucket_sizes_per_level,
            fold_ups,
            &peel_outcome.fit_quality,
            inventory.tag_taxonomy,
            cov_diagnostics,
        );

        // -- 12. Bundle artifact + final validate(). ------------------------
        let calibration_window = DateRange {
            start: dates[0],
            end: dates[asof_idx],
        };

        let factor_histories = Some(build_factor_histories(
            dates,
            &self.config.use_returns_or_levels,
            &peel_outcome.factor_returns,
        )?);
        let vol_state = build_vol_state(&config.covariance, &issuer_betas, self.config.vol_model)?;

        CreditFactorModel::from_calibration(CreditModelData {
            schema: CreditFactorModelSchema::CURRENT,
            as_of: inputs.as_of,
            calibration_window,
            policy: self.config.policy.clone(),
            generic_factor: inputs.generic_factor.spec.clone(),
            source,
            hierarchy: self.config.hierarchy.clone(),
            panel_frequency: self.config.panel_frequency,
            use_returns_or_levels: self.config.use_returns_or_levels,
            bucket_weighting: self.config.bucket_weighting,
            config,
            issuer_betas,
            anchor_state: anchor.levels,
            static_correlation,
            vol_state,
            factor_histories,
            diagnostics,
        })
    }
}

//! [`FactorModel`] risk decomposition, stress testing, and credit idiosyncratic variance.

use super::super::assignment::{FactorAssignmentReport, assign_position_factors};
use super::super::dependencies::factor_dependencies;
use crate::error::{Error, Result};
use crate::sensitivity::{DeltaBasedEngine, exact_factor_market_keys, factor_bump, portfolio_rows};
pub(super) use crate::sensitivity::{bump_credit_spreads, shift_credit_curves};
use crate::{Portfolio, dependencies::MarketFactorKey};
use finstack_quant_calibration::recalibration::CachedRecalibrationProvider;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::scaled::{ScaledFloat, scaled_float_sum};
use finstack_quant_core::types::CurveId;
use finstack_quant_factor::ISSUER_ID_META_KEY;
use finstack_quant_factor::SensitivityMatrix;
use finstack_quant_factor::risk::{
    ResidualAllocation, ResidualContributionSource, ResidualOverlay, ResidualSource,
    RiskDecomposition, UnmodelledReason, UnmodelledRisk, apply_residual_contributions,
    decompose_factors,
};
use finstack_quant_factor::{
    FactorBasis, FactorCovarianceMatrix, FactorDefinition, FactorId, FactorMatchError,
    FactorModelConfig, MarketDependency, MatchingConfig, RiskMeasure, UnmatchedPolicy,
};
use finstack_quant_valuations::instruments::Instrument;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

// The matcher omits zero hierarchy levels. Compare complete sparse vectors,
// including implicit zeros, before a shared curve is repriced for any holding.
fn record_curve_loadings(
    curves: &mut BTreeMap<CurveId, BTreeMap<FactorId, f64>>,
    curve_id: CurveId,
    loadings: BTreeMap<FactorId, f64>,
) -> Result<()> {
    if let Some(existing) = curves.get(&curve_id) {
        for id in existing.keys().chain(loadings.keys()) {
            let previous = existing.get(id).copied().unwrap_or_default();
            let current = loadings.get(id).copied().unwrap_or_default();
            // Authored loadings are exact. Both signs of zero are equivalent.
            if previous.partial_cmp(&current) != Some(std::cmp::Ordering::Equal) {
                return Err(Error::invalid_input(format!(
                    "Conflicting credit betas for shared hazard curve '{curve_id}' on factor '{id}': {previous} vs {current}"
                )));
            }
        }
    } else {
        curves.insert(curve_id, loadings);
    }
    Ok(())
}

fn collect_factor_dependencies(
    positions: &[crate::position::Position],
    market: &MarketContext,
) -> Result<Vec<Vec<MarketDependency>>> {
    positions
        .iter()
        .map(|position| {
            Ok(factor_dependencies(
                &position.instrument.market_dependencies()?,
                market,
            )?)
        })
        .collect()
}
/// Portfolio-level factor-model orchestrator.
///
/// A `FactorModel` owns the factor definitions, covariance matrix, and the
/// pluggable engines required to move from instrument dependencies to
/// portfolio-level risk decomposition.
pub struct FactorModel {
    pub(super) credit_idiosyncratic_variance: BTreeMap<finstack_quant_core::types::IssuerId, f64>,
    /// Whether the matching includes a credit hierarchy, whose credit
    /// positions each need a calibrated issuer row for their specific risk.
    pub(super) has_credit_hierarchy: bool,
    pub(super) factors: Vec<FactorDefinition>,
    pub(crate) covariance: FactorCovarianceMatrix,
    pub(super) matcher: Box<dyn finstack_quant_factor::FactorMatcher>,
    pub(super) sensitivity_engine: DeltaBasedEngine,
    pub(crate) risk_measure: RiskMeasure,
    pub(super) unmatched_policy: UnmatchedPolicy,
    pub(super) credit_bump_bp: Option<f64>,
    pub(super) horizon_years: f64,
}

impl FactorModel {
    /// Build a factor model directly from a declarative configuration.
    ///
    /// Python and WASM handles use the same validated constructor.
    ///
    /// # Arguments
    ///
    /// * `config` - Factor definitions, covariance matrix (axes in factor
    ///   order), dependency matching rules, bump sizes and risk
    ///   measure. Credit covariance is at the declared horizon. Annual issuer
    ///   variances are scaled to the same horizon during construction.
    ///
    /// # Returns
    ///
    /// A configured [`FactorModel`] ready to assign factors, compute
    /// sensitivities, and decompose risk.
    ///
    /// # Errors
    ///
    /// Returns the [`FactorModelConfig::validate`] error when matching rules
    /// reference undeclared factor IDs, the risk measure is invalid, or the
    /// covariance axes do not align with the configured factors, and a
    /// sensitivity-engine construction error for invalid bump settings.
    pub fn from_config(config: FactorModelConfig) -> Result<Self> {
        config.validate()?;

        let matcher = config
            .matching
            .build_matcher(config.covariance.factor_ids())?;
        let mut bump_config = config.bump_config.unwrap_or_default();
        bump_config.validate(&config.factors)?;
        // Every assigned factor and the residual share a single pre-beta
        // spread secant. Overrides on assignment factors must agree.
        let mut credit_bump_bp = None;
        for factor in config.factors.iter().filter(|f| f.is_assignment_driven()) {
            let (size, _) = factor_bump(&bump_config, factor)?;
            if credit_bump_bp.is_some_and(|previous: f64| previous.to_bits() != size.to_bits()) {
                return Err(Error::invalid_input(
                    "assignment-driven credit factors require the same quote bump in bp",
                ));
            }
            credit_bump_bp = Some(size);
            // The standalone engine receives only market-mapped columns.
            bump_config.overrides.remove(&factor.id);
        }
        let sensitivity_engine = DeltaBasedEngine::new(bump_config);
        Ok(FactorModel {
            credit_idiosyncratic_variance: credit_idiosyncratic_variance(&config.matching)?,
            has_credit_hierarchy: !config.matching.credit_configs().is_empty(),
            factors: config.factors,
            covariance: config.covariance,
            matcher,
            sensitivity_engine,
            risk_measure: config.risk_measure,
            unmatched_policy: config.unmatched_policy.unwrap_or_default(),
            credit_bump_bp,
            horizon_years: config.horizon_years,
        })
    }

    /// Borrow the factor definitions configured on the model.
    ///
    /// # Returns
    ///
    /// Factor definitions in covariance order.
    #[must_use]
    pub fn factors(&self) -> &[FactorDefinition] {
        &self.factors
    }

    /// Match each position dependency in `portfolio` to configured factors.
    ///
    /// # Arguments
    ///
    /// * `portfolio` - Portfolio whose instrument dependencies should be mapped
    ///   into the configured factor space.
    /// * `market` - Request market used to resolve credit-index aggregates into
    ///   their hazard, issuer-hazard, and base-correlation curve dependencies.
    ///
    /// # Returns
    ///
    /// Assignment report including both successful matches and unmatched
    /// dependencies.
    ///
    /// # Errors
    ///
    /// Returns an error when a position cannot report dependencies, a referenced
    /// credit index is absent from `market`, or the unmatched policy is strict
    /// and at least one dependency cannot be mapped.
    pub fn assign_factors(
        &self,
        portfolio: &Portfolio,
        market: &MarketContext,
    ) -> Result<FactorAssignmentReport> {
        let position_deps = collect_factor_dependencies(portfolio.positions(), market)?;
        self.assign_factors_with_dependencies(portfolio.positions(), &position_deps)
    }

    fn assign_factors_with_dependencies(
        &self,
        positions: &[crate::position::Position],
        position_deps: &[Vec<MarketDependency>],
    ) -> Result<FactorAssignmentReport> {
        let mut assignments = Vec::with_capacity(positions.len());
        let mut unmatched = Vec::new();

        for (position, dependencies) in positions.iter().zip(position_deps) {
            let (assignment, position_unmatched) = assign_position_factors(
                &position.position_id,
                dependencies,
                position.instrument.attributes(),
                self.matcher.as_ref(),
            )?;

            if self.unmatched_policy == UnmatchedPolicy::Strict && !position_unmatched.is_empty() {
                let first_unmatched = &position_unmatched[0];
                let issuer = position
                    .instrument
                    .attributes()
                    .get_meta(ISSUER_ID_META_KEY)
                    .map(|id| format!(" (issuer '{id}')"))
                    .unwrap_or_default();
                let message = format!(
                    "No factor matched dependency {:?} for position '{}'{issuer}",
                    first_unmatched.dependency, first_unmatched.position_id
                );
                return Err(Error::invalid_input(message));
            }

            if self.unmatched_policy == UnmatchedPolicy::Warn {
                for unmatched_entry in &position_unmatched {
                    tracing::warn!(
                        position_id = %unmatched_entry.position_id,
                        dependency = ?unmatched_entry.dependency,
                        "Unmatched dependency during factor assignment"
                    );
                }
            }

            assignments.push(assignment);
            unmatched.extend(position_unmatched);
        }

        FactorAssignmentReport::checked(assignments, unmatched)
    }

    /// Compute the weighted position-factor sensitivity matrix for `portfolio`.
    ///
    /// Each engine cell is a central difference of base-currency PVs. Native
    /// instrument values are converted with the portfolio spot FX helper on
    /// the bumped market at `as_of`. The row weight is
    /// [`crate::position::Position::scale_factor`].
    ///
    /// # Arguments
    ///
    /// * `portfolio` - Portfolio to analyze. `base_currency` is the reporting
    ///   currency for every converted PV.
    /// * `market` - Market context used by the sensitivity engine, including
    ///   the FX matrix required for any cross-currency position.
    /// * `as_of` - Valuation date for sensitivity generation and spot FX.
    ///
    /// # Returns
    ///
    /// Weighted sensitivity matrix with one row per position and one column per
    /// configured factor, in `portfolio.base_currency`.
    ///
    /// # Errors
    ///
    /// Propagates assignment, sensitivity-engine, or FX-conversion failures.
    pub fn compute_sensitivities(
        &self,
        portfolio: &Portfolio,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<SensitivityMatrix> {
        let position_deps = collect_factor_dependencies(portfolio.positions(), market)?;
        let mut credit_exposures = CreditExposureMatrix::new(market, portfolio.base_currency);
        self.compute_sensitivities_with_credit_exposures(
            portfolio,
            market,
            as_of,
            &position_deps,
            &mut credit_exposures,
        )
        .map(|(sensitivities, _)| sensitivities)
    }

    pub(super) fn compute_sensitivities_with_credit_exposures(
        &self,
        portfolio: &Portfolio,
        market: &MarketContext,
        as_of: Date,
        position_deps: &[Vec<MarketDependency>],
        credit_exposures: &mut CreditExposureMatrix,
    ) -> Result<(SensitivityMatrix, Vec<UnmodelledRisk>)> {
        let assignment_report =
            self.assign_factors_with_dependencies(portfolio.positions(), position_deps)?;
        // Standalone market mappings resolve their own exposure. A credit
        // assignment is the sole source of its issuer loading, so an
        // unmatched issuer precludes any numerical report in this scope.
        if self.credit_bump_bp.is_some() {
            let mut curves = BTreeMap::new();
            for (assignment, dependencies) in
                assignment_report.assignments.iter().zip(position_deps)
            {
                for dependency in dependencies {
                    let Some(curve) = credit_curve_id(dependency) else {
                        continue;
                    };
                    let loadings: BTreeMap<_, _> = assignment
                        .mappings
                        .iter()
                        .filter(|(dep, id, _)| {
                            dep == dependency
                                && self
                                    .factors
                                    .iter()
                                    .any(|factor| &factor.id == id && factor.is_assignment_driven())
                        })
                        .map(|(_, id, beta)| (id.clone(), *beta))
                        .collect();
                    let authorized = assignment.evidence.iter().any(|(dep, evidence)| {
                        dep == dependency
                            && matches!(
                                evidence.selection,
                                finstack_quant_factor::MatchSelection::Credit { .. }
                            )
                    });
                    if !authorized || loadings.is_empty() {
                        return Err(Error::invalid_input(format!(
                            "No authorized credit loading for position '{}' on {dependency:?}",
                            assignment.position_id
                        )));
                    }
                    record_curve_loadings(&mut curves, curve, loadings)?;
                }
            }
        }
        let mut unmodelled: Vec<UnmodelledRisk> = assignment_report
            .unmatched
            .iter()
            .map(|entry| UnmodelledRisk {
                position_id: entry.position_id.as_str().to_owned(),
                reason: UnmodelledReason::UnmatchedDependency {
                    dependency: format!("{:?}", entry.dependency),
                },
            })
            .collect();
        // A proxy supplies systematic betas only. Carry that limitation
        // even when the caller expressly requests systematic risk alone.
        for assignment in &assignment_report.assignments {
            if let Some(issuer) =
                assignment
                    .evidence
                    .iter()
                    .find_map(|(_, evidence)| match &evidence.selection {
                        finstack_quant_factor::MatchSelection::Credit {
                            issuer_id,
                            proxy_source: Some(_),
                            ..
                        } => Some(issuer_id),
                        _ => None,
                    })
            {
                unmodelled.push(UnmodelledRisk {
                    position_id: assignment.position_id.as_str().to_owned(),
                    reason: UnmodelledReason::UncalibratedIssuer {
                        issuer_id: Some(issuer.clone()),
                    },
                });
            }
        }
        // Same rows as `sensitivity::compute_factor_sensitivities`; market-mapped
        // factors run through `DeltaBasedEngine`, while assignment-driven credit
        // hierarchy factors are overlaid onto the restored declared factor axis.
        let rows = portfolio_rows(portfolio);
        let has_assignment_driven = self
            .factors
            .iter()
            .any(FactorDefinition::is_assignment_driven);
        let mut sensitivities = if !has_assignment_driven {
            self.sensitivity_engine.compute_sensitivities(
                &rows,
                &self.factors,
                market,
                as_of,
                portfolio.base_currency,
            )?
        } else {
            let mut mapped_indices = Vec::new();
            let mut mapped_factors = Vec::new();
            for (idx, factor) in self.factors.iter().enumerate() {
                if !factor.is_assignment_driven() {
                    mapped_indices.push(idx);
                    mapped_factors.push(factor.clone());
                }
            }
            let mapped = self.sensitivity_engine.compute_sensitivities(
                &rows,
                &mapped_factors,
                market,
                as_of,
                portfolio.base_currency,
            )?;
            let position_ids = rows.iter().map(|(id, _, _)| id.clone()).collect();
            let factor_ids = self
                .factors
                .iter()
                .map(|factor| factor.id.clone())
                .collect();
            let mut full = SensitivityMatrix::zeros(position_ids, factor_ids)?
                .with_base_currency(portfolio.base_currency)?
                .with_sensitivity_units(
                    self.factors
                        .iter()
                        .map(FactorDefinition::coordinate)
                        .collect(),
                )?;
            for (mapped_col, &orig_col) in mapped_indices.iter().enumerate() {
                for position_idx in 0..rows.len() {
                    let value = mapped.delta(position_idx, mapped_col)?;
                    full.set_delta(position_idx, orig_col, value)?;
                }
            }
            full
        };
        self.overlay_assignment_driven_credit_sensitivities(
            portfolio,
            as_of,
            &assignment_report,
            &mut sensitivities,
            credit_exposures,
        )?;
        Ok((sensitivities, unmodelled))
    }

    pub(super) fn overlay_assignment_driven_credit_sensitivities(
        &self,
        portfolio: &Portfolio,
        as_of: Date,
        assignment_report: &FactorAssignmentReport,
        sensitivities: &mut SensitivityMatrix,
        credit_exposures: &mut CreditExposureMatrix,
    ) -> Result<()> {
        for (position_idx, (position, assignment)) in portfolio
            .positions()
            .iter()
            .zip(&assignment_report.assignments)
            .enumerate()
        {
            let mut factor_terms: BTreeMap<usize, Vec<ScaledFloat>> = BTreeMap::new();
            for (dependency, factor_id, beta) in &assignment.mappings {
                let Some(curve_id) = credit_curve_id(dependency) else {
                    continue;
                };
                let Some(factor_idx) = self
                    .factors
                    .iter()
                    .position(|factor| factor.id == *factor_id)
                else {
                    return Err(Error::invalid_input(format!(
                        "Credit factor '{factor_id}' matched for position '{}' is not declared in the factor model",
                        position.position_id
                    )));
                };
                if !self.factors[factor_idx].is_assignment_driven() {
                    continue;
                }
                let bump_size = self
                    .credit_bump_bp
                    .ok_or_else(|| Error::invalid_input("missing credit quote bump"))?;
                let delta = credit_exposures.exposure(
                    position_idx,
                    position.instrument.as_ref(),
                    position.scale_factor(),
                    as_of,
                    &curve_id,
                    bump_size,
                )?;
                // Under the credit hierarchy model Δs_i = β_pc·ΔG +
                // Σ_k β_k·ΔL_k + Δε_i, so exposure to a factor is the
                // issuer CS01 scaled by that factor's calibrated loading —
                // the same convention credit attribution applies
                // (`attribution::credit_factor`). Dropping the beta here
                // would overstate risk for defensive names (β < 1) and
                // understate it for levered ones (β > 1).
                factor_terms
                    .entry(factor_idx)
                    .or_default()
                    .push(ScaledFloat::new(delta).mul_scaled(ScaledFloat::new(*beta)));
            }
            for (factor_idx, terms) in factor_terms {
                let weighted_delta = scaled_float_sum(terms)?.checked_value().map_err(|error| {
                    Error::invalid_input(format!(
                        "non-finite assignment-weighted credit sensitivity or underflow for position '{}' on factor '{}': {error}",
                        position.position_id, self.factors[factor_idx].id
                    ))
                })?;
                sensitivities.set_delta(position_idx, factor_idx, weighted_delta)?;
            }
        }
        Ok(())
    }

    /// Run the full sensitivity-plus-decomposition pipeline.
    ///
    /// Under `UnmatchedPolicy::Warn` the report retains out-of-scope
    /// dependencies. Issuer residuals remain mandatory for credit hierarchy
    /// models. Use [`Self::analyze_systematic`] to request only factor risk.
    ///
    /// # Arguments
    ///
    /// * `portfolio` - Portfolio to analyze.
    /// * `market` - Market context used for sensitivity generation.
    /// * `as_of` - Valuation date for the analysis.
    ///
    /// # Returns
    ///
    /// Portfolio-level risk decomposition in the configured risk-measure units.
    ///
    /// # Errors
    ///
    /// Propagates assignment, sensitivity and decomposition failures, including
    /// missing issuer-specific risk in a credit hierarchy under either policy.
    ///
    /// # References
    ///
    /// - `docs/REFERENCES.md#meucci-risk-and-asset-allocation`
    /// - `docs/REFERENCES.md#tasche-2008-capital-allocation`
    pub fn analyze(
        &self,
        portfolio: &Portfolio,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<RiskDecomposition> {
        self.analyze_with_sensitivities(portfolio, market, as_of)
            .map(|(decomposition, _)| decomposition)
    }

    /// Decompose systematic risk only, excluding all issuer residual shocks.
    ///
    /// An explicit proxy can supply the required systematic loadings. Missing
    /// authorization or an incomplete assignment fails under either policy.
    ///
    /// # Arguments
    ///
    /// * `portfolio` - Holdings and base currency of the monetary risk result.
    /// * `market` - Unshocked quote and FX snapshot for sensitivity generation.
    /// * `as_of` - Pricing date for both shock endpoints and FX translation.
    ///
    /// # Errors
    ///
    /// Propagates assignment, quote replay, pricing and decomposition failures.
    pub fn analyze_systematic(
        &self,
        portfolio: &Portfolio,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<RiskDecomposition> {
        self.systematic_analysis(portfolio, market, as_of)
            .map(|(decomposition, _, _, _)| decomposition)
    }

    /// Run one sensitivity pass and return it with the resulting decomposition.
    ///
    /// This is the canonical entry point for workflows that need both the
    /// baseline sensitivity matrix and its risk decomposition, such as
    /// position and factor what-if analysis. Credit bump contexts and
    /// exposures are shared across decomposition and residual-risk assembly
    /// within this call.
    ///
    /// # Arguments
    ///
    /// * `portfolio` - Portfolio whose weighted position-factor sensitivities
    ///   and risk decomposition are computed.
    /// * `market` - Market snapshot used for factor shocks and instrument
    ///   repricing.
    /// * `as_of` - Valuation date applied consistently to sensitivity and
    ///   residual-risk calculations.
    ///
    /// # Returns
    ///
    /// The risk decomposition together with the exact sensitivity matrix used
    /// to produce it.
    ///
    /// # Errors
    ///
    /// Propagates factor assignment, sensitivity generation, decomposition,
    /// credit-curve lookup, and residual-risk calculation failures.
    ///
    /// # References
    ///
    /// - `docs/REFERENCES.md#meucci-risk-and-asset-allocation`
    /// - `docs/REFERENCES.md#tasche-2008-capital-allocation`
    pub(crate) fn analyze_with_sensitivities(
        &self,
        portfolio: &Portfolio,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<(RiskDecomposition, SensitivityMatrix)> {
        self.analyze_for_what_if(portfolio, market, as_of)
            .map(|(decomposition, sensitivities, _, _)| (decomposition, sensitivities))
    }

    /// Run one baseline analysis pass and return reusable position dependencies
    /// and cached unit credit exposures for what-if scenarios.
    pub(crate) fn analyze_for_what_if(
        &self,
        portfolio: &Portfolio,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<(
        RiskDecomposition,
        SensitivityMatrix,
        Vec<Vec<MarketDependency>>,
        CreditExposureMatrix,
    )> {
        let (mut decomposition, sensitivities, position_deps, mut credit_exposures) =
            self.systematic_analysis(portfolio, market, as_of)?;
        let positions: Vec<(usize, &crate::position::Position, f64)> = portfolio
            .positions()
            .iter()
            .enumerate()
            .map(|(idx, position)| (idx, position, position.scale_factor()))
            .collect();
        self.add_credit_residual_risk_with_credit_exposures(
            &mut decomposition,
            &positions,
            &position_deps,
            as_of,
            &mut credit_exposures,
        )?;
        Ok((
            decomposition,
            sensitivities,
            position_deps,
            credit_exposures,
        ))
    }

    fn systematic_analysis(
        &self,
        portfolio: &Portfolio,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<(
        RiskDecomposition,
        SensitivityMatrix,
        Vec<Vec<MarketDependency>>,
        CreditExposureMatrix,
    )> {
        let position_deps = collect_factor_dependencies(portfolio.positions(), market)?;
        let mut credit_exposures = CreditExposureMatrix::new(market, portfolio.base_currency);
        let (sensitivities, unmodelled) = self.compute_sensitivities_with_credit_exposures(
            portfolio,
            market,
            as_of,
            &position_deps,
            &mut credit_exposures,
        )?;
        let mut decomposition = decompose_factors(
            &sensitivities,
            &self.covariance,
            &self.risk_measure,
            &FactorBasis::from_definitions(
                &self.factors,
                portfolio.base_currency,
                self.horizon_years,
            ),
        )?;
        decomposition.unmodelled_risk = unmodelled;
        Ok((
            decomposition,
            sensitivities,
            position_deps,
            credit_exposures,
        ))
    }

    pub(crate) fn add_credit_residual_risk_with_credit_exposures(
        &self,
        decomposition: &mut RiskDecomposition,
        positions: &[(usize, &crate::position::Position, f64)],
        position_dependencies: &[Vec<MarketDependency>],
        as_of: Date,
        credit_exposures: &mut CreditExposureMatrix,
    ) -> Result<()> {
        if !self.has_credit_hierarchy {
            return Ok(());
        }
        // Positions sharing an issuer load the *same* idiosyncratic shock,
        // so the issuer's idio variance is (Σ_p e_p)² · σ²_i on the netted
        // exposure — not Σ_p e_p² · σ²_i per position. First pass: collect
        // per-position exposures and accumulate the net exposure per
        // issuer in deterministic order.
        let mut per_position = Vec::with_capacity(positions.len());
        let mut issuer_exposures = BTreeMap::new();
        for &(position_idx, position, effective_scale) in positions {
            let dependencies = &position_dependencies[position_idx];
            if !dependencies
                .iter()
                .any(|dependency| credit_curve_id(dependency).is_some())
            {
                continue;
            }
            // An authorized proxy may cover systematic exposure only.
            // Report absent issuer-specific risk independently of that match.
            let issuer_meta = position
                .instrument
                .attributes()
                .get_meta(ISSUER_ID_META_KEY);
            let calibrated = issuer_meta.and_then(|issuer| {
                let issuer_id = finstack_quant_core::types::IssuerId::new(issuer);
                self.credit_idiosyncratic_variance
                    .get(&issuer_id)
                    .map(|variance| (issuer_id, *variance))
            });
            let Some((issuer_id, idio_variance)) = calibrated else {
                return Err(Error::invalid_input(format!(
                    "credit position '{}' (issuer {}) has no calibrated idiosyncratic variance in the credit hierarchy",
                    position.position_id,
                    issuer_meta.unwrap_or("<none>")
                )));
            };
            let mut exposures = Vec::new();
            for dependency in dependencies {
                if let Some(curve_id) = credit_curve_id(dependency) {
                    let leg_exposure = credit_exposures.exposure(
                        position_idx,
                        position.instrument.as_ref(),
                        effective_scale,
                        as_of,
                        &curve_id,
                        self.credit_bump_bp
                            .ok_or_else(|| Error::invalid_input("missing credit quote bump"))?,
                    )?;
                    exposures.push(ScaledFloat::new(leg_exposure));
                }
            }
            let exposure = scaled_float_sum(exposures)?;
            issuer_exposures
                .entry(issuer_id.clone())
                .or_insert_with(|| (Vec::new(), idio_variance))
                .0
                .push(exposure);
            per_position.push((
                position.position_id.as_str().to_owned(),
                issuer_id,
                exposure,
            ));
        }

        // Compute each non-negative issuer total independently of the
        // signed holding allocations. Only exact offsets have zero net.
        let mut sources = Vec::with_capacity(issuer_exposures.len());
        let mut issuer_products = BTreeMap::new();
        for (issuer_id, (acc, variance)) in issuer_exposures {
            let net = scaled_float_sum(acc)?;
            let product = net.mul_scaled(ScaledFloat::new(variance));
            sources.push(ResidualSource {
                source: ResidualContributionSource::FromCreditModel {
                    issuer_id: issuer_id.as_str().to_owned(),
                },
                variance: net.mul_scaled(product).checked_value()?,
            });
            issuer_products.insert(issuer_id, product);
        }
        let mut allocations = Vec::with_capacity(per_position.len());
        for (position_id, issuer_id, exposure) in per_position {
            let product = issuer_products
                .get(&issuer_id)
                .ok_or_else(|| Error::invalid_input("missing issuer residual source"))?;
            allocations.push(ResidualAllocation {
                position_id,
                residual_variance: product.mul_scaled(exposure).checked_value()?,
                source: ResidualContributionSource::FromCreditModel {
                    issuer_id: issuer_id.as_str().to_owned(),
                },
            });
        }
        Ok(apply_residual_contributions(
            decomposition,
            ResidualOverlay {
                reporting_currency: credit_exposures.base_currency,
                horizon_years: self.horizon_years,
                zero_cross_covariance: true,
                sources,
                allocations,
            },
        )?)
    }

    /// Build one stressed market and its exact selective-repricing manifest.
    ///
    /// Assignment-driven credit curve discovery is performed once per stressed
    /// factor (reusing position dependencies collected once on the base market)
    /// and reused for both the market shock and dependency keys.
    pub(crate) fn stressed_market_with_factor_keys(
        &self,
        portfolio: &Portfolio,
        market: &MarketContext,
        as_of: Date,
        stresses: &[(FactorId, f64)],
    ) -> Result<(MarketContext, Option<Vec<MarketFactorKey>>)> {
        use crate::sensitivity::bump_factor_market;

        let mut stress_by_id = HashMap::with_capacity(stresses.len());
        for (factor_id, shift) in stresses {
            if !self.factors.iter().any(|factor| factor.id == *factor_id) {
                return Err(Error::invalid_input(format!(
                    "Unknown factor '{factor_id}'"
                )));
            }
            if !shift.is_finite() {
                return Err(Error::invalid_input(format!(
                    "Stress shift for factor '{factor_id}' must be finite"
                )));
            }
            if stress_by_id.insert(factor_id, *shift).is_some() {
                return Err(Error::invalid_input(format!(
                    "Duplicate factor stress for factor '{factor_id}'; supply at most one shift per factor"
                )));
            }
        }

        let mut stressed = market.clone();
        let mut position_deps: Option<Vec<Vec<MarketDependency>>> = None;
        let mut exact_keys = (portfolio.dependency_index().indexed_position_count()
            == portfolio.positions().len())
        .then(Vec::new);
        for factor in &self.factors {
            let Some(shift) = stress_by_id.get(&factor.id).copied() else {
                continue;
            };
            let resolved_curve_ids = if factor.is_assignment_driven() {
                let deps = match position_deps.as_ref() {
                    Some(deps) => deps,
                    None => position_deps
                        .insert(collect_factor_dependencies(portfolio.positions(), market)?),
                };
                let curve_betas =
                    self.credit_curves_matched_to_factor(portfolio.positions(), deps, &factor.id)?;
                for (curve_id, beta) in &curve_betas {
                    if !(beta * shift).is_finite() {
                        return Err(Error::invalid_input(format!(
                            "Non-finite credit curve stress shift for curve '{curve_id}' on factor '{}' (beta = {beta}, shift = {shift})",
                            factor.id
                        )));
                    }
                }
                stressed = shift_credit_curves(&stressed, &curve_betas, shift)
                    .map_err(credit_spread_error)?;
                Some(
                    curve_betas
                        .into_iter()
                        .map(|(curve_id, _)| curve_id)
                        .collect::<Vec<_>>(),
                )
            } else {
                crate::sensitivity::validate_curve_targets(factor, &stressed)?;
                stressed = bump_factor_market(
                    &stressed,
                    &factor.market_mapping,
                    shift,
                    factor.factor_type.bump_units(),
                    as_of,
                )?;
                None
            };

            if exact_keys.is_some() {
                if let Some(factor_keys) =
                    exact_factor_market_keys(factor, market, resolved_curve_ids.as_deref())
                {
                    if let Some(keys) = exact_keys.as_mut() {
                        for key in factor_keys {
                            if !keys.contains(&key) {
                                keys.push(key);
                            }
                        }
                    }
                } else {
                    exact_keys = None;
                }
            }
        }

        Ok((stressed, exact_keys))
    }

    /// Credit curves matched to `factor_id`, each with the issuer's calibrated
    /// loading on that factor.
    ///
    /// The beta scales the curve shift under a factor shock (`Δs_i = β_i · ΔF`).
    /// Positions sharing a hazard curve must agree on its beta for `factor_id`;
    /// conflicting or non-finite betas are rejected. A stress requires
    /// an authorized issuer loading under both policies. Only the assignment
    /// report can display an unmatched issuer under Warn.
    fn credit_curves_matched_to_factor(
        &self,
        positions: &[crate::position::Position],
        position_deps: &[Vec<MarketDependency>],
        factor_id: &FactorId,
    ) -> Result<Vec<(CurveId, f64)>> {
        let mut curves = BTreeMap::new();
        for (position, dependencies) in positions.iter().zip(position_deps) {
            for dependency in dependencies {
                let Some(curve_id) = credit_curve_id(dependency) else {
                    continue;
                };
                let entries = match self
                    .matcher
                    .match_factor(dependency, position.instrument.attributes())
                {
                    Ok(Some(matched))
                        if matches!(
                            matched.evidence.selection,
                            finstack_quant_factor::MatchSelection::Credit { .. }
                        ) =>
                    {
                        matched.entries
                    }
                    Ok(_) => {
                        return Err(Error::invalid_input(format!(
                            "No authorized credit loading for position '{}' on curve '{curve_id}'",
                            position.position_id
                        )));
                    }
                    Err(FactorMatchError::UnmatchedCreditIssuer { issuer_id }) => {
                        return Err(Error::invalid_input(format!(
                            "No authorized credit loading for position '{}' on curve '{curve_id}' (issuer {issuer_id:?})",
                            position.position_id
                        )));
                    }
                    Err(err) => {
                        return Err(Error::invalid_input(format!(
                            "factor matching failed for position '{}': {err}",
                            position.position_id
                        )));
                    }
                };
                let loadings = entries
                    .into_iter()
                    .map(|entry| (entry.factor_id, entry.beta))
                    .collect();
                record_curve_loadings(&mut curves, curve_id, loadings)?;
            }
        }
        Ok(curves
            .into_iter()
            .filter_map(|(curve, loadings)| loadings.get(factor_id).map(|beta| (curve, *beta)))
            .collect())
    }
}

/// A credit-spread bump's invalid input (a hazard curve with no calibration
/// recipe, unparsable recipe parameters) is a portfolio validation error on
/// the factor-model path; other core failures keep their own kind.
fn credit_spread_error(error: Error) -> Error {
    match error {
        Error::Core(finstack_quant_core::Error::Validation(message)) => {
            Error::invalid_input(message)
        }
        other => other,
    }
}

pub(super) fn credit_idiosyncratic_variance(
    matching: &MatchingConfig,
) -> Result<BTreeMap<finstack_quant_core::types::IssuerId, f64>> {
    let mut out = BTreeMap::new();
    for config in matching.credit_configs() {
        for row in &config.issuer_betas {
            out.insert(
                row.issuer_id.clone(),
                row.residual_variance(config.horizon_years)?,
            );
        }
    }
    Ok(out)
}

pub(super) fn credit_curve_id(
    dependency: &MarketDependency,
) -> Option<finstack_quant_core::types::CurveId> {
    match dependency {
        MarketDependency::CreditCurve { id } => Some(id.clone()),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct CreditBumpKey {
    pub(super) curve_id: finstack_quant_core::types::CurveId,
    pub(super) bump_bits: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct CreditExposureKey {
    pub(super) position_index: usize,
    pub(super) curve_id: finstack_quant_core::types::CurveId,
    pub(super) bump_bits: u64,
}

/// Request-local cache of credit bump markets and unscaled unit position exposures.
///
/// The cache belongs to one evaluation call because every stored value depends
/// on that call's market snapshot and valuation date. It is shared by the
/// assignment overlay, idiosyncratic-residual, and what-if passes without being
/// retained on the model. Its direct high-precision raw up/down PVs are
/// derivative inputs, not ordinary `PortfolioValuation` results, so this
/// financially distinct kernel intentionally does not enter the Money-valued
/// portfolio executor.
pub(crate) struct CreditExposureMatrix {
    pub(super) base_currency: Currency,
    pub(super) bump_contexts: CreditBumpContexts,
    pub(super) exposures: HashMap<CreditExposureKey, ScaledFloat>,
}

impl CreditExposureMatrix {
    pub(super) fn new(base: &MarketContext, base_currency: Currency) -> Self {
        Self {
            base_currency,
            bump_contexts: CreditBumpContexts::new(base),
            exposures: HashMap::default(),
        }
    }

    pub(super) fn exposure(
        &mut self,
        position_index: usize,
        instrument: &dyn Instrument,
        quantity: f64,
        as_of: Date,
        curve_id: &CurveId,
        bump_size: f64,
    ) -> Result<f64> {
        if !quantity.is_finite() {
            return Err(Error::invalid_input(format!(
                "credit sensitivity quantity must be finite for position {position_index}, got {quantity}"
            )));
        }
        if !bump_size.is_finite() || bump_size <= 0.0 {
            return Err(Error::invalid_input(
                "credit factor bump size must be finite and positive for sensitivity computation",
            ));
        }
        let key = CreditExposureKey {
            position_index,
            curve_id: curve_id.clone(),
            bump_bits: bump_size.to_bits(),
        };
        let unit_exposure = if let Some(&cached) = self.exposures.get(&key) {
            cached
        } else {
            let (up, down) = self.bump_contexts.get(curve_id, bump_size)?;
            let pv_up = crate::fx::raw_pv_in_base(instrument, up, as_of, self.base_currency)?;
            let pv_down = crate::fx::raw_pv_in_base(instrument, down, as_of, self.base_currency)?;
            if !pv_up.is_finite() || !pv_down.is_finite() {
                return Err(Error::invalid_input(format!(
                    "non-finite bumped credit PV for position {position_index} on curve '{curve_id}' (up = {pv_up}, down = {pv_down})"
                )));
            }
            let unit = crate::sensitivity::unit_secant(pv_up, pv_down, bump_size);
            self.exposures.insert(key, unit);
            unit
        };

        unit_exposure.mul_scaled(ScaledFloat::new(quantity)).checked_value().map_err(|error| {
            Error::invalid_input(format!(
                "non-finite weighted credit sensitivity or underflow for position {position_index} on curve '{curve_id}': {error}"
            ))
        })
    }
}

pub(super) struct CreditBumpContexts {
    provider: CachedRecalibrationProvider,
    base: Arc<MarketContext>,
    pub(super) contexts: HashMap<CreditBumpKey, (MarketContext, MarketContext)>,
}

impl CreditBumpContexts {
    pub(super) fn new(base: &MarketContext) -> Self {
        Self {
            provider: CachedRecalibrationProvider::default(),
            base: Arc::new(base.clone()),
            contexts: HashMap::new(),
        }
    }

    pub(super) fn get(
        &mut self,
        curve_id: &finstack_quant_core::types::CurveId,
        bump_size: f64,
    ) -> Result<(&MarketContext, &MarketContext)> {
        let key = CreditBumpKey {
            curve_id: curve_id.clone(),
            bump_bits: bump_size.to_bits(),
        };
        if !self.contexts.contains_key(&key) {
            let bumped = |bp| -> Result<MarketContext> {
                let curve = bump_credit_spreads(&self.provider, &self.base, curve_id, bp)
                    .map_err(credit_spread_error)?;
                Ok(self.base.as_ref().clone().insert(curve)?)
            };
            let markets = (bumped(bump_size)?, bumped(-bump_size)?);
            self.contexts.insert(key.clone(), markets);
        }
        self.contexts
            .get(&key)
            .map(|(up, down)| (up, down))
            .ok_or_else(|| Error::invalid_input("credit bump context was not retained"))
    }
}

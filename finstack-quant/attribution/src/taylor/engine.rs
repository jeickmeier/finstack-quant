//! [`TaylorAttributionConfig`] and top-level Taylor-expansion attribution orchestration.

use super::factors::*;
use crate::AttributionRequest;
use crate::factors::{MarketRestoreFlags, MarketSnapshot};
use crate::metrics_based::shifts::{CreditMoveBasis, extract_credit_keyrates};
use crate::model_params::{ModelParamsSnapshot, extract_model_params};
use crate::pnl_support::*;
use crate::{AttributionFactor, AttributionMethod, PnlAttribution};
use finstack_quant_calibration::recalibration::CachedRecalibrationProvider;
use finstack_quant_core::Result;
use finstack_quant_core::market_data::surfaces::{VolQuoteType, VolSurface};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Configuration for Taylor-based P&L attribution.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaylorAttributionConfig {
    /// Include second-order (gamma/convexity) terms.
    #[serde(default)]
    pub include_gamma: bool,

    /// Rate bump size for DV01 computation (basis points).
    #[serde(default = "default_rate_bump_bp")]
    pub rate_bump_bp: f64,

    /// Credit spread bump size for CS01 computation (basis points).
    #[serde(default = "default_credit_spread_bump_bp")]
    pub credit_spread_bump_bp: f64,

    /// Vol bump size for vega, in the unit the surface is quoted in: `0.01` is
    /// one Black vol point and `0.0001` is one normal basis point. It must be
    /// below the lowest quote on the surface. When absent, a Black surface is
    /// bumped by one vol point and a normal surface by one basis point, or by
    /// half the lowest quote if that is smaller.
    #[serde(default)]
    pub vol_bump: Option<f64>,
}

pub(super) fn default_rate_bump_bp() -> f64 {
    1.0
}
pub(super) fn default_credit_spread_bump_bp() -> f64 {
    1.0
}

impl Default for TaylorAttributionConfig {
    fn default() -> Self {
        Self {
            include_gamma: false,
            rate_bump_bp: default_rate_bump_bp(),
            credit_spread_bump_bp: default_credit_spread_bump_bp(),
            vol_bump: None,
        }
    }
}

impl TaylorAttributionConfig {
    /// Validates configuration parameters.
    ///
    /// Rate and credit bumps are in basis points; `vol_bump` is in the quote
    /// unit of the surface it moves.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] unless each rate and
    /// credit bump lies in `[0.01, 100]` bp and a given volatility bump is
    /// finite and positive. Its size against the quotes is checked when the
    /// surface is bumped.
    ///
    /// The lower bounds guard the second-difference noise floor: a bump `h`
    /// far below the optimal finite-difference step makes the gamma estimate
    /// `(PV(+h) − 2·PV₀ + PV(−h))/h²` pure floating-point cancellation noise
    /// (Press et al., *Numerical Recipes*, §5.7) and can overflow the Decimal
    /// arithmetic used for repriced values.
    pub fn validate(&self) -> Result<()> {
        if !self.rate_bump_bp.is_finite() || !(0.01..=100.0).contains(&self.rate_bump_bp) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Rate bump size must lie in [0.01, 100] bp (below 0.01bp the second-difference \
                 gamma is cancellation noise), got {:.6}",
                self.rate_bump_bp
            )));
        }
        if !self.credit_spread_bump_bp.is_finite()
            || !(0.01..=100.0).contains(&self.credit_spread_bump_bp)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Credit bump size must lie in [0.01, 100] bp (below 0.01bp the second-difference \
                 gamma is cancellation noise), got {:.6}",
                self.credit_spread_bump_bp
            )));
        }
        if let Some(bump) = self.vol_bump {
            finstack_quant_core::validation::validate_f64_positive(bump, "vol_bump")?;
        }
        Ok(())
    }

    /// The vega bump for `surface`, in its own quote unit.
    pub(super) fn vol_bump_for(&self, surface: &VolSurface) -> Result<f64> {
        let lowest = surface.vols().iter().copied().fold(f64::INFINITY, f64::min);
        let bump = self.vol_bump.unwrap_or_else(|| {
            let market_step = match surface.quote_type() {
                VolQuoteType::BlackLognormal | VolQuoteType::ShiftedBlackLognormal => 0.01,
                VolQuoteType::Normal => 0.0001,
            };
            f64::min(market_step, 0.5 * lowest)
        });
        if bump > 0.0 && bump < lowest {
            return Ok(bump);
        }
        Err(finstack_quant_core::Error::Validation(format!(
            "volatility bump {bump} must be positive and below {lowest}, the lowest {} quote on \
             surface '{}'",
            surface.quote_type(),
            surface.id()
        )))
    }
}

impl TaylorAttributionResult {
    /// Record a Taylor factor result and its attempted pricing calls, including
    /// calls that returned an error before the factor completed.
    ///
    /// On failure the factor is recorded in `notes` and `result_invalid` is set:
    /// every factor routed through here is backed by a curve/surface that appears
    /// in the instrument's market dependencies, so a failure means part of the
    /// declared risk decomposition is silently missing and the result cannot be
    /// trusted.
    pub(super) fn record(
        &mut self,
        factor_kind: &str,
        factor_id: &str,
        result: Result<TaylorFactorResult>,
        repricings: usize,
    ) {
        self.num_repricings += repricings;
        match result {
            Ok(result) => self.factors.push(result),
            Err(e) => {
                tracing::warn!(
                    factor_kind = factor_kind,
                    factor_id,
                    error = %e,
                    "Taylor attribution: factor computation failed"
                );
                self.notes.push(format!(
                    "Taylor {factor_kind} factor '{factor_id}' failed: {e}"
                ));
                self.result_invalid = true;
            }
        }
    }
}

/// One Taylor factor's first-order and optional second-order P&L.
#[derive(Debug, Clone)]
pub(super) struct TaylorFactorResult {
    /// Attribution bucket the factor's P&L lands in (`Carry` for theta).
    pub factor: AttributionFactor,
    /// Diagnostic factor label, including its curve or volatility input ID.
    pub factor_name: String,
    /// First-order explained P&L. For key-rate factors this is the per-bucket
    /// sum `Σ sensitivityᵢ × moveᵢ` and is the authoritative number; for
    /// non-parallel moves it deliberately differs from
    /// `sensitivity × market_move`.
    pub explained_pnl: f64,
    /// Second-order P&L if requested. Key-rate curve factors measure curvature
    /// along the observed bucket moves, including cross-bucket effects.
    pub gamma_pnl: Option<f64>,
    /// Sensitivities and moves (or the repriced value) behind `explained_pnl`.
    pub working: FactorWorking,
}

/// Complete result of Taylor-based attribution.
#[derive(Debug, Clone)]
pub(super) struct TaylorAttributionResult {
    /// Per-factor breakdown.
    pub factors: Vec<TaylorFactorResult>,
    /// Number of repricings performed (bump-and-reprice calls).
    pub num_repricings: usize,
    /// Present value at T0.
    pub pv_t0: Money,
    /// Present value at T1.
    pub pv_t1: Money,
    /// Coupon income for the theta period, captured by `compute_theta_factor`.
    /// `None` when theta computation failed; otherwise lets `attribute_pnl_taylor`
    /// split theta into PV-only and coupon components without re-collecting
    /// cashflows.
    pub theta_coupon_income: Option<Money>,
    /// All realized period receipts, including returned principal.
    pub theta_cash_paid: Option<Money>,
    /// The repricing carry inputs (period cash, ΔAccrued, flat-yield window
    /// value, funding) the other methods use, built on theta's frozen market.
    /// `None` when theta failed or the inputs could not be priced.
    pub(super) theta_carry_inputs: Option<TotalReturnCarryInputs>,
    /// Diagnostic notes accumulated during factor computation (failed factors,
    /// missing volatility references, missing T0 FX). Threaded into
    /// `PnlAttribution::meta.notes` by `attribute_pnl_taylor`.
    pub notes: Vec<String>,
    /// True when a factor backed by a declared market dependency or the theta
    /// calculation failed. Part of the risk decomposition or period cash income
    /// is missing, so downstream consumers must not trust the residual split.
    pub result_invalid: bool,
}

/// Compute the detailed Taylor factor decomposition.
///
/// Theta carries the opening market to the [`Horizon`] (the opening curves
/// rolled to T1, valued at T1). Rate, forward and vol sensitivities are
/// bump-and-reprice measured there and multiplied by the observed move from
/// the rolled opening market to T1. Credit sensitivities are quote-space CS01s
/// measured there too, on hazard curves requoted at T1, against par-spread
/// moves at the opening pillars.
///
/// # Arguments
///
/// * `request` - Instrument, markets, dates, execution policy, optional
///   opening model parameters and prepared endpoint values.
/// * `config` - Taylor bump sizes and gamma treatment.
///
/// # Returns
///
/// `TaylorAttributionResult` with factors, endpoints and pricing diagnostics.
pub(super) fn compute_taylor_result(
    request: &AttributionRequest<'_>,
    config: &TaylorAttributionConfig,
) -> Result<TaylorAttributionResult> {
    config.validate()?;
    let AttributionRequest {
        instrument,
        market_t0,
        market_t1,
        as_of_t0,
        as_of_t1,
        execution_policy,
        model_params_t0,
        ..
    } = *request;
    let (instrument_t0, pv_t0, pv_t1) = endpoint_values(request)?;
    // Decimal-exact difference: subtracting two large `.amount()` f64s loses
    // precision at high notionals, and `checked_sub` also rejects a currency
    // mismatch instead of silently differencing across currencies.
    pv_t1.checked_sub(pv_t0)?;

    let mut acc = TaylorAttributionResult {
        factors: Vec::new(),
        num_repricings: 2,
        pv_t0,
        pv_t1,
        theta_coupon_income: None,
        theta_cash_paid: None,
        theta_carry_inputs: None,
        notes: Vec::new(),
        result_invalid: false,
    };

    let market_deps =
        crate::pnl_support::attribution_dependencies(instrument_t0.as_ref(), market_t0)?;
    // Theta's endpoint and the expansion point of the rate and vol
    // sensitivities. Without it neither theta nor those factors has a base.
    acc.num_repricings += 1;
    let window = HorizonWindow::for_request(request, instrument_t0.as_ref(), &market_deps);
    let horizon = match Horizon::build(&instrument_t0, window) {
        Ok(horizon) => Some(horizon),
        Err(e) => {
            tracing::warn!(error = %e, "Taylor attribution: horizon valuation failed");
            acc.notes.push(format!(
                "Taylor horizon valuation (opening market rolled to {as_of_t1}) failed: {e}; \
                 theta and the rate and vol sensitivities are unavailable; total P&L \
                 excludes period cash receipts"
            ));
            acc.result_invalid = true;
            None
        }
    };

    // Rate sensitivities (key-rate DV01 per discount curve)
    // A risky discount curve belongs to the credit factor even though its
    // storage family also makes it a discount dependency.
    let mut rate_curve_ids: Vec<CurveId> = market_deps
        .curves
        .discount_curves
        .iter()
        .filter(|id| !market_deps.curves.credit_curves.contains(id))
        .cloned()
        .collect();
    let local_provider = CachedRecalibrationProvider::default();
    let recalibration_provider = request.recalibration.unwrap_or(&local_provider);
    let mut independent_forwards = Vec::new();
    let mut ownership_changed = false;
    for id in rate_forwards(&market_deps, market_t0) {
        let source = market_t0.get_overnight_projection_source(id);
        if source != market_t1.get_overnight_projection_source(id) {
            ownership_changed = true;
            break;
        }
        if let Some(source) = source {
            if !rate_curve_ids.contains(source)
                && !market_deps.curves.credit_curves.contains(source)
            {
                rate_curve_ids.push(source.clone());
            }
        } else {
            independent_forwards.push(id.clone());
        }
    }
    if let (false, Some(horizon)) = (ownership_changed, horizon.as_ref()) {
        // Key-rate DV01 per discount curve, then per projection curve.
        for (kind, factor_kind, curve_ids) in [
            (CurveKind::Discount, "rate", rate_curve_ids.as_slice()),
            (
                CurveKind::Forward,
                "forward",
                independent_forwards.as_slice(),
            ),
        ] {
            let compute = |curve_id: &CurveId| {
                let mut repricings = 0;
                let result = compute_curve_factor(CurveFactorInputs {
                    kind,
                    horizon,
                    market_t1,
                    curve_id,
                    config,
                    repricings: &mut repricings,
                });
                (curve_id.clone(), result, repricings)
            };
            for (curve_id, result, repricings) in map_policy(execution_policy, curve_ids, compute) {
                acc.record(factor_kind, curve_id.as_str(), result, repricings);
            }
        }
    }

    // Credit sensitivities — key-rate aware, measured at the horizon.
    //
    // Hazard curves are requoted at T₁ (surviving opening pillars as dated
    // par quotes) and their quote-space CS01s are measured there. Each pairs
    // with its pillar's par-spread move: the closing curve against the rolled
    // opening curve, the same contracts on the same date (D3 for credit). A
    // risky discount curve is measured in zero-rate moves from its rolled
    // curve. Instruments without a `BucketedCs01` calculator yield no
    // per-pillar keys and `compute_credit_factor` uses an aggregate CS01
    // times the mean pillar move.
    let credit_curves = &market_deps.curves.credit_curves;
    if let (false, Some(horizon)) = (credit_curves.is_empty(), horizon.as_ref()) {
        let basis = CreditMoveBasis {
            opening: market_t0,
            rolled: &horizon.market,
            closing: market_t1,
            as_of: as_of_t1,
        };
        let credit_horizon = requoted_credit_market(horizon, credit_curves, recalibration_provider)
            .and_then(|market| {
                acc.num_repricings += 1;
                let centre = horizon.value(&market)?;
                Ok((market, centre))
            });
        let credit_keyrate = credit_horizon.as_ref().ok().and_then(|(market, _)| {
            acc.num_repricings += 1;
            instrument_t0
                .price_with_metrics(
                    market,
                    as_of_t1,
                    &[finstack_quant_valuations::metrics::MetricId::BucketedCs01],
                    request
                        .pricing_options
                        .cloned()
                        .unwrap_or_else(finstack_quant_calibration::recalibration::pricing_options),
                )
                .and_then(|vr| {
                    extract_credit_keyrates(
                        vr.get_measures(),
                        credit_curves,
                        market,
                        &basis,
                        recalibration_provider,
                    )
                    .map_err(Into::into)
                })
                .map_err(|error| {
                    acc.result_invalid = true;
                    acc.notes.push(format!(
                        "Taylor bucketed credit sensitivities failed: {error}"
                    ));
                    error
                })
                .ok()
        });
        let compute_credit = |curve_id: &CurveId| {
            let (credit_market, centre) = match (&credit_horizon, &credit_keyrate) {
                (Ok((market, centre)), Some(_)) => (market, *centre),
                (Err(error), _) => {
                    return (
                        curve_id.clone(),
                        Err(finstack_quant_core::Error::Validation(format!(
                            "credit curves could not be requoted at the horizon: {error}"
                        ))),
                        0,
                    );
                }
                (Ok(_), None) => {
                    return (
                        curve_id.clone(),
                        Err(finstack_quant_core::Error::Validation(
                            "credit risk unavailable after bucket validation failed".into(),
                        )),
                        0,
                    );
                }
            };
            let keyrate = credit_keyrate
                .as_ref()
                .and_then(|m| m.get(curve_id))
                .map(|v| v.as_slice());
            let mut repricings = 0;
            let result = compute_credit_factor(CreditFactorInputs {
                horizon,
                credit_market,
                centre,
                basis: &basis,
                curve_id,
                config,
                keyrate,
                recalibration_provider,
                repricings: &mut repricings,
            });
            (curve_id.clone(), result, repricings)
        };
        let credit_results = map_policy(execution_policy, credit_curves, compute_credit);
        for (curve_id, result, repricings) in credit_results {
            acc.record("credit", curve_id.as_str(), result, repricings);
        }
    }

    // Volatility dependencies split by the store that holds them. Strike
    // surfaces carry a vega sensitivity measured at the contractual expiry and
    // strike. SABR cubes and FX delta-quoted surfaces have no such
    // sensitivity/move pair, so each is attributed by restoring its T₀ state on
    // the T₁ market and repricing (the opening quote held at its opening
    // coordinates, as Parallel does). Scalar vol quotes are restored together.
    // An elected scenario roll belongs to carry. Measure only the change
    // from its actual pre-shock surface in the volatility factor.
    let vol_base = request.pre_shock.unwrap_or(market_t0);
    let vol_t0 =
        MarketSnapshot::extract_with_dependencies(vol_base, MarketRestoreFlags::VOL, &market_deps);
    let vol_t1 =
        MarketSnapshot::extract_with_dependencies(market_t1, MarketRestoreFlags::VOL, &market_deps);
    let in_store = |id: &CurveId| {
        let surface = vol_t0.surfaces.contains_key(id) || vol_t1.surfaces.contains_key(id);
        let restored = vol_t0.vol_cubes.contains_key(id)
            || vol_t1.vol_cubes.contains_key(id)
            || vol_t0.vol_index_curves.contains_key(id)
            || vol_t1.vol_index_curves.contains_key(id)
            || vol_t0.fx_delta_vol_surfaces.contains_key(id)
            || vol_t1.fx_delta_vol_surfaces.contains_key(id);
        let scalar = vol_t0.volatility_scalars.contains_key(id)
            || vol_t1.volatility_scalars.contains_key(id);
        (surface, restored, scalar)
    };
    // A single vega can only be paired with a single reference quote.
    // On a corridor, the sensitivities at the two strikes can offset,
    // so averaging the two moves loses the skew contribution.
    let mut reference_strikes = indexmap::IndexMap::<CurveId, Option<f64>>::new();
    let mut restored_store_ids: Vec<CurveId> = Vec::new();
    for dependency in &market_deps.volatility_dependencies {
        let id = &dependency.vol_surface_id;
        match in_store(id) {
            (true, _, _) => {
                reference_strikes
                    .entry(id.clone())
                    .and_modify(|strike| {
                        if *strike != dependency.reference_strike {
                            *strike = None;
                        }
                    })
                    .or_insert(dependency.reference_strike);
            }
            (false, true, _) => {
                if !restored_store_ids.contains(id) {
                    restored_store_ids.push(id.clone());
                }
            }
            (false, false, true) => {}
            // Neither market quotes this vol (an instrument priced from an
            // implied-vol override still declares its surface): there is no
            // market vol move to attribute.
            (false, false, false) => acc.notes.push(format!(
                "Taylor vol dependency '{id}' is in no volatility store of either market; \
                 no vol move attributed"
            )),
        }
    }
    // Reprice the whole opening surface once if the payoff has several
    // reference strikes, no reference point or a non-strike quote axis.
    let mut quotes = Vec::new();
    for (id, strike) in reference_strikes {
        if let (Some(expiry), Some(strike)) = (instrument_t0.expiry(), strike)
            && vol_t0.surfaces.get(&id).is_some_and(|surface| {
                surface.secondary_axis()
                    == finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike
            })
        {
            quotes.push((id, expiry, strike));
        } else {
            restored_store_ids.push(id);
        }
    }
    if let Some(horizon) = horizon.as_ref() {
        let vol_results = map_policy(execution_policy, &quotes, |(id, expiry, strike)| {
            let mut repricings = 0;
            let result = compute_vol_factor(VolFactorInputs {
                vol_surface_id: id,
                expiry: *expiry,
                strike: *strike,
                market_t0: vol_base,
                market_t1,
                horizon,
                config,
                repricings: &mut repricings,
            });
            (id.clone(), result, repricings)
        });
        for (vol_surface_id, result, repricings) in vol_results {
            acc.record("vol", vol_surface_id.as_str(), result, repricings);
        }
    }

    // One reprice per cube, delta surface or unreferenced strike surface: the
    // T₁ vol family with only that store at its T₀ state. A store first quoted
    // at T₁ keeps its T₁ state (no opening quote to restore) and is noted.
    for id in &restored_store_ids {
        let mut restore = vol_t1.clone();
        let surface = vol_t0.surfaces.get(id);
        let cube = vol_t0.vol_cubes.get(id);
        let delta = vol_t0.fx_delta_vol_surfaces.get(id);
        let vol_index = vol_t0.vol_index_curves.get(id);
        if surface.is_none() && cube.is_none() && delta.is_none() && vol_index.is_none() {
            acc.notes.push(format!(
                "Taylor vol store '{id}' has no T0 state; its move stays in residual"
            ));
            continue;
        }
        if let Some(surface) = surface {
            let surface = if request.pre_shock.is_none()
                && should_reanchor_vol_clocks(request.instrument.as_ref())
            {
                reanchor_surface_clock(surface, request.as_of_t0, request.as_of_t1)?
            } else {
                Arc::clone(surface)
            };
            restore.surfaces.insert(id.clone(), surface);
        }
        if let Some(cube) = cube {
            restore.vol_cubes.insert(id.clone(), Arc::clone(cube));
        }
        if let Some(vol_index) = vol_index {
            restore
                .vol_index_curves
                .insert(id.clone(), Arc::clone(vol_index));
        }
        if let Some(delta) = delta {
            restore
                .fx_delta_vol_surfaces
                .insert(id.clone(), Arc::clone(delta));
        }
        let name = format!("Vol:{id}");
        let mut repricings = 0;
        let result = restored_family_factor(
            request,
            &window,
            &restore,
            pv_t1,
            (AttributionFactor::Volatility, MarketRestoreFlags::VOL),
            &name,
            &mut repricings,
        );
        acc.record("vol", &name, result, repricings);
    }

    if !vol_t0.volatility_scalars.is_empty() || !vol_t1.volatility_scalars.is_empty() {
        // T1 surfaces/cubes remain in the snapshot; only scalar vol quotes move.
        let mut scalar_vol_restore = vol_t1.clone();
        scalar_vol_restore.volatility_scalars = vol_t0.volatility_scalars.clone();
        let mut repricings = 0;
        let result = restored_family_factor(
            request,
            &window,
            &scalar_vol_restore,
            pv_t1,
            (AttributionFactor::Volatility, MarketRestoreFlags::VOL),
            "Vol:scalars",
            &mut repricings,
        );
        acc.record("vol", "Vol:scalars", result, repricings);
    }

    // FX-exposure factor: pricing impact of FX-rate changes on cross-currency
    // instruments. Attempted when EITHER market carries an FX matrix: FX
    // introduced at T1 is still an FX-rate move (restoring the T0 state clears
    // the matrix), so gating on T0 alone silently pushed that P&L into
    // residual. When neither market has FX there is nothing to restore and the
    // factor is omitted (single-currency instruments stay at zero FX P&L).
    if market_t0.fx().is_some() || market_t1.fx().is_some() {
        if market_t0.fx().is_none() {
            acc.notes.push(
                "Taylor FX factor: T0 market has no FX matrix; FX-exposure P&L is measured \
                 against an FX-less T0 restore"
                    .to_string(),
            );
        }
        // Both values are in the instrument's native currency. A
        // single-currency instrument that does not read the FX matrix
        // produces exactly zero.
        let fx_snapshot = MarketSnapshot::extract(market_t0, MarketRestoreFlags::FX);
        match restored_family_factor(
            request,
            &window,
            &fx_snapshot,
            pv_t1,
            (AttributionFactor::Fx, MarketRestoreFlags::FX),
            "Fx",
            &mut acc.num_repricings,
        ) {
            Ok(result) => {
                acc.factors.push(result);
            }
            Err(e) => {
                tracing::warn!(
                    error = %e,
                    "Taylor attribution: FX factor computation failed"
                );
                acc.notes.push(format!("Taylor FX factor failed: {e}"));
                acc.result_invalid = true;
            }
        }
    }

    // Restore-and-reprice families (same isolation as FX / parallel):
    // inflation curves, base correlations, and market scalars. The isolated
    // P&L already includes that family's higher-order effects.
    for (factor, factor_kind, factor_name) in [
        (AttributionFactor::InflationCurves, "inflation", "Inflation"),
        (
            AttributionFactor::Correlations,
            "correlations",
            "Correlations",
        ),
        (
            AttributionFactor::MarketScalars,
            "market-scalar",
            "MarketScalars",
        ),
    ] {
        if let Some(flags) = MarketRestoreFlags::for_factor(&factor) {
            record_restored_family_factor(
                &mut acc,
                request,
                &window,
                &market_deps,
                pv_t1,
                (factor, flags),
                (factor_kind, factor_name),
            );
        }
    }

    // Model-parameter snapshot: reprice T1 market with T0 params restored.
    let params_t0 = model_params_t0
        .cloned()
        .unwrap_or_else(|| extract_model_params(instrument.as_ref()));
    if !matches!(params_t0, ModelParamsSnapshot::None) {
        let result = compute_model_params_factor(
            request,
            &window,
            pv_t1,
            &params_t0,
            &mut acc.num_repricings,
        );
        acc.record("model-parameter", "ModelParameters", result, 0);
    }

    // Theta (time decay): the horizon value less the opening value plus
    // period cash. The outcome also carries `coupon_income` so
    // `attribute_pnl_taylor` can split theta into PV-only and coupon
    // components without re-collecting cashflows.
    let Some(horizon) = horizon else {
        return Ok(acc);
    };
    match compute_theta_factor(&instrument_t0, request, &horizon, pv_t0) {
        Ok(outcome) => {
            let frozen = &horizon.market;
            let ThetaFactorOutcome {
                factor: result,
                coupon_income,
                cash_paid,
            } = outcome;
            if request.settlement.is_none() {
                // The same carry inputs Parallel and Waterfall use, so the credit
                // carry split sees ΔAccrued and the flat-yield window value.
                match total_return_carry_inputs(
                    instrument_t0.as_ref(),
                    market_t0,
                    frozen,
                    as_of_t0,
                    as_of_t1,
                    pv_t0.currency(),
                ) {
                    Ok(inputs) => acc.theta_carry_inputs = Some(inputs),
                    Err(e) => acc.notes.push(format!(
                        "Taylor carry detail inputs unavailable: {e}; carry split uses cash only"
                    )),
                }
            }

            if ownership_changed {
                // With no common owner for per-curve moves, reprice the opening rate
                // family on the closing date. This already includes fixing surprises.
                let mut snapshot = MarketSnapshot::extract(frozen, MarketRestoreFlags::RATES);
                // A risky discount curve acting as credit keeps its closing
                // state: its move is the credit factor's, not rates'.
                for id in &market_deps.curves.credit_curves {
                    if let Ok(curve) = market_t1.get_discount(id.as_str()) {
                        snapshot.discount_curves.insert(id.clone(), curve);
                    }
                }
                let mut repricings = 0;
                let combined = restored_family_factor(
                    request,
                    &window,
                    &snapshot,
                    pv_t1,
                    (AttributionFactor::RatesCurves, MarketRestoreFlags::RATES),
                    "Rates",
                    &mut repricings,
                );
                acc.record("rate", "Rates", combined, repricings);
                acc.notes.push(
                    "Rates attributed by full repricing, not sensitivities: an overnight \
                     projection is derived from a discount curve in one market and independent \
                     in the other, so curve moves have no common owner"
                        .to_string(),
                );
            } else {
                record_fixing_factor(&mut acc, request, &horizon, &market_deps, pv_t1);
            }
            acc.theta_coupon_income = Some(coupon_income);
            acc.theta_cash_paid = Some(cash_paid);
            acc.factors.push(result);
        }
        Err(e) => {
            tracing::warn!(
                error = %e,
                "Taylor attribution: theta factor computation failed"
            );
            acc.notes.push(format!(
                "Taylor theta factor failed: {e}; total P&L excludes period cash receipts"
            ));
            acc.result_invalid = true;
        }
    }

    Ok(acc)
}

/// Compute Taylor-based P&L attribution.
///
/// This maps Taylor factors into the standard `PnlAttribution` struct so Taylor
/// output can be used interchangeably with parallel/waterfall results.
///
/// # Factor coverage
///
/// Taylor attribution covers **rates, credit, vol, FX-exposure, inflation,
/// correlations, market scalars, model parameters, and theta**.
/// [`attribute_pnl_taylor`] computes bump-and-reprice sensitivities for discount
/// curves, forward curves, hazard curves and vol surfaces, restore-and-reprice
/// isolation for benchmark fixings, FX, inflation curves, base-correlation curves, and market
/// scalars (the same `MarketRestoreFlags` families the parallel methodology
/// uses), T₀-vs-T₁ model-parameter snapshot P&L via the internal
/// snapshot/restore pnl_support, and
/// theta. Each factor maps into its dedicated `PnlAttribution` bucket here, so
/// an FX-rate, spot, inflation, correlation, or model-parameter move lands in
/// its named field rather than silently inflating `residual`.
///
/// FX *translation* into a non-native reporting currency is out of scope
/// for this standalone path, which reports in the instrument's pricing currency.
///
/// The result uses bump-and-reprice first-order factor P&Ls and any configured
/// gamma term. Rate, forward and vol sensitivities are measured at the
/// horizon (the opening market rolled to T1, valued at T1), so they see the
/// instrument as it is at the end of the window. Credit CS01s are measured
/// there on hazard curves requoted at T1. The residual reconciles actual
/// repriced P&L less explained
/// factor P&L; factor computations that fail internally are recorded through
/// the result metadata/residual rather than aborting the entire attribution
/// whenever the base repricing remains available. `execution_policy` is copied
/// into result metadata so callers can distinguish deterministic and parallel
/// runs.
///
/// # Arguments
///
/// * `request` - Instrument, market states, dates, execution policy,
///   optional opening model-parameter snapshot and prepared endpoints. The
///   request's `FinstackConfig` supplies the result rounding context.
/// * `config` - Taylor attribution policy, including factor selection, bump
///   sizes, and optional gamma treatment.
///
/// # Errors
///
/// Returns an error if the base instrument repricing, required market lookup,
/// FX conversion used to calculate total P&L, or result construction fails.
/// It can also return an error when factor accumulation detects an invalid
/// currency or non-finite monetary amount.
pub(crate) fn attribute_pnl_taylor(
    request: &AttributionRequest<'_>,
    config: &TaylorAttributionConfig,
) -> Result<PnlAttribution> {
    let instrument = request.instrument;
    let mut taylor = compute_taylor_result(request, config)?;
    let mut theta_carry_inputs = taylor.theta_carry_inputs.take();
    let mut attribution = seed_attribution(
        request,
        taylor.pv_t0,
        taylor.pv_t1,
        AttributionMethod::Taylor(config.clone()),
        request.execution_policy,
    )?;
    let ccy = attribution.total_pnl.currency();

    // Surface the factor-level diagnostics collected during computation
    // (failed factors, missing volatility references, missing T0 FX) and
    // propagate the invalid flag when a dependency-backed factor or theta failed.
    attribution.meta.notes.extend(taylor.notes.iter().cloned());
    if taylor.result_invalid {
        attribution.result_invalid = true;
    }

    // Taylor factor P&Ls arrive as raw f64s; a degenerate curve or bump can
    // make one non-finite. Route every f64 → Money construction through
    // `factor_money_or_invalid` so a NaN/Inf flags the attribution invalid
    // instead of panicking inside `Money::new`.
    let mut non_finite_detected = false;

    let mut carry_repricings = 0;
    let mut projected_cash = None;
    for factor in &taylor.factors {
        if factor.factor == AttributionFactor::Carry
            && let Some(cash) = request.settlement
        {
            // The held mark and signed ledger are already Money. Keep both
            // exact instead of subtracting and re-adding cash via binary64.
            let FactorWorking::Repriced { pv } = &factor.working else {
                return Err(finstack_quant_core::Error::Validation(
                    "simulated Taylor theta requires its held mark".into(),
                ));
            };
            apply_simulated_carry(&mut attribution, pv.checked_sub(taylor.pv_t0)?, cash.total)?;
            projected_cash = Some(cash.total);
            attribution.sensitivity_steps.push(sensitivity_step(
                &factor.factor_name,
                factor.working.clone(),
                attribution.carry,
                None,
                &mut attribution.meta.notes,
            ));
            continue;
        }
        let pnl_amount = factor.explained_pnl + factor.gamma_pnl.unwrap_or(0.0);
        let factor_money = factor_money_or_invalid(
            pnl_amount,
            ccy,
            &factor.factor_name,
            &mut attribution.meta.notes,
            &mut non_finite_detected,
        );
        // Expose the working behind this factor. A non-finite component is
        // already flagged through `factor_money` above.
        let step = sensitivity_step(
            &factor.factor_name,
            factor.working.clone(),
            money_or_zero(factor.explained_pnl, ccy),
            factor.gamma_pnl,
            &mut attribution.meta.notes,
        );
        attribution.sensitivity_steps.push(step);

        // Route accumulation through Money::checked_add so a currency
        // mismatch surfaces as an error instead of being silently coerced into
        // `ccy`.
        if factor.factor == AttributionFactor::Carry {
            // Taylor theta already includes cashflows from compute_theta_factor.
            let zero = Money::from((0_i64, ccy));
            let ci = taylor.theta_coupon_income.unwrap_or(zero);
            let cash_paid = taylor.theta_cash_paid.unwrap_or(zero);
            let theta_only = Money::new(factor_money.amount() - cash_paid.amount(), ccy)?;
            let carry_inputs = match theta_carry_inputs.take() {
                Some(inputs) => inputs,
                None => TotalReturnCarryInputs {
                    cash_paid,
                    income_cash_paid: ci,
                    delta_accrued: None,
                    constant_yield_return: None,
                    funding_cost: None,
                    num_repricings: 0,
                    warnings: Vec::new(),
                },
            };
            projected_cash = Some(carry_inputs.cash_paid);
            carry_repricings +=
                apply_total_return_carry(&mut attribution, theta_only, carry_inputs)?;
            continue;
        }
        let bucket = attribution.factor_pnl_mut(&factor.factor);
        *bucket = bucket.checked_add(factor_money)?;
        if factor.factor == AttributionFactor::Fx {
            stamp_fx_policy(
                &mut attribution,
                ccy,
                "Taylor FX-exposure P&L (T0 FX matrix restored vs T1)",
            );
        }
    }

    if non_finite_detected {
        attribution.result_invalid = true;
    }

    // After every factor: cash the window paid beyond its opening projection.
    if let Some(cash) = projected_cash {
        let opening = instrument_at_t0(instrument, request.model_params_t0)?;
        let dependencies = attribution_dependencies(opening.as_ref(), request.market_t0)?;
        let window = HorizonWindow::for_request(request, opening.as_ref(), &dependencies);
        book_realized_period_cash(&mut attribution, opening.as_ref(), &window, cash, |_| true)?;
    }

    finalize_attribution(
        &mut attribution,
        instrument.id(),
        "taylor",
        taylor.num_repricings + carry_repricings,
        10.0,
        5.0,
    );
    let residual_share = attribution.meta.residual_pct.map_or_else(
        || "undefined (zero total)".to_string(),
        |pct| format!("{pct:.2}%"),
    );
    attribution.meta.notes.push(format!(
        "Taylor attribution: {residual_share} residual ({} factors, {} repricings)",
        taylor.factors.len(),
        taylor.num_repricings + carry_repricings,
    ));
    attribution.meta.notes.push(
        "Taylor coverage: rates/credit/vol/FX-exposure/inflation/correlations/\
         market-scalars/model-parameters/theta. Restore-and-reprice families \
         (rate fixings, FX, inflation, correlations, scalars, model parameters, vol cubes, \
         FX delta-quoted vol surfaces) isolate the full family P&L; curve and strike-surface \
         contributions use sensitivity × observed move. Rate, forward, credit and vol \
         sensitivities are measured at the horizon (opening market rolled to T1)."
            .to_string(),
    );

    Ok(attribution)
}

//! Calibration target construction and shared input validation.

use super::isda_cds::IsdaQuote;
use crate::CalibrationReport;
use crate::api::schema::HazardCurveParams;
use crate::build::context::CreditBuildCtx;
use crate::build::prepared::PreparedQuote;
use crate::config::{CalibrationConfig, CalibrationMethod, HazardCurveSolveConfig};
use crate::constants::WEIGHT_MIN_FLOOR;
use crate::quotes::CdsQuote;
use crate::quotes::{ExtractQuotes, MarketQuote};
use crate::solver::bootstrap;
use crate::solver::global;
use crate::solver::traits::TimeGridAndGuesses;
use crate::solver::traits::{BootstrapTarget, GlobalSolveTarget};
use crate::targets::setup::{scheme_factor, sorted_knot_grid};
use finstack_quant_core::Result;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{
    CalibrationOutcome, HazardCalibrationInput, HazardCalibrationRecipe, HazardCurve,
};
use finstack_quant_valuations_core::market::conventions::ids::{CdsConventionKey, CdsDocClause};
use finstack_quant_valuations_core::market::conventions::{CdsConventionSpec, ConventionRegistry};
use finstack_quant_valuations_credit::cds::{CreditDefaultSwap, PreparedCds};
use std::str::FromStr;
use std::sync::Arc;

/// Bootstrapper for hazard curves from CDS quotes.
///
/// Implements sequential bootstrapping of hazard curves (survival probabilities)
/// using market CDS quotes with varying maturities. It derives standard ISDA
/// conventions (e.g., North American, European, Asian) from the currency and
/// prices synthetic CDS instruments to solve for the hazard rate at each knot.
///
/// # Invariants
/// - Hazard rates must be non-negative (to ensure non-increasing survival).
/// - Knot times must be strictly increasing.
///
/// # See Also
/// - [`finstack_quant_valuations_credit::cds`] for details on the underlying instruments.
pub(crate) struct HazardCurveTarget {
    /// Parameters defining the hazard curve structure and IDs.
    pub(crate) params: HazardCurveParams,
    /// CDS market conventions resolved from quote keys (and optional params check).
    pub(crate) cds_conventions: &'static CdsConventionSpec,
    /// Market context providing discount curves for PV calculations.
    pub(crate) base_context: MarketContext,
    /// Global calibration settings (used for solver controls and weights).
    pub(crate) config: CalibrationConfig,
}

/// One source quote and its immutable CDS pricing workspace.
#[derive(Clone)]
pub(crate) struct PreparedHazardQuote {
    source: PreparedQuote<CdsQuote>,
    pricer: HazardPricer,
    /// First trial for this quote's equivalent-par bootstrap, never a committed knot.
    par_center_seed: Option<f64>,
}

#[derive(Clone)]
enum HazardPricer {
    Standard(Arc<PreparedCds>),
    FixedCoupon(Arc<IsdaQuote>),
}

/// Numerical source qualification and exact scenario evidence have different
/// obligations when the original calibration ran on another target.
#[derive(Clone, Copy, Debug)]
pub(crate) enum HazardFitCheck {
    /// A fresh zero-shock solve must also reproduce the retained source.
    ReplaySource,
    /// Each signed residual must reproduce the same-build report exactly.
    ReportEvidence,
}

impl PreparedHazardQuote {
    /// Use the very same contractual payout, settlement and clean/dirty
    /// convention at fit publication and when verifying retained evidence.
    fn spread_risk_quote(&self, curve: &HazardCurve, market: &MarketContext) -> Result<CdsQuote> {
        let input = self.source.quote.as_ref();
        if matches!(input, CdsQuote::CdsParSpread { .. }) {
            return Ok(input.clone());
        }
        let spread_bp = match &self.pricer {
            HazardPricer::FixedCoupon(pricer) => pricer.par_spread_bp(curve),
            HazardPricer::Standard(_) => {
                prepared_cds(&self.source)?.zero_upfront_spread(market, curve.base_date())
            }
        }
        .map_err(|error| {
            finstack_quant_core::Error::Validation(format!(
                "cannot derive par-spread replay input for fixed-coupon quote '{}': {error}",
                input.id()
            ))
        })?;
        Ok(input.to_par_spread_quote(input.pillar().clone(), spread_bp))
    }
}

fn prepared_cds(source: &PreparedQuote<CdsQuote>) -> Result<&CreditDefaultSwap> {
    source
        .instrument
        .as_any()
        .downcast_ref::<CreditDefaultSwap>()
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "hazard quote '{}' must construct a CDS",
                source.quote.id()
            ))
        })
}

/// Resolve settlement once for the whole curve, including mixed quotes.
pub(crate) fn index_settlement(
    params: &HazardCurveParams,
    config: &HazardCurveSolveConfig,
    quotes: &[CdsQuote],
) -> Result<bool> {
    let index = config.index_settlement
        || quotes
            .iter()
            .any(|q| matches!(q, CdsQuote::CdsQuotedSpread { .. }));
    if index
        && !params
            .cds_valuation_convention
            .unwrap_or_default()
            .uses_clean_price()
    {
        return Err(finstack_quant_core::Error::Validation(
            "index settlement requires a clean CDS convention".into(),
        ));
    }
    Ok(index)
}

/// Requote a dated CDS under its original settlement and premium conventions.
pub(crate) fn pillar_par_spread(
    quote: &CdsQuote,
    build: &CreditBuildCtx,
    market: &MarketContext,
    recovery_rate: f64,
    index_settlement: bool,
) -> Result<f64> {
    // Replay quotes are par equivalents on the fitted term curve. Only the
    // original conventional spread needs a flat-hazard conversion.
    let mut cds = crate::build::cds::build_cds_instrument(quote, build)?;
    cds.protection_leg.recovery_rate = recovery_rate;
    if index_settlement {
        let curve = market.get_hazard(&build.credit_curve_id)?;
        return IsdaQuote::new(quote, &cds, market, build.as_of, recovery_rate)?
            .par_spread_bp(&curve);
    }
    cds.zero_upfront_spread(market, build.as_of)
}

impl std::fmt::Debug for PreparedHazardQuote {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreparedHazardQuote")
            .field("source", &self.source)
            .finish_non_exhaustive()
    }
}

fn assert_hazard_doc_clause(params: &HazardCurveParams, key: &CdsConventionKey) -> Result<()> {
    let Some(raw) = params.doc_clause.as_deref() else {
        return Ok(());
    };
    let parsed = CdsDocClause::from_str(raw).map_err(finstack_quant_core::Error::Validation)?;
    if parsed.effective() == key.doc_clause.effective() {
        return Ok(());
    }
    Err(finstack_quant_core::Error::Validation(format!(
        "HazardCurveParams.doc_clause '{raw}' is inconsistent with quote convention {key}"
    )))
}

fn resolve_hazard_conventions(
    params: &HazardCurveParams,
    quotes: &[&CdsQuote],
) -> Result<&'static CdsConventionSpec> {
    let registry = ConventionRegistry::try_global()?;
    let first = quotes
        .first()
        .ok_or(finstack_quant_core::InputError::TooFewPoints)?;
    let key = first.convention();
    let spec = registry.resolve_cds(key)?;
    for quote in quotes {
        let quote_key = quote.convention();
        if quote_key.currency != params.currency {
            return Err(finstack_quant_core::Error::Validation(format!(
                "hazard quote currency {} does not match params.currency {}",
                quote_key.currency, params.currency
            )));
        }
        if quote_key.doc_clause.effective() != key.doc_clause.effective()
            || registry.resolve_cds(quote_key)? != spec
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "hazard quotes mix incompatible CDS conventions: {key} vs {quote_key}"
            )));
        }
    }
    assert_hazard_doc_clause(params, key)?;
    Ok(spec)
}

#[derive(Clone)]
pub(crate) struct ReplayQuote {
    pub(crate) quote: CdsQuote,
    pub(crate) pillar_date: finstack_quant_core::dates::Date,
    pub(crate) pillar_time: f64,
}

pub(crate) fn validate_hazard_recipe_bindings(
    params: &HazardCurveParams,
    recipe: &HazardCalibrationRecipe,
) -> Result<(Vec<ReplayQuote>, Vec<ReplayQuote>)> {
    let mut quotes = Vec::new();
    for (input_kind, inputs) in [
        ("calibration", recipe.calibration_inputs()),
        ("spread-risk", recipe.spread_risk_inputs()),
    ] {
        for input in inputs {
            quotes.push((
                input_kind,
                input,
                serde_json::from_value::<CdsQuote>(input.quote.clone()).map_err(|error| {
                    finstack_quant_core::Error::Validation(format!(
                        "hazard {input_kind} replay contains an invalid serialized CDS quote: {error}"
                    ))
                })?,
            ));
        }
    }
    let quote_refs: Vec<&CdsQuote> = quotes.iter().map(|(_, _, quote)| quote).collect();
    let conventions = resolve_hazard_conventions(params, &quote_refs)?;
    let build_ctx = CreditBuildCtx::new(
        params.base_date,
        params.notional,
        params.discount_curve_id.clone(),
        params.curve_id.clone(),
    )
    .with_cds_valuation_convention(params.cds_valuation_convention);

    let mut calibration = Vec::new();
    let mut spread_risk = Vec::new();
    for (input_kind, input, quote) in quotes {
        let prepared = crate::build::prepared::prepare_cds_quote(
            quote.clone(),
            &build_ctx,
            conventions.day_count,
        )?;
        if prepared.pillar_date != input.pillar_date
            || prepared.pillar_time.to_bits() != input.pillar_time.to_bits()
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "hazard {input_kind} serialized quote '{}' resolves to pillar date {} and time {}, \
                     not stored pillar date {} and time {}",
                quote.id(),
                prepared.pillar_date,
                prepared.pillar_time,
                input.pillar_date,
                input.pillar_time
            )));
        }
        let replay = ReplayQuote {
            quote,
            pillar_date: input.pillar_date,
            pillar_time: input.pillar_time,
        };
        if input_kind == "calibration" {
            calibration.push(replay);
        } else {
            spread_risk.push(replay);
        }
    }
    Ok((calibration, spread_risk))
}

/// Build the log-spaced hazard bracketing scan grid for a spread-implied
/// `initial_guess`, bounded by `cfg.hazard_hard_min` / `cfg.hazard_hard_max`.
///
/// # Item 6: distressed / jump-to-default upside resolution
///
/// The grid has two parts:
///
///  * A *primary window* `[log_center − 4, log_center + 2]` decades around the
///    spread-implied guess. The asymmetric `+2 / −4` shape concentrates resolution in
///    the typical low-hazard regime.
///
///  * A *distressed/JTD upside augmentation*: a coarser log-spaced set spanning
///    `(log_center + 2, log10(hazard_hard_max)]`. The previous grid had only the lone
///    `hazard_hard_max` anchor above the primary window, so a distressed name — whose
///    true hazard can sit far above a moderate `spread/(1−R)` guess when the CDS curve
///    is steep or inverted — could at best be bracketed against an extremely wide
///    `[10^(log_center+2), hazard_hard_max]` interval with no interior resolution.
///
/// The augmentation is **purely additive**: every primary-window point is retained
/// unchanged. The bracketing solver selects the sign-change bracket whose midpoint is
/// closest to the initial guess, so a normal (non-distressed) name — whose root lies
/// inside the primary window — gets the *same* bracket as before, keeping bit-stable
/// Bloomberg golden fixtures unaffected. Only a distressed name, whose root is above
/// the primary window, benefits from the added upper-region resolution.
///
/// Genuinely unbracketable cases (true hazard above `hazard_hard_max`) are a hard
/// error downstream: `resolve_no_bracket` fails loud when no sign-change bracket is
/// found rather than pinning the knot to the cap (item 10).
fn hazard_scan_grid(cfg: &HazardCurveSolveConfig, initial_guess: f64) -> Vec<f64> {
    let hazard_min = cfg.hazard_hard_min;
    let max_h = cfg.hazard_hard_max;
    let min_positive = 1e-10_f64;

    let center = if initial_guess.is_finite() {
        initial_guess.clamp(hazard_min, max_h)
    } else {
        0.01_f64
    };

    let mut pts = Vec::with_capacity(80);
    pts.push(hazard_min);
    pts.push(center);
    pts.push(max_h);

    let center_pos = center.max(min_positive);
    let log_center = center_pos.log10();
    let low_exp = (log_center - 4.0).max(min_positive.log10());
    let max_h_exp = max_h.max(min_positive).log10();
    let high_exp = (log_center + 2.0).min(max_h_exp);

    // Primary window: dense log-spaced grid over `[low_exp, high_exp]`.
    const N: usize = 48;
    if (high_exp - low_exp).abs() > 1e-12 {
        for i in 0..N {
            let t = i as f64 / (N - 1) as f64;
            let exp = low_exp + t * (high_exp - low_exp);
            let v = 10f64.powf(exp);
            if v.is_finite() && v >= hazard_min && v <= max_h {
                pts.push(v);
            }
        }
    } else {
        pts.push(center_pos);
    }

    // Distressed/JTD upside augmentation: coarse log-spaced points spanning the region
    // above the primary window, `(high_exp, max_h_exp]`. Additive only — does not
    // perturb the primary-window points used by normal-name calibrations.
    const N_UPPER: usize = 16;
    if max_h_exp - high_exp > 1e-9 {
        for i in 1..=N_UPPER {
            let t = i as f64 / N_UPPER as f64;
            let exp = high_exp + t * (max_h_exp - high_exp);
            let v = 10f64.powf(exp);
            if v.is_finite() && v >= hazard_min && v <= max_h {
                pts.push(v);
            }
        }
    }

    pts.sort_by(|a, b| a.total_cmp(b));
    pts.dedup_by(|a, b| (*a - *b).abs() < 1e-12);
    pts
}

impl HazardCurveTarget {
    /// Creates a new hazard curve bootstrapper.
    ///
    /// # Arguments
    ///
    /// * `params` - Parameters defining the hazard curve structure
    /// * `base_context` - Market context containing discount curves
    /// * `config` - Global calibration settings (solver controls and weights)
    ///
    /// # Returns
    ///
    /// A new `HazardCurveTarget` instance ready for calibration.
    ///
    /// # Note
    ///
    /// CDS conventions are resolved from quote keys via
    /// [`ConventionRegistry::resolve_cds`]. `HazardCurveParams.doc_clause` is
    /// an optional consistency check against those quote-derived conventions.
    pub(crate) fn new(
        params: HazardCurveParams,
        base_context: MarketContext,
        config: CalibrationConfig,
        quotes: &[CdsQuote],
    ) -> Result<Self> {
        let quote_refs: Vec<&CdsQuote> = quotes.iter().collect();
        let cds_conventions = resolve_hazard_conventions(&params, &quote_refs)?;

        Ok(Self {
            params,
            cds_conventions,
            base_context,
            config,
        })
    }

    /// Execute the full calibration for a hazard curve step.
    /// Only the replay owner can supply a requalified source for the
    /// equivalent-par bootstrap on the source market.
    pub(crate) fn solve(
        params: &HazardCurveParams,
        quotes: &[MarketQuote],
        context: &MarketContext,
        global_config: &CalibrationConfig,
        par_center: Option<&HazardCurve>,
    ) -> Result<(HazardCurve, CalibrationReport)> {
        let cds_quotes: Vec<crate::quotes::CdsQuote> = quotes.extract_quotes();

        if cds_quotes.is_empty() {
            return Err(finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::TooFewPoints,
            ));
        }

        // Resolve the settlement rule once for all pillars. Keep it in the
        // stored recipe when risk replays use only equivalent par spreads.
        let mut config = global_config.clone();
        config.hazard_curve.index_settlement =
            index_settlement(params, &config.hazard_curve, &cds_quotes)?;
        let target =
            HazardCurveTarget::new(params.clone(), context.clone(), config.clone(), &cds_quotes)?;

        let mut prepared_quotes: Vec<PreparedHazardQuote> = Vec::with_capacity(cds_quotes.len());
        let build_ctx = CreditBuildCtx::new(
            params.base_date,
            params.notional,
            params.discount_curve_id.clone(),
            params.curve_id.clone(),
        )
        .with_cds_valuation_convention(params.cds_valuation_convention);
        for q in cds_quotes {
            prepared_quotes.push(target.prepare_contract(q, &build_ctx)?);
        }

        // The solver works in maturity order. Persist the same permutation for
        // observations, derived par quotes and their resolved contract dates.
        prepared_quotes.sort_by(|a, b| a.source.pillar_time.total_cmp(&b.source.pillar_time));

        if let Some(source) = par_center {
            let mismatch = || {
                finstack_quant_core::Error::Validation(
                    "hazard par-center seed does not match the qualified source grid".into(),
                )
            };
            if !matches!(params.method, CalibrationMethod::Bootstrap)
                || source.id() != &params.curve_id
                || source.base_date() != params.base_date
                || source.recovery_rate() != params.recovery_rate
                || source.knots().len() != prepared_quotes.len()
            {
                return Err(mismatch());
            }
            for (contract, (time, intensity)) in prepared_quotes.iter_mut().zip(source.iter_knots())
            {
                if time != contract.source.pillar_time
                    || !matches!(
                        contract.source.quote.as_ref(),
                        CdsQuote::CdsParSpread { .. }
                    )
                {
                    return Err(mismatch());
                }
                target.validate_knot(time, intensity)?;
                contract.par_center_seed = Some(intensity);
            }
        }

        // Target-specific validation tolerance for hazard curves.
        let success_tolerance = config.hazard_curve.validation_tolerance;

        let (curve, report) = match params.method {
            CalibrationMethod::Bootstrap => bootstrap::bootstrap(
                &target,
                &prepared_quotes,
                Vec::new(),
                &config,
                success_tolerance,
            )?,
            CalibrationMethod::GlobalSolve {
                use_analytical_jacobian,
            } => global::optimize(
                &target,
                &prepared_quotes,
                &config,
                success_tolerance,
                use_analytical_jacobian,
            )?,
        };

        let report = report
            .with_model_version(crate::versions::ISDA_STANDARD_MODEL)
            .with_metadata("calibration_type", "hazard_curve")
            .with_metadata("curve_id", params.curve_id.as_str())
            .with_metadata("entity", &params.entity);
        let mut report = report;
        report.update_solver_config(config.solver.clone());

        if !report.success {
            return Ok((curve, report));
        }
        let calibrated_context = context.clone().insert(curve.clone())?;
        let mut calibration_inputs = Vec::with_capacity(prepared_quotes.len());
        let mut spread_risk_inputs = Vec::with_capacity(prepared_quotes.len());
        for contract in &prepared_quotes {
            let prepared = &contract.source;
            let original_quote = prepared.quote.as_ref();
            let original_payload = serde_json::to_value(original_quote).map_err(|error| {
                finstack_quant_core::Error::Validation(format!(
                    "failed to persist hazard calibration quote: {error}"
                ))
            })?;
            calibration_inputs.push(HazardCalibrationInput {
                quote: original_payload,
                pillar_date: prepared.pillar_date,
                pillar_time: prepared.pillar_time,
            });

            let risk_quote = contract.spread_risk_quote(&curve, &calibrated_context)?;
            risk_quote.validate()?;
            spread_risk_inputs.push(HazardCalibrationInput {
                quote: serde_json::to_value(risk_quote).map_err(|error| {
                    finstack_quant_core::Error::Validation(format!(
                        "failed to persist hazard spread-risk quote: {error}"
                    ))
                })?,
                pillar_date: prepared.pillar_date,
                pillar_time: prepared.pillar_time,
            });
        }

        let dependency = super::curve_record::discount(context, &params.discount_curve_id)?;
        let outcome = super::curve_record::outcome(
            &curve,
            Some((&params.discount_curve_id, dependency)),
            &report,
        )?;
        let calibration_recipe = HazardCalibrationRecipe::new(
            finstack_quant_core::market_data::term_structures::HazardCalibrationOrigin::Fit(
                Box::new(outcome),
            ),
            serde_json::to_value(params).map_err(|error| {
                finstack_quant_core::Error::Validation(format!(
                    "failed to persist hazard calibration parameters: {error}"
                ))
            })?,
            calibration_inputs,
            spread_risk_inputs,
            serde_json::to_value(&config).map_err(|error| {
                finstack_quant_core::Error::Validation(format!(
                    "failed to persist hazard calibration policy: {error}"
                ))
            })?,
        )?;
        validate_hazard_recipe_bindings(params, &calibration_recipe)?;

        let id = curve.id().clone();
        let curve = curve
            .to_builder_with_id(id)
            .hazard_calibration(calibration_recipe)
            .build()?;

        Ok((curve, report))
    }

    fn prepare_contract(
        &self,
        quote: CdsQuote,
        ctx: &CreditBuildCtx,
    ) -> Result<PreparedHazardQuote> {
        let source =
            crate::build::prepared::prepare_cds_quote(quote, ctx, self.cds_conventions.day_count)?;
        let cds = prepared_cds(&source)?;
        let pricer = if self.config.hazard_curve.index_settlement {
            HazardPricer::FixedCoupon(Arc::new(IsdaQuote::new(
                &source.quote,
                cds,
                &self.base_context,
                self.params.base_date,
                self.params.recovery_rate,
            )?))
        } else {
            HazardPricer::Standard(Arc::new(PreparedCds::new(
                cds,
                &self.base_context,
                self.params.base_date,
            )?))
        };
        Ok(PreparedHazardQuote {
            source,
            pricer,
            par_center_seed: None,
        })
    }

    /// Reprice every original observation on the delivered evaluator. The
    /// fit's output copy and residual table alone cannot establish pricing.
    /// Call after `curve_record::verify_fit` checks the retained residuals
    /// against the fit policy. Returns whether the par-risk center requires
    /// its own solve.
    pub(crate) fn verify_fit_observations(
        curve: &HazardCurve,
        fit: &CalibrationOutcome,
        params: &HazardCurveParams,
        config: &CalibrationConfig,
        original: &[ReplayQuote],
        check: HazardFitCheck,
    ) -> Result<bool> {
        use super::curve_record;
        use finstack_quant_core::Error;
        let invalid = || {
            Error::Validation(format!(
                "hazard replay for '{}' has inconsistent evaluator or quote coverage",
                curve.id()
            ))
        };
        let recipe = curve.hazard_calibration().ok_or_else(invalid)?;
        let risk = recipe.spread_risk_inputs();
        if original.is_empty()
            || original.len() != curve.knots().len()
            || original.len() != risk.len()
            || original.len() != fit.residuals_per_unit.len()
        {
            return Err(invalid());
        }
        let market =
            curve_record::discount_market(fit, &params.discount_curve_id)?.insert(curve.clone())?;
        let quotes: Vec<_> = original.iter().map(|input| input.quote.clone()).collect();
        let target = Self::new(params.clone(), market, config.clone(), &quotes)?;
        let times: Vec<_> = original.iter().map(|input| input.pillar_time).collect();
        // Rebuild only the allowed evaluator shape from the quote grid
        // and stored intensities. This excludes overlays, changed clocks,
        // recovery mismatches and hidden segments beyond the last maturity.
        let expected = target.build_curve_from_params(&times, curve.hazard_rates())?;
        if !curve_record::same_payload(&curve_record::evaluator(&expected)?, &fit.output) {
            return Err(invalid());
        }
        let build = CreditBuildCtx::new(
            params.base_date,
            params.notional,
            params.discount_curve_id.clone(),
            params.curve_id.clone(),
        )
        .with_cds_valuation_convention(params.cds_valuation_convention);
        let mut needs_center = false;
        for (quote, par) in quotes.into_iter().zip(risk) {
            needs_center |= !matches!(quote, CdsQuote::CdsParSpread { .. });
            let contract = target.prepare_contract(quote, &build)?;
            let key = contract.source.quote.id().as_str();
            let recorded = fit.residuals_per_unit.get(key).ok_or_else(invalid)?;
            let actual = target.calculate_residual(curve, &contract)?;
            if !actual.is_finite()
                || actual.abs() > config.hazard_curve.validation_tolerance
                || (matches!(check, HazardFitCheck::ReportEvidence) && *recorded != actual)
            {
                return Err(Error::Validation(format!(
                    "zero-shock hazard replay differs from the recorded fit: hazard replay quote '{key}' failed signed PV-per-unit residual verification"
                )));
            }
            let expected = contract.spread_risk_quote(curve, &target.base_context)?;
            curve_record::require_complete(&par.quote, &expected, "hazard spread-risk quote")?;
        }
        Ok(needs_center)
    }

    fn quote_hazard_guess(&self, pq: &PreparedHazardQuote) -> Option<f64> {
        // W6: prefer the *curve's* recovery (`params.recovery_rate`) for the
        // initial guess. The quote-level `recovery_rate` is the protection
        // seller's assumption at quote time; the curve-level recovery is what
        // actually drives the protection-leg PV during calibration. Using
        // them inconsistently biases the spread-implied λ ≈ S/(1-R) guess
        // when the two values disagree (e.g. quote has the desk's standard
        // 0.4 but the curve was overridden to 0.25 for a stressed name).
        // Fall back to the quote recovery if the curve recovery is missing
        // or sentinel (NaN).
        let curve_recovery = self.params.recovery_rate;
        let quote_spread_bp = match pq.source.quote.as_ref() {
            CdsQuote::CdsParSpread { spread_bp, .. }
            | CdsQuote::CdsQuotedSpread { spread_bp, .. } => *spread_bp,
            crate::quotes::CdsQuote::CdsUpfront { coupon_bp, .. } => *coupon_bp,
        };
        let recovery = if curve_recovery.is_finite() {
            curve_recovery
        } else {
            pq.source.quote.recovery_rate()
        };

        let min_lgd = self.config.validation.minimum_lgd_for_hazard_guess;
        let loss_given_default = (1.0 - recovery).max(min_lgd);
        let guess = (quote_spread_bp / 10_000.0) / loss_given_default;
        let hazard_min = self.config.hazard_curve.hazard_hard_min;
        let hazard_max = self.config.hazard_curve.hazard_hard_max;
        if guess.is_finite() && guess >= 0.0 {
            Some(guess.clamp(hazard_min, hazard_max))
        } else {
            None
        }
    }
}

impl BootstrapTarget for HazardCurveTarget {
    type Quote = PreparedHazardQuote;
    type Curve = HazardCurve;

    fn quote_value(&self, quote: &Self::Quote) -> Option<f64> {
        Some(match quote.source.quote.as_ref() {
            CdsQuote::CdsParSpread { spread_bp, .. }
            | CdsQuote::CdsQuotedSpread { spread_bp, .. } => *spread_bp,
            CdsQuote::CdsUpfront {
                upfront_fraction, ..
            } => *upfront_fraction,
        })
    }

    fn residual_key(&self, quote: &Self::Quote, _idx: usize) -> String {
        quote.source.quote.id().as_str().to_string()
    }

    fn quote_time(&self, quote: &Self::Quote) -> Result<f64> {
        Ok(quote.source.pillar_time)
    }

    fn build_curve_for_solver(&self, knots: &[(f64, f64)]) -> Result<Self::Curve> {
        HazardCurve::builder(self.params.curve_id.to_string())
            .base_date(self.params.base_date)
            .day_count(self.cds_conventions.day_count)
            .issuer(self.params.entity.clone())
            .seniority(self.params.seniority)
            .currency(self.params.currency)
            .recovery_rate(self.params.recovery_rate)
            .knots(knots.to_vec())
            .build()
    }

    fn residual_units(&self) -> crate::report::ResidualUnits {
        crate::report::ResidualUnits::PvPerUnitNotional
    }

    fn calculate_residual(&self, curve: &Self::Curve, quote: &Self::Quote) -> Result<f64> {
        match &quote.pricer {
            HazardPricer::Standard(pricer) => Ok(pricer.price(curve)? / self.params.notional),
            HazardPricer::FixedCoupon(pricer) => pricer.residual(curve),
        }
    }

    fn initial_guess(&self, quote: &Self::Quote, previous_knots: &[(f64, f64)]) -> Result<f64> {
        let hazard_min = self.config.hazard_curve.hazard_hard_min;
        let hazard_max = self.config.hazard_curve.hazard_hard_max;

        if let Some(seed) = quote.par_center_seed {
            return Ok(seed);
        }

        // Prefer a spread-implied guess: λ ≈ spread / (1 − R)
        if let Some(spread_guess) = self.quote_hazard_guess(quote) {
            return Ok(spread_guess.clamp(hazard_min, hazard_max));
        }

        let guess = previous_knots.last().map(|&(_, v)| v).unwrap_or(0.01);
        if guess.is_finite() {
            Ok(guess.clamp(hazard_min, hazard_max))
        } else {
            Ok(0.01)
        }
    }

    fn scan_points(&self, _quote: &Self::Quote, initial_guess: f64) -> Result<Vec<f64>> {
        // The scan grid is maturity- and quote-agnostic; it depends only on the
        // spread-implied `initial_guess` and the configured hazard bounds. The grid
        // construction is factored into the free function `hazard_scan_grid` so it can
        // be unit-tested directly (item 6) without fabricating a prepared quote.
        Ok(hazard_scan_grid(&self.config.hazard_curve, initial_guess))
    }

    fn supports_nearest_first_bracketing(&self) -> bool {
        true
    }

    fn validate_knot(&self, time: f64, value: f64) -> Result<()> {
        let hazard_min = self.config.hazard_curve.hazard_hard_min;
        let hazard_max = self.config.hazard_curve.hazard_hard_max;

        if !time.is_finite() || time <= 0.0 {
            return Err(finstack_quant_core::Error::Calibration {
                message: format!(
                    "Invalid hazard knot time for {}: t={}",
                    self.params.curve_id, time
                ),
                category: "bootstrapping".to_string(),
            });
        }
        if !value.is_finite() {
            return Err(finstack_quant_core::Error::Calibration {
                message: format!(
                    "Non-finite hazard rate for {} at t={:.6}",
                    self.params.curve_id, time
                ),
                category: "bootstrapping".to_string(),
            });
        }
        if value < hazard_min {
            return Err(finstack_quant_core::Error::Calibration {
                message: format!(
                    "Negative hazard rate for {} at t={:.6}: {:.6}",
                    self.params.curve_id, time, value
                ),
                category: "bootstrapping".to_string(),
            });
        }
        if value > hazard_max {
            return Err(finstack_quant_core::Error::Calibration {
                message: format!(
                    "Hazard rate out of bounds for {} at t={:.6}: {:.6} (max {:.6})",
                    self.params.curve_id, time, value, hazard_max
                ),
                category: "bootstrapping".to_string(),
            });
        }
        Ok(())
    }

    fn knot_bounds(&self, _quote: &Self::Quote, _time: f64) -> (Option<f64>, Option<f64>) {
        (
            Some(self.config.hazard_curve.hazard_hard_min),
            Some(self.config.hazard_curve.hazard_hard_max),
        )
    }
}

impl GlobalSolveTarget for HazardCurveTarget {
    type Quote = PreparedHazardQuote;
    type Curve = HazardCurve;

    fn build_time_grid_and_guesses(
        &self,
        quotes: &[Self::Quote],
    ) -> Result<TimeGridAndGuesses<Self::Quote>> {
        let seed_curve = self
            .base_context
            .get_hazard(self.params.curve_id.as_str())
            .ok();

        let hazard_min = self.config.hazard_curve.hazard_hard_min;
        let hazard_max = self.config.hazard_curve.hazard_hard_max;

        let mut entries = Vec::with_capacity(quotes.len());

        for quote in quotes {
            let t = self.quote_time(quote)?;
            if !t.is_finite() || t <= 0.0 {
                continue;
            }

            let guess = if let Some(curve) = seed_curve.as_ref() {
                curve.hazard_rate(t)?
            } else {
                self.quote_hazard_guess(quote).unwrap_or(0.01)
            };

            let guess = if guess.is_finite() {
                guess.clamp(hazard_min, hazard_max)
            } else {
                0.01
            };

            entries.push((t, guess, quote.clone()));
        }

        sorted_knot_grid(entries, "hazard")
    }

    fn build_curve_from_params(&self, times: &[f64], params: &[f64]) -> Result<Self::Curve> {
        let mut knots = Vec::with_capacity(times.len());

        for (&t, &lambda) in times.iter().zip(params.iter()) {
            self.validate_knot(t, lambda)?;
            knots.push((t, lambda));
        }

        self.build_curve_for_solver(&knots)
    }

    fn residual_units(&self) -> crate::report::ResidualUnits {
        crate::report::ResidualUnits::PvPerUnitNotional
    }

    fn calculate_residuals(
        &self,
        curve: &Self::Curve,
        quotes: &[Self::Quote],
        residuals: &mut [f64],
    ) -> Result<()> {
        for (residual, quote) in residuals.iter_mut().zip(quotes) {
            *residual = self.calculate_residual(curve, quote)?;
        }
        Ok(())
    }

    fn quote_value(&self, quote: &Self::Quote) -> Option<f64> {
        BootstrapTarget::quote_value(self, quote)
    }

    fn residual_key(&self, quote: &Self::Quote, _idx: usize) -> String {
        quote.source.quote.id().as_str().to_string()
    }

    fn residual_weights(&self, quotes: &[Self::Quote], weights_out: &mut [f64]) -> Result<()> {
        for (i, quote) in quotes.iter().enumerate() {
            let t = self.quote_time(quote)?.max(1e-6);

            // Use hazard-curve-specific weighting scheme, not discount curve's.
            weights_out[i] =
                scheme_factor(&self.config.hazard_curve.weighting_scheme, t).max(WEIGHT_MIN_FLOOR);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solver::traits::BootstrapTarget;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::types::CurveId;
    use time::Month;

    fn base_params() -> HazardCurveParams {
        HazardCurveParams {
            curve_id: CurveId::new("TEST-HAZ".to_string()),
            entity: "ACME".to_string(),
            seniority: finstack_quant_core::market_data::term_structures::Seniority::Senior,
            currency: Currency::USD,
            base_date: Date::from_calendar_date(2025, Month::January, 1).expect("valid base_date"),
            discount_curve_id: CurveId::new("USD-OIS".to_string()),
            recovery_rate: 0.4,
            notional: 1.0,
            method: crate::config::CalibrationMethod::Bootstrap,

            doc_clause: None,
            cds_valuation_convention: None,
        }
    }

    fn par_quote(clause: CdsDocClause) -> CdsQuote {
        CdsQuote::CdsParSpread {
            id: crate::quotes::QuoteId::new("ACME-5Y"),
            entity: "ACME".into(),
            convention: CdsConventionKey {
                currency: Currency::USD,
                doc_clause: clause,
            },
            pillar: crate::quotes::Pillar::Date(time::macros::date!(2030 - 03 - 20)),
            spread_bp: 100.0,
            recovery_rate: 0.4,
        }
    }

    #[test]
    fn hazard_fit_and_provider_replay_accept_analytic_discount_source() {
        use finstack_quant_core::market_data::term_structures::{
            NelsonSiegelModel, ParametricCurve,
        };
        use finstack_quant_valuations_core::recalibration::{
            HazardRecalibrationAction, HazardRecalibrationRequest, QuoteBump, RecalibrationProvider,
        };
        let params = base_params();
        let discount = ParametricCurve::builder(params.discount_curve_id.clone())
            .base_date(params.base_date)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .model(NelsonSiegelModel::ns(0.03, 0.0, 0.0, 2.0).expect("constant 3% NS"))
            .build()
            .expect("analytic discount source");
        let context = MarketContext::new().insert(discount).expect("market");
        let (market, report) = crate::step_runtime::execute_params_and_apply(
            &crate::api::schema::StepParams::Hazard(params.clone()),
            &[MarketQuote::Cds(par_quote(CdsDocClause::IsdaNa))],
            &context,
            &CalibrationConfig::default(),
        )
        .expect("hazard calibration with analytic discounting");
        assert!(report.success);
        let market = Arc::new(market);
        let hazard = market
            .get_hazard(params.curve_id.as_str())
            .expect("fitted hazard");
        let request = HazardRecalibrationRequest {
            hazard: Arc::clone(&hazard),
            source_market: Arc::clone(&market),
            target_market: market,
            discount_curve_id: params.discount_curve_id,
            doc_clause: Some(CdsDocClause::Xr14),
            cds_valuation_convention: None,
            deal_quote_override: None,
            action: HazardRecalibrationAction::SpreadBump(QuoteBump::ParallelBp(1.0)),
        };
        let bumped = crate::recalibration::CachedRecalibrationProvider::default()
            .rebuild_hazard_curve(&request)
            .expect("accepted par spread shock");
        // Independently integrate discounted default density and accrued
        // coupon over each ACT/360 day with four-point Gauss-Legendre,
        // NYSE quarterly rolls and 60% LGD. Invert 100bp and 101bp.
        for (curve, expected) in [
            (hazard.as_ref(), 0.920337521891567),
            (bumped.as_ref(), 0.9195738033859153),
        ] {
            let actual = curve.sp(5.).expect("5Y survival");
            assert!((actual - expected).abs() < 1e-8, "{actual} vs {expected}");
        }
    }

    #[test]
    fn same_region_different_restructuring_clause_is_rejected() {
        let cr = par_quote(CdsDocClause::Cr14);
        let xr = par_quote(CdsDocClause::Xr14);
        let na = par_quote(CdsDocClause::IsdaNa);
        let asia = par_quote(CdsDocClause::IsdaAs);
        let mut params = base_params();
        assert!(resolve_hazard_conventions(&params, &[&cr, &xr]).is_err());
        params.doc_clause = Some("xr14".into());
        assert!(resolve_hazard_conventions(&params, &[&cr]).is_err());
        assert!(resolve_hazard_conventions(&params, &[&xr]).is_ok());
        assert!(resolve_hazard_conventions(&params, &[&na, &xr]).is_ok());
        assert!(resolve_hazard_conventions(&params, &[&asia, &xr]).is_err());
    }

    #[test]
    fn validate_knot_rejects_negative_hazard() {
        let target = HazardCurveTarget::new(
            base_params(),
            MarketContext::default(),
            CalibrationConfig::default(),
            &[par_quote(CdsDocClause::IsdaNa)],
        )
        .expect("target");
        let err = target
            .validate_knot(1.0, -1e-6)
            .expect_err("should reject negative hazard");
        assert!(err.to_string().to_lowercase().contains("negative hazard"));
    }

    #[test]
    fn validate_knot_rejects_hazard_above_max() {
        let config = CalibrationConfig::default();
        let hazard_max = config.hazard_curve.hazard_hard_max;
        let target = HazardCurveTarget::new(
            base_params(),
            MarketContext::default(),
            config,
            &[par_quote(CdsDocClause::IsdaNa)],
        )
        .expect("target");
        let err = target
            .validate_knot(1.0, hazard_max + 1e-6)
            .expect_err("should reject excessive hazard");
        assert!(err.to_string().to_lowercase().contains("out of bounds"));
    }

    /// Item 6: the hazard scan grid must give distressed / jump-to-default names
    /// resolution above the primary `+2`-decade window.
    ///
    /// For a moderate spread-implied guess (2% hazard), the primary window's upper edge
    /// is `10^(log10(0.02)+2) ≈ 2.0`. Pre-fix the *only* grid point in `(2.0, hazard_max]`
    /// was the lone `hazard_hard_max` anchor — no interior resolution for a distressed
    /// root sitting up there. Post-fix the upside augmentation adds many log-spaced
    /// points across that region. The primary window itself must be unchanged so
    /// bit-stable Bloomberg golden fixtures (normal IG/HY names) are unaffected.
    #[test]
    fn item6_hazard_scan_grid_has_distressed_upside_resolution() {
        let cfg = CalibrationConfig::default();
        let hcfg = &cfg.hazard_curve;
        let max_h = hcfg.hazard_hard_max; // 10.0 by default

        let guess = 0.02_f64; // 2% hazard — a moderate spread-implied guess
        let grid = hazard_scan_grid(hcfg, guess);

        // Upper edge of the primary +2-decade window.
        let primary_upper = 2.0;
        assert!(
            primary_upper < max_h,
            "test fixture invalid: primary window must not already reach hazard_max \
             (primary_upper={primary_upper}, max_h={max_h})",
        );

        // Count grid points strictly inside the upper region (primary_upper, max_h).
        let upper_region_points = grid
            .iter()
            .filter(|&&v| v > primary_upper * (1.0 + 1e-9) && v < max_h * (1.0 - 1e-9))
            .count();
        assert!(
            upper_region_points >= 5,
            "Item 6: the scan grid must provide distressed/JTD resolution above the \
             primary window — found only {upper_region_points} point(s) in \
             ({primary_upper:.4}, {max_h:.4}); pre-fix there were none",
        );

        // The grid must still span the full range and stay within bounds.
        assert!(
            grid.iter()
                .all(|&v| v >= hcfg.hazard_hard_min && v <= max_h)
        );
        assert!(
            grid.iter().any(|&v| (v - max_h).abs() < 1e-12),
            "hazard_hard_max anchor must still be present"
        );

        // Golden-safety: for a normal name the primary window is dense and the grid
        // contains the spread-implied guess itself as an anchor.
        assert!(
            grid.iter().any(|&v| (v - guess).abs() < 1e-12),
            "the spread-implied guess must remain a grid anchor"
        );
        // Strictly increasing & deduplicated.
        for w in grid.windows(2) {
            assert!(w[1] > w[0], "scan grid must be strictly increasing");
        }
    }

    #[test]
    fn build_curve_preserves_monotone_survival() {
        let target = HazardCurveTarget::new(
            base_params(),
            MarketContext::default(),
            CalibrationConfig::default(),
            &[par_quote(CdsDocClause::IsdaNa)],
        )
        .expect("target");

        let curve = target
            .build_curve_for_solver(&[(1.0, 0.02), (5.0, 0.03)])
            .expect("curve build should succeed");

        let s1 = curve.sp(1.0).expect("s1");
        let s5 = curve.sp(5.0).expect("s5");
        let s10 = curve.sp(10.0).expect("s10");
        assert!((0.0..=1.0).contains(&s1));
        assert!((0.0..=1.0).contains(&s5));
        assert!((0.0..=1.0).contains(&s10));
        assert!(s1 >= s5 && s5 >= s10);
    }
}

//! CECL (ASC 326) variant of expected credit loss computation.
//!
//! CECL (Current Expected Credit Losses) under US GAAP ASC 326 uses a
//! different model from IFRS 9:
//!
//! - **Always lifetime**: No staging; all exposures use remaining maturity
//! - **Reasonable-and-supportable (R&S) forecast**: Forward-looking PD applies
//!   only within the R&S horizon, then reverts to historical loss rates
//! - **Reversion methods**: Immediate or linear blending from forecast to
//!   historical
//!
//! # Scope: no collective (pooled) assessment
//!
//! ASC 326-20-30-2 requires measuring expected credit losses on a
//! collective (pool) basis when financial assets share similar risk
//! characteristics. This module prices each [`Exposure`] individually;
//! grouping exposures into pools with shared parameters (PD/LGD segments,
//! pooled loss rates) is the **caller's responsibility** — e.g. by mapping
//! each pool to a representative exposure or by aggregating per-exposure
//! results host-side. `Exposure::segments` is pass-through tagging metadata
//! for that grouping; the engine does not read it.
//!
//! # References
//!
//! - ASC 326-20 -- Financial Instruments: Credit Losses `docs/REFERENCES.md#asc-326-cecl`
//! - FASB Staff Q&A 2019 -- Reasonable and Supportable Forecast Periods

use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::probability::{hazard_to_pd, pd_to_hazard};
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};

use super::engine::MacroScenario;
use super::types::{Exposure, PdTermStructure};

/// How the PD curve reverts from forecast to historical after the R&S period.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReversionMethod {
    /// Immediate: PD jumps to historical at the R&S boundary.
    Immediate,
    /// Linear: hazard linearly interpolates from forecast to historical over
    /// a specified reversion period.
    Linear {
        /// Reversion period in years (e.g., 1.0 = 1-year linear fade).
        reversion_years: f64,
        /// Positive boundary-hazard lookback in years, ending at forecast
        /// close and no longer than the forecast horizon.
        lookback_years: f64,
    },
}

/// CECL calculation methodology.
///
/// [`CeclMethodology::PdLgdEad`] is the discounted PD-LGD-EAD integration;
/// [`CeclMethodology::Warm`] is the undiscounted weighted-average remaining
/// maturity loss-rate method. (A `Vintage` variant existed through 0.6.x but
/// was removed before it was ever implemented — no cohort data model exists
/// to support it honestly.)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CeclMethodology {
    /// PD-LGD-EAD approach (same formula as IFRS 9, always lifetime).
    PdLgdEad,
    /// Weighted-Average Remaining Maturity (WARM) loss-rate method.
    ///
    /// `ECL = warm_annual_loss_rate × exposure-years` — the average annual
    /// charge-off rate applied to the amortization-adjusted exposure-years
    /// over the remaining contractual life (`Exposure::ead_at` over
    /// `remaining_maturity_years`). Undiscounted; PD term structures,
    /// scenarios, LGD, and EIR are not used. Credit-impaired exposures
    /// requiring individual assessment should use
    /// [`CeclMethodology::PdLgdEad`].
    ///
    /// # References
    ///
    /// - ASC 326-20-30-3 (methodology flexibility); FASB Staff Q&A (2019),
    ///   "Whether the WARM Method Is Acceptable" — WARM is an acceptable
    ///   CECL loss-rate method for less complex pools. `docs/REFERENCES.md#asc-326-cecl`
    /// - Fed/FASB/SEC interagency webinar (April 2019): "CECL:
    ///   Weighted-Average Remaining Maturity (WARM) Method." `docs/REFERENCES.md#asc-326-cecl`
    Warm,
}

/// Configuration for CECL (US GAAP ASC 326) calculation.
///
/// Direct policies must supply every field except the method-specific
/// `warm_annual_loss_rate`. Use [`CeclConfig::default`] to select the complete
/// embedded policy rather than inheriting individual assumptions.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CeclConfig {
    /// Time bucket width in years (same as IFRS 9).
    /// Must be finite and at least 0.0001 years (at most one million buckets
    /// for the maximum supported 100-year maturity).
    pub bucket_width_years: f64,

    /// Reasonable and supportable (R&S) forecast period in years.
    /// Beyond this horizon, PD reverts to historical average.
    /// Typical range: 1-3 years.
    pub forecast_horizon_years: f64,

    /// Reversion method: how PD transitions from R&S to historical.
    pub reversion_method: ReversionMethod,

    /// Historical long-run annual PD used after the R&S period.
    pub historical_annual_pd: f64,

    /// DPD threshold at or above which an exposure is treated as
    /// credit-impaired under CECL.
    pub impaired_dpd_threshold: u32,

    /// Whether objective qualitative default evidence triggers the
    /// credit-impaired CECL shortcut.
    pub impaired_qualitative_triggers_enabled: bool,

    /// Expected time to recovery / resolution for credit-impaired exposures,
    /// in years. Impaired allowance is current EAD less expected recovery
    /// `(1 - LGD) * EAD`, discounted to this horizon when discounting is enabled.
    pub impaired_time_to_recovery_years: f64,

    /// Whether expected losses are discounted at the exposure EIR.
    pub discount_expected_losses: bool,

    /// CECL methodology selection.
    pub methodology: CeclMethodology,

    /// Average annual net charge-off rate (decimal) for the WARM method.
    /// Required when `methodology == CeclMethodology::Warm`; rejected otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warm_annual_loss_rate: Option<f64>,
}

impl CeclConfig {
    /// Validate the configuration.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] for an invalid bucket width, forecast
    /// horizon, historical annual PD, impaired recovery horizon, or
    /// linear-reversion horizon.
    pub fn validate(&self) -> Result<()> {
        if !self.bucket_width_years.is_finite() || self.bucket_width_years < 1e-4 {
            return Err(Error::Validation(
                "bucket_width_years must be finite and at least 0.0001 years".to_string(),
            ));
        }
        if !self.forecast_horizon_years.is_finite() || self.forecast_horizon_years < 0.0 {
            return Err(Error::Validation(
                "forecast_horizon_years must be non-negative".to_string(),
            ));
        }
        if !self.historical_annual_pd.is_finite()
            || self.historical_annual_pd < 0.0
            || self.historical_annual_pd > 1.0
        {
            return Err(Error::Validation(
                "historical_annual_pd must be a finite value in [0, 1]".to_string(),
            ));
        }
        if !self.impaired_time_to_recovery_years.is_finite()
            || self.impaired_time_to_recovery_years < 0.0
        {
            return Err(Error::Validation(
                "impaired_time_to_recovery_years must be finite and non-negative".to_string(),
            ));
        }
        if let ReversionMethod::Linear {
            reversion_years,
            lookback_years,
        } = self.reversion_method
        {
            if !reversion_years.is_finite() || reversion_years <= 0.0 {
                return Err(Error::Validation(
                    "Linear reversion_years must be positive and finite".into(),
                ));
            }
            if !lookback_years.is_finite()
                || lookback_years <= 0.0
                || lookback_years > self.forecast_horizon_years
            {
                return Err(Error::Validation(
                    "Linear lookback_years must be positive and no longer than the forecast horizon"
                        .into(),
                ));
            }
        }
        match self.methodology {
            CeclMethodology::Warm => {
                let rate = self.warm_annual_loss_rate.ok_or_else(|| {
                    Error::Validation(
                        "CECL WARM methodology requires warm_annual_loss_rate".to_string(),
                    )
                })?;
                if !rate.is_finite() || !(0.0..=1.0).contains(&rate) {
                    return Err(Error::Validation(format!(
                        "warm_annual_loss_rate must be a finite value in [0, 1], got {rate}"
                    )));
                }
            }
            CeclMethodology::PdLgdEad => {
                if self.warm_annual_loss_rate.is_some() {
                    return Err(Error::Validation(
                        "warm_annual_loss_rate is only valid with the Warm methodology; \
                         remove it or select CeclMethodology::Warm"
                            .to_string(),
                    ));
                }
            }
        }
        Ok(())
    }
}

/// CECL result for a single exposure.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CeclResult {
    /// Exposure identifier.
    pub exposure_id: String,
    /// Total lifetime ECL.
    pub ecl: f64,
    /// ECL horizon in years (always remaining maturity).
    pub horizon: f64,
    /// Methodology used.
    pub methodology: CeclMethodology,
}

/// CECL engine computing lifetime ECL with R&S forecast and historical reversion.
pub struct CeclEngine<'a> {
    config: CeclConfig,
    pd_sources: Vec<(&'a MacroScenario, &'a PdTermStructure)>,
}

impl<'a> CeclEngine<'a> {
    /// Create a new CECL engine.
    ///
    /// `pd_sources` requirements apply only to [`CeclMethodology::PdLgdEad`];
    /// the [`CeclMethodology::Warm`] path ignores PD sources entirely.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when the configuration is invalid, or,
    /// for [`CeclMethodology::PdLgdEad`], when `pd_sources` is empty or its
    /// scenario weights are outside [0, 1] or do not total exactly one.
    ///
    /// # Arguments
    ///
    /// * `config` - CECL integration bucket width, supportable forecast horizon,
    ///   historical annual PD, reversion, impairment, and methodology settings.
    /// * `pd_sources` - Authoritative scenario IDs, probability weights, and
    ///   optional LGD overrides paired with current reporting-date PD curves.
    ///   For PD-LGD-EAD, weights must be in [0, 1] and sum to exactly one; WARM ignores these sources.
    pub fn new(
        config: CeclConfig,
        pd_sources: Vec<(&'a MacroScenario, &'a PdTermStructure)>,
    ) -> Result<Self> {
        config.validate()?;
        if config.methodology == CeclMethodology::PdLgdEad {
            if pd_sources.is_empty() {
                return Err(Error::Validation(
                    "At least one PD source is required for CeclEngine".to_string(),
                ));
            }
            super::engine::validate_scenario_weights(
                pd_sources.iter().map(|(scenario, _)| *scenario),
            )?;
        }
        Ok(Self { config, pd_sources })
    }

    /// Compute CECL for a single exposure.
    ///
    /// Always uses the full remaining maturity (no staging).
    /// PD term structure is blended: forecast PD for the R&S period,
    /// then reverts to historical.
    ///
    /// The bucket integration uses the unconditional bucket default
    /// probability `S(t_start) * P(default in [t_start, t_end] | survive to t_start)`,
    /// with the running survival `S` carried across the forecast → historical
    /// boundary so the reverted portion remains properly conditional on
    /// surviving the R&S window.
    ///
    /// # Errors
    ///
    /// Propagates exposure validation and PD-term-structure lookup errors for
    /// the exposure rating. Errors from the configured PD sources are surfaced
    /// before calculating lifetime loss.
    pub fn compute_cecl(&self, exposure: &Exposure) -> Result<CeclResult> {
        exposure.validate()?;
        if self.config.methodology == CeclMethodology::Warm {
            if self.is_credit_impaired(exposure) {
                return Err(Error::Validation(format!(
                    "Exposure '{}': WARM does not measure credit-impaired exposures; use a separate recovery assessment",
                    exposure.id
                )));
            }
            return self.compute_warm(exposure);
        }
        let horizon = exposure.remaining_maturity_years;
        let rating = exposure.current_rating.as_deref().unwrap_or("NR");
        let active = || {
            self.pd_sources
                .iter()
                .filter(|(scenario, _)| !scenario.weight.0.is_zero())
        };
        for (_, pd_source) in active() {
            if !(0.0..=1.0).contains(&pd_source.cumulative_pd(rating, 0.0)?) {
                return Err(Error::Validation(
                    "PD source must return finite probabilities in [0, 1]".into(),
                ));
            }
        }

        if self.is_credit_impaired(exposure) {
            let t_recovery = self.config.impaired_time_to_recovery_years;
            let mut weighted_ecl = 0.0;
            let ead = exposure.ead_at(0.0)?;
            for (scenario, _) in active() {
                let lgd = scenario.lgd_override.unwrap_or(exposure.lgd);
                let df = self.discount_factor(exposure, t_recovery)?;
                weighted_ecl += super::engine::weighted_allowance(
                    scenario.weight,
                    ead - (1.0 - lgd) * ead * df,
                )?;
            }
            super::engine::validate_finite_ecl(weighted_ecl)?;
            return Ok(CeclResult {
                exposure_id: exposure.id.clone(),
                ecl: weighted_ecl,
                horizon: t_recovery,
                methodology: self.config.methodology,
            });
        }

        let mut weighted_ecl = 0.0;
        let forecast_end = self.config.forecast_horizon_years;
        let forecast_limit = forecast_end.min(horizon);
        let historical_hazard = pd_to_hazard(self.config.historical_annual_pd)?;

        let ead_at = exposure.ead_projection()?;
        for (scenario, pd_source) in active() {
            let pd_knots = pd_source.knots(rating).ok_or_else(|| {
                Error::Validation(format!("No cumulative PD curve for rating '{rating}'"))
            })?;
            if !pd_knots.last().is_some_and(|&(t, _)| t >= forecast_limit) {
                return Err(Error::Validation(format!(
                    "Cumulative PD curve for rating '{rating}' must cover the forecast through {forecast_limit} years"
                )));
            }
            let reversion = match self.config.reversion_method {
                ReversionMethod::Linear {
                    reversion_years,
                    lookback_years,
                } if horizon > forecast_end => {
                    let pd = pd_source.marginal_pd(
                        rating,
                        forecast_end - lookback_years,
                        forecast_end,
                    )?;
                    Some((reversion_years, pd_to_hazard(pd)? / lookback_years))
                }
                _ => None,
            };
            let boundaries = [
                forecast_end,
                reversion.map_or(horizon, |(years, _)| forecast_end + years),
            ];
            let edges = super::engine::measurement_edges(
                horizon,
                self.config.bucket_width_years,
                pd_knots
                    .iter()
                    .map(|&(t, _)| t)
                    .filter(|&t| t < forecast_limit)
                    .chain(exposure.ead_schedule.iter().flatten().map(|&(t, _)| t))
                    .chain(boundaries),
            );
            let mut scenario_ecl = 0.0;
            let mut survival = 1.0_f64;
            for edge in edges.windows(2) {
                let (start, end) = (edge[0], edge[1]);
                let t_mid = start.midpoint(end);
                let cond_mpd = if start < forecast_end && end <= forecast_end {
                    pd_source.marginal_pd(rating, start, end)?
                } else if let Some((years, boundary_hazard)) = reversion
                    && start < forecast_end + years
                {
                    // Within one linear segment the midpoint hazard equals its
                    // exact time average. Never multiply an infinite hazard by zero.
                    let blend = ((t_mid - forecast_end) / years).clamp(0.0, 1.0);
                    let average = if blend == 0.0 {
                        boundary_hazard
                    } else if blend >= 1.0 {
                        historical_hazard
                    } else {
                        (1.0 - blend) * boundary_hazard + blend * historical_hazard
                    };
                    hazard_to_pd(average * (end - start))?
                } else {
                    hazard_to_pd(historical_hazard * (end - start))?
                };

                if !(0.0..=1.0).contains(&cond_mpd) {
                    return Err(Error::Validation(
                        "Conditional PD must be finite and in [0, 1]".into(),
                    ));
                }

                // Unconditional bucket default probability: S(t_start) * cond_mpd.
                let uncond_mpd = (survival * cond_mpd).max(0.0);
                survival = (survival * (1.0 - cond_mpd)).max(0.0);

                let lgd = scenario.lgd_override.unwrap_or(exposure.lgd);
                let df = self.discount_factor(exposure, t_mid)?;
                scenario_ecl += uncond_mpd * lgd * ead_at(t_mid)? * df;
            }
            weighted_ecl += super::engine::weighted_allowance(scenario.weight, scenario_ecl)?;
        }

        super::engine::validate_finite_ecl(weighted_ecl)?;
        Ok(CeclResult {
            exposure_id: exposure.id.clone(),
            ecl: weighted_ecl,
            horizon,
            methodology: self.config.methodology,
        })
    }

    /// WARM loss-rate ECL integrates piecewise-linear EAD over remaining life.
    ///
    /// Undiscounted by design (loss-rate method); see
    /// [`CeclMethodology::Warm`] for methodology references.
    fn compute_warm(&self, exposure: &Exposure) -> Result<CeclResult> {
        let rate = self.config.warm_annual_loss_rate.ok_or_else(|| {
            // Unreachable after validate(), but fail closed for direct
            // struct-literal configs.
            Error::Validation("CECL WARM methodology requires warm_annual_loss_rate".to_string())
        })?;
        let horizon = exposure.remaining_maturity_years;
        let mut exposure_years = finstack_quant_core::math::summation::NeumaierAccumulator::new();
        let mut start = 0.0;
        let ead_at = exposure.ead_projection()?;
        let mut start_ead = ead_at(start)?;
        let edges = exposure
            .ead_schedule
            .iter()
            .flatten()
            .copied()
            .filter(|&(time, _)| time > 0.0 && time < horizon);
        for (end, drawn) in edges {
            let end_ead = exposure.ead_from_drawn(drawn)?;
            exposure_years.add(start_ead.midpoint(end_ead) * (end - start))?;
            start = end;
            start_ead = end_ead;
        }
        exposure_years.add(start_ead.midpoint(ead_at(horizon)?) * (horizon - start))?;

        let ecl = rate * exposure_years.get_total()?;
        super::engine::validate_finite_ecl(ecl)?;
        Ok(CeclResult {
            exposure_id: exposure.id.clone(),
            ecl,
            horizon,
            methodology: CeclMethodology::Warm,
        })
    }

    fn is_credit_impaired(&self, exposure: &Exposure) -> bool {
        exposure.days_past_due >= self.config.impaired_dpd_threshold
            || (self.config.impaired_qualitative_triggers_enabled
                && exposure.qualitative_flags.has_default_evidence())
    }

    fn discount_factor(&self, exposure: &Exposure, t: f64) -> Result<f64> {
        if self.config.discount_expected_losses {
            Compounding::ANNUAL.df_from_rate(exposure.eir, t)
        } else {
            Ok(1.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::ecl::types::{QualitativeFlags, RawPdCurve};

    fn make_exposure() -> Exposure {
        Exposure {
            id: "CECL-001".to_string(),
            currency: finstack_quant_core::currency::Currency::USD,
            segments: vec!["corporate".to_string()],
            ead: 1_000_000.0,
            eir: 0.05,
            remaining_maturity_years: 5.0,
            lgd: 0.45,
            days_past_due: 0,
            current_rating: Some("BBB".to_string()),
            origination_rating: Some("BBB".to_string()),
            qualitative_flags: QualitativeFlags::default(),
            consecutive_performing_periods: 0,
            previous_stage: None,
            ead_schedule: None,
            undrawn: 0.0,
            ccf: None,
        }
    }

    fn make_pd_curve() -> PdTermStructure {
        PdTermStructure::Curve(
            RawPdCurve::new(
                "BBB",
                vec![(0.0, 0.0), (1.0, 0.02), (2.0, 0.04), (5.0, 0.10)],
            )
            .expect("valid BBB PD curve"),
        )
    }

    #[test]
    fn test_cecl_always_lifetime() {
        let curve = make_pd_curve();
        let scenario = MacroScenario {
            id: "base".into(),
            weight: finstack_quant_core::wire::DecimalWire("1.0".parse().unwrap()),
            lgd_override: None,
        };
        let pd_sources = vec![(&scenario, &curve)];

        let config = CeclConfig::default();
        let engine = CeclEngine::new(config, pd_sources).unwrap();
        let exposure = make_exposure();
        let result = engine.compute_cecl(&exposure).unwrap();

        // CECL always uses remaining maturity
        assert!(
            (result.horizon - 5.0).abs() < 1e-10,
            "CECL horizon should equal remaining maturity"
        );
        // Quarter-midpoint worksheet, 5% EIR. Forecast default mass
        // 0.5% per quarter for 2 years, then 98% annual survival.
        assert!((result.ecl - 38601.22562669659).abs() < 1e-8);
    }

    #[test]
    fn lifetime_loss_distinguishes_immediate_and_linear_reversion() {
        let curve = make_pd_curve();
        let scenario = MacroScenario {
            id: "base".into(),
            weight: finstack_quant_core::wire::DecimalWire("1.0".parse().unwrap()),
            lgd_override: None,
        };

        // Year one has 2% default risk. Year two either switches to 3%
        // immediately or uses the midpoint of the two annual hazards.
        let linear = ReversionMethod::Linear {
            reversion_years: 1.0,
            lookback_years: 1.0,
        };
        // 450,000 loss given default, with the geometric mean of the
        // annual survivals for the blended year and 97% thereafter.
        for (reversion_method, years, expected) in [
            (ReversionMethod::Immediate, 2.0, 22230.0),
            (linear, 2.0, 20030.65388332626),
            (linear, 3.0, 32929.73426682649),
        ] {
            let exposure = Exposure {
                remaining_maturity_years: years,
                ..make_exposure()
            };
            for bucket_width_years in [0.6, 1.0, 4.0] {
                let config = CeclConfig {
                    bucket_width_years,
                    forecast_horizon_years: 1.0,
                    reversion_method,
                    historical_annual_pd: 0.03,
                    discount_expected_losses: false,
                    ..CeclConfig::default()
                };
                let engine = CeclEngine::new(config, vec![(&scenario, &curve)]).unwrap();
                let loss = engine.compute_cecl(&exposure).unwrap().ecl;
                assert!(
                    (loss - expected).abs() < 1e-9,
                    "{reversion_method:?} loss over {years} years {loss}, expected {expected}"
                );
            }
        }
    }

    #[test]
    fn test_cecl_validation_negative_historical_pd() {
        let config = CeclConfig {
            historical_annual_pd: -0.01,
            ..CeclConfig::default()
        };
        assert!(config.validate().is_err());
    }

    #[test]
    fn cecl_config_rejects_nan_historical_pd() {
        // A non-finite PD must be rejected rather than silently propagating a
        // NaN allowance: `x < 0.0 || x > 1.0` is false for NaN, so the bare
        // range check alone would accept it.
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let config = CeclConfig {
                historical_annual_pd: bad,
                ..CeclConfig::default()
            };
            assert!(
                config.validate().is_err(),
                "historical_annual_pd = {bad} must fail validation"
            );
        }
    }

    #[test]
    fn cecl_rejects_invalid_source_weights() {
        let curve = make_pd_curve();
        let scenario = MacroScenario {
            id: "base".into(),
            weight: finstack_quant_core::wire::DecimalWire("0.8".parse().unwrap()),
            lgd_override: None,
        };
        assert!(CeclEngine::new(CeclConfig::default(), vec![(&scenario, &curve)]).is_err());
    }

    #[test]
    fn cecl_source_lgd_override_controls_allowance() {
        let curve =
            PdTermStructure::Curve(RawPdCurve::new("BBB", vec![(0.0, 0.0), (1.0, 0.20)]).unwrap());
        let scenario = MacroScenario {
            id: "downside".into(),
            weight: finstack_quant_core::wire::DecimalWire("1.0".parse().unwrap()),
            lgd_override: Some(0.90),
        };
        let config = CeclConfig {
            forecast_horizon_years: 1.0,
            ..CeclConfig::default()
        };
        let engine = CeclEngine::new(config, vec![(&scenario, &curve)]).unwrap();
        let exposure = Exposure {
            ead: 100.0,
            eir: 0.0,
            lgd: 0.40,
            remaining_maturity_years: 1.0,
            ..make_exposure()
        };
        let result = engine.compute_cecl(&exposure).unwrap();
        assert!((result.ecl - 18.0).abs() < 1e-12);
    }

    #[test]
    fn test_cecl_vs_ifrs9_stage2() {
        // CECL should produce similar results to IFRS 9 Stage 2 (both lifetime)
        // when using same PD curve and no reversion (R&S covers full horizon).
        let curve = make_pd_curve();
        let exposure = make_exposure();

        // CECL with R&S covering full maturity
        let cecl_scenario = MacroScenario {
            id: "base".into(),
            weight: finstack_quant_core::wire::DecimalWire("1.0".parse().unwrap()),
            lgd_override: None,
        };
        let cecl_pd = vec![(&cecl_scenario, &curve)];
        let cecl_config = CeclConfig {
            forecast_horizon_years: 10.0, // Covers full 5-year maturity
            reversion_method: ReversionMethod::Immediate,
            historical_annual_pd: 0.02,
            ..CeclConfig::default()
        };
        let cecl_engine = CeclEngine::new(cecl_config, cecl_pd).unwrap();
        let cecl_result = cecl_engine.compute_cecl(&exposure).unwrap();

        // IFRS 9 Stage 2
        let ifrs9_config = super::super::engine::EclConfig::default();
        let ifrs9_result = super::super::engine::compute_ecl_from_curve(
            &exposure,
            crate::analysis::ecl::types::Stage::Stage2,
            &curve,
            &ifrs9_config,
        )
        .unwrap();

        // Twenty quarterly default increments of 0.5%, with midpoint
        // discounting at 5% annual effective. Allow floating summation error.
        assert!((cecl_result.ecl - 39931.25371445115).abs() < 1e-8);
        assert!((ifrs9_result.ecl - 39931.25371445115).abs() < 1e-8);
    }

    #[test]
    fn cecl_methodology_vintage_is_removed_from_the_wire() {
        // Vintage was removed 2026-07-24: no cohort data model exists to support
        // it honestly. Inbound JSON must fail to parse rather than silently map
        // anywhere.
        let parsed: std::result::Result<CeclMethodology, _> = serde_json::from_str("\"Vintage\"");
        assert!(parsed.is_err(), "removed variant must not deserialize");
    }

    #[test]
    fn cecl_direct_policy_requires_explicit_discount_choice() {
        let error = serde_json::from_str::<CeclConfig>(
            r#"{
                "bucket_width_years": 0.25,
                "forecast_horizon_years": 2.0,
                "reversion_method": "immediate",
                "historical_annual_pd": 0.02,
                "impaired_dpd_threshold": 90,
                "impaired_qualitative_triggers_enabled": true,
                "impaired_time_to_recovery_years": 1.0,
                "methodology": "pd_lgd_ead"
            }"#,
        )
        .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("missing field `discount_expected_losses`")
        );
    }

    #[test]
    fn warm_constant_ead_value() {
        // WARM = rate × Σ EAD(t_mid) × Δt.
        // Constant EAD 1,000,000 over 5.0y with 0.25y buckets:
        //   Σ EAD × Δt = 1,000,000 × 5.0 = 5,000,000 exposure-years.
        // rate 0.005 → ECL = 0.005 × 5,000,000 = 25,000. Undiscounted (eir ignored).
        let config = CeclConfig {
            methodology: CeclMethodology::Warm,
            warm_annual_loss_rate: Some(0.005),
            ..CeclConfig::default()
        };
        let engine = CeclEngine::new(config, vec![]).unwrap();
        let exposure = make_exposure(); // ead 1_000_000, maturity 5.0, eir 0.05
        let result = engine.compute_cecl(&exposure).unwrap();
        assert!((result.ecl - 25_000.0).abs() < 1e-9, "got {}", result.ecl);
        assert_eq!(result.methodology, CeclMethodology::Warm);
        assert!((result.horizon - 5.0).abs() < 1e-12);
    }

    #[test]
    fn warm_amortizing_ead_value() {
        // Linear amortization 1,000,000 → 0 over 5y. Midpoint-rule sum is exact
        // for a linear profile: ∫₀⁵ EAD(t) dt = 1,000,000 × 5 / 2 = 2,500,000.
        // rate 0.005 → ECL = 12,500.
        let config = CeclConfig {
            methodology: CeclMethodology::Warm,
            warm_annual_loss_rate: Some(0.005),
            ..CeclConfig::default()
        };
        let engine = CeclEngine::new(config, vec![]).unwrap();
        let mut exposure = make_exposure();
        exposure.ead_schedule = Some(vec![(0.0, 1_000_000.0), (5.0, 0.0)]);
        let result = engine.compute_cecl(&exposure).unwrap();
        assert!((result.ecl - 12_500.0).abs() < 1e-9, "got {}", result.ecl);
    }

    #[test]
    fn warm_rejects_an_exposure_at_the_impairment_backstop() {
        let config = CeclConfig {
            methodology: CeclMethodology::Warm,
            warm_annual_loss_rate: Some(0.005),
            ..CeclConfig::default()
        };
        let engine = CeclEngine::new(config, vec![]).unwrap();
        let exposure = Exposure {
            days_past_due: 90,
            ..make_exposure()
        };
        let error = engine.compute_cecl(&exposure).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("WARM does not measure credit-impaired exposures")
        );
    }

    #[test]
    fn warm_requires_loss_rate_and_rejects_it_under_pdlgdead() {
        // Warm without a rate must fail closed.
        let missing = CeclConfig {
            methodology: CeclMethodology::Warm,
            warm_annual_loss_rate: None,
            ..CeclConfig::default()
        };
        assert!(missing.validate().is_err());

        // Out-of-range rate rejected.
        for bad in [-0.01, 1.5, f64::NAN, f64::INFINITY] {
            let config = CeclConfig {
                methodology: CeclMethodology::Warm,
                warm_annual_loss_rate: Some(bad),
                ..CeclConfig::default()
            };
            assert!(
                config.validate().is_err(),
                "rate {bad} must fail validation"
            );
        }

        // Symmetric inert-config guard: a WARM knob under PdLgdEad is exactly the
        // silently-ignored-config pattern this change removes. Reject it.
        let inert = CeclConfig {
            methodology: CeclMethodology::PdLgdEad,
            warm_annual_loss_rate: Some(0.005),
            ..CeclConfig::default()
        };
        assert!(inert.validate().is_err());
    }

    #[test]
    fn warm_config_serde_is_additive() {
        // Pre-change CeclConfig JSON (no warm_annual_loss_rate) must still parse.
        let json = serde_json::to_string(&CeclConfig::default()).unwrap();
        assert!(
            !json.contains("warm_annual_loss_rate"),
            "None must be skipped on the wire"
        );
        let parsed: CeclConfig = serde_json::from_str(&json).unwrap();
        assert!(parsed.warm_annual_loss_rate.is_none());
    }

    #[test]
    fn cecl_and_ifrs9_preserve_tiny_pd_and_boundary_invariants() {
        use crate::analysis::ecl::engine::{EclConfig, compute_ecl_from_curve};
        use crate::analysis::ecl::types::Stage;

        // One-year constant exposure of 1e18, PD 1e-18, LGD 1, zero discount -> ECL 1.0.
        let exposure = Exposure {
            id: "TINY-PD".into(),
            currency: finstack_quant_core::currency::Currency::USD,
            segments: vec![],
            ead: 1e18,
            eir: 0.0,
            remaining_maturity_years: 1.0,
            lgd: 1.0,
            days_past_due: 0,
            current_rating: Some("AAA".into()),
            origination_rating: Some("AAA".into()),
            qualitative_flags: QualitativeFlags::default(),
            consecutive_performing_periods: 0,
            previous_stage: None,
            ead_schedule: None,
            undrawn: 0.0,
            ccf: None,
        };
        let pd_curve =
            PdTermStructure::Curve(RawPdCurve::new("AAA", vec![(0.0, 0.0), (1.0, 1e-18)]).unwrap());
        let scenario = MacroScenario {
            id: "base".into(),
            weight: finstack_quant_core::wire::DecimalWire("1.0".parse().unwrap()),
            lgd_override: None,
        };

        let cecl_cfg = CeclConfig {
            forecast_horizon_years: 1.0,
            reversion_method: ReversionMethod::Immediate,
            historical_annual_pd: 1e-18,
            bucket_width_years: 0.25,
            ..CeclConfig::default()
        };
        let cecl = CeclEngine::new(cecl_cfg, vec![(&scenario, &pd_curve)])
            .unwrap()
            .compute_cecl(&exposure)
            .unwrap();
        assert!((cecl.ecl - 1.0).abs() < 1e-12, "CECL got {}", cecl.ecl);

        let ecl_cfg = EclConfig {
            bucket_width_years: 0.25,
            ..EclConfig::default()
        };
        let ecl = compute_ecl_from_curve(&exposure, Stage::Stage2, &pd_curve, &ecl_cfg).unwrap();
        assert!((ecl.ecl - 1.0).abs() < 1e-12, "IFRS9 got {}", ecl.ecl);

        // Zero blend with infinite historical hazard and future cutoff protection.
        let base_curve = PdTermStructure::Curve(
            RawPdCurve::new("AAA", vec![(0.0, 0.0), (0.5, 1e-18), (2.0, 0.5)]).unwrap(),
        );
        let future_curve = PdTermStructure::Curve(
            RawPdCurve::new("AAA", vec![(0.0, 0.0), (0.5, 1e-18), (2.0, 0.99)]).unwrap(),
        );
        let linear_cfg = CeclConfig {
            forecast_horizon_years: 0.5,
            reversion_method: ReversionMethod::Linear {
                reversion_years: 1.0,
                lookback_years: 0.5,
            },
            historical_annual_pd: 1.0,
            bucket_width_years: 1.0,
            ..CeclConfig::default()
        };
        let r1 = CeclEngine::new(linear_cfg.clone(), vec![(&scenario, &base_curve)])
            .unwrap()
            .compute_cecl(&exposure)
            .unwrap();
        let r2 = CeclEngine::new(linear_cfg, vec![(&scenario, &future_curve)])
            .unwrap()
            .compute_cecl(&exposure)
            .unwrap();
        assert!(r1.ecl.is_finite() && (r1.ecl - r2.ecl).abs() == 0.0);

        // Straddling split with tiny PDs.
        let split_curve = PdTermStructure::Curve(
            RawPdCurve::new("AAA", vec![(0.0, 0.0), (0.5, 1e-18), (1.0, 0.9)]).unwrap(),
        );
        let split_engine = CeclEngine::new(
            CeclConfig {
                forecast_horizon_years: 0.5,
                reversion_method: ReversionMethod::Immediate,
                historical_annual_pd: 2e-18,
                bucket_width_years: 1.0,
                ..CeclConfig::default()
            },
            vec![(&scenario, &split_curve)],
        )
        .unwrap();
        let result = split_engine.compute_cecl(&exposure).unwrap();
        assert!((result.ecl - 2.0).abs() < 1e-12, "loss={}", result.ecl);
    }
}

//! Nelson-Siegel / Nelson-Siegel-Svensson parametric curve calibration target.
//!
//! Implements `GlobalSolveTarget` to fit parametric yield curves from
//! market instruments using the Levenberg-Marquardt optimizer.

use crate::CalibrationReport;
use crate::api::schema::{ParametricCurveParams, ParametricTauBounds, ParametricTauRange};
use crate::build::RatesBuildCtx;
use crate::build::prepared::{PreparedQuote, prepare_rate_quotes};
use crate::config::CalibrationConfig;
use crate::quotes::RateQuote;
use crate::quotes::{ExtractQuotes, MarketQuote};
use crate::solver::global;
use crate::solver::traits::GlobalSolveTarget;
use crate::solver::traits::TimeGridAndGuesses;
use crate::targets::setup::ContextScratch;
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{
    NelsonSiegelModel, NsVariant, ParametricCurve,
};
use finstack_quant_core::types::CurveId;

/// Parameters for constructing a [`ParametricCurveTarget`].
#[derive(Clone)]
pub(crate) struct ParametricCurveTargetParams {
    /// Base date for the calibration.
    pub(crate) base_date: Date,
    /// Curve identifier.
    pub(crate) curve_id: CurveId,
    /// NS or NSS variant.
    pub(crate) variant: NsVariant,
    /// Required initial parameter seed.
    pub(crate) initial_params: NelsonSiegelModel,
    /// Explicit decay-horizon bounds matching `variant`.
    pub(crate) tau_bounds: ParametricTauBounds,
    /// Residual normalization notional (used to scale PV residuals to per-unit notional).
    ///
    /// Calibration tolerances are interpreted in **per-notional** residual units, so
    /// a realistic notional can be used for instrument construction without making
    /// solver tolerances unrealistically tight in absolute currency terms.
    pub(crate) residual_notional: f64,
}

pub(crate) fn validate_fit_controls(params: &ParametricCurveParams) -> Result<()> {
    if params.initial_params.variant() != params.model {
        return Err(finstack_quant_core::Error::Validation(
            "Parametric model variant must match the initial parameter seed".into(),
        ));
    }

    let parameter_values = params.initial_params.to_params_vec();
    let (tau_ranges, tau_offset): (Vec<ParametricTauRange>, usize) =
        match (&params.model, &params.tau_bounds) {
            (NsVariant::Ns, ParametricTauBounds::Ns { tau }) => (vec![*tau], 3),
            (NsVariant::Nss, ParametricTauBounds::Nss { tau1, tau2 }) => {
                if !(tau1.upper < tau2.lower || tau2.upper < tau1.lower) {
                    return Err(finstack_quant_core::Error::Validation(
                        "NSS tau1 and tau2 bounds must be finite and non-overlapping".into(),
                    ));
                }
                (vec![*tau1, *tau2], 4)
            }
            _ => {
                return Err(finstack_quant_core::Error::Validation(
                    "Parametric tau bounds variant must match the selected model".into(),
                ));
            }
        };

    for (index, range) in tau_ranges.iter().enumerate() {
        if !range.lower.is_finite()
            || !range.upper.is_finite()
            || range.lower <= 0.0
            || range.lower >= range.upper
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Parametric tau range {index} must have finite bounds with 0 < lower < upper"
            )));
        }
        let seed = parameter_values[tau_offset + index];
        if !seed.is_finite() || seed < range.lower || seed > range.upper {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Parametric tau seed {seed} is outside its configured range [{}, {}]",
                range.lower, range.upper
            )));
        }
    }
    Ok(())
}

/// Calibration target for parametric (NS/NSS) curves.
///
/// Uses global optimization to fit 4 (NS) or 6 (NSS) parameters
/// from rate instrument quotes.
pub(crate) struct ParametricCurveTarget {
    params: ParametricCurveTargetParams,
    /// Reusable scratch context (see [`ContextScratch`]).
    scratch: ContextScratch,
}

impl ParametricCurveTarget {
    fn new(params: ParametricCurveTargetParams, base_context: MarketContext) -> Self {
        Self {
            params,
            scratch: ContextScratch::new(base_context),
        }
    }

    /// Clamp NS/NSS parameters to feasible region. Used by both solver-curve and
    /// final-curve builders so the reported curve matches what was priced.
    fn clamp_params(&self, params: &[f64]) -> Vec<f64> {
        let mut p = params.to_vec();
        match self.params.tau_bounds {
            ParametricTauBounds::Ns { tau } if p.len() == 4 => {
                p[3] = p[3].clamp(tau.lower, tau.upper);
            }
            ParametricTauBounds::Nss { tau1, tau2 } if p.len() == 6 => {
                p[4] = p[4].clamp(tau1.lower, tau1.upper);
                p[5] = p[5].clamp(tau2.lower, tau2.upper);
            }
            _ => {}
        }
        p
    }

    /// Execute the full calibration for a parametric curve step.
    pub(crate) fn solve(
        schema_params: &ParametricCurveParams,
        quotes: &[MarketQuote],
        context: &MarketContext,
        global_config: &CalibrationConfig,
    ) -> Result<(ParametricCurve, CalibrationReport)> {
        validate_fit_controls(schema_params)?;
        let residual_notional: f64 = 1_000_000.0;
        let discount_id = &schema_params.curve_id;
        let projection = schema_params.forward_curve_id.as_ref();
        if let Some(id) = projection {
            context.get_forward(id)?;
        }
        let mut projected_index = None;
        for quote in quotes {
            let MarketQuote::Rates(rate) = quote else {
                return Err(finstack_quant_core::Error::Validation(
                    "Parametric discount fit requires rate quotes".into(),
                ));
            };
            super::setup::validate_rate_currency(rate, schema_params.currency)?;
            let overnight = super::setup::rate_quote_index(rate)?.kind
                == finstack_quant_valuations_core::market::conventions::RateIndexKind::OvernightRfr;
            let eligible = match rate {
                RateQuote::Deposit { .. } => true,
                RateQuote::Swap { .. } => projection.is_some() || overnight,
                RateQuote::Futures { .. } => projection.is_none() && overnight,
                RateQuote::Fra { .. } => false,
            };
            if matches!(rate, RateQuote::Swap { .. } | RateQuote::Futures { .. }) {
                let index = super::setup::rate_quote_index_id(rate)?;
                if projected_index
                    .replace(index)
                    .is_some_and(|previous| previous != index)
                {
                    return Err(finstack_quant_core::Error::Validation(
                        "One parametric discount fit cannot project two distinct rate benchmarks from the same source".into()
                    ));
                }
            }
            if !eligible {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Quote {} cannot identify the selected parametric discount source",
                    rate.id()
                )));
            }
        }
        let build_ctx = RatesBuildCtx::new(
            schema_params.base_date,
            residual_notional,
            discount_id.clone(),
            projection.unwrap_or(discount_id).clone(),
        );
        let prepared_quotes =
            prepare_rate_quotes(quotes.extract_quotes(), &build_ctx, DayCount::Act365F)?;
        if projection.is_some() {
            for quote in &prepared_quotes {
                quote.require_discount_cash_dates()?;
            }
        }

        let config = global_config.clone();
        let target = Self::new(
            ParametricCurveTargetParams {
                base_date: schema_params.base_date,
                curve_id: schema_params.curve_id.clone(),
                variant: schema_params.model,
                initial_params: schema_params.initial_params.clone(),
                tau_bounds: schema_params.tau_bounds,
                residual_notional,
            },
            context.clone(),
        );
        let success_tolerance = config.discount_curve.validation_tolerance;
        let (curve, report) =
            global::optimize(&target, &prepared_quotes, &config, success_tolerance, false)?;

        Ok((curve, report))
    }
}

impl GlobalSolveTarget for ParametricCurveTarget {
    type Quote = PreparedQuote<RateQuote>;
    type Curve = ParametricCurve;

    fn quote_value(&self, quote: &Self::Quote) -> Option<f64> {
        Some(quote.quote.value())
    }

    fn residual_key(&self, quote: &Self::Quote, _idx: usize) -> String {
        quote.quote.id().as_str().to_string()
    }

    fn build_time_grid_and_guesses(
        &self,
        quotes: &[Self::Quote],
    ) -> Result<TimeGridAndGuesses<Self::Quote>> {
        let guesses = self.params.initial_params.to_params_vec();
        // This target ignores `times`, but the shared input validation
        // requires a positive, increasing grid.
        let times: Vec<f64> = (1..=guesses.len()).map(|i| i as f64).collect();
        Ok(TimeGridAndGuesses {
            times,
            initials: guesses,
            quotes: quotes.to_vec(),
        })
    }

    fn build_curve_from_params(&self, _times: &[f64], params: &[f64]) -> Result<Self::Curve> {
        // Clamp the same way as the solver curve so the final reported curve
        // matches what the LM iterations actually priced against.
        let p = self.clamp_params(params);
        let model = NelsonSiegelModel::from_params_vec(self.params.variant, &p)?;
        ParametricCurve::builder(self.params.curve_id.clone())
            .base_date(self.params.base_date)
            .day_count(DayCount::Act365F)
            .model(model)
            .build()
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
        self.scratch.with_curve(curve, |ctx| {
            for (i, q) in quotes.iter().enumerate() {
                let pv = q.calibration_value_raw(ctx, self.params.base_date)?;
                residuals[i] = pv / self.params.residual_notional;
            }
            Ok(())
        })
    }

    fn lower_bounds(&self) -> Option<Vec<f64>> {
        let mut bounds = match self.params.variant {
            NsVariant::Ns => vec![-2.0, -2.0, -2.0],
            NsVariant::Nss => vec![-2.0, -2.0, -2.0, -2.0],
        };
        match self.params.tau_bounds {
            ParametricTauBounds::Ns { tau } => bounds.push(tau.lower),
            ParametricTauBounds::Nss { tau1, tau2 } => {
                bounds.push(tau1.lower);
                bounds.push(tau2.lower);
            }
        }
        Some(bounds)
    }

    fn upper_bounds(&self) -> Option<Vec<f64>> {
        let mut bounds = match self.params.variant {
            NsVariant::Ns => vec![2.0, 2.0, 2.0],
            NsVariant::Nss => vec![2.0, 2.0, 2.0, 2.0],
        };
        match self.params.tau_bounds {
            ParametricTauBounds::Ns { tau } => bounds.push(tau.upper),
            ParametricTauBounds::Nss { tau1, tau2 } => {
                bounds.push(tau1.upper);
                bounds.push(tau2.upper);
            }
        }
        Some(bounds)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ParametricCurveTarget, ParametricCurveTargetParams, ParametricTauBounds,
        ParametricTauRange, validate_fit_controls,
    };
    use crate::api::schema::ParametricCurveParams;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::{NelsonSiegelModel, NsVariant};
    use finstack_quant_core::types::CurveId;
    use time::Month;

    fn nss_params(tau1: ParametricTauRange, tau2: ParametricTauRange) -> ParametricCurveParams {
        ParametricCurveParams {
            currency: Currency::USD,
            forward_curve_id: None,
            curve_id: CurveId::new("USD-NS"),
            base_date: Date::from_calendar_date(2025, Month::January, 2).expect("base date"),
            model: NsVariant::Nss,
            initial_params: NelsonSiegelModel::nss(0.03, -0.02, 0.01, 0.01, 0.05, 0.5)
                .expect("valid NSS seed"),
            tau_bounds: ParametricTauBounds::Nss { tau1, tau2 },
        }
    }

    #[test]
    fn nss_controls_require_disjoint_bounds_containing_each_seed() {
        let valid = nss_params(
            ParametricTauRange {
                lower: 0.01,
                upper: 0.1,
            },
            ParametricTauRange {
                lower: 0.11,
                upper: 1.0,
            },
        );
        assert!(validate_fit_controls(&valid).is_ok());

        let overlapping = nss_params(
            ParametricTauRange {
                lower: 0.01,
                upper: 0.2,
            },
            ParametricTauRange {
                lower: 0.15,
                upper: 1.0,
            },
        );
        assert!(
            validate_fit_controls(&overlapping)
                .expect_err("overlapping NSS ranges are invalid")
                .to_string()
                .contains("non-overlapping")
        );

        let excludes_seed = nss_params(
            ParametricTauRange {
                lower: 0.01,
                upper: 0.04,
            },
            ParametricTauRange {
                lower: 0.11,
                upper: 1.0,
            },
        );
        assert!(
            validate_fit_controls(&excludes_seed)
                .expect_err("seed outside bounds is invalid")
                .to_string()
                .contains("outside its configured range")
        );
    }

    #[test]
    fn nss_candidate_uses_the_elected_non_overlapping_decay_ranges() {
        let target = ParametricCurveTarget::new(
            ParametricCurveTargetParams {
                base_date: Date::from_calendar_date(2025, Month::January, 2)
                    .expect("valid base date"),
                curve_id: CurveId::new("USD-NS"),
                variant: NsVariant::Nss,
                initial_params: NelsonSiegelModel::nss(0.03, -0.02, 0.01, 0.01, 1.5, 5.0)
                    .expect("valid NSS seed"),
                tau_bounds: ParametricTauBounds::Nss {
                    tau1: ParametricTauRange {
                        lower: 0.01,
                        upper: 3.0,
                    },
                    tau2: ParametricTauRange {
                        lower: 3.01,
                        upper: 30.0,
                    },
                },
                residual_notional: 1_000_000.0,
            },
            MarketContext::new(),
        );

        let candidate = target.clamp_params(&[0.03, -0.02, 0.01, 0.01, 1.5, 1.5]);
        assert_eq!(candidate[4], 1.5);
        assert_eq!(candidate[5], 3.01);
    }
}

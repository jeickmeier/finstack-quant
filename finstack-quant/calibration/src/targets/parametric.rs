//! Nelson-Siegel / Nelson-Siegel-Svensson parametric curve calibration target.
//!
//! Implements `GlobalSolveTarget` to fit parametric yield curves from
//! market instruments using the Levenberg-Marquardt optimizer.

use crate::CalibrationReport;
use crate::api::schema::ParametricCurveParams;
use crate::build::prepared::PreparedQuote;
use crate::config::CalibrationConfig;
use crate::quotes::MarketQuote;
use crate::quotes::RateQuote;
use crate::solver::global;
use crate::solver::traits::GlobalSolveTarget;
use crate::solver::traits::TimeGridAndGuesses;
use crate::targets::setup::{
    ContextScratch, discount_and_forward_curve_ids, prepare_rate_calibration_quotes,
};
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
    /// Optional initial parameter guesses.
    pub(crate) initial_params: NelsonSiegelModel,
    /// Residual normalization notional (used to scale PV residuals to per-unit notional).
    ///
    /// Calibration tolerances are interpreted in **per-notional** residual units, so
    /// a realistic notional can be used for instrument construction without making
    /// solver tolerances unrealistically tight in absolute currency terms.
    pub(crate) residual_notional: f64,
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
        const TAU_LO: f64 = 0.01;
        const TAU_HI: f64 = 30.0;
        const TAU_MIN_SEPARATION: f64 = 0.01;
        let mut p = params.to_vec();
        match self.params.variant {
            NsVariant::Ns => {
                if p.len() == 4 {
                    p[3] = p[3].clamp(TAU_LO, TAU_HI);
                }
            }
            NsVariant::Nss => {
                if p.len() == 6 {
                    p[4] = p[4].clamp(TAU_LO, TAU_HI);
                    p[5] = p[5].clamp(TAU_LO, TAU_HI);
                    if (p[4] - p[5]).abs() < TAU_MIN_SEPARATION {
                        // Push tau2 above tau1, but stay inside [TAU_LO, TAU_HI].
                        p[5] = (p[4] + 0.5).min(TAU_HI);
                        if (p[4] - p[5]).abs() < TAU_MIN_SEPARATION {
                            p[4] = (p[5] - 0.5).max(TAU_LO);
                        }
                    }
                }
            }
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
        let prepared = prepare_rate_calibration_quotes(
            quotes,
            schema_params.base_date,
            discount_and_forward_curve_ids(
                discount_id.as_ref(),
                projection.unwrap_or(discount_id).as_ref(),
            ),
            Some(DayCount::Act365F),
            residual_notional,
            None,
        )?;
        let prepared_quotes = prepared.quotes;
        if projection.is_some() {
            for quote in &prepared_quotes {
                quote.require_discount_cash_dates()?;
            }
        }

        let initial_params = schema_params.initial_params.clone().map_or_else(
            || match schema_params.model {
                NsVariant::Ns => NelsonSiegelModel::ns(0.03, -0.02, 0.01, 1.5),
                NsVariant::Nss => NelsonSiegelModel::nss(0.03, -0.02, 0.01, 0.01, 1.5, 5.0),
            },
            Ok,
        )?;

        let config = global_config.clone();
        let target = Self::new(
            ParametricCurveTargetParams {
                base_date: schema_params.base_date,
                curve_id: schema_params.curve_id.clone(),
                variant: schema_params.model,
                initial_params,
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
        Some(match self.params.variant {
            NsVariant::Ns => vec![-2.0, -2.0, -2.0, 0.01],
            NsVariant::Nss => vec![-2.0, -2.0, -2.0, -2.0, 0.01, 0.01],
        })
    }

    fn upper_bounds(&self) -> Option<Vec<f64>> {
        Some(match self.params.variant {
            NsVariant::Ns => vec![2.0, 2.0, 2.0, 30.0],
            NsVariant::Nss => vec![2.0, 2.0, 2.0, 2.0, 30.0, 30.0],
        })
    }
}

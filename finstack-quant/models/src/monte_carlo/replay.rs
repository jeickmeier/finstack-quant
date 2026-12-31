//! Typed contract inputs for the built-in pricing routes.

use super::results::{MonteCarloResult, Sampling};
use crate::monte_carlo::payoff::asian::{Asian, AsianFixing, AveragingMethod};
use crate::monte_carlo::process::gbm::{GbmParams, GbmProcess};
use crate::monte_carlo::process::heston::{HestonProcess, HestonProcessParams};
use crate::monte_carlo::traits::ProcessMetadata;
use crate::types::{OptionContractParams, OptionMarketParams};
use crate::volatility::heston::HestonParams;
use finstack_quant_core::cashflow::flat_discount_factor;
use finstack_quant_core::{Error, Result};

/// Pricing inputs that complement the reported execution grid, sampling
/// profile, counts and currency. Built-in contracts use one unit, flat
/// continuous carry and discounting to expiry, and no payoff uniforms.
/// Philox stream IDs are independent estimator indices. Sobol coordinates
/// follow the reported profile, one point per path.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum PricingReplay {
    /// A generic callback or product owner must supply the original inputs.
    Unavailable,
    /// Terminal option under exact GBM, consuming one normal per interval.
    ExactGbmEuropean {
        /// Opening spot, flat market inputs and option terms.
        market: OptionMarketParams,
    },
    /// Discrete Asian under exact GBM, consuming one normal per interval.
    ExactGbmAsian {
        /// Opening spot, flat market inputs and option terms.
        market: OptionMarketParams,
        /// Averaging applied to historical and simulated fixings together.
        averaging: AveragingMethod,
        /// Ordered grid indices and contractual multipliers, including ties.
        fixings: Vec<AsianFixing>,
        /// Already observed levels in strike units.
        history: Vec<f64>,
        /// Contractual payment date annotation, when supplied by the caller.
        #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
        settlement_date: Option<time::Date>,
    },
    /// Terminal option under Heston QE-M. The scheme owns correlation and
    /// uses two independent normal coordinates per interval.
    QeMHestonEuropean {
        /// Opening spot, continuous carry and option terms.
        contract: OptionContractParams,
        /// Opening variance and dynamics, including spot-variance correlation.
        heston: HestonParams,
    },
}

impl PricingReplay {
    pub(super) fn validate(&self, result: &MonteCarloResult) -> Result<()> {
        if matches!(self, Self::Unavailable) {
            return Ok(());
        }
        let mismatch = || {
            Error::Validation(
                "pricing replay inputs conflict with the reported run or capture".into(),
            )
        };
        let run = result.run.as_ref().ok_or_else(mismatch)?;
        if run.seed.is_none()
            || matches!(result.estimate.sampling, Sampling::Deterministic)
            || (matches!(result.estimate.sampling, Sampling::Sobol { .. })
                && !matches!(self, Self::ExactGbmAsian { .. }))
        {
            return Err(mismatch());
        }

        let mut schedule_bytes = 0;
        if let Self::ExactGbmAsian {
            averaging,
            fixings,
            history,
            ..
        } = self
        {
            Asian::validate_schedule(*averaging, fixings, history)?;
            if fixings.last().is_some_and(|row| row.step > run.num_steps) {
                return Err(mismatch());
            }
            schedule_bytes = size_of_val(fixings.as_slice())
                .checked_add(size_of_val(history.as_slice()))
                .and_then(|n| n.checked_mul(2))
                .ok_or_else(mismatch)?;
        }

        let (contract, variance) = match self {
            Self::ExactGbmEuropean { market } | Self::ExactGbmAsian { market, .. } => {
                market.validate()?;
                (market.contract(), None)
            }
            Self::QeMHestonEuropean { contract, heston } => {
                contract.validate()?;
                heston.validate()?;
                (*contract, Some(heston.get_v0()))
            }
            Self::Unavailable => return Ok(()),
        };
        if run.times.last() != Some(&contract.time_to_expiry) {
            return Err(mismatch());
        }
        let dimension = 1 + usize::from(variance.is_some());
        let count = if matches!(result.estimate.sampling, Sampling::Sobol { .. }) {
            result.estimate.num_simulated_paths
        } else {
            result.estimate.num_paths
        };
        super::convenience::check_pricing_work(
            count,
            run.num_steps,
            run.antithetic,
            dimension,
            false,
            schedule_bytes,
        )?;
        let discount = flat_discount_factor(contract.rate, contract.time_to_expiry)?;
        finstack_quant_core::decimal::f64_to_decimal(discount)?;
        let Some(data) = result
            .capture
            .as_ref()
            .and_then(|capture| capture.paths.as_ref())
        else {
            return Ok(());
        };
        let mut metadata = match self {
            Self::ExactGbmEuropean { market } | Self::ExactGbmAsian { market, .. } => {
                GbmProcess::new(GbmParams::new(
                    market.rate,
                    market.dividend_yield,
                    market.volatility,
                )?)
                .metadata()
            }
            Self::QeMHestonEuropean { contract, heston } => {
                HestonProcess::new(HestonProcessParams {
                    r: contract.rate,
                    q: contract.dividend_yield,
                    model: *heston,
                })
                .metadata()
            }
            Self::Unavailable => return Ok(()),
        };
        metadata
            .parameters
            .insert("settlement_discount_factor".into(), discount);
        if data.run.as_ref() != Some(run)
            || data.model != metadata.process_type
            || data.parameters != metadata.parameters
            || data.correlation != metadata.correlation
            || !data
                .factors
                .iter()
                .map(|factor| &factor.name)
                .eq(&metadata.factor_names)
            || (data.request.states
                && data.paths.iter().any(|path| {
                    path.states.first() != Some(&contract.spot)
                        || variance.is_some_and(|v| path.states.get(1) != Some(&v))
                }))
        {
            return Err(mismatch());
        }
        Ok(())
    }
}

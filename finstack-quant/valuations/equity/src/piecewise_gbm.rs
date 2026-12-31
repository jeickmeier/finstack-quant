//! Market adapter and Monte Carlo driver for the piecewise-constant GBM used
//! by the equity path-dependent Monte Carlo pricers (cliquet, autocallable).
//!
//! The process, its exact discretization and the bootstrap live in
//! [`finstack_quant_models::monte_carlo::process::piecewise_gbm`]; this
//! module turns dated schedule points, a discount curve and the volatility
//! override / surface resolution into the model-level checkpoints, and runs
//! the engine over a caller-built time grid and payoff.

use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{VolQuoteType, VolSurfaceAxis};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_models::monte_carlo::engine::McEngine;
use finstack_quant_models::monte_carlo::engine::McPricingInputs;
use finstack_quant_models::monte_carlo::pricer::path_dependent::PathDependentPricerConfig;
use finstack_quant_models::monte_carlo::process::piecewise_gbm::{
    GbmCheckpoint, PiecewiseExactGbm, PiecewiseGbmProcess,
};
use finstack_quant_models::monte_carlo::results::MoneyEstimate;
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use finstack_quant_models::monte_carlo::traits::Payoff;
use finstack_quant_models::volatility::get_surface_vol;
use finstack_quant_valuations_core::instruments::pricing_overrides::{
    InstrumentPricingOverrides, MarketQuoteOverrides,
};

/// Volatility inputs of [`bootstrap_forward_gbm`].
#[derive(Clone, Copy)]
pub(crate) struct GbmVolSource<'a> {
    /// Market holding the volatility surface.
    pub(crate) curves: &'a MarketContext,
    /// Instrument quote overrides; a flat implied volatility override wins
    /// over the surface.
    pub(crate) market_quotes: &'a MarketQuoteOverrides,
    /// Surface identifier used when no override is set.
    pub(crate) vol_surface_id: &'a str,
}

/// Bootstrap the forward-vol / forward-rate GBM for dated schedule points.
///
/// Discount factors are the exact date-based factors from `as_of`, so the
/// bridge is correct even when the curve base date or day count differs from
/// the model clock; volatility comes from the override or the surface at the
/// ATM forward of each point.
///
/// # Arguments
///
/// * `disc_curve` - Discount curve for the pricing currency.
/// * `vol_source` - Where each point's volatility comes from: the quote
///   override, else the named surface in the market.
/// * `as_of` - Valuation date the discount factors start from.
/// * `initial_spot` - Spot at `as_of`.
/// * `div_yield` - Continuous dividend yield as a decimal.
/// * `check_points` - Model time and calendar date of each schedule point, in increasing time.
/// * `context_label` - Caller name used in error messages.
///
/// # Errors
///
/// Propagates discount-factor, volatility-resolution and bootstrap errors.
pub(crate) fn bootstrap_forward_gbm(
    disc_curve: &DiscountCurve,
    vol_source: GbmVolSource<'_>,
    as_of: Date,
    initial_spot: f64,
    div_yield: f64,
    check_points: &[(f64, Date)],
    context_label: &str,
) -> Result<PiecewiseGbmProcess> {
    let scalar = vol_source.market_quotes.implied_volatility;
    let surface = if scalar.is_some() {
        None
    } else {
        let s = vol_source.curves.get_surface(vol_source.vol_surface_id)?;
        s.require_quote_type(VolQuoteType::BlackLognormal)?;
        s.require_secondary_axis(VolSurfaceAxis::Strike)?;
        Some(s)
    };
    let mut previous = as_of;
    let mut points = Vec::with_capacity(check_points.len());
    for &(t, date) in check_points {
        if date <= previous {
            return Err(finstack_quant_core::Error::Validation(
                "piecewise GBM needs strictly ordered future dates".into(),
            ));
        }
        let source_time = match &surface {
            Some(s) => s
                .expiry_clock()
                .filter(|clock| clock.get_reference_date() == as_of)
                .ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "piecewise GBM requires a surface clock anchored at valuation".into(),
                    )
                })?
                .expiry_time(date)?,
            None => t,
        };
        points.push(GbmCheckpoint {
            t,
            source_time,
            df: disc_curve.df_between_dates(as_of, date)?,
        });
        previous = date;
    }
    finstack_quant_models::monte_carlo::process::piecewise_gbm::bootstrap_forward_gbm(
        &points,
        initial_spot,
        div_yield,
        |time, forward| match (scalar, &surface) {
            (Some(sigma), _) => Ok(sigma),
            (None, Some(s)) => get_surface_vol(s, time, forward),
            _ => Err(finstack_quant_core::Error::Validation(
                "missing GBM volatility source".into(),
            )),
        },
        context_label,
    )
}

/// One piecewise-GBM Monte Carlo run of a path-dependent equity payoff.
pub(crate) struct PiecewiseGbmMc<'a> {
    /// Path configuration with the instrument's path-count and antithetic
    /// overrides already merged.
    pub(crate) config: &'a PathDependentPricerConfig,
    /// Instrument overrides supplying the target confidence-interval half-width.
    pub(crate) overrides: &'a InstrumentPricingOverrides,
    /// Simulation grid in model years from `as_of`.
    pub(crate) time_grid: TimeGrid,
    /// Bootstrapped forward-vol / forward-rate process.
    pub(crate) process: &'a PiecewiseGbmProcess,
    /// Spot at `as_of`.
    pub(crate) initial_spot: f64,
    /// Currency of the payoff amounts.
    pub(crate) currency: Currency,
    /// Discount factor applied once to the path payoff (expiry-value units).
    pub(crate) discount_factor: f64,
    /// Contractual final settlement date for terminal cashflows.
    pub(crate) settlement_date: Date,
}

impl PiecewiseGbmMc<'_> {
    /// Price `payoff` with the exact piecewise-GBM discretization and a Philox
    /// stream seeded from the instrument id.
    ///
    /// # Arguments
    ///
    /// * `payoff` - Path payoff in expiry-value units of `currency`.
    ///
    /// # Errors
    ///
    /// Propagates engine and payoff errors.
    pub(crate) fn price<F: Payoff>(self, payoff: &F) -> Result<MoneyEstimate> {
        if self.config.sobol.is_some() {
            return Err(finstack_quant_core::Error::Validation(
                "Piecewise GBM requires Philox sampling".into(),
            ));
        }
        let mut engine_config = self.config.engine_config(self.time_grid);
        engine_config.settlement_date = Some(self.settlement_date);
        let engine = McEngine::new(engine_config.with_process(self.process));
        let rng = PhiloxRng::with_stream(self.config.seed, 0);
        let estimate = engine
            .price(McPricingInputs {
                rng: &rng,
                process: self.process,
                disc: &PiecewiseExactGbm::new(),
                initial_state: &[self.initial_spot],
                payoff,
                currency: self.currency,
                discount_factor: self.discount_factor,
            })?
            .estimate;
        finstack_quant_valuations_core::instruments::pricing::monte_carlo::check_mc_precision(
            &estimate,
            self.overrides.model_config.mc_target_ci_half_width,
        )?;
        Ok(estimate)
    }
}

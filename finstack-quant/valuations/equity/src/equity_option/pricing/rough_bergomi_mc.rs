//! Monte Carlo pricer for the rough Bergomi (rBergomi) stochastic volatility model.
//!
//! The standard engine advances grid-bound RL states. Stochastic-grid
//! calls use bounded put observations and a deterministic parity adjustment.

use super::{ModelInputs, stochastic_vol_inputs};
use crate::equity_option::types::EquityOption;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::{scale_mul_exp, summation::scaled_sum};
use finstack_quant_core::money::Money;
use finstack_quant_models::monte_carlo::{
    discretization::rough_bergomi::RoughBergomiEuler,
    engine::{McEngine, McEngineConfig, McPricingInputs},
    payoff::vanilla::European,
    rng::philox::PhiloxRng,
    traits::ProcessMetadata,
};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::PricingError;
use finstack_quant_valuations_core::pricer::expect_inst;

/// Monte Carlo pricer for the rough Bergomi model.
///
/// Simulates spot paths under rBergomi dynamics where the instantaneous variance
/// is a functional of a fractional Brownian motion path:
///
/// ```text
/// V_t = xi_0(t) * exp(eta * W_H(t) - 0.5 * eta^2 * Var_grid(W_H(t)))
/// ```
///
/// Model parameters are read from the scoped
/// [`StochasticVolParameters::RoughBergomi`](finstack_quant_core::market_data::context::StochasticVolParameters::RoughBergomi)
/// block keyed by `(RoughBergomi, underlying_ticker)` in `MarketContext`.
///
/// The forward variance curve ξ₀(t) is built from the ATM-forward implied
/// vol term structure of the option's vol surface (total-variance
/// differencing across the surface's expiry strip). This is an ATM proxy,
/// not a variance-swap strip or an exact stochastic-volatility calibration.
pub(crate) struct EquityOptionRoughBergomiMcPricer;

/// Bundle of rough-Bergomi parameters resolved from a market context.
///
/// Mirrors `RoughHestonScalars` (rough_heston_market.rs): production pricing
/// requires explicit calibrated scalars so missing model calibration cannot
/// silently fall back to representative defaults.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RoughBergomiScalars {
    /// Vol-of-vol scaling (η).
    pub eta: f64,
    /// Hurst exponent (H).
    pub hurst: f64,
    /// Spot/vol correlation (ρ).
    pub rho: f64,
}

impl RoughBergomiScalars {
    /// Read the scoped rough-Bergomi parameter block for `underlying` from the
    /// market. No numerical validation is done beyond block admission;
    /// downstream constructors (`RoughBergomiParams::new`, `HurstExponent::new`)
    /// enforce model invariants.
    pub(crate) fn from_market_strict(
        market: &MarketContext,
        underlying: &str,
    ) -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::market_data::context::{
            StochasticVolModelKind, StochasticVolParameters,
        };
        let model =
            market.get_stochastic_vol_model(StochasticVolModelKind::RoughBergomi, underlying)?;
        let StochasticVolParameters::RoughBergomi { eta, hurst, rho } = model.parameters else {
            return Err(finstack_quant_core::Error::Validation(format!(
                "stochastic volatility block for '{underlying}' is not rough Bergomi"
            )));
        };
        Ok(Self { eta, hurst, rho })
    }
}

/// Build the forward variance curve ξ₀(t) from the ATM-forward implied vol
/// term structure of the option's vol surface.
///
/// The surface is sampled at the ATM-forward strike `K(u) = S·e^{(r−q)u}`
/// across its expiry strip (clipped to the option maturity `t`, with `t`
/// itself always included). Total variances `w(u) = σ²(u, K(u))·u` are
/// differenced into per-interval forward variances
/// `ξ_i = (w_{i} − w_{i−1})/(u_i − u_{i−1})`, held constant on the corresponding
/// interval. Integrating this curve reproduces every sampled total variance.
/// A flat surface retains its strip knots when the engine builds the grid.
/// ATM implied total variance is a proxy for expected integrated variance; it
/// does not replace variance-swap estimation or iterative model calibration.
///
/// When the instrument carries an `implied_volatility` override, that flat σ
/// wins (standard revaluation convention) and ξ₀ = σ² flat.
fn build_xi0_from_surface(
    market: &MarketContext,
    equity_option: &EquityOption,
    as_of: Date,
    spot: f64,
    r: f64,
    q: f64,
    t: f64,
) -> finstack_quant_core::Result<
    finstack_quant_core::market_data::term_structures::ForwardVarianceCurve,
> {
    use finstack_quant_core::market_data::term_structures::ForwardVarianceCurve;

    if let Some(iv) = equity_option
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility
    {
        let variance = iv * iv;
        if iv < 0.0 || (iv > 0.0 && variance == 0.0) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "rough Bergomi volatility override {iv} cannot be represented as a nonnegative variance rate"
            )));
        }
        return ForwardVarianceCurve::flat(variance);
    }

    let surface = market.get_surface(equity_option.vol_surface_id.as_str())?;
    // Validate Strike axis, BlackLognormal quote type, anchor date, and matching clock.
    let _clock = super::inputs::equity_surface_clock(&surface, equity_option, as_of, true)?;

    // Maturity strip: surface expiries strictly inside (0, t), plus t itself.
    let mut strip: Vec<f64> = surface
        .expiries()
        .iter()
        .copied()
        .filter(|&u| u > 0.0 && u < t)
        .collect();
    strip.push(t);

    // Total variances at the ATM-forward strike, then forward-variance
    // differencing over consecutive intervals (starting from w(0) = 0).
    let mut intervals = Vec::with_capacity(strip.len());
    let mut prev_u = 0.0;
    let mut prev_w = 0.0;
    for &u in &strip {
        let atm_forward = scale_mul_exp(
            spot,
            finstack_quant_core::math::summation::scaled_dot(&[r, -q], &[u, u])?,
        )?;
        if u < surface.expiries()[0]
            || u > surface.expiries()[surface.expiries().len() - 1]
            || atm_forward < surface.secondary_values()[0]
            || atm_forward > surface.secondary_values()[surface.secondary_values().len() - 1]
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "rough Bergomi ATM forward {atm_forward} at {u} outside volatility surface support"
            )));
        }
        let sigma_u = finstack_quant_models::volatility::get_surface_vol(&surface, u, atm_forward)?;
        // Weight first when u rescales the square toward the representable range.
        let w = if (u > 1.0) == (sigma_u < 1.0) {
            (sigma_u * u) * sigma_u
        } else {
            (sigma_u * sigma_u) * u
        };
        if sigma_u > 0.0 && w == 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "positive ATM total variance underflows at expiry {u}"
            )));
        }
        let xi = (w - prev_w) / (u - prev_u);
        if !xi.is_finite() || xi < 0.0 || (w > prev_w && xi == 0.) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "rough Bergomi xi0 strip: invalid forward variance {xi} over \
                 ({prev_u}, {u}) from surface '{}' — ATM total variance must be \
                 nondecreasing in maturity",
                equity_option.vol_surface_id
            )));
        }
        intervals.push((u, xi));
        prev_u = u;
        prev_w = w;
    }

    ForwardVarianceCurve::from_intervals(&intervals)
}

type RoughBergomiMcDetails = (
    u64,
    Vec<f64>,
    finstack_quant_models::monte_carlo::results::MoneyEstimate,
);

impl EquityOptionRoughBergomiMcPricer {
    fn price_raw_internal(
        equity_option: &EquityOption,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, Option<RoughBergomiMcDetails>), PricingError> {
        let (spot, r, q, t, payment_date, payment_df) = match stochastic_vol_inputs(
            equity_option,
            market,
            as_of,
            finstack_quant_valuations_core::pricer::ModelKey::MonteCarloRoughBergomi,
            "rough Bergomi Monte Carlo",
        )? {
            ModelInputs::Settled(pv) => return Ok((pv.amount(), None)),
            ModelInputs::Live(inputs) => (
                inputs.spot,
                inputs.r,
                inputs.q,
                inputs.t_vol,
                inputs.payment_date,
                inputs.payment_df,
            ),
        };

        let err_ctx = finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(
            equity_option,
        )
        .model(finstack_quant_valuations_core::pricer::ModelKey::MonteCarloRoughBergomi);

        // Fetch scoped rBergomi parameters — all required, no silent defaults.
        finstack_quant_valuations_core::instruments::pricing::heston_market::validate_stochastic_vol_clock(
            market,
            finstack_quant_core::market_data::context::StochasticVolModelKind::RoughBergomi,
            &equity_option.underlying_ticker,
            as_of,
            equity_option.day_count,
        )
        .map_err(|e| {
            finstack_quant_valuations_core::pricer::PricingError::from_core(e, err_ctx.clone())
        })?;
        let RoughBergomiScalars { eta, hurst, rho } =
            RoughBergomiScalars::from_market_strict(market, &equity_option.underlying_ticker)
                .map_err(|e| {
                    finstack_quant_valuations_core::pricer::PricingError::from_core(
                        e,
                        err_ctx.clone(),
                    )
                })?;

        // Build ξ₀(t) from the ATM-forward implied vol term structure.
        let xi =
            build_xi0_from_surface(market, equity_option, as_of, spot, r, q, t).map_err(|e| {
                finstack_quant_valuations_core::pricer::PricingError::from_core(e, err_ctx.clone())
            })?;

        let map_error = |error| PricingError::from_core(error, err_ctx.clone());
        if eta > 0. && rho > 0. && xi.knots().any(|(_, v)| v > 0.) {
            return Err(PricingError::model_failure_with_context(
                "active rough Bergomi pricing requires nonpositive Brownian correlation",
                err_ctx,
            ));
        }
        let breaks: Vec<_> = xi
            .knots()
            .filter_map(|(u, _)| (u > 0. && u < t).then_some(u))
            .collect();
        let super::rough_mc::Run {
            seed: seed_val,
            groups: num_paths,
            grid: time_grid,
            parallel,
            paired,
        } = super::rough_mc::prepare(equity_option, t, &breaks).map_err(map_error)?;
        let steps = time_grid.get_num_steps();
        let mut stochastic = false;
        if eta > 0. {
            for &left in &time_grid.get_times()[1..steps] {
                if xi.get_value(left).map_err(map_error)? > 0. {
                    stochastic = true;
                    break;
                }
            }
        }
        let parity = stochastic && equity_option.option_type == OptionType::Call;
        let forward = scale_mul_exp(
            spot,
            finstack_quant_core::math::summation::scaled_dot(&[r, -q], &[t, t])
                .map_err(map_error)?,
        )
        .map_err(map_error)?;
        let hurst_exp =
            finstack_quant_core::math::fractional::HurstExponent::new(hurst).map_err(|e| {
                finstack_quant_valuations_core::pricer::PricingError::from_core(e, err_ctx.clone())
            })?;
        let params =
            finstack_quant_models::monte_carlo::process::rough_bergomi::RoughBergomiParams::new(
                r, q, hurst_exp, eta, rho, xi,
            )
            .map_err(|e| {
                finstack_quant_valuations_core::pricer::PricingError::from_core(e, err_ctx.clone())
            })?;
        let process =
            finstack_quant_models::monte_carlo::process::rough_bergomi::RoughBergomiProcess::new(
                params,
            );

        let disc = RoughBergomiEuler::new(&process, &time_grid).map_err(map_error)?;
        let ccy = equity_option.currency;

        let quantity = equity_option.quantity;
        let strike = equity_option.strike;
        let df = payment_df;
        let shift = if parity {
            finstack_quant_core::math::summation::scaled_dot(&[df, -df], &[forward, strike])
                .map_err(map_error)?
        } else {
            0.
        };
        let payoff = European::new(
            if parity {
                OptionType::Put
            } else {
                equity_option.option_type
            },
            strike,
            1.,
            steps,
        )
        .map_err(map_error)?
        .with_observation_dates(
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::observation_dates(
                &time_grid,
                as_of,
                equity_option.expiry,
                [],
            ),
        );
        let mut metadata = process.metadata();
        metadata.add_param("quantity", quantity);
        metadata.add_param("unit_parity_pv", shift);
        metadata.basis = Some(
            if parity {
                "unit_put_before_call_parity"
            } else {
                "equity_unit_premium"
            }
            .into(),
        );
        let actual_times = time_grid.get_times().to_vec();
        let mut config =
            McEngineConfig::new(num_paths, time_grid, parallel, paired).process_params(metadata);
        config.seed = Some(seed_val);
        config.settlement_date = Some(payment_date);
        let estimate = McEngine::new(config)
            .price(McPricingInputs {
                rng: &PhiloxRng::with_stream(seed_val, 0),
                process: &process,
                disc: &disc,
                initial_state: &[spot],
                payoff: &payoff,
                currency: ccy,
                discount_factor: df,
            })
            .map_err(map_error)?
            .estimate;
        let unit = scaled_sum(&[estimate.mean.amount(), shift]).map_err(map_error)?;
        if parity && (unit <= 0. || unit > df * forward) {
            return Err(PricingError::model_failure_with_context(
                format!(
                    "rough Bergomi call precision failure: PV={unit}, stderr={:?}, groups={num_paths}",
                    estimate.stderr
                ),
                err_ctx,
            ));
        }
        let raw_pv = unit * quantity;
        let pv = Money::from_model_value(raw_pv, ccy).map_err(map_error)?;
        let bounds = if let Some((lo, hi)) = estimate.ci_95 {
            let a = scaled_sum(&[lo.amount(), shift]).map_err(map_error)? * quantity;
            let b = scaled_sum(&[hi.amount(), shift]).map_err(map_error)? * quantity;
            Some((
                Money::from_model_value(a.min(b), ccy).map_err(map_error)?,
                Money::from_model_value(a.max(b), ccy).map_err(map_error)?,
            ))
        } else {
            None
        };
        let position = finstack_quant_models::monte_carlo::results::MoneyEstimate {
            mean: pv,
            stderr: estimate.stderr.map(|e| e * quantity.abs()),
            std_dev: estimate.std_dev.map(|v| v * quantity.abs()),
            ci_95: bounds,
            ..estimate
        };
        position.validate().map_err(map_error)?;
        Ok((raw_pv, Some((seed_val, actual_times, position))))
    }
}

impl finstack_quant_valuations_core::pricer::Pricer for EquityOptionRoughBergomiMcPricer {
    fn key(&self) -> finstack_quant_valuations_core::pricer::PricerKey {
        finstack_quant_valuations_core::pricer::PricerKey::new(
            finstack_quant_valuations_core::pricer::InstrumentType::EquityOption,
            finstack_quant_valuations_core::pricer::ModelKey::MonteCarloRoughBergomi,
        )
    }

    #[tracing::instrument(
        name = "equity_option.rough_bergomi_mc.price_dyn",
        level = "debug",
        skip(self, instrument, market),
        fields(
            inst_id = %instrument.id(),
            as_of = %as_of,
        ),
        err,
    )]
    fn price_dyn(
        &self,
        instrument: &dyn finstack_quant_valuations_core::instruments::Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<finstack_quant_valuations_core::results::ValuationResult, PricingError>
    {
        let equity_option = expect_inst::<EquityOption>(
            instrument,
            finstack_quant_valuations_core::pricer::InstrumentType::EquityOption,
        )?;
        let (raw_pv, details) = Self::price_raw_internal(equity_option, market, as_of)?;
        let Some((seed_val, actual_times, position)) = details else {
            let err_ctx =
                finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(
                    equity_option,
                )
                .model(finstack_quant_valuations_core::pricer::ModelKey::MonteCarloRoughBergomi);
            let pv = Money::from_model_value(raw_pv, equity_option.currency)
                .map_err(|e| PricingError::from_core(e, err_ctx))?;
            return Ok(
                finstack_quant_valuations_core::results::ValuationResult::stamped(
                    equity_option.id(),
                    as_of,
                    pv,
                ),
            );
        };
        super::rough_mc::finish(
            equity_option,
            as_of,
            finstack_quant_valuations_core::pricer::ModelKey::MonteCarloRoughBergomi,
            seed_val,
            actual_times,
            position,
        )
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn finstack_quant_valuations_core::instruments::Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let equity_option = expect_inst::<EquityOption>(
            instrument,
            finstack_quant_valuations_core::pricer::InstrumentType::EquityOption,
        )?;
        let (raw_pv, _) = Self::price_raw_internal(equity_option, market, as_of)?;
        Ok((raw_pv, equity_option.currency))
    }
}

#[cfg(test)]
mod variance_strip_tests {
    use super::*;
    use finstack_quant_core::market_data::surfaces::{
        VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };

    const STRIP_DATE: Date = time::macros::date!(2025 - 01 - 01);

    fn market_and_option() -> (MarketContext, EquityOption) {
        let option = EquityOption::example().expect("example");
        // Positive interval variances rise from .04 to .12, then fall to .02.
        let surface = VolSurface::builder(option.vol_surface_id.as_str())
            .expiry_clock(
                finstack_quant_valuations_test_support::volatility::act365f_clock(STRIP_DATE),
            )
            .expiries(&[0.25, 1.0, 1.5])
            .secondary_values(&[80.0, 100.0, 120.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.2; 3])
            .row(&[0.316227766016838; 3])
            .row(&[0.270801280154532; 3])
            .build()
            .expect("surface");
        (MarketContext::new().insert_surface(surface), option)
    }

    #[test]
    fn bootstrap_matches_each_forward_variance_interval() {
        let (market, option) = market_and_option();
        let curve = build_xi0_from_surface(&market, &option, STRIP_DATE, 100.0, 0.0, 0.0, 1.5)
            .expect("variance strip");
        // Annualized interval rates for cumulative variances .01, .10, .11.
        assert!(curve.is_piecewise_constant());
        assert_eq!(curve.knots().len(), 3);
        for ((end, rate), (time, expected)) in
            curve.knots().zip([(0.25, 0.04), (1.0, 0.12), (1.5, 0.02)])
        {
            assert_eq!(end, time);
            assert!((rate - expected).abs() < 1e-14);
        }
    }

    #[test]
    fn equal_atm_total_variances_give_zero_forward_variance() {
        let (_, option) = market_and_option();
        let surface = VolSurface::builder(option.vol_surface_id.as_str())
            .expiry_clock(
                finstack_quant_valuations_test_support::volatility::act365f_clock(STRIP_DATE),
            )
            .expiries(&[0.25, 1.0])
            .secondary_values(&[80.0, 120.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.5; 2])
            .row(&[0.25; 2])
            .build()
            .unwrap();
        let market = MarketContext::new().insert_surface(surface);
        let xi =
            build_xi0_from_surface(&market, &option, STRIP_DATE, 100.0, 0.0, 0.0, 1.0).unwrap();
        assert_eq!(xi.get_value(0.0).unwrap(), 0.25);
        assert_eq!(xi.get_value(0.25).unwrap(), 0.0);
    }

    #[test]
    fn variance_strip_rejects_shifted_normal_and_tenor_surfaces() {
        let (market, option) = market_and_option();
        let surface = market.get_surface(option.vol_surface_id.as_str()).unwrap();
        for unsupported in [
            finstack_quant_core::market_data::surfaces::VolSurface::from_grid(
                surface.id(),
                surface.expiries(),
                surface.secondary_values(),
                surface.vols(),
                VolGridOpts {
                    secondary_axis: surface.secondary_axis(),
                    quote_type: VolQuoteType::ShiftedBlackLognormal,
                    interpolation_mode: surface.interpolation_mode(),
                },
                Some(&[20.0; 3]),
            )
            .expect("shifted surface"),
            finstack_quant_valuations_test_support::volatility::relabel_quote_type(
                surface.as_ref(),
                VolQuoteType::Normal,
            )
            .unwrap(),
            finstack_quant_core::market_data::surfaces::VolSurface::from_grid(
                surface.id(),
                surface.expiries(),
                surface.secondary_values(),
                surface.vols(),
                VolGridOpts {
                    secondary_axis: VolSurfaceAxis::Tenor,
                    quote_type: surface.quote_type(),
                    interpolation_mode: surface.interpolation_mode(),
                },
                None,
            )
            .expect("tenor surface"),
        ] {
            let market = market.clone().insert_surface(unsupported);
            assert!(
                build_xi0_from_surface(&market, &option, STRIP_DATE, 100.0, 0.0, 0.0, 1.5).is_err()
            );
        }
    }

    #[test]
    fn bootstrap_preserves_clipped_and_single_interval_totals() {
        let (market, option) = market_and_option();
        // Independent interval forward-variance rates from the linearly
        // interpolated ATM volatilities, clipped at each requested maturity.
        let cases: &[(f64, &[(f64, f64)])] = &[
            (0.6, &[(0.25, 0.04), (0.6, 0.082236205400207)]),
            (1.2, &[(0.25, 0.04), (1.0, 0.12), (1.2, 0.0330284655103705)]),
        ];
        assert!(build_xi0_from_surface(&market, &option, STRIP_DATE, 100., 0., 0., 0.1).is_err());
        for &(maturity, expected_knots) in cases {
            let curve =
                build_xi0_from_surface(&market, &option, STRIP_DATE, 100.0, 0.0, 0.0, maturity)
                    .expect("variance strip");
            let actual: Vec<(f64, f64)> = curve.knots().collect();
            assert_eq!(actual.len(), expected_knots.len(), "maturity={maturity}");
            for ((end, rate), &(exp_end, exp_rate)) in actual.iter().zip(expected_knots.iter()) {
                assert_eq!(*end, exp_end);
                assert!(
                    (*rate - exp_rate).abs() < 1e-14,
                    "maturity={maturity}, end={end}: got {rate}, expected {exp_rate}"
                );
            }
        }
    }

    #[test]
    fn surface_strip_rejects_stale_or_mismatched_clocks() {
        let (market, mut option) = market_and_option();
        let tomorrow = STRIP_DATE.next_day().unwrap();
        let stale = build_xi0_from_surface(&market, &option, tomorrow, 100.0, 0.0, 0.0, 1.5)
            .expect_err("stale forward variance strip");
        assert!(stale.to_string().contains("anchored"), "{stale}");
        option.day_count = finstack_quant_core::dates::DayCount::Act360;
        let mismatch = build_xi0_from_surface(&market, &option, STRIP_DATE, 100.0, 0.0, 0.0, 1.5)
            .expect_err("incompatible strip clock");
        assert!(mismatch.to_string().contains("matching"), "{mismatch}");
    }

    #[test]
    fn volatility_override_remains_flat() {
        let (market, mut option) = market_and_option();
        option
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.3);
        let curve = build_xi0_from_surface(&market, &option, STRIP_DATE, 100.0, 0.0, 0.0, 1.5)
            .expect("override");
        for time in [0.0, 0.25, 1.0, 1.5, 2.0] {
            assert!((curve.get_value(time).unwrap() - 0.09).abs() < 1e-14);
        }
    }

    #[test]
    fn small_eta_prices_match_deterministic_variance_with_grid_refinement() {
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::scalars::MarketScalar;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_valuations_core::pricer::Pricer;
        use time::macros::date;

        let as_of = date!(2025 - 01 - 01);
        let expiry = date!(2026 - 01 - 01);
        let (market, example) = market_and_option();
        let option = EquityOption::builder()
            .id("XI0-DETERMINISTIC-LIMIT".into())
            .underlying_ticker("SPX".to_string())
            .strike(100.0)
            .option_type(finstack_quant_models::types::OptionType::Call)
            .exercise_style(finstack_quant_models::types::ExerciseStyle::European)
            .expiry(expiry)
            .quantity(1.0)
            .currency(Currency::USD)
            .day_count(DayCount::Act365F)
            .settlement(finstack_quant_valuations_core::instruments::SettlementType::Cash)
            .discount_curve_id("USD-OIS".into())
            .spot_id("EQUITY-SPOT".into())
            .vol_surface_id(example.vol_surface_id)
            .attributes(Default::default())
            .build()
            .expect("option");
        let discount = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (2.0, 1.0)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount");
        let market = market
            .insert(discount)
            .expect("insert market curve")
            .insert_price(
                "EQUITY-SPOT",
                MarketScalar::unitless(100.0).expect("valid scalar"),
            )
            .insert_price(
                "EQUITY-DIVYIELD",
                MarketScalar::unitless(0.0).expect("valid scalar"),
            )
            .insert_stochastic_vol_model(
                finstack_quant_core::market_data::context::StochasticVolModel {
                    underlying: "SPX".into(),
                    base_date: as_of,
                    day_count: DayCount::Act365F,
                    parameters:
                        finstack_quant_core::market_data::context::StochasticVolParameters::RoughBergomi {
                            eta: 1e-10,
                            hurst: 0.1,
                            rho: 0.0,
                        },
                },
            )
            .expect("rough Bergomi block");
        // Independent ATM Black integral with exact .25 split and
        // total variance .10 on both refined grids.
        let discrete_price = 12.563293883710816;
        for steps in [31, 127] {
            let mut option = option.clone();
            configure(&mut option, 15_000, steps);
            let result = EquityOptionRoughBergomiMcPricer
                .price_dyn(&option, &market, as_of)
                .expect("rough Bergomi price");
            let stderr = result.get_measures()
                [&finstack_quant_valuations_core::metrics::MetricId::custom("mc_stderr")];
            assert!(
                (result.value.amount() - discrete_price).abs() <= 5.0 * stderr,
                "price={}, discrete_limit={discrete_price}, stderr={stderr}",
                result.value.amount()
            );
        }
    }

    fn configure(option: &mut EquityOption, groups: usize, steps: usize) {
        let cfg = &mut option.instrument_pricing_overrides.model_config;
        cfg.rough_steps = Some(steps);
        cfg.rough_history_budget = Some(1_000_000_000);
        cfg.rough_use_parallel = Some(false);
        cfg.mc_paths = Some(groups);
        cfg.mc_antithetic = Some(false);
        cfg.mc_seed_scenario = Some("base".into());
    }

    fn rough_market_and_option() -> (MarketContext, EquityOption) {
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::scalars::MarketScalar;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use time::macros::date;

        let as_of = date!(2025 - 01 - 01);
        let expiry = date!(2026 - 01 - 01);
        let (market, example) = market_and_option();
        let option = EquityOption::builder()
            .id("RBERGOMI-PATH-EDGE-CASES".into())
            .underlying_ticker("SPX".to_string())
            .strike(100.0)
            .option_type(finstack_quant_models::types::OptionType::Call)
            .exercise_style(finstack_quant_models::types::ExerciseStyle::European)
            .expiry(expiry)
            .quantity(1.0)
            .currency(Currency::USD)
            .day_count(DayCount::Act365F)
            .settlement(finstack_quant_valuations_core::instruments::SettlementType::Cash)
            .discount_curve_id("USD-OIS".into())
            .spot_id("EQUITY-SPOT".into())
            .vol_surface_id(example.vol_surface_id)
            .attributes(Default::default())
            .build()
            .expect("option");
        let discount =
            DiscountCurve::flat("USD-OIS", as_of, 0.03, DayCount::Act365F).expect("discount curve");
        let market = market
            .insert(discount)
            .expect("insert discount curve")
            .insert_price(
                "EQUITY-SPOT",
                MarketScalar::unitless(100.0).expect("valid scalar"),
            )
            .insert_price(
                "EQUITY-DIVYIELD",
                MarketScalar::unitless(0.0).expect("valid scalar"),
            )
            .insert_stochastic_vol_model(
                finstack_quant_core::market_data::context::StochasticVolModel {
                    underlying: "SPX".into(),
                    base_date: as_of,
                    day_count: DayCount::Act365F,
                    parameters:
                        finstack_quant_core::market_data::context::StochasticVolParameters::RoughBergomi {
                            eta: 0.5,
                            hurst: 0.1,
                            rho: -0.7,
                        },
                },
            )
            .expect("rough Bergomi block");
        (market, option)
    }

    #[test]
    fn rough_bergomi_capture_observes_actual_discounted_paths() {
        use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
        use finstack_quant_valuations_core::pricer::Pricer;

        let (market, option) = rough_market_and_option();
        let mut option = option;
        configure(&mut option, 32, 16);
        let pricer = EquityOptionRoughBergomiMcPricer;
        let price = || pricer.price_dyn(&option, &market, STRIP_DATE);
        let reference = price().unwrap();
        // Independent dense power-integral path reference, plain observations.
        assert!((reference.value.amount() - 14.25874300413442).abs() < 1e-9);
        let request = CaptureRequest {
            paths: Some(PathRequest::all().with_payoffs()),
            tree: None,
        };
        let (observed, capture) = with_capture(Some(&request), price).unwrap();
        assert_eq!(reference.value, observed.value);
        assert_eq!(reference.get_measures(), observed.get_measures());
        let data = capture.unwrap().paths.unwrap();
        assert_eq!(data.paths.len(), 32);
        assert_eq!(data.model, "rBergomi");
        assert_eq!(data.basis.as_deref(), Some("unit_put_before_call_parity"));
        assert_eq!(data.parameters["rho"], -0.7);
        assert_eq!(data.as_of, Some(STRIP_DATE));
        assert_eq!(data.parameters["xi_interval_end_0"], 0.25);
        assert_eq!(data.parameters["xi_interval_end_1"], 1.0);
        assert!((data.parameters["xi_0"] - 0.04).abs() < 1e-14);
        assert!((data.parameters["xi_1"] - 0.12).abs() < 1e-14);
        assert_eq!(data.factors[0].name, "spot");
        assert_eq!(data.factors[0].unit, "spot_quote");
        // Production validation checks each path's payment, settlement and
        // discounted PV, and reconciles the retained distribution.
        data.validate().expect("consistent captured settlements");
        assert!(data.is_complete());
        let distribution = data.distribution.as_ref().expect("all paths retained");
        assert_eq!(distribution.count, 32);
        assert_eq!(distribution.min, 0.0);
        assert!(distribution.max > observed.value.amount());
        assert!(observed.value.amount() > 0.0);
        assert!(distribution.min <= distribution.percentile_25);
        assert!(distribution.percentile_25 <= distribution.median);
        assert!(distribution.median <= distribution.percentile_75);
        assert!(distribution.percentile_75 <= distribution.max);
        // Independent one-year discount, 3% continuous ACT/365F.
        assert!(
            (data.parameters["settlement_discount_factor"] - 0.970_445_533_548_508_2).abs() < 1e-14
        );
        let mut terminal_settlements = Vec::with_capacity(data.paths.len());
        for (id, path) in data.paths.iter().enumerate() {
            assert_eq!(path.path_id, id);
            assert_eq!(path.times.len(), 17);
            assert_eq!(path.dates[0], Some(STRIP_DATE));
            assert_eq!(path.dates[16], Some(option.expiry));
            assert!(path.dates[1..16].iter().all(Option::is_none));
            assert_eq!(path.states[0], 100.);
            assert_eq!(path.payoffs[16], path.settlement.map(|v| v.amount()));
            let settlement = path.settlement.expect("path settlement").amount();
            if path.states[16] >= option.strike {
                assert_eq!(settlement, 0.0);
            } else {
                assert!(settlement > 0.0);
            }
            terminal_settlements.push((path.states[16], settlement));
            assert_eq!(path.events[0].kind == "exercise", path.states[16] < 100.0);
            assert_eq!(path.events[0].kind == "expire", path.states[16] >= 100.0);
            assert_eq!(path.cashflows[0].payment_date, Some(option.expiry));
            assert_eq!(
                path.cashflows[0].discount_factor,
                Some(data.parameters["settlement_discount_factor"])
            );
        }
        terminal_settlements.sort_by(|a, b| a.0.total_cmp(&b.0));
        for pair in terminal_settlements.windows(2) {
            assert!(
                pair[1].1 <= pair[0].1,
                "sampled put settlement must be non-increasing in terminal spot: {pair:?}"
            );
        }

        // Change only the surface. The seed, pricing grid and benchmark
        // scalars are unchanged, while the effective variance strip differs.
        let alternative = VolSurface::builder(option.vol_surface_id.as_str())
            .expiry_clock(
                finstack_quant_valuations_test_support::volatility::act365f_clock(STRIP_DATE),
            )
            .expiries(&[0.25, 1.0])
            .secondary_values(&[80.0, 100.0, 120.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.3; 3])
            .row(&[0.3; 3])
            .build()
            .unwrap();
        let new_market = market.insert_surface(alternative);
        let (_, capture) = with_capture(Some(&request), || {
            pricer.price_dyn(&option, &new_market, STRIP_DATE)
        })
        .unwrap();
        let other = capture.unwrap().paths.unwrap();
        assert_eq!(data.run, other.run);
        assert_eq!(data.paths[0].times, other.paths[0].times);
        assert!((other.parameters["xi_0"] - 0.09).abs() < 1e-14);
        assert!((other.parameters["xi_1"] - 0.09).abs() < 1e-14);
        assert_ne!(data.paths[0].states[16], other.paths[0].states[16]);
    }

    #[test]
    fn signed_paired_call_uses_put_uncertainty_and_enforces_precision() {
        use finstack_quant_valuations_core::{metrics::MetricId, pricer::Pricer};
        let (market, mut option) = rough_market_and_option();
        configure(&mut option, 32, 16);
        option.quantity = -3.;
        option
            .instrument_pricing_overrides
            .model_config
            .mc_antithetic = Some(true);
        let price = |opt: &EquityOption| {
            EquityOptionRoughBergomiMcPricer.price_dyn(opt, &market, STRIP_DATE)
        };
        let result = price(&option).unwrap();
        // Independent NumPy dense power-integral paths for Philox key
        // 17272491831880972572. Average the two opposite put legs, apply the
        // parity shift and signed position. Student t(31) .975 = 2.039513446396408.
        // 1e-9 USD covers path, quantile and endpoint rounding.
        assert!((result.value.amount() + 37.8648765394981).abs() < 1e-9);
        let value = |key: &str| result.get_measures()[&MetricId::custom(key)];
        assert_eq!(value("mc_num_paths"), 32.);
        assert_eq!(value("mc_num_simulated_paths"), 64.);
        assert!((value("mc_stderr") - 3.7987837363411057).abs() < 1e-9);
        assert!((value("mc_ci_95_low") + 45.61254704971777).abs() < 1e-9);
        assert!((value("mc_ci_95_high") + 30.117206029278424).abs() < 1e-9);
        option
            .instrument_pricing_overrides
            .model_config
            .mc_target_ci_half_width = Some(7.);
        assert!(
            price(&option)
                .unwrap_err()
                .to_string()
                .contains("half-width")
        );
    }

    #[test]
    fn positive_leverage_requires_inactive_variance_or_zero_eta() {
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::context::{
            StochasticVolModel, StochasticVolParameters,
        };
        use finstack_quant_valuations_core::pricer::Pricer;
        let (market, mut option) = rough_market_and_option();
        configure(&mut option, 32, 1);
        let market = market
            .insert_stochastic_vol_model(StochasticVolModel {
                underlying: "SPX".into(),
                base_date: STRIP_DATE,
                day_count: DayCount::Act365F,
                parameters: StochasticVolParameters::RoughBergomi {
                    eta: 0.5,
                    hurst: 0.1,
                    rho: 0.5,
                },
            })
            .expect("valid positive-rho block");
        option
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.2);
        let price = |market: &MarketContext| {
            EquityOptionRoughBergomiMcPricer.price_dyn(&option, market, STRIP_DATE)
        };
        assert!(
            price(&market)
                .unwrap_err()
                .to_string()
                .contains("nonpositive")
        );
        let deterministic = market
            .insert_stochastic_vol_model(StochasticVolModel {
                underlying: "SPX".into(),
                base_date: STRIP_DATE,
                day_count: DayCount::Act365F,
                parameters: StochasticVolParameters::RoughBergomi {
                    eta: 0.0,
                    hurst: 0.1,
                    rho: 0.5,
                },
            })
            .expect("valid deterministic block");
        assert!(price(&deterministic).is_ok());
    }

    #[test]
    fn rough_pricing_requires_complete_controls_and_admissible_work() {
        use finstack_quant_valuations_core::pricer::Pricer;

        let (market, option) = rough_market_and_option();
        let as_of = STRIP_DATE;

        let price =
            |opt: &EquityOption| EquityOptionRoughBergomiMcPricer.price_dyn(opt, &market, as_of);
        assert!(price(&option).is_err());
        let mut option = option;
        for groups in [0, 1] {
            configure(&mut option, groups, 16);
            assert!(price(&option).is_err());
        }
        // 16 cells have 136 triangular entries plus 16 state updates.
        configure(&mut option, 32, 16);
        let cfg = &mut option.instrument_pricing_overrides.model_config;
        cfg.rough_history_budget = Some(4_863);
        assert!(price(&option).unwrap_err().to_string().contains("4864"));
        option
            .instrument_pricing_overrides
            .model_config
            .rough_history_budget = Some(4_864);
        assert!(price(&option).is_ok());
        option
            .instrument_pricing_overrides
            .model_config
            .mc_antithetic = Some(true);
        assert!(price(&option).unwrap_err().to_string().contains("9728"));
    }
}

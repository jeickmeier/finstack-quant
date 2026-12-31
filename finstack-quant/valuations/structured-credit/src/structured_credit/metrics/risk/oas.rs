//! Option-adjusted spread (OAS) for structured-credit tranches.
//!
//! Solves for the constant spread `s` such that the Monte-Carlo average tranche
//! PV equals a quoted market price. The spread has the deal's
//! `quote_compounding` unless `model_config.oas_quote_compounding` is set. It adds on that basis to the
//! curve's zero rate `z` from settlement to each cashflow, so a semiannual spread
//! multiplies a cashflow at `t` by `(1 + z/2)^(2t) / (1 + (z + s)/2)^(2t)`, with
//! `z` semiannual too. Either stochastic dimension can be enabled:
//!
//! - **Stochastic rates**: a Hull-White 1-factor short rate, decomposed as the
//!   discount curve's deterministic forwards plus a mean-zero Ornstein-Uhlenbeck
//!   deviation, `r(t) = f(0,t) + x(t)`. The absolute path drives rate-dependent
//!   prepayment; discounting applies the *exact* curve discount factor times the
//!   OU factor `exp(-∫x)`, so the model is curve-consistent (no-arbitrage) and
//!   collapses to the curve when volatility is zero — no flat-rate proxy.
//! - **Stochastic credit**: a systematic factor per scenario applies correlated
//!   (mean-corrected lognormal) stress to default and prepayment.
//! - **Both**: each scenario carries an independent rate path and credit factor.
//!
//! With neither dimension enabled the OAS reduces to the deterministic z-spread
//! (a single curve-discounted scenario) on the OAS compounding, which is the
//! reported z-spread unless `model_config.oas_quote_compounding` changes it.
//!
//! # References
//!
//! - Hull-White short-rate model: Hull & White (1990). `docs/REFERENCES.md#hull-white-1990-pricing-ird`
//! - Templated on the agency-MBS Monte-Carlo OAS
//!   ([`finstack_quant_valuations_fixed_income::mbs_passthrough`]).
use crate::structured_credit::StructuredCredit;
use crate::structured_credit::pricing::simulation_engine::{
    InstrumentPathFlowSource, OasPathFlowSource, PreparedInstrumentSchedules,
    prepare_deal_simulation, simulate_prepared,
};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DateExt, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::math::stats::mean_var;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use finstack_quant_models::monte_carlo::traits::RandomStream;
use finstack_quant_models::rates::hull_white::{hw_b, ou_transition_std_dev};
use finstack_quant_valuations_core::instruments::Instrument;
use serde::{Deserialize, Serialize};

/// Substream offset of the instrument-collateral process draws inside one
/// OAS scenario: scenario `p` uses `2p` for rates, `2p + 1` for credit and
/// `2p + OAS_INSTRUMENT_STREAM_OFFSET` for revolver processes, which never
/// collides for any `p` below the path cap.
const OAS_INSTRUMENT_STREAM_OFFSET: u64 = 1 << 40;

/// Configuration for the structured-credit OAS calculation.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OasConfig {
    /// Number of Monte-Carlo scenarios (forced to 1 when neither dimension is
    /// stochastic, since every scenario is then identical).
    pub num_paths: usize,
    /// Couple a stochastic Hull-White short-rate path (rate paths + rate-dependent
    /// prepayment, stochastic discounting).
    pub stochastic_rates: bool,
    /// Couple a systematic stochastic-credit factor (correlated default/prepay stress).
    pub stochastic_credit: bool,
    /// Hull-White 1F mean reversion `κ`, per year.
    pub hw1f_mean_reversion: f64,
    /// Hull-White 1F short-rate volatility `σ`, absolute annual decimal
    /// (`0.01` = 100 bp).
    pub hw1f_sigma: f64,
    /// Rate-dependent prepayment sensitivity `β`.
    pub prepay_beta: f64,
    /// Credit factor loading for the lognormal default/prepayment shocks.
    pub credit_loading: f64,
    /// RNG seed (deterministic, reproducible results).
    #[serde(with = "finstack_quant_core::wire::seed")]
    #[schemars(with = "finstack_quant_core::wire::SeedWire")]
    pub seed: u64,
    /// Brent solver tolerance.
    pub tolerance: f64,
}

impl Default for OasConfig {
    fn default() -> Self {
        Self {
            num_paths: 256,
            stochastic_rates: false,
            stochastic_credit: true,
            hw1f_mean_reversion: 0.05,
            hw1f_sigma: 0.01,
            prepay_beta: 7.0,
            credit_loading: 0.3,
            seed: 42,
            tolerance: 1e-7,
        }
    }
}

impl OasConfig {
    /// Validate numerical bounds and path count before running OAS pricing.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` when any parameter is non-finite, out of
    /// domain, or `num_paths` is zero.
    pub fn validate(&self) -> Result<()> {
        if self.num_paths == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "OAS num_paths must be at least 1".into(),
            ));
        }
        if !self.hw1f_mean_reversion.is_finite() || self.hw1f_mean_reversion < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "OAS hw1f_mean_reversion must be finite and non-negative, got {}",
                self.hw1f_mean_reversion
            )));
        }
        if !self.hw1f_sigma.is_finite() || self.hw1f_sigma < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "OAS hw1f_sigma must be finite and non-negative, got {}",
                self.hw1f_sigma
            )));
        }
        if !self.prepay_beta.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "OAS prepay_beta must be finite, got {}",
                self.prepay_beta
            )));
        }
        if !self.credit_loading.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "OAS credit_loading must be finite, got {}",
                self.credit_loading
            )));
        }
        if !self.tolerance.is_finite() || self.tolerance <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "OAS tolerance must be finite and positive, got {}",
                self.tolerance
            )));
        }
        Ok(())
    }
}

/// Result of an OAS calculation.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct OasResult {
    /// Option-adjusted spread (decimal; `0.01` = 100 bp) on the deal's
    /// `quote_compounding`, unless `model_config.oas_quote_compounding` is set.
    pub oas: f64,
    /// Model clean settlement price (% of the tranche's CURRENT balance, the
    /// factor-adjusted quote basis) at the solved OAS.
    pub model_price: f64,
    /// Target clean settlement price (% of current balance).
    pub market_price: f64,
    /// Number of scenarios used.
    pub num_paths: usize,
    /// Monte-Carlo standard error of the mean price (% of current balance), or
    /// `None` when not estimated (deterministic single-path run or zero notional).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_std_error: Option<f64>,
}

impl OasResult {
    /// Export the option-adjusted spread, settlement prices and simulation diagnostics as one row.
    ///
    /// # Errors
    ///
    /// Returns an error if the simulation path count cannot fit in an Arrow Int64 column.
    pub fn to_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let num_paths = i64::try_from(self.num_paths).map_err(|_| {
            finstack_quant_core::Error::Validation("num_paths overflows i64".into())
        })?;
        TableEnvelope::new(
            vec![
                TableColumn::new("oas", TableColumnData::Float64(vec![self.oas])),
                TableColumn::new(
                    "model_price",
                    TableColumnData::Float64(vec![self.model_price]),
                ),
                TableColumn::new(
                    "market_price",
                    TableColumnData::Float64(vec![self.market_price]),
                ),
                TableColumn::new("num_paths", TableColumnData::Int64(vec![num_paths])),
                TableColumn::new(
                    "price_std_error",
                    TableColumnData::NullableFloat64(vec![self.price_std_error]),
                ),
            ],
            Default::default(),
        )
    }
}

/// Calculate the option-adjusted spread for a tranche.
///
/// # Arguments
///
/// * `deal` - Validated structured-credit deal owning the requested tranche
///   and its waterfall and credit assumptions.
/// * `tranche_id` - Identifier of the tranche whose option-adjusted spread is
///   solved.
/// * `market` - Market context supplying the discount curve and stochastic
///   scenario dependencies.
/// * `as_of` - Valuation date used for projected tranche cashflows and
///   discounting.
/// * `market_price_pct` - Observed clean price as a percentage of the
///   tranche's CURRENT balance (the factor-adjusted quote basis). Accrued
///   interest is added exactly once at the deal's quote settlement date;
///   payments on or before settlement are excluded.
/// * `config` - stochastic-rate/credit coupling and Monte-Carlo settings.
///
/// # Errors
///
/// Returns an error if the tranche is missing, the discount curve is
/// unavailable, the deal asks for a simple OAS compounding, a scenario fails to
/// simulate, the solver fails to converge, or a result field is non-finite.
pub fn tranche_oas(
    deal: &StructuredCredit,
    tranche_id: &str,
    market: &MarketContext,
    as_of: Date,
    market_price_pct: f64,
    config: &OasConfig,
) -> Result<OasResult> {
    deal.validate_for_pricing()?;
    config.validate()?;
    let compounding = deal
        .instrument_pricing_overrides
        .model_config
        .oas_compounding(deal.quote_compounding)?;
    let disc = market.get_discount(deal.discount_curve_id.as_str())?;
    let tranche = deal.tranches.require(tranche_id)?;
    // Prices are per CURRENT face (the factor-adjusted quote basis).
    let current_balance = tranche.current_balance.amount();
    let base_cashflows = deal.tranche_cashflows(tranche_id, market, as_of)?;
    let quote = super::super::quote::SettlementQuote::for_tranche(
        deal,
        as_of,
        current_balance,
        &base_cashflows,
    )?;
    let target_pv = quote.clean_target(market_price_pct)?;

    let day_count = crate::structured_credit::metrics::METRIC_TIME_BASIS;
    if quote.settlement < as_of {
        return Err(finstack_quant_core::Error::Validation(
            "OAS quote settlement cannot precede valuation date".into(),
        ));
    }
    let maturity = deal
        .tranches
        .tranches
        .iter()
        .map(|t| t.maturity)
        .max()
        .unwrap_or(as_of);
    let num_months = if as_of < maturity {
        as_of.months_until(maturity)? as usize
    } else {
        0
    } + 12;

    let stochastic = config.stochastic_rates || config.stochastic_credit;
    // Cap path count: each path runs a full deterministic deal simulation.
    const MAX_OAS_PATHS: usize = 100_000;
    if config.num_paths > MAX_OAS_PATHS {
        return Err(finstack_quant_core::Error::Validation(format!(
            "OAS num_paths {} exceeds the {MAX_OAS_PATHS} cap; each path runs a \
             full deal simulation",
            config.num_paths
        )));
    }
    let num_paths = if stochastic { config.num_paths } else { 1 };

    // Correct `curve_df · exp(-∫_{V}^{t} x)` by `exp(-½ Var(∫_{V}^{t} x))`,
    // anchored at the valuation origin `V = as_of` so future settlement uses
    // the exact buyer bridge `D_path(V, t) / D(V, S) = D(S, t) · exp(-∫_V^t x) · adj_V(t)`.
    let rate_convexity_adj = if config.stochastic_rates {
        Some(ou_integral_convexity_adjustments(
            config.hw1f_mean_reversion,
            config.hw1f_sigma,
            0,
            num_months,
        )?)
    } else {
        None
    };

    let build_entries = |cashflows: &[(Date, finstack_quant_core::money::Money)],
                         deviation: Option<&[f64]>|
     -> Result<Vec<(f64, f64, f64)>> {
        let mut entries = Vec::with_capacity(cashflows.len());
        for (date, amount) in cashflows {
            if *date <= quote.settlement {
                continue;
            }
            let t = day_count.year_fraction(quote.settlement, *date, DayCountContext::default())?;
            // Deterministic curve DF over `[settlement, date]` feeds
            // `Compounding::spread_discount_factor`, keeping the zero-rate base exact.
            let curve_df = disc.df_between_dates(quote.settlement, *date)?;
            let mut stochastic_factor = 1.0;
            if let Some(dev) = deviation {
                let month = usize::try_from(as_of.months_until(*date)?).map_err(|_| {
                    finstack_quant_core::Error::Validation(
                        "OAS cashflow date cannot precede valuation date".into(),
                    )
                })?;
                stochastic_factor *= ou_discount_factor(dev, month);
                if let Some(adj) = &rate_convexity_adj {
                    stochastic_factor *= adj
                        .get(month)
                        .copied()
                        .or_else(|| adj.last().copied())
                        .unwrap_or(1.0);
                }
            }
            entries.push((t, curve_df, amount.amount() * stochastic_factor));
        }
        Ok(entries)
    };

    // Cache `(t, curve_df, CF · ou_df · convexity_adj)` per scenario; a trial
    // OAS adds only its own spread discount factor via `Compounding::spread_discount_factor`.
    let mut scenarios: Vec<Vec<(f64, f64, f64)>> = Vec::with_capacity(num_paths);

    if !stochastic {
        scenarios.push(build_entries(&base_cashflows.cashflows, None)?);
    } else {
        let rng = PhiloxRng::with_stream(config.seed, 0);

        // Hull-White path: deterministic forwards anchored at `as_of` plus
        // mean-zero OU deviation x.
        let forwards = if config.stochastic_rates {
            Some(monthly_forwards_from(disc.as_ref(), as_of, num_months)?)
        } else {
            None
        };
        let base_rate = match forwards.as_deref() {
            Some(fwd) => *fwd.first().ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "OAS stochastic_rates requires a non-empty forward curve horizon".into(),
                )
            })?,
            None => 0.0,
        };

        // Resolve and prepare the deal once; every scenario reuses the schedule,
        // waterfall and (for instrument collateral) the bucketed instrument
        // schedules.
        let resolved = deal.resolved_for_pricing()?;
        let prepared = prepare_deal_simulation(&resolved, as_of)?.ok_or_else(|| {
            finstack_quant_core::Error::from(finstack_quant_core::InputError::NotFound {
                id: format!("tranche:{tranche_id}"),
            })
        })?;
        let instrument_schedules = if resolved.pool.instruments.is_some() {
            Some(PreparedInstrumentSchedules::prepare(
                &resolved, market, &prepared,
            )?)
        } else {
            None
        };
        let asset_correlation = resolved.revolver_asset_correlation()?;

        for path in 0..num_paths {
            // Mean-zero OU deviation for this scenario's prepayment rate path.
            let deviation = if config.stochastic_rates {
                let mut sub = rng.substream(2 * path as u64);
                Some(simulate_ou_deviation(
                    config.hw1f_mean_reversion,
                    config.hw1f_sigma,
                    num_months,
                    &mut sub,
                )?)
            } else {
                None
            };
            let rate_path = match (&forwards, &deviation) {
                (Some(fwd), Some(dev)) => Some(absolute_rate_path(
                    fwd,
                    dev,
                    config.hw1f_mean_reversion,
                    config.hw1f_sigma,
                )?),
                _ => None,
            };
            // The path's departure from the deterministic forward curve,
            // applied to FLOATING coupon projection so a floater's coupons move
            // with the same rates that drive its discount factors.
            let rate_shift_path = match (&forwards, &rate_path) {
                (Some(fwd), Some(path)) => Some(
                    path.iter()
                        .zip(fwd.iter())
                        .map(|(r, f)| r - f)
                        .collect::<Vec<f64>>(),
                ),
                _ => None,
            };
            let credit_z = if config.stochastic_credit {
                let mut sub = rng.substream(2 * path as u64 + 1);
                Some(sub.next_std_normal()?)
            } else {
                None
            };

            let modulation = OasPathFlowSource::new(
                as_of,
                rate_path,
                rate_shift_path,
                credit_z,
                config.prepay_beta,
                base_rate,
                config.credit_loading,
            );
            let results = match &instrument_schedules {
                Some(schedules) => {
                    // Instrument collateral: the same scenario modulation drives
                    // the instrument path engine; revolver process draws take the
                    // path's own substream, disjoint from the rate/credit draws.
                    let mut source = InstrumentPathFlowSource::new(
                        schedules,
                        modulation,
                        None,
                        asset_correlation,
                        rng.substream(2 * path as u64 + OAS_INSTRUMENT_STREAM_OFFSET),
                        false,
                    );
                    simulate_prepared(&resolved, market, &prepared, &mut source, None)?.tranches
                }
                None => {
                    let mut source = modulation;
                    simulate_prepared(&resolved, market, &prepared, &mut source, None)?.tranches
                }
            };
            let cashflows = &results
                .get(tranche_id)
                .ok_or_else(|| {
                    finstack_quant_core::Error::from(finstack_quant_core::InputError::NotFound {
                        id: format!("tranche:{tranche_id}"),
                    })
                })?
                .cashflows;

            scenarios.push(build_entries(cashflows, deviation.as_deref())?);
        }
    }

    let path_count = num_paths as f64;
    let path_pv = |entries: &[(f64, f64, f64)], oas: f64| -> Result<f64> {
        let mut pv = NeumaierAccumulator::new();
        for &(t, curve_df, cf_stoch) in entries {
            pv.add(cf_stoch * compounding.spread_discount_factor(curve_df, t, oas)?)?;
        }
        pv.get_total()
    };
    let objective = |oas: f64| -> Result<f64> {
        let mut total = NeumaierAccumulator::new();
        for entries in &scenarios {
            total.add(path_pv(entries, oas)?)?;
        }
        Ok(total.get_total()? / path_count - target_pv)
    };

    let solver = BrentSolver::new(config.tolerance, 100)?;
    let oas = solver.solve(objective, 0.0, -0.95, 10.0, 0.05, 40)?;
    let residual = objective(oas)?;
    let currency_unit = 10_f64.powi(-i32::from(tranche.current_balance.currency().decimals()));
    let residual_tol = (target_pv.abs() * config.tolerance.max(1e-6)).max(currency_unit * 0.01);
    if !residual.is_finite() || residual.abs() > residual_tol {
        return Err(finstack_quant_core::Error::Validation(format!(
            "structured-credit OAS native-currency residual {residual} exceeds tolerance {residual_tol}"
        )));
    }

    // Per-scenario PVs at solved OAS for model price and Monte Carlo error.
    let path_pvs = scenarios
        .iter()
        .map(|entries| path_pv(entries, oas))
        .collect::<Result<Vec<f64>>>()?;
    let (mean_opt, var_opt) = mean_var(&path_pvs)?;
    let mean_pv = mean_opt.unwrap_or(0.0);
    let var = var_opt.unwrap_or(0.0);
    let model_price = quote.clean_price(mean_pv)?;
    let price_std_error = if num_paths > 1 && quote.notional > 0.0 {
        // Bessel-corrected standard error of the mean: sqrt(var / n).
        Some((var / path_count).sqrt() / quote.notional * 100.0)
    } else {
        None
    };

    let result = OasResult {
        oas,
        model_price,
        market_price: market_price_pct,
        num_paths,
        price_std_error,
    };
    super::super::finite::ensure_oas_finite(&result)?;
    Ok(result)
}

/// Monthly continuously-compounded forward rates from the discount curve
/// anchored at `as_of`, over `[as_of + m months, as_of + (m+1) months]` for
/// `m` in `0..num_months`.
fn monthly_forwards_from(
    curve: &DiscountCurve,
    as_of: Date,
    num_months: usize,
) -> Result<Vec<f64>> {
    let day_count = curve.day_count();
    let ctx = DayCountContext::default();
    (0..num_months)
        .map(|m| {
            let m0 = i32::try_from(m).map_err(|_| {
                finstack_quant_core::Error::Validation("OAS horizon overflows i32 months".into())
            })?;
            let m1 = m0.checked_add(1).ok_or_else(|| {
                finstack_quant_core::Error::Validation("OAS horizon overflows i32 months".into())
            })?;
            let d1 = as_of.add_months(m0)?;
            let d2 = as_of.add_months(m1)?;
            let tau = day_count.year_fraction(d1, d2, ctx)?;
            if tau <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(
                    "OAS forward interval must have positive year fraction".into(),
                ));
            }
            let df1 = curve.df_between_dates(as_of, d1)?;
            let df2 = curve.df_between_dates(as_of, d2)?;
            if df1 <= 0.0 || df2 <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(
                    "OAS forward discount factors must be positive".into(),
                ));
            }
            Ok((df1 / df2).ln() / tau)
        })
        .collect()
}

/// Simulate a monthly mean-zero Ornstein-Uhlenbeck deviation `x` (the stochastic
/// part of the Hull-White short rate), `x₀ = 0`. Exact OU discretization.
fn simulate_ou_deviation(
    kappa: f64,
    sigma: f64,
    num_months: usize,
    rng: &mut PhiloxRng,
) -> Result<Vec<f64>> {
    let dt = 1.0 / 12.0;
    let one_minus_exp_k = -(-kappa * dt).exp_m1();
    let vol = ou_transition_std_dev(kappa, sigma, dt)?;
    let mut deviation = Vec::with_capacity(num_months + 1);
    let mut x = 0.0;
    deviation.push(x);
    for _ in 0..num_months {
        let z = rng.next_std_normal()?;
        x = (x - one_minus_exp_k * x) + vol * z;
        deviation.push(x);
    }
    Ok(deviation)
}

/// Absolute Hull-White short-rate path, `r(t) = f(0,t) + alpha(t) + x(t)`.
///
/// The HW1F drift is
/// `alpha(t) = sigma^2/(2*kappa^2) * (1 - e^{-kappa*t})^2`; at the default
/// `kappa = 0.05`, `sigma = 0.01`, it is 31 bp at 10 years and 121 bp at
/// 30 years. See Brigo & Mercurio (2006), *Interest Rate Models*, §3.3.
/// Length matches `forwards`.
fn absolute_rate_path(
    forwards: &[f64],
    deviation: &[f64],
    kappa: f64,
    sigma: f64,
) -> Result<Vec<f64>> {
    forwards
        .iter()
        .enumerate()
        .map(|(m, f)| {
            let t = m as f64 / 12.0;
            Ok(f + hull_white_alpha(kappa, sigma, t)? + deviation.get(m).copied().unwrap_or(0.0))
        })
        .collect()
}

/// Hull-White deterministic drift `alpha(t) = sigma^2/(2*kappa^2)*(1-e^{-kappa t})^2`.
///
/// Reduces to the `kappa -> 0` limit `sigma^2 * t^2 / 2` (a driftless Ho-Lee
/// short rate), so a zero mean-reversion configuration stays finite rather than
/// dividing by zero.
fn hull_white_alpha(kappa: f64, sigma: f64, t: f64) -> Result<f64> {
    let exposure = sigma * hw_b(kappa, 0.0, t)?;
    Ok(0.5 * exposure * exposure)
}

/// Stochastic (OU) contribution to the discount factor at `month`:
/// `exp(-Δt · Σ_{m<month} x_m)`. The curve discount factor is applied
/// separately, so this is `1.0` when the deviation is identically zero.
fn ou_discount_factor(deviation: &[f64], month: usize) -> f64 {
    let dt = 1.0 / 12.0;
    let last = month.min(deviation.len());
    let acc: f64 = deviation[..last].iter().map(|x| -x * dt).sum();
    acc.exp()
}

/// Per-month Hull-White convexity adjustments `exp(-½·Var(∫_{s}^{t} x ds))`
/// for the discretised integrated OU deviation starting at `settle_month`.
///
/// `adj[k]` corresponds to a cashflow `k` months past `settle_month` (whose
/// stochastic discount factor uses `W_{s,s+k} = Σ_{s≤j<s+k} x_j`, the
/// left-Riemann sum `Δt·W ≈ ∫x`). Because `Δt·W` is exactly Gaussian,
/// multiplying `exp(-Δt·W)` by `exp(-½·Var(Δt·W))` makes its expectation
/// exactly `1`, removing the Jensen/convexity bias so the model is
/// martingale-consistent (the average stochastic discount factor reproduces
/// the forward curve discount factor from settlement).
///
/// The variance recursion first advances `Var(x_m)` from `0` to `settle_month`,
/// then tracks `Var(x_m)`, `Cov(W_{s,m}, x_m)` and `Var(W_{s,m})` along the
/// exact OU step `x_{m+1} = a·x_m + b·z_m` (`a = e^{-κΔt}`, `b` the exact OU
/// step volatility), so it is exact for the discretised process and needs no
/// closed-form integral. Returns `num_months.saturating_sub(settle_month) + 1`
/// factors (`k = 0..=span`); every factor is `1.0` at zero volatility.
///
/// # References
/// - Brigo & Mercurio (2006), *Interest Rate Models — Theory and Practice*,
///   §3.3 (Hull-White bond reconstitution / convexity). `docs/REFERENCES.md#brigo-mercurio-2006-interest-rate-models`
fn ou_integral_convexity_adjustments(
    kappa: f64,
    sigma: f64,
    settle_month: usize,
    num_months: usize,
) -> Result<Vec<f64>> {
    let dt = 1.0 / 12.0;
    let a = (-kappa * dt).exp();
    let b = ou_transition_std_dev(kappa, sigma, dt)?;

    let mut var_x = 0.0_f64;
    for _ in 0..settle_month {
        var_x = a * a * var_x + b * b;
    }

    let span = num_months.saturating_sub(settle_month);
    let mut adj = Vec::with_capacity(span + 1);
    let (mut cov_wx, mut var_w) = (0.0_f64, 0.0_f64);
    for _ in 0..=span {
        adj.push((-0.5 * dt * dt * var_w).exp());
        // Advance to the next month: W_{m+1} = W_m + x_m, x_{m+1} = a·x_m + b·z.
        let new_var_w = var_w + 2.0 * cov_wx + var_x;
        let new_cov_wx = a * (cov_wx + var_x);
        let new_var_x = a * a * var_x + b * b;
        var_w = new_var_w;
        cov_wx = new_cov_wx;
        var_x = new_var_x;
    }
    Ok(adj)
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::math::interp::InterpStyle;
    use time::Month;

    /// A steep curve separates the one-month forward from the average zero rate.
    fn steep_curve() -> DiscountCurve {
        DiscountCurve::builder("USD-STEEP")
            .base_date(Date::from_calendar_date(2024, Month::January, 1).expect("date"))
            .knots([(0.0, 1.0), (1.0, 0.97), (5.0, 0.80), (10.0, 0.58)])
            .interp(InterpStyle::LogLinear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve")
    }

    /// The prepayment multiplier `exp(-beta * (r - base_rate))` starts at one.
    #[test]
    fn rate_path_starts_at_the_reference_rate() {
        let curve = steep_curve();
        let as_of = Date::from_calendar_date(2024, Month::January, 1).expect("date");
        let forwards = monthly_forwards_from(&curve, as_of, 12).expect("monthly forwards");
        // Zero vol: the path is the forward curve plus a zero drift.
        let path = absolute_rate_path(&forwards, &[0.0; 12], 0.05, 0.0).unwrap();
        // First segment is log-linear with a one-year discount factor of 0.97.
        let base_rate = 0.030_459_207_484_708_574;

        assert!(
            (path[0] - base_rate).abs() < 1e-12,
            "at t=0 the rate path {} must equal the reference rate {base_rate}, \
             so the prepayment multiplier is exactly 1",
            path[0]
        );
    }

    #[test]
    fn monthly_forwards_from_anchors_at_as_of_not_curve_base() {
        let curve = steep_curve(); // base_date = 2024-01-01, knots 1y=0.97, 5y=0.80
        let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
        let forwards = monthly_forwards_from(&curve, as_of, 1).expect("monthly forwards");
        let end = as_of.add_months(1).expect("add month");
        let tau = curve
            .day_count()
            .year_fraction(as_of, end, DayCountContext::default())
            .expect("tau");
        let df_end = curve.df_between_dates(as_of, end).expect("df");
        let expected = (-df_end.ln()) / tau;
        assert!(
            (forwards[0] - expected).abs() < 1e-12,
            "forward {0} must anchor at as_of ({expected}), not curve base",
            forwards[0]
        );
        // Curve's 0..1m forward is ~3.05%, whereas 1y..13m forward is ~4.82%.
        assert!(
            (forwards[0] - 0.030_459_207_484_708_574).abs() > 0.01,
            "anchored forward must differ from curve t=0 forward, got {}",
            forwards[0]
        );
    }

    #[test]
    fn oas_config_rejects_zero_paths_and_invalid_parameters() {
        let zero_paths = OasConfig {
            num_paths: 0,
            ..OasConfig::default()
        };
        assert!(zero_paths.validate().is_err());

        let neg_tol = OasConfig {
            tolerance: 0.0,
            ..OasConfig::default()
        };
        assert!(neg_tol.validate().is_err());

        let neg_vol = OasConfig {
            hw1f_sigma: -0.01,
            ..OasConfig::default()
        };
        assert!(neg_vol.validate().is_err());
    }

    #[test]
    fn oas_future_settlement_uses_valuation_origin_bridge() {
        let mut deal = crate::structured_credit::StructuredCredit::example().expect("deal");
        let as_of = deal.closing_date;
        let settlement = as_of.add_months(1).expect("settlement");
        deal.quote_settlement_date = Some(settlement);
        let curve = DiscountCurve::flat(
            deal.discount_curve_id.as_str(),
            as_of,
            0.04,
            finstack_quant_core::dates::DayCount::Act365F,
        )
        .expect("curve");
        let market = MarketContext::new().insert(curve).expect("market");
        let cfg = OasConfig {
            num_paths: 4,
            stochastic_rates: false,
            stochastic_credit: false,
            ..OasConfig::default()
        };
        let res = super::tranche_oas(
            &deal,
            deal.tranches.tranches[0].id.as_str(),
            &market,
            as_of,
            100.0,
            &cfg,
        )
        .expect("future-settlement deterministic OAS");
        assert!((res.model_price - 100.0).abs() < 1e-4);
        assert!(res.oas.is_finite());
        assert_eq!(res.price_std_error, None);
    }

    /// The rate path includes the Hull-White drift in closed form.
    ///
    /// `alpha(t) = sigma^2/(2*kappa^2) * (1 - e^{-kappa t})^2` (Brigo &
    /// Mercurio 2006, section 3.3), approximately 31 bp at 10 years under the
    /// default `kappa = 0.05`, `sigma = 0.01`.
    #[test]
    fn rate_path_carries_the_hull_white_drift() {
        const KAPPA: f64 = 0.05;
        const SIGMA: f64 = 0.01;

        // Offline Hull–White closed form at 10y, decimal rates. The path
        // must add the drift to the 3% forward even for a zero OU draw.
        let alpha = hull_white_alpha(KAPPA, SIGMA, 10.0).unwrap();
        assert!((alpha - 0.003_096_362_434_923_509_6).abs() < 1e-15);
        let forwards = vec![0.03_f64; 121];
        let with_drift = absolute_rate_path(&forwards, &[0.0; 121], KAPPA, SIGMA).unwrap();
        let without_drift = absolute_rate_path(&forwards, &[0.0; 121], KAPPA, 0.0).unwrap();
        assert!((with_drift[120] - 0.033_096_362_434_923_51).abs() < 1e-15);
        assert!((without_drift[120] - 0.03).abs() < 1e-15);

        // Zero volatility means no drift, at any horizon.
        assert!(
            hull_white_alpha(KAPPA, 0.0, 30.0).unwrap().abs() < 1e-15,
            "sigma = 0 must give zero drift"
        );
        // And kappa -> 0 must stay finite (the Ho-Lee limit sigma^2 t^2 / 2).
        let ho_lee = hull_white_alpha(0.0, SIGMA, 10.0).unwrap();
        assert!(
            (ho_lee - 0.005).abs() < 1e-12,
            "the kappa -> 0 limit must be sigma^2 t^2 / 2, got {ho_lee}"
        );
    }

    /// Independent monthly Gaussian MGF values. Discounting the integrated
    /// OU innovations requires the reciprocal of their exponential moment,
    /// evaluated offline from the geometric loadings on each innovation.
    #[test]
    fn convexity_adjustment_matches_gaussian_martingale_correction() {
        let adj = ou_integral_convexity_adjustments(0.05, 0.01, 0, 120).unwrap();
        for (month, expected) in [
            (12, 0.999_985_872_532_496_5),
            (60, 0.998_307_511_769_400_1),
            (120, 0.988_546_182_864_284_5),
        ] {
            assert!((adj[month] - expected).abs() < 1e-14, "month {month}");
        }
        // A constant 2% deviation for ten years discounts by exp(-0.20).
        let discount = ou_discount_factor(&[0.02; 120], 120);
        assert!((discount - 0.818_730_753_077_981_8).abs() < 1e-14);
    }

    /// Forward-settlement (`settle_month = 6`) convexity factors match an
    /// independent discrete OU covariance-matrix MGF calculation.
    #[test]
    fn forward_settlement_convexity_matches_gaussian_mgf_and_martingale() {
        let kappa = 0.05;
        let sigma = 0.01;
        let settle_month = 6;
        let num_months = 126;
        let adj =
            ou_integral_convexity_adjustments(kappa, sigma, settle_month, num_months).unwrap();
        for (rel_month, expected) in [
            (0, 1.0),
            (12, 0.999_962_575_458_762_1),
            (60, 0.997_829_185_477_368),
            (120, 0.987_048_270_789_452),
        ] {
            assert!(
                (adj[rel_month] - expected).abs() < 1e-14,
                "rel_month {rel_month}: got {}, expected {expected}",
                adj[rel_month]
            );
        }
        let rng = PhiloxRng::with_stream(54_321, 0);
        let n_paths = 20_000;
        for (rel_month, four_se) in [(12usize, 2.5e-4), (60, 1.9e-3), (120, 4.6e-3)] {
            let mut sum = 0.0;
            for p in 0..n_paths {
                let mut sub = rng.substream(p as u64);
                let dev = simulate_ou_deviation(kappa, sigma, num_months, &mut sub)
                    .expect("OU deviations");
                sum += ou_discount_factor(&dev[settle_month..], rel_month) * adj[rel_month];
            }
            let mean = sum / f64::from(n_paths);
            assert!(
                (mean - 1.0).abs() < four_se,
                "rel_month {rel_month}: mean forward stochastic DF {mean} is not a martingale"
            );
        }
    }

    /// With the convexity correction, the Monte-Carlo mean of the stochastic
    /// discount factor times its adjustment is 1, so the average stochastic
    /// discount factor reproduces the curve discount factor. Seed 12,345,
    /// 20,000 paths, kappa 5%, sigma 1%.
    ///
    /// The adjusted factor is lognormal with mean 1 and log-variance
    /// `-2 ln(adj)`, so one path has standard deviation
    /// `sqrt(1 / adj^2 - 1)`: 0.005316, 0.05824 and 0.1527 at months 12, 60
    /// and 120 for the adjustments pinned above. Dividing by sqrt(20,000)
    /// gives standard errors of 3.76e-5, 4.12e-4 and 1.080e-3. Each bound is
    /// four standard errors.
    #[test]
    fn convexity_adjustment_makes_discount_factor_a_martingale() {
        let kappa = 0.05;
        let sigma = 0.01;
        let num_months = 120;
        let adj = ou_integral_convexity_adjustments(kappa, sigma, 0, num_months).unwrap();
        let rng = PhiloxRng::with_stream(12_345, 0);
        let n_paths = 20_000;
        for (month, four_standard_errors) in [(12usize, 1.51e-4), (60, 1.65e-3), (120, 4.32e-3)] {
            let mut sum = 0.0;
            for p in 0..n_paths {
                let mut sub = rng.substream(p as u64);
                let dev = simulate_ou_deviation(kappa, sigma, num_months, &mut sub)
                    .expect("OU deviations");
                sum += ou_discount_factor(&dev, month) * adj[month];
            }
            let mean = sum / f64::from(n_paths);
            assert!(
                (mean - 1.0).abs() < four_standard_errors,
                "month {month}: mean stochastic DF {mean} is not a martingale (expected ~1)"
            );
        }
    }

    /// At zero volatility every adjustment is exactly the identity.
    #[test]
    fn zero_vol_convexity_adjustment_is_identity() {
        let adj = ou_integral_convexity_adjustments(0.05, 0.0, 0, 24).unwrap();
        assert!(adj.iter().all(|&a| (a - 1.0).abs() < 1e-15));
    }

    /// The adjustment is non-increasing in the horizon (variance accumulates),
    /// and strictly below 1 once volatility is positive and time has elapsed.
    #[test]
    fn convexity_adjustment_decreases_with_horizon() {
        let adj = ou_integral_convexity_adjustments(0.05, 0.01, 0, 60).unwrap();
        for w in adj.windows(2) {
            assert!(w[1] <= w[0] + 1e-15, "adjustment must be non-increasing");
        }
        assert!(*adj.last().unwrap() < 1.0);
    }
    /// Every [`OasConfig`] field is mandatory, so a misspelled key previously
    /// surfaced as a confusing "missing field" naming the *correct* key rather
    /// than the typo the caller actually wrote. `deny_unknown_fields` makes the
    /// error name the offending key, and guards the silent-default hole that
    /// would open the moment any field gained `#[serde(default)]`.
    #[test]
    fn typo_in_oas_config_field_is_rejected_by_name() {
        let json = r#"{
            "num_path": 128,
            "stochastic_rates": false,
            "stochastic_credit": true,
            "hw1f_mean_reversion": 0.05,
            "hw1f_sigma": 0.01,
            "prepay_beta": 7.0,
            "credit_loading": 0.3,
            "seed": "42",
            "tolerance": 1e-7
        }"#;
        let err = serde_json::from_str::<OasConfig>(json)
            .expect_err("a misspelled num_paths must be rejected");
        let msg = err.to_string();
        assert!(
            msg.contains("num_path"),
            "the error must name the key the caller typed, not the one they meant; got: {msg}"
        );
    }

    #[test]
    fn oas_config_rejects_retired_hull_white_keys() {
        let mut value = serde_json::to_value(OasConfig::default()).expect("serializable");
        let object = value.as_object_mut().expect("object");
        object.remove("hw1f_mean_reversion");
        object.remove("hw1f_sigma");
        // schema-rejection-test
        object.insert("hw_kappa".into(), serde_json::json!(0.05));
        object.insert("hw_sigma".into(), serde_json::json!(0.01));
        let err = serde_json::from_value::<OasConfig>(value)
            .expect_err("retired Hull-White keys must be rejected");
        assert!(err.to_string().contains("hw_"), "{err}");
    }

    /// The fully specified config must still parse, so strictness has not made
    /// any legitimate field unreachable.
    #[test]
    fn well_formed_oas_config_still_parses() {
        let json = serde_json::to_string(&OasConfig::default()).expect("serializable");
        let cfg: OasConfig =
            serde_json::from_str(&json).expect("the default config must round-trip");
        assert_eq!(cfg.num_paths, OasConfig::default().num_paths);
    }
}

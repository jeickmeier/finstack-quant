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
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_models::monte_carlo::estimate::independent_estimator_stats;
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use finstack_quant_models::monte_carlo::traits::RandomStream;
use finstack_quant_models::rates::clock::model_time;
use finstack_quant_models::rates::hull_white::HullWhiteParams;
use finstack_quant_models::rates::hw1f::{FittedHullWhite, FittedHullWhiteStep};
use finstack_quant_valuations_core::instruments::Instrument;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Substream offset of the instrument-collateral process draws inside one
/// OAS scenario: scenario `p` uses `2p` for rates, `2p + 1` for credit and
/// `2p + OAS_INSTRUMENT_STREAM_OFFSET` for revolver processes, which never
/// collides for any `p` below the path cap.
const OAS_INSTRUMENT_STREAM_OFFSET: u64 = 1 << 40;

fn default_true() -> bool {
    true
}

fn default_bracket_low() -> f64 {
    -0.95
}

fn default_bracket_high() -> f64 {
    10.0
}

fn default_max_iterations() -> usize {
    100
}

/// Configuration for the structured-credit OAS calculation.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OasConfig {
    /// Number of independent Monte-Carlo estimator groups (must be at least 2
    /// when `stochastic_rates` or `stochastic_credit` is enabled; forced to 1
    /// when neither dimension is stochastic).
    pub num_paths: usize,
    /// Couple an exact fitted Hull-White 1-factor short-rate path (joint
    /// `(x(t), ∫x)` discounting + rate-dependent prepayment).
    pub stochastic_rates: bool,
    /// Couple a systematic stochastic-credit factor (correlated default/prepay stress).
    pub stochastic_credit: bool,
    /// Hull-White 1F mean reversion `κ >= 0`, per year.
    pub hw1f_mean_reversion: f64,
    /// Hull-White 1F short-rate volatility `σ >= 0`, absolute annual decimal
    /// (`0.01` = 100 bp).
    pub hw1f_sigma: f64,
    /// Rate-dependent prepayment sensitivity `β >= 0`.
    pub prepay_beta: f64,
    /// Credit factor loading for the lognormal default/prepayment shocks.
    pub credit_loading: f64,
    /// RNG seed (deterministic, reproducible results).
    #[serde(with = "finstack_quant_core::wire::seed")]
    #[schemars(with = "finstack_quant_core::wire::SeedWire")]
    pub seed: u64,
    /// Brent solver coordinate tolerance (positive finite decimal).
    pub tolerance: f64,
    /// Pair each independent group with its antithetic mirror (`2 × num_paths`
    /// physical trajectories when stochastic). Defaults to `true`.
    #[serde(default = "default_true")]
    pub antithetic: bool,
    /// Explicit lower bound of the finite spread bracket (annual decimal).
    #[serde(default = "default_bracket_low")]
    pub bracket_low: f64,
    /// Explicit upper bound of the finite spread bracket (annual decimal).
    #[serde(default = "default_bracket_high")]
    pub bracket_high: f64,
    /// Maximum Brent solver iterations (positive).
    #[serde(default = "default_max_iterations")]
    pub max_iterations: usize,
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
            tolerance: 1e-12,
            antithetic: true,
            bracket_low: default_bracket_low(),
            bracket_high: default_bracket_high(),
            max_iterations: default_max_iterations(),
        }
    }
}

impl OasConfig {
    /// Validate numerical bounds, solver bracket, and path count before
    /// running OAS pricing (Record 17 items 3, 5, 6).
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` when any parameter is non-finite or out of
    /// domain, `prepay_beta < 0`, a stochastic run has fewer than 2
    /// independent groups, the physical trajectory count exceeds 100,000, or
    /// the solver bracket/iteration budget is invalid.
    pub fn validate(&self) -> Result<()> {
        const MAX_OAS_PATHS: usize = 100_000;
        let stochastic = self.stochastic_rates || self.stochastic_credit;
        if self.num_paths == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "OAS num_paths must be at least 1".into(),
            ));
        }
        if stochastic && self.num_paths < 2 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "stochastic OAS requires at least 2 independent groups, got {}",
                self.num_paths
            )));
        }
        let physical = if stochastic {
            self.num_paths
                .checked_mul(if self.antithetic { 2 } else { 1 })
                .ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "OAS physical path count overflow".into(),
                    )
                })?
        } else {
            1
        };
        if physical > MAX_OAS_PATHS {
            return Err(finstack_quant_core::Error::Validation(format!(
                "OAS physical trajectory count {physical} exceeds the {MAX_OAS_PATHS} cap"
            )));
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
        if !self.prepay_beta.is_finite() || self.prepay_beta < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "OAS prepay_beta must be finite and non-negative, got {}",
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
        if !self.bracket_low.is_finite()
            || !self.bracket_high.is_finite()
            || self.bracket_low >= self.bracket_high
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "OAS solver bracket [{}, {}] must be finite with bracket_low < bracket_high",
                self.bracket_low, self.bracket_high
            )));
        }
        if self.max_iterations == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "OAS max_iterations must be positive".into(),
            ));
        }
        Ok(())
    }
}

/// Result of an OAS calculation.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OasResult {
    /// Option-adjusted spread (decimal; `0.01` = 100 bp) on the deal's
    /// `quote_compounding`, unless `model_config.oas_quote_compounding` is set.
    pub oas: f64,
    /// Model clean settlement price (% of the tranche's CURRENT balance, the
    /// factor-adjusted quote basis) at the solved OAS.
    pub model_price: f64,
    /// Target clean settlement price (% of current balance).
    pub market_price: f64,
    /// Number of independent estimator groups used (`1` for deterministic).
    pub num_paths: usize,
    /// Monte-Carlo standard error of the mean price (% of current balance)
    /// over independent estimator groups (averaging paired legs first), or
    /// `None` for deterministic runs or zero notional.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_std_error: Option<f64>,
    /// Native settlement-currency signed pricing residual (`model_dirty_pv − target_dirty_pv`).
    #[serde(default)]
    pub residual: f64,
    /// Total physical waterfall trajectories simulated (`2 × num_paths` when
    /// stochastic and antithetic, `num_paths` otherwise).
    #[serde(default)]
    pub physical_paths: usize,
    /// Whether antithetic pairing was active on stochastic trajectories.
    #[serde(default)]
    pub antithetic: bool,
    /// Effective spread compounding basis applied in the OAS fit.
    pub compounding: Compounding,
}

impl OasResult {
    /// Export the option-adjusted spread, settlement prices, residual and
    /// simulation provenance as one row.
    ///
    /// # Errors
    ///
    /// Returns an error if a path count cannot fit in an Arrow Int64 column.
    pub fn to_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let num_paths = i64::try_from(self.num_paths).map_err(|_| {
            finstack_quant_core::Error::Validation("num_paths overflows i64".into())
        })?;
        let physical_paths = i64::try_from(self.physical_paths).map_err(|_| {
            finstack_quant_core::Error::Validation("physical_paths overflows i64".into())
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
                TableColumn::new("residual", TableColumnData::Float64(vec![self.residual])),
                TableColumn::new(
                    "physical_paths",
                    TableColumnData::Int64(vec![physical_paths]),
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

    let day_count = disc.day_count();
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
    if stochastic {
        if deal.pool.assets.iter().any(|a| a.liquidation.is_some()) {
            return Err(finstack_quant_core::Error::Validation(
                "stochastic OAS does not support unresolved NPL workout timelines (Record 05 item 6)"
                    .into(),
            ));
        }
        if deal.pool.assets.iter().any(|a| {
            !a.defaulted
                && a.balloon
                    .is_some_and(|b| b.extension_prob > 0.0 || b.loss_prob > 0.0)
        }) {
            return Err(finstack_quant_core::Error::Validation(
                "stochastic OAS does not support unresolved modeled CMBS balloon splits (Record 06 item 7)"
                    .into(),
            ));
        }
        if deal.credit_model.card.is_some() {
            return Err(finstack_quant_core::Error::Validation(
                "stochastic OAS does not support active card master-trust portfolios (Record 07 item 7)"
                    .into(),
            ));
        }
    }

    let num_groups = if stochastic { config.num_paths } else { 1 };
    let antithetic = stochastic && config.antithetic;
    let physical_paths = if antithetic {
        num_groups * 2
    } else {
        num_groups
    };

    // Discount factor D(V, S) for future-settlement buyer bridge (Record 17 item 4).
    let settle_df_from_as_of = if quote.settlement == as_of {
        1.0
    } else {
        let df = disc.df_between_dates(as_of, quote.settlement)?;
        if !df.is_finite() || df <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "OAS future settlement requires positive D(as_of, settlement), got {df}"
            )));
        }
        df
    };

    // Build `(date, t, zero_rate, cf * path_df_settlement)` entries per scenario,
    // honoring `deal.include_same_day_cashflows` for same-day settlement cash
    // (at `t = 0` with unit spread multiplier when included).
    let build_entries = |cashflows: &[(Date, finstack_quant_core::money::Money)],
                         hw_path_dfs: Option<&BTreeMap<Date, f64>>|
     -> Result<Vec<(Date, f64, f64, f64)>> {
        let mut entries = Vec::with_capacity(cashflows.len());
        for (date, amount) in cashflows {
            if *date < quote.settlement
                || (!deal.include_same_day_cashflows && *date == quote.settlement)
            {
                continue;
            }
            let (t, zero_rate, curve_df) = if *date == quote.settlement {
                (0.0, 0.0, 1.0)
            } else {
                let t =
                    day_count.year_fraction(quote.settlement, *date, DayCountContext::default())?;
                let curve_df = disc.df_between_dates(quote.settlement, *date)?;
                if !curve_df.is_finite() || curve_df <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "OAS requires positive discount factor to {date}, got {curve_df}"
                    )));
                }
                (t, -curve_df.ln() / t, curve_df)
            };
            let path_df_settlement = match hw_path_dfs {
                Some(map) => {
                    let df_v_t = *map.get(date).ok_or_else(|| {
                        finstack_quant_core::Error::Validation(format!(
                            "OAS Hull-White grid missing exact node for cashflow date {date}"
                        ))
                    })?;
                    df_v_t / settle_df_from_as_of
                }
                None => curve_df,
            };
            entries.push((*date, t, zero_rate, amount.amount() * path_df_settlement));
        }
        Ok(entries)
    };

    // Cache `(date, t, zero_rate, CF * path_df_settlement)` per physical trajectory.
    let mut scenarios: Vec<Vec<(Date, f64, f64, f64)>> = Vec::with_capacity(physical_paths);

    if !stochastic {
        scenarios.push(build_entries(&base_cashflows.cashflows, None)?);
    } else {
        let rng = PhiloxRng::with_stream(config.seed, 0);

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
        let last_period_months = prepared
            .periods
            .last()
            .filter(|p| p.get_payment_date() > as_of)
            .map(|p| as_of.months_until(p.get_payment_date()))
            .transpose()?
            .unwrap_or(0) as usize;
        let num_months = num_months.max(last_period_months + 2);

        // Prepare exact joint `(x(t), ∫x)` Hull-White transitions on an event-aligned
        // ACT/365F grid covering valuation, settlement, monthly observation nodes,
        // and every scheduled/recovery cashflow date (Record 17 item 2).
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

        let hw_grid = if config.stochastic_rates {
            let mut dates = Vec::with_capacity(num_months + prepared.periods.len() + 4);
            dates.push(as_of);
            if quote.settlement > as_of {
                dates.push(quote.settlement);
            }
            for m in 1..=num_months {
                let m_i32 = i32::try_from(m).map_err(|_| {
                    finstack_quant_core::Error::Validation(
                        "OAS horizon overflows i32 months".into(),
                    )
                })?;
                dates.push(as_of.add_months(m_i32)?);
            }
            for period in &prepared.periods {
                let pd = period.get_payment_date();
                if pd > as_of {
                    dates.push(pd);
                }
            }
            for &(d, _) in &base_cashflows.cashflows {
                if d > as_of {
                    dates.push(d);
                }
            }
            let recovery_lag = resolved.credit_model.recovery_spec.get_lag_months();
            if recovery_lag > 0 {
                let lag_i32 = i32::try_from(recovery_lag).map_err(|_| {
                    finstack_quant_core::Error::Validation("recovery lag overflows i32".into())
                })?;
                for period in &prepared.periods {
                    let tail_date = period.get_payment_date().add_months(lag_i32)?;
                    if tail_date > as_of {
                        dates.push(tail_date);
                    }
                }
            }
            dates.sort_unstable();
            dates.dedup();
            Some(prepare_exact_hw_grid(
                disc.as_ref(),
                as_of,
                config.hw1f_mean_reversion,
                config.hw1f_sigma,
                &dates,
                num_months,
            )?)
        } else {
            None
        };

        for path_idx in 0..physical_paths {
            let pair_id = if antithetic { path_idx / 2 } else { path_idx };
            let negate = antithetic && path_idx % 2 == 1;

            let (rate_path, rate_shift_path, hw_path_dfs) = if let Some(grid) = &hw_grid {
                let mut sub = rng.substream(2 * pair_id as u64);
                let sim = simulate_exact_hw_path(
                    grid,
                    forwards.as_deref().unwrap_or(&[]),
                    &mut sub,
                    negate,
                )?;
                (
                    Some(sim.monthly_rates),
                    Some(sim.monthly_shifts),
                    Some(sim.dfs_by_date),
                )
            } else {
                (None, None, None)
            };

            let credit_z = if config.stochastic_credit {
                let mut sub = rng.substream(2 * pair_id as u64 + 1);
                let z = sub.next_std_normal()?;
                Some(if negate { -z } else { z })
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
                    let mut source = InstrumentPathFlowSource::new(
                        schedules,
                        modulation,
                        None,
                        asset_correlation,
                        rng.substream(2 * pair_id as u64 + OAS_INSTRUMENT_STREAM_OFFSET),
                        negate,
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

            // If a dynamic recovery date fell outside our prebuilt grid, extend
            // deterministically? No — Rec 17 item 2 prohibits horizon fallback;
            // build_entries errors cleanly if any cashflow date is missing.
            scenarios.push(build_entries(cashflows, hw_path_dfs.as_ref())?);
        }
    }

    // Validate nonnegative mean discounted cash coefficients at positive spread
    // times and dirty target above same-day cash before Brent (Record 17 item 5).
    let path_count = physical_paths as f64;
    let mut mean_by_date: BTreeMap<Date, (f64, f64, f64)> = BTreeMap::new();
    for entries in &scenarios {
        for &(date, t, zero_rate, cf_disc) in entries {
            let entry = mean_by_date.entry(date).or_insert((t, zero_rate, 0.0));
            entry.2 += cf_disc / path_count;
        }
    }
    let mut same_day_mean = 0.0;
    let mut has_positive_future = false;
    for (&date, &(t, _, mean_cf)) in &mean_by_date {
        if t == 0.0 {
            same_day_mean += mean_cf;
        } else {
            if !mean_cf.is_finite() || mean_cf < -1e-12 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "OAS requires nonnegative mean discounted cash coefficients at positive spread times; got {mean_cf} on {date}"
                )));
            }
            if mean_cf > 0.0 {
                has_positive_future = true;
            }
        }
    }
    if !has_positive_future {
        return Err(finstack_quant_core::Error::Validation(
            "OAS requires at least one strictly positive mean discounted future cashflow".into(),
        ));
    }
    if target_pv <= same_day_mean {
        return Err(finstack_quant_core::Error::Validation(format!(
            "OAS dirty target ({target_pv}) must exceed mean same-day settlement cash ({same_day_mean})"
        )));
    }

    let path_pv = |entries: &[(Date, f64, f64, f64)], oas: f64| -> Result<f64> {
        let mut pv = NeumaierAccumulator::new();
        for &(_, t, zero_rate, cf_disc) in entries {
            let mult = if t == 0.0 {
                1.0
            } else {
                (-compounding.continuous_spread_shift(zero_rate, oas)? * t).exp()
            };
            pv.add(cf_disc * mult)?;
        }
        pv.get_total()
    };
    let objective = |oas: f64| -> Result<f64> {
        let mut total = NeumaierAccumulator::new();
        for &(t, zero_rate, mean_cf) in mean_by_date.values() {
            let mult = if t == 0.0 {
                1.0
            } else {
                (-compounding.continuous_spread_shift(zero_rate, oas)? * t).exp()
            };
            total.add(mean_cf * mult)?;
        }
        Ok(total.get_total()? - target_pv)
    };

    // Explicit finite bracket with no hidden widening (Record 17 item 5).
    let solver = BrentSolver::new(config.tolerance, config.max_iterations)?;
    let oas = solver
        .solve_in_bracket(objective, config.bracket_low, config.bracket_high)
        .map_err(|e| {
            finstack_quant_core::Error::Validation(format!(
                "structured-credit OAS solver failed to converge in [{}, {}]: {e}",
                config.bracket_low, config.bracket_high
            ))
        })?;
    let residual = objective(oas)?;
    let currency_unit = 10_f64.powi(-i32::from(tranche.current_balance.currency().decimals()));
    let residual_tol = (target_pv.abs() * config.tolerance.max(1e-6)).max(currency_unit * 0.01);
    if !residual.is_finite() || residual.abs() > residual_tol {
        return Err(finstack_quant_core::Error::Validation(format!(
            "structured-credit OAS native-currency residual {residual} exceeds tolerance {residual_tol}"
        )));
    }

    // Per-trajectory PVs at solved OAS for model price and independent-group SE.
    let path_pvs = scenarios
        .iter()
        .map(|entries| path_pv(entries, oas))
        .collect::<Result<Vec<f64>>>()?;
    let (mean_pv, price_std_error) = if stochastic && quote.notional > 0.0 {
        let stats = independent_estimator_stats(&path_pvs, antithetic)?;
        let mean = stats.get_mean()?.unwrap_or(0.0);
        let se = stats
            .get_stderr()?
            .map(|se_currency| se_currency / quote.notional * 100.0);
        (mean, se)
    } else {
        (path_pvs.first().copied().unwrap_or(0.0), None)
    };
    let model_price = quote.clean_price(mean_pv)?;

    let result = OasResult {
        oas,
        model_price,
        market_price: market_price_pct,
        num_paths: num_groups,
        price_std_error,
        residual,
        physical_paths,
        antithetic,
        compounding,
    };
    super::super::finite::ensure_oas_finite(&result)?;
    Ok(result)
}

/// Prepared exact Hull-White transition grid on the ACT/365F clock.
struct ExactHwGrid {
    dates: Vec<Date>,
    steps: Vec<FittedHullWhiteStep>,
    initial_rate: f64,
    monthly_node_indices: Vec<usize>,
}

struct ExactHwPath {
    monthly_rates: Vec<f64>,
    monthly_shifts: Vec<f64>,
    dfs_by_date: BTreeMap<Date, f64>,
}

fn prepare_exact_hw_grid(
    curve: &DiscountCurve,
    as_of: Date,
    kappa: f64,
    sigma: f64,
    dates: &[Date],
    num_months: usize,
) -> Result<ExactHwGrid> {
    let times: Vec<f64> = dates.iter().map(|&d| model_time(as_of, d)).collect();
    let grid = TimeGrid::from_times(times)?;
    let params = HullWhiteParams::constant(kappa, sigma)?;
    let curve_arc: Arc<dyn Discounting> = Arc::new(curve.clone());
    let fitted = FittedHullWhite::new(params, curve_arc, as_of)?;
    let initial_rate = fitted.get_initial_rate()?;
    let steps = fitted.prepare_grid(&grid)?;
    let mut monthly_node_indices = Vec::with_capacity(num_months);
    for m in 0..num_months {
        let target = if m == 0 {
            as_of
        } else {
            as_of.add_months(i32::try_from(m).map_err(|_| {
                finstack_quant_core::Error::Validation("OAS horizon overflows i32 months".into())
            })?)?
        };
        let idx = dates.binary_search(&target).map_err(|_| {
            finstack_quant_core::Error::Internal(format!(
                "exact Hull-White grid missing monthly node {target}"
            ))
        })?;
        monthly_node_indices.push(idx);
    }
    Ok(ExactHwGrid {
        dates: dates.to_vec(),
        steps,
        initial_rate,
        monthly_node_indices,
    })
}

fn simulate_exact_hw_path(
    grid: &ExactHwGrid,
    _forwards: &[f64],
    rng: &mut PhiloxRng,
    negate: bool,
) -> Result<ExactHwPath> {
    let mut centered_state = 0.0_f64;
    let mut log_bank = 0.0_f64;
    let mut node_rates = Vec::with_capacity(grid.dates.len());
    let mut node_shifts = Vec::with_capacity(grid.dates.len());
    let mut dfs_by_date = BTreeMap::new();
    node_rates.push(grid.initial_rate);
    node_shifts.push(0.0);
    dfs_by_date.insert(grid.dates[0], 1.0);

    for (idx, step) in grid.steps.iter().enumerate() {
        let mut z_state = rng.next_std_normal()?;
        let mut z_bank = rng.next_std_normal()?;
        if negate {
            z_state = -z_state;
            z_bank = -z_bank;
        }
        let (next_state, log_bank_inc) = step.advance(centered_state, z_state, z_bank)?;
        centered_state = next_state;
        log_bank += log_bank_inc;
        node_rates.push(step.short_rate(centered_state));
        node_shifts.push(centered_state);
        dfs_by_date.insert(grid.dates[idx + 1], (-log_bank).exp());
    }

    let mut monthly_rates = Vec::with_capacity(grid.monthly_node_indices.len());
    let mut monthly_shifts = Vec::with_capacity(grid.monthly_node_indices.len());
    for &node_idx in &grid.monthly_node_indices {
        monthly_rates.push(node_rates[node_idx]);
        monthly_shifts.push(node_shifts[node_idx]);
    }

    Ok(ExactHwPath {
        monthly_rates,
        monthly_shifts,
        dfs_by_date,
    })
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

    /// Zero-volatility exact Hull-White grid reproduces curve discount factors
    /// identically at every node (Record 17 item 2).
    #[test]
    fn exact_hw1f_zero_vol_reproduces_curve_discount_factors() {
        let curve = steep_curve();
        let as_of = Date::from_calendar_date(2024, Month::January, 1).expect("date");
        let dates = vec![
            as_of,
            as_of.add_months(12).expect("1y"),
            as_of.add_months(60).expect("5y"),
            as_of.add_months(120).expect("10y"),
        ];
        let grid = prepare_exact_hw_grid(&curve, as_of, 0.05, 0.0, &dates, 1).expect("grid");
        let forwards = monthly_forwards_from(&curve, as_of, 1).expect("forwards");
        let mut rng = PhiloxRng::with_stream(42, 0);
        let path = simulate_exact_hw_path(&grid, &forwards, &mut rng, false).expect("path");
        // Offline 60-digit Python Decimal log-linear ACT/365F discount factors
        // on `steep_curve()` at 0d, 366d (2024 leap year), 1827d, and 3653d.
        let expected_dfs = [
            1.0_f64,
            0.969_871_992_136_515_2_f64,
            0.799_718_113_346_220_4_f64,
            0.579_693_475_269_614_2_f64,
        ];
        for (&date, &expected_df) in dates.iter().zip(&expected_dfs) {
            let sim_df = *path.dfs_by_date.get(&date).expect("node df");
            assert!(
                (sim_df - expected_df).abs() < 1e-12,
                "date {date}: sim_df={sim_df} vs expected={expected_df}"
            );
        }
    }

    #[test]
    fn monthly_forwards_from_anchors_at_as_of_not_curve_base() {
        let curve = steep_curve(); // base_date = 2024-01-01, knots 1y=0.97, 5y=0.80
        let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
        let forwards = monthly_forwards_from(&curve, as_of, 1).expect("monthly forwards");
        // Both as_of (2025-01-01, t = 366/365) and end (2025-02-01, t = 397/365) lie
        // inside the log-linear ACT/365F [1y=0.97, 5y=0.80] segment, so the exact
        // continuous forward rate is -ln(0.80 / 0.97) / 4.0.
        let expected = 0.048_171_085_957_375_3_f64;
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

    /// Exact joint `(x(t), ∫x)` Hull-White simulation preserves the
    /// risk-neutral martingale property `E[exp(-∫r)] = P(0, T)` on both spot
    /// and forward-settlement horizons without separate discrete convexity
    /// corrections (Record 17 item 2).
    #[test]
    fn exact_hw1f_martingale_matches_curve_discount_factors() {
        let curve = steep_curve();
        let as_of = Date::from_calendar_date(2024, Month::January, 1).expect("date");
        let dates = vec![
            as_of,
            as_of.add_months(12).expect("1y"),
            as_of.add_months(60).expect("5y"),
            as_of.add_months(120).expect("10y"),
        ];
        let grid = prepare_exact_hw_grid(&curve, as_of, 0.05, 0.01, &dates, 1).expect("grid");
        let forwards = monthly_forwards_from(&curve, as_of, 1).expect("forwards");
        let rng = PhiloxRng::with_stream(12_345, 0);
        let n_groups = 2_000usize;
        let mut sums = [0.0_f64; 4];
        for g in 0..n_groups {
            let mut sub_pos = rng.substream(g as u64);
            let mut sub_neg = rng.substream(g as u64);
            let p_pos = simulate_exact_hw_path(&grid, &forwards, &mut sub_pos, false).expect("pos");
            let p_neg = simulate_exact_hw_path(&grid, &forwards, &mut sub_neg, true).expect("neg");
            for (i, &date) in dates.iter().enumerate() {
                let d_pos = *p_pos.dfs_by_date.get(&date).expect("pos df");
                let d_neg = *p_neg.dfs_by_date.get(&date).expect("neg df");
                sums[i] += 0.5 * (d_pos + d_neg);
            }
        }
        // Offline 60-digit Python Decimal log-linear ACT/365F discount factors
        // on `steep_curve()` at 0d, 366d (2024 leap year), 1827d, and 3653d.
        let expected_dfs = [
            1.0_f64,
            0.969_871_992_136_515_2_f64,
            0.799_718_113_346_220_4_f64,
            0.579_693_475_269_614_2_f64,
        ];
        for (i, (&date, &expected)) in dates.iter().zip(&expected_dfs).enumerate() {
            let mean = sums[i] / (n_groups as f64);
            assert!(
                (mean - expected).abs() < 2e-3,
                "date {date}: MC mean {mean} vs curve {expected}"
            );
        }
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

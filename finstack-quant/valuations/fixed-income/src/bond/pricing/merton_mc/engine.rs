use super::{MertonMcResult, MertonMcRun, PathStatistics};
use crate::bond::pricing::time_basis::{BondModelSchedule, merton_grid};
use crate::{BarrierCrossing, MertonMcConfig, PikMode};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::math::random::{Pcg64Rng, path_stream};
use finstack_quant_core::math::stats::{self, exact};
use finstack_quant_core::math::{Compounding, MAX_WORKSPACE_BYTES};
use finstack_quant_core::money::Money;
use finstack_quant_models::credit::{AssetDynamics, MertonBarrierType};
use finstack_quant_models::credit::{
    CreditState, CreditStateInput, CreditStateVariable, MertonModel, ToggleExerciseModel,
};
use finstack_quant_models::{
    capture::{
        CaptureBudget, CapturedCashflow, CapturedPath, PathRecorder, PathRequest, PricingEvent,
    },
    monte_carlo::estimate::independent_estimator_stats,
    monte_carlo::results::RunMetadata,
};
use smallvec::SmallVec;

/// Reserved PCG logical stream start offsets keeping contractual pricing,
/// trial calibration, and out-of-sample cash validation strictly disjoint
/// under one root seed (VALUATIONS-BONDS-09 §5).
pub(crate) const MERTON_PRICING_STREAM_OFFSET: u64 = 0;
pub(crate) const MERTON_CALIBRATION_STREAM_OFFSET: u64 = 10_000_000;
pub(crate) const MERTON_VALIDATION_STREAM_OFFSET: u64 = 20_000_000;

/// Simulation stage options for stream separation and settlement buyer-claim
/// valuation `J(θ)` (VALUATIONS-BONDS-09 §3 & §5).
#[derive(Debug, Clone, Default)]
pub(crate) struct MertonSimOptions<'a> {
    /// Reserved PCG base stream offset (`0`, `10_000_000`, or `20_000_000`).
    pub(crate) stream_offset: u64,
    /// Optional ACT/365F settlement cutoff time `t_S > 0` for buyer-claim
    /// valuation `J(θ)`. Defaults occurring at `t <= t_S` belong to the
    /// `as_of` holder rather than the settlement buyer.
    pub(crate) buyer_claim_cutoff_time: Option<f64>,
    /// Optional per-coupon mask aligned with `terms.coupons`: `true` marks a
    /// coupon retained by the `as_of` holder (paid on/before settlement or
    /// detached ex-coupon) and excluded from the buyer claim `J(θ)`.
    pub(crate) detached_coupon_mask: Option<&'a [bool]>,
}

/// Maximum concurrent worker blocks/draw buffers admitted by the Merton MC engine.
///
/// Chunking base paths into at most this many blocks keeps both the upfront
/// storage budget and peak transient buffer memory independent of host core count.
const MAX_LOGICAL_WORKERS: usize = 32;

fn workspace_bytes(
    n_base: usize,
    outcome_size: usize,
    leg_count: usize,
    shared: usize,
    per_worker: usize,
) -> u128 {
    let workers = n_base.min(MAX_LOGICAL_WORKERS);
    n_base as u128 * outcome_size as u128
        + (leg_count as u128 + shared as u128 + workers as u128 * per_worker as u128)
            * size_of::<f64>() as u128
}

#[derive(Default)]
struct LegOutcome {
    pv: f64,
    defaulted_at: Option<f64>,
    recovery_rate: f64,
    survived: bool,
    terminal_notional: f64,
    pik_elections: usize,
    coupon_periods: usize,
}

struct DefaultEvent {
    step_index: usize,
    t: f64,
    v: f64,
    n_current: f64,
    barrier_level: f64,
    event_kind: &'static str,
}

struct MertonSimEnv<'a> {
    terms: &'a MertonBondTerms<'a>,
    config: &'a MertonMcConfig,
    run: &'a MertonMcRun,
    discount_rate: f64,
    mu: f64,
    sigma: f64,
    debt_barrier: f64,
    first_passage: bool,
    bridge_active: bool,
    total_steps: usize,
    grid: &'a finstack_quant_core::math::time_grid::TimeGrid,
    first_passage_barriers: &'a [f64],
    signs: &'a [f64],
    layout: Option<&'a MertonLayout>,
    logistic_coupons: &'a [usize],
    buyer_claim_cutoff_time: Option<f64>,
    detached_coupon_mask: Option<&'a [bool]>,
}

struct AggregatedOutcomes {
    path_pvs: Vec<f64>,
    total_defaults: usize,
    total_default_time: f64,
    total_terminal_notional: f64,
    total_recovery_rate: f64,
    total_pik_elections: usize,
    total_coupon_periods: usize,
    surviving_paths: usize,
}

/// Upper bounds for one leg. Only coupon dates produce intermediate
/// emissions, even on a much finer first-passage simulation grid.
struct MertonLayout {
    knots: usize,
    dates: usize,
    events: usize,
    payments: usize,
    discounts: usize,
}

impl MertonLayout {
    fn new(
        request: &PathRequest,
        terms: &MertonBondTerms<'_>,
        config: &MertonMcConfig,
        knots: usize,
    ) -> Self {
        let dated = terms.calendar.is_some();
        // One final redemption or default. A split coupon has two events
        // but a single cash payment. A toggle can choose cash or PIK.
        let mut events = usize::from(request.events);
        let mut payments = usize::from(request.cashflows);
        if request.events || request.cashflows {
            for &(time, _, _) in &terms.coupons {
                let mode = config.pik_schedule.mode_at_validated(time);
                if request.events {
                    events += 1 + usize::from(matches!(mode, PikMode::Split { .. }));
                }
                if request.cashflows && !matches!(mode, PikMode::Pik) {
                    payments += 1;
                }
            }
        }
        Self {
            knots,
            dates: if dated && (request.states || request.payoffs) {
                knots
            } else {
                0
            },
            events,
            payments,
            discounts: if dated { payments } else { 0 },
        }
    }

    fn reserve(&self, recorder: &PathRecorder, path: &mut CapturedPath) -> Result<()> {
        // Charge the longest emitted label for every owned event or payment
        // string and both possible economic outcomes before growing any buffer.
        let label = "bridge_default".len();
        let outcomes =
            CaptureBudget::outcome_bytes(2, "terminal_notional".len() + "default_time".len());
        let extra = self
            .dates
            .saturating_mul(size_of::<Option<Date>>())
            .saturating_add(
                self.events
                    .saturating_mul(size_of::<PricingEvent>() + label),
            )
            .saturating_add(
                self.payments
                    .saturating_mul(size_of::<CapturedCashflow>() + label),
            )
            .saturating_add(self.discounts.saturating_mul(size_of::<(Date, f64)>()))
            .saturating_add(outcomes);
        recorder.reserve_points(path, self.knots, extra)?;
        let allocation = |_| {
            finstack_quant_core::Error::Validation(
                "Unable to reserve Merton path diagnostics".into(),
            )
        };
        path.dates
            .try_reserve_exact(self.dates)
            .map_err(allocation)?;
        path.events
            .try_reserve_exact(self.events)
            .map_err(allocation)?;
        path.cashflows
            .try_reserve_exact(self.payments)
            .map_err(allocation)?;
        if self.discounts != 0 {
            path.bank_discounts
                .get_or_insert_default()
                .try_reserve_exact(self.discounts)
                .map_err(allocation)?;
        }
        Ok(())
    }
}

/// A single selected leg, emitted on the pricing thread in simulation order.
struct MertonTrace<'a> {
    recorder: &'a mut PathRecorder,
    path: CapturedPath,
    failed: bool,
    calendar: Option<(Date, &'a BondModelSchedule)>,
}
impl MertonTrace<'_> {
    // Keep contractual dates only at their exact pricing knots. An off-coupon
    // first-passage recovery is dated on the model clock alone.
    fn date(&self, time: f64) -> Option<Date> {
        let (as_of, schedule) = self.calendar?;
        if time == 0.0 {
            return Some(as_of);
        }
        if time.to_bits() == schedule.maturity_years.to_bits() {
            return Some(schedule.horizon);
        }
        schedule
            .coupons
            .binary_search_by(|row| row.0.total_cmp(&time))
            .ok()
            .map(|i| schedule.coupons[i].2)
    }

    fn point(&mut self, t: f64, assets: f64, debt: f64, barrier: f64, pv: f64) {
        if !self.failed && (self.recorder.request().states || self.recorder.request().payoffs) {
            let snapshot = self.recorder.request().payoffs.then_some(pv);
            let coordinates = [assets, debt, barrier];
            let state = if self.recorder.request().states {
                coordinates.as_slice()
            } else {
                &[]
            };
            self.path.point(t, state, snapshot);
            if self.calendar.is_some() {
                self.path.dates.push(self.date(t));
            }
        }
    }
    fn event(&mut self, step: usize, time: f64, kind: &str, value: f64, cash: Option<(f64, f64)>) {
        if self.failed {
            return;
        }
        if matches!(kind, "default" | "bridge_default" | "redemption") {
            self.path.settlement = match cash
                .map(|(amount, _)| {
                    Money::from_model_value(amount, self.recorder.dataset_mut().currency)
                })
                .transpose()
            {
                Ok(settlement) => settlement,
                Err(error) => {
                    self.failed = true;
                    self.recorder.fail(error.to_string());
                    return;
                }
            };
            if self
                .recorder
                .dataset_mut()
                .run
                .as_ref()
                .is_some_and(|run| step < run.num_steps)
            {
                self.path.termination_step = Some(step);
            }
        }
        if self.recorder.request().events {
            self.path.events.push(PricingEvent {
                step,
                time,
                kind: kind.to_owned(),
                value: Some(value),
                ..Default::default()
            });
        }
        if self.recorder.request().cashflows
            && let Some((amount, discount_factor)) = cash
        {
            let payment_date = self.date(time);
            if let Some(date) = payment_date {
                let factors = self.path.bank_discounts.get_or_insert_default();
                if factors.last().is_none_or(|p| p.0 != date) {
                    factors.push((date, discount_factor));
                }
            }
            match Money::from_model_value(amount, self.recorder.dataset_mut().currency) {
                Ok(amount) => self.path.cashflows.push(CapturedCashflow {
                    step,
                    time,
                    payment_time: Some(time),
                    payment_date,
                    discount_factor: Some(discount_factor),
                    amount,
                    component: kind.to_owned(),
                }),
                Err(e) => {
                    self.failed = true;
                    self.recorder.fail(e.to_string());
                }
            }
        }
    }
    fn finish(mut self, pv: f64, default_time: Option<f64>, debt: f64) {
        if self.failed {
            return;
        }
        if self.path.bank_discounts.as_ref().is_some_and(Vec::is_empty) {
            self.path.bank_discounts = None;
        }
        self.path.pv = pv;
        if let Some(value) = self.path.payoffs.last_mut() {
            *value = Some(pv);
        }
        self.path.outcomes.insert("terminal_notional".into(), debt);
        if let Some(t) = default_time {
            self.path.outcomes.insert("default_time".into(), t);
        }
        self.recorder.push(self.path);
    }
}

/// Contractual terms of the bond leg simulated by [`MertonMcEngine`].
///
/// Dated times are ACT/365F years from the valuation date. Each coupon
/// retains its contractual accrual. Every remaining coupon is paid in full, so the
/// simulated PV is a DIRTY value; `accrued` converts it to clean.
#[derive(Debug, Clone)]
pub(crate) struct MertonBondTerms<'a> {
    /// Dated schedule when priced through a bond. Synthetic inputs have no dates.
    pub(crate) calendar: Option<(Date, &'a BondModelSchedule)>,
    /// Initial face amount in currency units.
    pub(crate) notional: f64,
    /// Horizon (final redemption) time in years; strictly positive.
    pub(crate) maturity_years: f64,
    /// Remaining coupons as `(payment time, accrual year fraction, coupon rate)`,
    /// ascending, with every payment time in `(0, maturity_years]`.
    pub(crate) coupons: Vec<(f64, f64, f64)>,
    /// Accrued interest at the valuation date in currency units.
    pub(crate) accrued: f64,
    /// Compounding of the reported effective spread.
    pub(crate) quote_compounding: Compounding,
}

/// No-default coupons and redemption on the simulation clock, as
/// `(time, discount factor, amount)`, with their present value.
struct Benchmark {
    payments: Vec<(f64, f64, f64)>,
    pv: f64,
}

/// Monetary alternatives shared by election, payment, and benchmark.
struct ToggleAmounts {
    cash: f64,
    pik: f64,
}

impl ToggleAmounts {
    fn new(debt: f64, accrual: f64, cash_rate: f64, pik_rate: f64) -> Result<Self> {
        let amount = |rate: f64| {
            let value = debt * rate * accrual;
            if !value.is_finite() || value < 0.0 || (value == 0.0 && rate > 0.0 && accrual > 0.0) {
                return Err(finstack_quant_core::Error::Validation(
                    "unrepresentable Merton toggle coupon".into(),
                ));
            }
            Ok(value)
        };
        Ok(Self {
            cash: amount(cash_rate)?,
            pik: amount(pik_rate)?,
        })
    }

    fn state(
        &self,
        config: &MertonMcConfig,
        rule: &ToggleExerciseModel,
        assets: f64,
        debt: f64,
        remaining: f64,
    ) -> Result<CreditState> {
        if !assets.is_finite() || assets <= 0.0 || !debt.is_finite() || debt <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "Merton toggle requires positive finite assets and accreted debt".into(),
            ));
        }
        let feature = |variable, value, basis: &str| CreditStateInput::Feature {
            variable,
            value,
            basis: basis.into(),
        };
        let input = match rule.state_variable() {
            Some(CreditStateVariable::Leverage) => feature(
                CreditStateVariable::Leverage,
                debt / assets,
                "accreted bond debt / firm assets proxy",
            ),
            Some(CreditStateVariable::HazardRate) => {
                let map = config.endogenous_hazard.as_ref().ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "missing Merton toggle hazard map".into(),
                    )
                })?;
                feature(
                    CreditStateVariable::HazardRate,
                    map.hazard_after_pik_accrual(debt, assets)?,
                    "annual intensity mapped from accreted bond debt / firm assets proxy",
                )
            }
            Some(CreditStateVariable::DistanceToDefault) => {
                let m = &config.merton;
                let terminal = MertonModel::new(
                    assets,
                    m.asset_vol(),
                    debt,
                    m.risk_free_rate(),
                    m.payout_rate(),
                    MertonBarrierType::Terminal,
                    finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
                )?;
                feature(
                    CreditStateVariable::DistanceToDefault,
                    terminal.distance_to_default(remaining)?,
                    "risk-neutral terminal GBM distance at remaining bond maturity against accreted debt",
                )
            }
            None => CreditStateInput::EquityComparison {
                asset_value: assets,
                debt,
                cash_outflow: self.cash,
                pik_addition: self.pik,
            },
        };
        CreditState::new(input)
    }
}

/// Merton Monte Carlo pricing engine for PIK bonds.
pub struct MertonMcEngine;

impl MertonMcEngine {
    /// Price a bond with structural credit model via Monte Carlo.
    ///
    /// Asset paths evolve under the risk-neutral measure using the Merton
    /// model's `risk_free_rate` as drift (GBM only). Cashflows are discounted
    /// using `config.cashflow_dfs` when available, falling back to
    /// `exp(-discount_rate * t)`. The same factors discount the no-default
    /// benchmark. Without explicit benchmark elections for toggle coupons,
    /// expected loss, tail loss and effective spread are unavailable. The
    /// effective spread is semiannual here; a bond uses its own
    /// `quote_compounding`.
    ///
    /// Per-coupon PIK behavior is controlled by `config.pik_schedule`:
    /// - `PikMode::Cash` → coupon paid in cash
    /// - `PikMode::Pik` → coupon accreted to notional
    /// - `PikMode::Split` → coupon split between cash and PIK
    /// - `PikMode::Toggle` → deferred to `config.toggle_model`
    ///
    /// Coupons sit on a regular grid anchored backward from maturity. When
    /// `maturity_years` is not a whole number of periods the valuation date
    /// falls inside the first period: that coupon is paid in full, so
    /// `dirty_price_pct` is the simulated PV and `clean_price_pct` subtracts
    /// the accrued interest for the elapsed part of the period.
    ///
    /// # Arguments
    ///
    /// * `notional` - Bond face amount in major currency units used as the repayment basis
    /// * `coupon_rate` - Annual coupon rate as a decimal (for example 0.08 for 8%)
    /// * `maturity_years` - Time to maturity in years under the pricing day-count;
    ///   must be positive
    /// * `coupon_frequency` - Number of coupon periods per year (for example 2 for
    ///   semi-annual); must be at least 1
    /// * `config` - Structural model, PIK schedule, recovery and time grid
    /// * `run` - Independent-estimator count, root seed, antithetic flag and optional path capture with reporting currency
    /// * `discount_rate` - Annual continuous decimal rate used to discount
    ///   cash flows when `cashflow_dfs` is absent.
    ///
    /// # Errors
    ///
    /// Returns an error if the configuration is invalid (e.g., non-GBM
    /// dynamics, invalid PIK split fractions), a path or barrier is outside
    /// positive finite range, or a simulation buffer exceeds 512,000,000 bytes.
    pub fn price(
        notional: f64,
        coupon_rate: f64,
        maturity_years: f64,
        coupon_frequency: usize,
        config: &MertonMcConfig,
        run: &MertonMcRun,
        discount_rate: f64,
    ) -> Result<MertonMcResult> {
        let _capture_scope = finstack_quant_models::capture::enter_direct_price(
            run.capture.map(|(request, _)| request),
        );
        if coupon_frequency == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "Merton MC requires coupon_frequency >= 1".to_string(),
            ));
        }
        if !maturity_years.is_finite() || maturity_years <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "Merton MC requires maturity_years > 0".into(),
            ));
        }
        let coupons: Vec<_> = Self::coupon_schedule(maturity_years, coupon_frequency)?
            .map(|(t, accrual)| (t, accrual, coupon_rate))
            .collect();
        let elapsed = coupons
            .first()
            .map_or(0.0, |&(first, period, _)| (period - first).max(0.0));
        let terms = MertonBondTerms {
            calendar: None,
            notional,
            maturity_years,
            coupons,
            accrued: notional * coupon_rate * elapsed,
            quote_compounding: Compounding::SEMI_ANNUAL,
        };
        Self::price_terms(&terms, config, run, discount_rate)
    }

    /// Price explicit bond terms (coupon grid, horizon and accrued).
    ///
    /// This is the engine behind [`MertonMcEngine::price`] and
    /// `Bond::price_merton_mc`; see [`MertonBondTerms`] for the inputs.
    pub(crate) fn price_terms(
        terms: &MertonBondTerms<'_>,
        config: &MertonMcConfig,
        run: &MertonMcRun,
        discount_rate: f64,
    ) -> Result<MertonMcResult> {
        Self::price_terms_with_options(
            terms,
            config,
            run,
            discount_rate,
            &MertonSimOptions {
                stream_offset: MERTON_PRICING_STREAM_OFFSET,
                buyer_claim_cutoff_time: None,
                detached_coupon_mask: None,
            },
        )
    }

    /// Price explicit bond terms with reserved stage stream offsets and
    /// optional settlement buyer-claim filtering `J(θ)` (VALUATIONS-BONDS-09 §3, §5).
    pub(crate) fn price_terms_with_options(
        terms: &MertonBondTerms<'_>,
        config: &MertonMcConfig,
        run: &MertonMcRun,
        discount_rate: f64,
        options: &MertonSimOptions<'_>,
    ) -> Result<MertonMcResult> {
        let (notional, maturity_years) = (terms.notional, terms.maturity_years);
        if !matches!(config.merton.dynamics(), AssetDynamics::GeometricBrownian) {
            return Err(finstack_quant_core::Error::Validation(
                "Merton MC engine requires geometric Brownian asset dynamics".to_string(),
            ));
        }
        config.validate()?;
        // A single estimator has no variance estimate (division by n-1 = 0)
        // and no meaningful MC statistics.
        if run.num_paths < 2 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Merton MC requires instrument_pricing_overrides.model_config.mc_paths >= 2 \
                 independent estimators (got {}); a single estimator has no variance estimate",
                run.num_paths
            )));
        }
        if !maturity_years.is_finite() || maturity_years <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Merton MC requires maturity_years > 0 (got {maturity_years}); \
                 an expired or same-day bond has PV = 0 and cannot be simulated"
            )));
        }
        if !notional.is_finite() || notional <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Merton MC requires a positive finite notional (got {notional})"
            )));
        }

        let num_paths = run.num_paths;
        let sigma = config.merton.asset_vol();
        let r = config.merton.risk_free_rate();
        let mu = r - config.merton.payout_rate() - 0.5 * sigma * sigma;

        if !mu.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "Merton log drift is not representable".into(),
            ));
        }

        // Remaining coupon grid, shared with the risk-free leg.
        let coupon_schedule = terms.coupons.as_slice();
        let num_coupons = coupon_schedule.len();

        let dfs_ref = config.cashflow_dfs.as_deref();
        let benchmark = Self::benchmark_payments(terms, config, discount_rate)?;

        // Barrier parameters
        let debt_barrier = config.merton.debt_barrier();
        let (barrier_type, barrier_growth_rate) = match config.merton.barrier_type() {
            MertonBarrierType::FirstPassage {
                barrier_growth_rate,
            } => (
                MertonBarrierType::FirstPassage {
                    barrier_growth_rate: *barrier_growth_rate,
                },
                *barrier_growth_rate,
            ),
            MertonBarrierType::Terminal => (MertonBarrierType::Terminal, 0.0),
        };

        // One base path (RNG stream) per independent estimator; antithetic
        // sampling adds its sign-flipped mirror.
        let n_base = num_paths;
        let signs: &[f64] = if run.antithetic { &[1.0, -1.0] } else { &[1.0] };

        let leg_count = num_paths.checked_mul(signs.len()).ok_or_else(|| {
            finstack_quant_core::Error::Validation("Merton path count overflow".into())
        })?;
        // Stable stream assignment is independent of worker order, skipped
        // elections, early default and the other leg of an antithetic pair.
        let mut logistic_coupons = Vec::new();
        let mut nested_grid_values = 0;
        if let Some(model) = &config.toggle_model {
            for (coupon_idx, &(t, _, _)) in coupon_schedule.iter().enumerate() {
                if !matches!(
                    config.pik_schedule.mode_at_validated(t),
                    PikMode::Toggle { .. }
                ) {
                    continue;
                }
                if model.state_variable() == Some(CreditStateVariable::DistanceToDefault)
                    && (t >= maturity_years || sigma <= 0.0)
                {
                    return Err(finstack_quant_core::Error::Validation("Merton distance trigger requires positive remaining maturity and volatility".into()));
                }
                if matches!(model, ToggleExerciseModel::Stochastic(_)) {
                    logistic_coupons.push(coupon_idx);
                }
                let last = (leg_count - 1)
                    .checked_mul(num_coupons)
                    .and_then(|base| base.checked_add(coupon_idx))
                    .ok_or_else(|| {
                        finstack_quant_core::Error::Validation(
                            "Merton decision index overflow".into(),
                        )
                    })?;
                if let (
                    ToggleExerciseModel::EquityComparison(first),
                    ToggleExerciseModel::EquityComparison(last),
                ) = (
                    model.for_decision(coupon_idx as u64)?,
                    model.for_decision(last as u64)?,
                ) {
                    let params = first.get_params();
                    // One equity grid per concurrent worker, reused in size
                    // across every decision. The inner constructor bounds steps.
                    nested_grid_values = 2 * params.steps + 1;
                    let decisions = params.stream..=last.get_params().stream;
                    if params.asset_vol > 0.0
                        && params.seed == run.seed
                        && (0..n_base as u64).any(|path| decisions.contains(&path_stream(path)))
                    {
                        return Err(finstack_quant_core::Error::Validation(
                            "nested equity PCG stream overlaps an outer Merton stream".into(),
                        ));
                    }
                }
            }
        }
        if let Some(mask) = options.detached_coupon_mask
            && mask.len() != num_coupons
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Merton detached coupon mask length ({}) does not match coupon count ({num_coupons})",
                mask.len()
            )));
        }
        let mut mandatory_knots: Vec<f64> = coupon_schedule.iter().map(|row| row.0).collect();
        if let Some(t_cut) = options.buyer_claim_cutoff_time
            && t_cut > 0.0
            && t_cut < maturity_years
        {
            mandatory_knots.push(t_cut);
            mandatory_knots.sort_by(f64::total_cmp);
            mandatory_knots.dedup_by(|a, b| (*a - *b).abs() <= 1e-12);
        }
        let grid = merton_grid(
            maturity_years,
            config.steps_per_year,
            mandatory_knots.into_iter(),
        )?;
        let total_steps = grid.get_num_steps();
        let mut recorder = if let Some((request, currency)) = run.capture {
            request.storage_bytes(leg_count, total_steps, 3, false)?;
            let mut rec = PathRecorder::new(
                request,
                leg_count,
                currency,
                "merton_pik",
                &["asset_value", "debt", "barrier"],
            )?;
            let data = rec.dataset_mut();
            data.as_of = terms.calendar.map(|(as_of, _)| as_of);
            for f in &mut data.factors {
                f.unit = currency.to_string();
            }
            data.parameters.extend([
                ("asset_vol".into(), sigma),
                ("debt_barrier".into(), debt_barrier),
                ("barrier_growth_rate".into(), barrier_growth_rate),
                ("initial_face".into(), notional),
                ("risk_free_rate".into(), config.merton.risk_free_rate()),
                ("payout_rate".into(), config.merton.payout_rate()),
            ]);
            data.run = Some(RunMetadata {
                times: grid.get_times().to_vec(),
                seed: Some(run.seed),
                use_parallel: false,
                antithetic: run.antithetic,
                chunk_size: 1,
                num_steps: total_steps,
            });
            Some(rec)
        } else {
            None
        };
        let layout = recorder
            .as_ref()
            .map(|r| MertonLayout::new(r.request(), terms, config, grid.get_times().len()));
        let first_passage = matches!(barrier_type, MertonBarrierType::FirstPassage { .. });
        let bridge_active = first_passage
            && matches!(config.barrier_crossing, BarrierCrossing::BrownianBridge)
            && sigma > 0.0;
        let bridge_draws = if bridge_active { total_steps } else { 0 };
        let toggle_draws = if logistic_coupons.is_empty() {
            0
        } else {
            num_coupons
        };

        // The retained outcomes coexist with path PVs, common knots and
        // barriers, and at most MAX_LOGICAL_WORKERS draw buffers so the
        // budget and peak transient memory do not depend on host core count.
        let shared = grid.get_times().len() * (1 + usize::from(first_passage))
            + total_steps
            + 2 * dfs_ref.map_or(0, <[_]>::len);
        let per_worker = total_steps + bridge_draws + toggle_draws + nested_grid_values;
        let storage = workspace_bytes(
            n_base,
            size_of::<SmallVec<[LegOutcome; 2]>>(),
            leg_count,
            shared,
            per_worker,
        );
        if storage > MAX_WORKSPACE_BYTES as u128 {
            return Err(finstack_quant_core::Error::Validation(
                "Merton path outcomes and draw buffers exceed the storage limit".into(),
            ));
        }

        // First-passage barriers depend only on the time step (deterministic in
        // `t`), so precompute them once rather than evaluating two `exp()` per step
        // per path. Empty for `Terminal`, which uses the flat `debt_barrier`.
        let first_passage_barriers: Vec<f64> = match barrier_type {
            MertonBarrierType::FirstPassage { .. } => grid
                .get_times()
                .iter()
                .map(|&t| debt_barrier * (barrier_growth_rate * t).exp())
                .collect(),
            MertonBarrierType::Terminal => Vec::new(),
        };

        if first_passage_barriers
            .iter()
            .any(|value| !value.is_finite() || *value <= 0.0)
        {
            return Err(finstack_quant_core::Error::Validation(
                "Merton first-passage barrier is not representable".into(),
            ));
        }

        let env = MertonSimEnv {
            terms,
            config,
            run,
            discount_rate,
            mu,
            sigma,
            debt_barrier,
            first_passage,
            bridge_active,
            total_steps,
            grid: &grid,
            first_passage_barriers: &first_passage_barriers,
            signs,
            layout: layout.as_ref(),
            logistic_coupons: &logistic_coupons,
            buyer_claim_cutoff_time: options.buyer_claim_cutoff_time,
            detached_coupon_mask: options.detached_coupon_mask,
        };

        // The base-path loop is embarrassingly parallel: every path draws from
        // a distinct per-path RNG stream (`Pcg64Rng::new(seed, path_stream(path))`,
        // because streams numbered directly by path start out correlated).
        // We simulate the paths concurrently and collect one small vector of
        // per-leg outcomes per base path. `try_map_ordered_init` preserves order,
        // and the outcomes are folded back into running accumulators on one
        // thread in exact serial order — keeping every statistic bit-identical.
        let init_bufs = || {
            (
                vec![0.0f64; total_steps],
                vec![0.0f64; bridge_draws],
                vec![0.0f64; toggle_draws],
            )
        };
        let stream_offset = options.stream_offset;
        let simulate_base = |bufs: &mut (Vec<f64>, Vec<f64>, Vec<f64>),
                             path_idx: usize,
                             mut rec: Option<&mut PathRecorder>| {
            let (normals, uniforms, toggle_uniforms) = bufs;
            let logical_stream = stream_offset.checked_add(path_idx as u64).ok_or_else(|| {
                finstack_quant_core::Error::Validation("Merton stream offset overflow".into())
            })?;
            let mut rng = Pcg64Rng::new(run.seed, path_stream(logical_stream));

            // Reserve draws before defaults or elections can change the path.
            for n in normals.iter_mut() {
                *n = rng.normal(0.0, 1.0)?;
            }
            // Top-52-bit reflected midpoint grid so every bridge uniform and
            // its mirror are strictly inside (0, 1) (VALUATIONS-BONDS-08 §7).
            const BINS: f64 = (1_u64 << 52) as f64;
            for u in uniforms.iter_mut() {
                *u = ((rng.uniform() * BINS).floor() + 0.5) / BINS;
            }
            // The midpoint of each 52-bit bin and its reflection are
            // both exactly representable and strictly inside (0, 1).
            for &coupon in env.logistic_coupons {
                toggle_uniforms[coupon] = ((rng.uniform() * BINS).floor() + 0.5) / BINS;
            }

            let mut legs: SmallVec<[LegOutcome; 2]> = SmallVec::new();
            for (leg_idx, &sign) in signs.iter().enumerate() {
                let leg = Self::simulate_single_leg(
                    &env,
                    path_idx,
                    leg_idx,
                    sign,
                    bufs,
                    rec.as_deref_mut(),
                )?;
                legs.push(leg);
            }
            Ok(legs)
        };

        let serial = |mut recorder: Option<&mut PathRecorder>| {
            let mut bufs = init_bufs();
            (0..n_base)
                .map(|id| simulate_base(&mut bufs, id, recorder.as_deref_mut()))
                .collect::<Result<Vec<_>>>()
        };
        #[cfg(target_arch = "wasm32")]
        let outcome_chunks = vec![serial(recorder.as_mut())?];
        #[cfg(not(target_arch = "wasm32"))]
        let outcome_chunks = if recorder.is_some() {
            // Deliver selected legs directly on the host thread. The same
            // per-stream simulation and ordered reduction run in both modes.
            vec![serial(recorder.as_mut())?]
        } else {
            let blocks = n_base.min(MAX_LOGICAL_WORKERS);
            let block_len = n_base.div_ceil(blocks.max(1));
            finstack_quant_core::parallel::try_map_ordered_init(
                0..blocks,
                init_bufs,
                |bufs, block| {
                    let start = block * block_len;
                    let end = (start + block_len).min(n_base);
                    let mut chunk = Vec::with_capacity(end.saturating_sub(start));
                    for id in start..end {
                        chunk.push(simulate_base(bufs, id, None)?);
                    }
                    Result::Ok(chunk)
                },
            )?
        };

        let mut agg = Self::aggregate_outcomes(outcome_chunks, leg_count)?;
        let actual_paths = agg.path_pvs.len() as f64;
        let missing_sample = || {
            finstack_quant_core::Error::Internal(
                "Merton simulation returned fewer than two observations".into(),
            )
        };
        let mean_pv = stats::mean(&agg.path_pvs)?.ok_or_else(missing_sample)?;
        let dirty_price_pct = mean_pv / notional * 100.0;
        let clean_price_pct = dirty_price_pct - terms.accrued / notional * 100.0;
        let std_dev = stats::std_dev(&agg.path_pvs)?.ok_or_else(missing_sample)?;
        let path_pv_dispersion_fraction = std_dev / notional;
        let estimator_stats = independent_estimator_stats(&agg.path_pvs, run.antithetic)?;
        let standard_error =
            estimator_stats.get_stderr()?.ok_or_else(missing_sample)? / notional * 100.0;
        if [
            dirty_price_pct,
            clean_price_pct,
            path_pv_dispersion_fraction,
            standard_error,
        ]
        .iter()
        .any(|x| !x.is_finite())
        {
            return Err(finstack_quant_core::Error::Internal(
                "Merton price or dispersion is outside the finite binary64 range".into(),
            ));
        }

        // Tail selection may permute legs, so it follows all paired calculations.
        let (expected_loss, expected_shortfall_95, effective_spread_bp) =
            if let Some(reference) = benchmark {
                let pv = exact::rational(reference.pv)?;
                let relative = exact::rational_to_f64(&((&pv - exact::rational(mean_pv)?) / pv))?;
                let tail = Self::tail_loss_95(&mut agg.path_pvs, reference.pv, notional)?;
                let spread = Self::solve_effective_spread(terms, mean_pv, &reference)?;
                (Some(relative), Some(tail), Some(spread))
            } else {
                (None, None, None)
            };

        let average_pik_fraction = if agg.total_coupon_periods > 0 {
            agg.total_pik_elections as f64 / agg.total_coupon_periods as f64
        } else {
            0.0
        };
        let default_rate = agg.total_defaults as f64 / actual_paths;
        let avg_default_time =
            (agg.total_defaults > 0).then(|| agg.total_default_time / agg.total_defaults as f64);
        let avg_terminal_notional = (agg.surviving_paths > 0)
            .then(|| agg.total_terminal_notional / agg.surviving_paths as f64);
        let avg_recovery_rate =
            (agg.total_defaults > 0).then(|| agg.total_recovery_rate / agg.total_defaults as f64);

        Ok(MertonMcResult {
            capture: recorder.map(PathRecorder::finish),
            num_simulated_paths: leg_count,
            clean_price_pct,
            dirty_price_pct,
            expected_loss,
            path_pv_dispersion_fraction,
            expected_shortfall_95,
            average_pik_fraction,
            effective_spread_bp,
            path_statistics: PathStatistics {
                default_rate,
                avg_default_time,
                avg_terminal_notional,
                avg_recovery_rate,
                pik_exercise_rate: average_pik_fraction,
            },
            num_paths,
            standard_error,
        })
    }

    fn record_default(
        env: &MertonSimEnv<'_>,
        event: DefaultEvent,
        path_pv: &mut finstack_quant_core::math::summation::NeumaierAccumulator,
        leg: &mut LegOutcome,
        trace: &mut Option<MertonTrace<'_>>,
    ) -> Result<()> {
        let recovery_rate = env
            .config
            .dynamic_recovery
            .as_ref()
            .map_or(Ok(env.config.recovery_rate), |dr| {
                dr.recovery_at_notional(event.n_current)
            })?;
        let recovery_cashflow = recovery_rate * event.n_current;
        let df = Self::df_at_time(
            env.config.cashflow_dfs.as_deref(),
            event.t,
            env.discount_rate,
        );
        // For settlement buyer-claim valuation `J(θ)` (VALUATIONS-BONDS-09 §3),
        // default occurring on or before settlement belongs to the `as_of` holder.
        let buyer_entitled = env
            .buyer_claim_cutoff_time
            .is_none_or(|t_settle| event.t > t_settle + 1e-12);
        if buyer_entitled {
            path_pv.add(recovery_cashflow * df)?;
        }
        leg.defaulted_at = Some(event.t);
        leg.recovery_rate = recovery_rate;
        if let Some(tr) = trace {
            tr.point(
                event.t,
                event.v,
                event.n_current,
                event.barrier_level,
                path_pv.get_total()?,
            );
            tr.event(
                event.step_index,
                event.t,
                event.event_kind,
                recovery_rate,
                Some((recovery_cashflow, df)),
            );
        }
        Ok(())
    }

    fn simulate_single_leg(
        env: &MertonSimEnv<'_>,
        path_idx: usize,
        leg_idx: usize,
        sign: f64,
        (normals, uniforms, toggle_uniforms): &(Vec<f64>, Vec<f64>, Vec<f64>),
        rec: Option<&mut PathRecorder>,
    ) -> Result<LegOutcome> {
        let config = env.config;
        let terms = env.terms;
        let dfs_ref = config.cashflow_dfs.as_deref();
        let coupon_schedule = terms.coupons.as_slice();
        let num_coupons = coupon_schedule.len();
        let mut leg = LegOutcome::default();
        let mut v = config.merton.asset_value();
        let mut n_current = terms.notional;
        let mut defaulted = false;
        let mut path_pv = finstack_quant_core::math::summation::NeumaierAccumulator::default();
        let mut path_pik_elections: usize = 0;
        let mut path_coupon_periods: usize = 0;
        let mut coupon_idx: usize = 0;

        let id = path_idx * env.signs.len() + leg_idx;
        let mut trace =
            rec.filter(|r| r.includes(id))
                .zip(env.layout)
                .and_then(|(recorder, layout)| {
                    let mut path = CapturedPath::new(id);
                    if let Err(error) = layout.reserve(recorder, &mut path) {
                        recorder.fail(error.to_string());
                        return None;
                    }
                    if env.run.antithetic {
                        path.pair(path_idx, leg_idx == 1);
                    }
                    Some(MertonTrace {
                        recorder,
                        path,
                        failed: false,
                        calendar: terms.calendar,
                    })
                });
        if let Some(tr) = &mut trace {
            tr.point(0.0, v, n_current, env.debt_barrier, 0.0);
        }

        if env.first_passage && v <= env.debt_barrier {
            leg.defaulted_at = Some(0.0);
            leg.recovery_rate = config
                .dynamic_recovery
                .as_ref()
                .map_or(Ok(config.recovery_rate), |dr| {
                    dr.recovery_at_notional(n_current)
                })?;
            let buyer_entitled = env
                .buyer_claim_cutoff_time
                .is_none_or(|t_settle| 0.0 > t_settle + 1e-12);
            leg.pv = if buyer_entitled {
                leg.recovery_rate * n_current
            } else {
                0.0
            };
            if let Some(mut tr) = trace {
                tr.event(0, 0.0, "default", leg.recovery_rate, Some((leg.pv, 1.0)));
                tr.finish(leg.pv, leg.defaulted_at, n_current);
            }
            return Ok(leg);
        }
        for (step, &normal_draw) in normals.iter().enumerate() {
            let t = env.grid.get_time(step + 1)?;
            let dt = env.grid.get_dt(step)?;
            let z = normal_draw * sign;
            let v_prev = v;
            let barrier_prev = if env.first_passage {
                env.first_passage_barriers[step]
            } else {
                env.debt_barrier
            };

            // 1. Evolve asset value (GBM)
            v *= (env.mu * dt + env.sigma * dt.sqrt() * z).exp();
            if !v.is_finite() || v <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Merton asset value is not representable at path {path_idx}, step {step}"
                )));
            }

            // 2. Check default
            if env.first_passage {
                let barrier = env.first_passage_barriers[step + 1];
                let crossed = if v <= barrier {
                    true
                } else if env.bridge_active {
                    let draw = uniforms[step];
                    let u = if sign < 0.0 { 1.0 - draw } else { draw };
                    let x0 = (v_prev / barrier_prev).ln();
                    let x1 = (v / barrier).ln();
                    if x0 > 0.0 && x1 > 0.0 {
                        let denom = env.sigma * env.sigma * dt;
                        let p = (-2.0 * x0 * x1 / denom).exp();
                        u < p
                    } else {
                        true
                    }
                } else {
                    false
                };
                if crossed {
                    Self::record_default(
                        env,
                        DefaultEvent {
                            step_index: step + 1,
                            t,
                            v,
                            n_current,
                            barrier_level: barrier,
                            event_kind: if v > barrier {
                                "bridge_default"
                            } else {
                                "default"
                            },
                        },
                        &mut path_pv,
                        &mut leg,
                        &mut trace,
                    )?;
                    defaulted = true;
                    break;
                }
            } else if step + 1 == env.total_steps && v <= env.debt_barrier {
                Self::record_default(
                    env,
                    DefaultEvent {
                        step_index: step + 1,
                        t,
                        v,
                        n_current,
                        barrier_level: env.debt_barrier,
                        event_kind: "default",
                    },
                    &mut path_pv,
                    &mut leg,
                    &mut trace,
                )?;
                defaulted = true;
                break;
            }

            // 3. At coupon dates (using pre-computed schedule)
            while coupon_idx < coupon_schedule.len()
                && t.to_bits() == coupon_schedule[coupon_idx].0.to_bits()
            {
                let (coupon_t, accrual, coupon_rate) = coupon_schedule[coupon_idx];
                let coupon_amount = n_current * coupon_rate * accrual;
                path_coupon_periods += 1;
                let df = Self::df_at_time(dfs_ref, coupon_t, env.discount_rate);
                let coupon_detached_for_buyer = env
                    .detached_coupon_mask
                    .and_then(|mask| mask.get(coupon_idx).copied())
                    .unwrap_or(false);

                match config.pik_schedule.mode_at_validated(coupon_t) {
                    PikMode::Cash => {
                        if !coupon_detached_for_buyer {
                            path_pv.add(coupon_amount * df)?;
                        }
                        if let Some(tr) = &mut trace {
                            tr.event(
                                step + 1,
                                t,
                                "coupon",
                                coupon_amount,
                                Some((coupon_amount, df)),
                            );
                        }
                    }
                    PikMode::Pik => {
                        n_current += coupon_amount;
                        if let Some(tr) = &mut trace {
                            tr.event(step + 1, t, "pik", coupon_amount, None);
                        }
                        path_pik_elections += 1;
                    }
                    PikMode::Split { cash_fraction } => {
                        let cash_share =
                            finstack_quant_core::decimal::decimal_to_f64_nearest(cash_fraction);
                        let cash_coupon = coupon_amount * cash_share;
                        let pik_coupon = coupon_amount - cash_coupon;
                        if !coupon_detached_for_buyer {
                            path_pv.add(cash_coupon * df)?;
                        }
                        n_current += pik_coupon;
                        if let Some(tr) = &mut trace {
                            tr.event(step + 1, t, "coupon", cash_coupon, Some((cash_coupon, df)));
                            tr.event(step + 1, t, "pik", pik_coupon, None);
                        }
                        if cash_fraction < rust_decimal::Decimal::ONE {
                            path_pik_elections += 1;
                        }
                    }
                    PikMode::Toggle {
                        cash_rate,
                        pik_rate,
                    } => {
                        let model = config.toggle_model.as_ref().ok_or_else(|| {
                            finstack_quant_core::Error::Validation(
                                "Merton toggle requires an exercise model".into(),
                            )
                        })?;
                        let amounts = ToggleAmounts::new(n_current, accrual, cash_rate, pik_rate)?;
                        let state = amounts.state(
                            config,
                            model,
                            v,
                            n_current,
                            terms.maturity_years - coupon_t,
                        )?;
                        // The maximum offset was checked before launching paths.
                        let offset = id * num_coupons + coupon_idx;
                        let rule = model.for_decision(offset as u64)?;
                        let draw = toggle_uniforms
                            .get(coupon_idx)
                            .map(|&u| if sign < 0.0 { 1.0 - u } else { u });
                        if rule.should_pik(&state, draw)? {
                            n_current += amounts.pik;
                            if let Some(tr) = &mut trace {
                                tr.event(step + 1, t, "toggle_pik", amounts.pik, None);
                            }
                            if !n_current.is_finite() {
                                return Err(finstack_quant_core::Error::Validation(
                                    "Merton PIK debt overflow".into(),
                                ));
                            }
                            path_pik_elections += 1;
                        } else {
                            path_pv.add(amounts.cash * df)?;
                            if let Some(tr) = &mut trace {
                                tr.event(
                                    step + 1,
                                    t,
                                    "toggle_cash",
                                    amounts.cash,
                                    Some((amounts.cash, df)),
                                );
                            }
                        }
                    }
                }
                coupon_idx += 1;
            }
            if let Some(tr) = &mut trace {
                let level = if env.first_passage {
                    env.first_passage_barriers[step + 1]
                } else {
                    env.debt_barrier
                };
                tr.point(t, v, n_current, level, path_pv.get_total()?);
            }
        }

        // 4. Terminal payment (if survived)
        if !defaulted {
            let df = Self::df_at_time(dfs_ref, terms.maturity_years, env.discount_rate);
            path_pv.add(n_current * df)?;
            leg.survived = true;
            leg.terminal_notional = n_current;
            if let Some(tr) = &mut trace {
                tr.event(
                    env.total_steps,
                    terms.maturity_years,
                    "redemption",
                    n_current,
                    Some((n_current, df)),
                );
            }
        }
        let final_pv = path_pv.get_total()?;
        if let Some(tr) = trace {
            tr.finish(final_pv, leg.defaulted_at, n_current);
        }

        leg.pik_elections = path_pik_elections;
        leg.coupon_periods = path_coupon_periods;
        leg.pv = final_pv;
        Ok(leg)
    }

    fn aggregate_outcomes(
        outcome_chunks: Vec<Vec<SmallVec<[LegOutcome; 2]>>>,
        leg_count: usize,
    ) -> Result<AggregatedOutcomes> {
        // Serial, order-preserving fold into the running accumulators. This
        // reproduces the exact serial accumulation sequence (base path, then
        // leg, then statistic), so every aggregate stays bit-identical.
        let mut path_pvs: Vec<f64> = Vec::with_capacity(leg_count);
        let mut total_defaults: usize = 0;
        let mut total_default_time =
            finstack_quant_core::math::summation::NeumaierAccumulator::default();
        let mut total_terminal_notional =
            finstack_quant_core::math::summation::NeumaierAccumulator::default();
        let mut total_recovery_rate =
            finstack_quant_core::math::summation::NeumaierAccumulator::default();
        let mut total_pik_elections: usize = 0;
        let mut total_coupon_periods: usize = 0;
        let mut surviving_paths: usize = 0;

        for chunk in outcome_chunks {
            for legs in chunk {
                for leg in legs {
                    if let Some(t) = leg.defaulted_at {
                        total_defaults += 1;
                        total_default_time.add(t)?;
                        total_recovery_rate.add(leg.recovery_rate)?;
                    }
                    if leg.survived {
                        surviving_paths += 1;
                        total_terminal_notional.add(leg.terminal_notional)?;
                    }
                    total_pik_elections += leg.pik_elections;
                    total_coupon_periods += leg.coupon_periods;
                    path_pvs.push(leg.pv);
                }
            }
        }

        Ok(AggregatedOutcomes {
            path_pvs,
            total_defaults,
            total_default_time: total_default_time.get_total()?,
            total_terminal_notional: total_terminal_notional.get_total()?,
            total_recovery_rate: total_recovery_rate.get_total()?,
            total_pik_elections,
            total_coupon_periods,
            surviving_paths,
        })
    }

    /// Log-linear interpolation of discount factors with flat-rate fallback.
    fn df_at_time(cashflow_dfs: Option<&[(f64, f64)]>, t: f64, flat_rate: f64) -> f64 {
        let Some(dfs) = cashflow_dfs.filter(|d| !d.is_empty()) else {
            return (-flat_rate * t).exp();
        };
        if t <= 0.0 {
            return 1.0;
        }
        let idx = dfs.partition_point(|&(ti, _)| ti < t);
        if idx < dfs.len() && dfs[idx].0.to_bits() == t.to_bits() {
            return dfs[idx].1;
        }
        if idx == 0 {
            let (t0, df0) = dfs[0];
            if t0 > 0.0 {
                let r0 = -df0.ln() / t0;
                return (-r0 * t).exp();
            }
            return (-flat_rate * t).exp();
        }
        let last = dfs.len() - 1;
        if idx == dfs.len() {
            let (tn, dfn) = dfs[last];
            if tn > 0.0 {
                let rn = -dfn.ln() / tn;
                return (-rn * t).exp();
            }
            return (-flat_rate * t).exp();
        }
        let (t0, df0) = dfs[idx - 1];
        let (t1, df1) = dfs[idx];
        let w = (t - t0) / (t1 - t0);
        (df0.ln() * (1.0 - w) + df1.ln() * w).exp()
    }

    /// Regular coupon grid anchored backward from maturity for the synthetic
    /// [`MertonMcEngine::price`] entry point.
    ///
    /// Returns `(time, accrual)` pairs with `accrual = 1 / coupon_frequency`
    /// for every coupon. `maturity_years` is read as the remaining life of a
    /// bond on a regular schedule, so when it is not a whole number of
    /// periods the valuation date sits inside the first period and that
    /// coupon is still paid in full (dirty valuation); the elapsed part of
    /// the period is the accrued interest.
    fn coupon_schedule(
        maturity_years: f64,
        coupon_frequency: usize,
    ) -> Result<impl ExactSizeIterator<Item = (f64, f64)>> {
        let frequency = coupon_frequency as f64;
        let periods = (maturity_years * frequency).floor() as usize;
        // Compare against the represented coupon date. Rounding the count
        // or imposing a tolerance can lose a payment just after the origin.
        let stub = maturity_years > periods as f64 / frequency;
        let count = periods.saturating_add(usize::from(stub));
        if count > MAX_WORKSPACE_BYTES / size_of::<(f64, f64, f64)>() {
            return Err(finstack_quant_core::Error::Validation(
                "Merton coupon schedule exceeds the storage limit".into(),
            ));
        }
        let period = 1.0 / frequency;
        Ok((0..count)
            .rev()
            .map(move |k| (maturity_years - k as f64 / frequency, period)))
    }

    /// Take one twentieth of the physical sample by mass. The smallest PVs
    /// are the largest losses. Give full observations weight 20 and the
    /// boundary weight L mod 20, then divide by L. Round only after scaling
    /// the signed benchmark difference by face, including in near ties.
    fn tail_loss_95(path_pvs: &mut [f64], reference: f64, face: f64) -> Result<f64> {
        let count = path_pvs.len();
        let (whole, boundary, _) = path_pvs.select_nth_unstable_by(count / 20, f64::total_cmp);
        let weighted = exact::sum(whole)? * exact::rational(20.0)?
            + exact::rational(*boundary)? * exact::rational((count % 20) as f64)?;
        let loss = exact::rational(reference)? - weighted / exact::rational(count as f64)?;
        exact::rational_to_f64(&(loss / exact::rational(face)?))
    }

    /// Freeze the same discounted coupon and principal amounts for both the
    /// benchmark diagnostics and the spread fit. Only a toggle date can use
    /// a user-selected reference election.
    fn benchmark_payments(
        terms: &MertonBondTerms<'_>,
        config: &MertonMcConfig,
        discount_rate: f64,
    ) -> Result<Option<Benchmark>> {
        let df = |time| Self::df_at_time(config.cashflow_dfs.as_deref(), time, discount_rate);
        let mut payments = Vec::with_capacity(terms.coupons.len() + 1);
        let mut n = terms.notional;
        for &(t, accrual, coupon_rate) in &terms.coupons {
            let (mode, coupon) = match config.pik_schedule.mode_at_validated(t) {
                PikMode::Toggle {
                    cash_rate,
                    pik_rate,
                } => {
                    let Some(schedule) = &config.benchmark_pik_schedule else {
                        return Ok(None);
                    };
                    let mode = schedule.mode_at_validated(t);
                    let amounts = ToggleAmounts::new(n, accrual, cash_rate, pik_rate)?;
                    (
                        mode,
                        if mode == PikMode::Cash {
                            amounts.cash
                        } else {
                            amounts.pik
                        },
                    )
                }
                mode => (mode, n * coupon_rate * accrual),
            };
            match mode {
                PikMode::Cash => payments.push((t, df(t), coupon)),
                PikMode::Pik => n += coupon,
                PikMode::Split { cash_fraction } => {
                    let cash_share =
                        finstack_quant_core::decimal::decimal_to_f64_nearest(cash_fraction);
                    let cash_coupon = coupon * cash_share;
                    let pik_coupon = coupon - cash_coupon;
                    payments.push((t, df(t), cash_coupon));
                    n += pik_coupon;
                }
                PikMode::Toggle { .. } => {
                    return Err(finstack_quant_core::Error::Validation(
                        "Merton benchmark must resolve each toggle".into(),
                    ));
                }
            }
        }
        payments.push((terms.maturity_years, df(terms.maturity_years), n));
        let pv = finstack_quant_core::math::summation::neumaier_sum(
            payments.iter().map(|&(_, df, amount)| amount * df),
        )?;
        if !pv.is_finite() {
            return Err(finstack_quant_core::Error::Internal(
                "Merton benchmark PV is non-finite".into(),
            ));
        }
        Ok((pv > 0.0).then_some(Benchmark { payments, pv }))
    }

    /// Fit the spread in bp, in the terms' quote compounding, to the frozen
    /// no-default payments.
    fn solve_effective_spread(
        terms: &MertonBondTerms<'_>,
        target_pv: f64,
        reference: &Benchmark,
    ) -> Result<f64> {
        let (notional, maturity_years) = (terms.notional, terms.maturity_years);
        let rf_pv = reference.pv;
        if !target_pv.is_finite() || !rf_pv.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "Merton effective spread inputs must be finite".into(),
            ));
        }
        if target_pv <= 0.0 || maturity_years <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Merton effective spread requires positive target_pv and maturity_years \
                 (got target_pv={target_pv}, maturity_years={maturity_years})"
            )));
        }
        let pv_at = |s: f64| -> Result<f64> {
            let mut pv = finstack_quant_core::math::summation::NeumaierAccumulator::default();
            for &(t, df, amount) in &reference.payments {
                pv.add(amount * terms.quote_compounding.spread_discount_factor(df, t, s)?)?;
            }
            pv.get_total()
        };
        let objective = |s: f64| pv_at(s).map(|pv| pv - target_pv);
        let f_zero = objective(0.0)?;
        if !f_zero.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "Merton effective spread objective is non-finite at zero spread".into(),
            ));
        }
        if f_zero == 0.0 {
            return Ok(0.0);
        }

        // Bracket symmetrically for signed effective spreads (positive when
        // target_pv < rf_pv, negative when target_pv > rf_pv).
        let (lo, hi) = if f_zero > 0.0 {
            let mut hi = ((rf_pv / target_pv).ln() / maturity_years).max(0.01);
            if !hi.is_finite() {
                return Err(finstack_quant_core::Error::Validation(
                    "Merton effective spread initial upper bound is non-finite".into(),
                ));
            }
            let mut f_hi = objective(hi)?;
            for _ in 0..32 {
                if !f_hi.is_finite() {
                    return Err(finstack_quant_core::Error::Validation(
                        "Merton effective spread objective is non-finite while bracketing".into(),
                    ));
                }
                if f_hi <= 0.0 {
                    break;
                }
                hi *= 2.0;
                if !hi.is_finite() {
                    return Err(finstack_quant_core::Error::Validation(
                        "Merton effective spread could not bracket the target PV".into(),
                    ));
                }
                f_hi = objective(hi)?;
            }
            if f_hi > 0.0 {
                return Err(finstack_quant_core::Error::Validation(
                    "Merton effective spread could not bracket the target PV".into(),
                ));
            }
            if f_hi == 0.0 {
                return Ok(hi * 10_000.0);
            }
            (0.0, hi)
        } else {
            let mut lo = ((rf_pv / target_pv).ln() / maturity_years).min(-0.01);
            if !lo.is_finite() {
                return Err(finstack_quant_core::Error::Validation(
                    "Merton effective spread initial lower bound is non-finite".into(),
                ));
            }
            let mut f_lo = objective(lo)?;
            for _ in 0..32 {
                if !f_lo.is_finite() {
                    return Err(finstack_quant_core::Error::Validation(
                        "Merton effective spread objective is non-finite while bracketing".into(),
                    ));
                }
                if f_lo >= 0.0 {
                    break;
                }
                lo *= 2.0;
                if !lo.is_finite() {
                    return Err(finstack_quant_core::Error::Validation(
                        "Merton effective spread could not bracket the negative target PV".into(),
                    ));
                }
                f_lo = objective(lo)?;
            }
            if f_lo < 0.0 {
                return Err(finstack_quant_core::Error::Validation(
                    "Merton effective spread could not bracket the negative target PV".into(),
                ));
            }
            if f_lo == 0.0 {
                return Ok(lo * 10_000.0);
            }
            (lo, 0.0)
        };

        let spread = finstack_quant_core::math::solver::BrentSolver::new(1e-12, 100)?
            .solve_in_bracket(objective, lo, hi)?;
        let pv = pv_at(spread)?;
        let tol = target_pv.abs().max(notional * 1e-12) * 1e-8;
        if !spread.is_finite() || !pv.is_finite() || (pv - target_pv).abs() > tol {
            return Err(finstack_quant_core::Error::Validation(
                "Merton effective spread solve did not converge to the target PV".into(),
            ));
        }
        Ok(spread * 10_000.0)
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

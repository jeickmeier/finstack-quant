//! Revalue an admitted netting set on dated market factor paths.

use crate::evaluation::{EvaluationProfile, PortfolioEvaluationPlan, PositionExecution};
use crate::valuation::{PortfolioValuationOptions, RequestedMetrics, value_portfolio_at};
use crate::{Error, Portfolio, Result};
use finstack_quant_core::canonical::content_hash;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxConversionPolicy, FxQuery};
use finstack_quant_core::types::{CurveId, PriceId};
use finstack_quant_margin::types::NettingSetId;
use finstack_quant_margin::xva::types::{ExposureBasis, ExposureDiagnostics, ExposureProfile};
use finstack_quant_models::monte_carlo::simulate::{
    PathSimulationSpec, ProcessSpec, SchemeSpec, TimeGridSpec, simulate_paths,
};
use finstack_quant_scenarios::{
    CurveKind, ExecutionContext, OperationSpec, ScenarioEngine, ScenarioSpec, TimeRollMode,
};
use finstack_quant_valuations::instruments::HorizonHold;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::BTreeSet;

/// Maximum number of Monte Carlo paths evaluated per parallel batch, bounding
/// both per-batch mark buffers and request-local recalibration caches.
const PATH_BATCH_SIZE: usize = 256;

/// Minimum simulated path count at which outer path-level parallelism replaces
/// inner per-date position-level Rayon dispatch.
const PATH_PARALLEL_MIN_PATHS: usize = 8;

/// Mapping from an admitted simulation state component to an exact market target.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ExposureFactor {
    /// A parallel zero or forward rate movement. State is in decimal annual rate units.
    Rate {
        /// Index into the selected process state vector.
        state: usize,
        /// Discount or forward curve selected for the parallel move.
        curve_kind: CurveKind,
        /// Exact market curve identifier.
        curve_id: CurveId,
        /// Explicit discount dependency when the curve's shock recipe requires it.
        discount_curve_id: Option<CurveId>,
    },
    /// An FX spot level in quote currency per one unit of base currency.
    Fx {
        /// Index into the selected process state vector.
        state: usize,
        /// Base currency in the simulation quote.
        base: Currency,
        /// Quote currency in the simulation quote.
        quote: Currency,
    },
    /// An equity spot level in the contract's declared quote currency.
    Equity {
        /// Index into the selected process state vector.
        state: usize,
        /// Exact market price identifier.
        price_id: PriceId,
    },
}

impl ExposureFactor {
    fn state_index(&self) -> usize {
        match self {
            Self::Rate { state, .. } | Self::Fx { state, .. } | Self::Equity { state, .. } => {
                *state
            }
        }
    }

    fn target(&self) -> String {
        match self {
            Self::Rate {
                curve_kind,
                curve_id,
                ..
            } => format!("rate:{curve_kind:?}:{curve_id}"),
            Self::Fx { base, quote, .. } if base < quote => format!("fx:{base}:{quote}"),
            Self::Fx { base, quote, .. } => format!("fx:{quote}:{base}"),
            Self::Equity { price_id, .. } => format!("equity:{price_id}"),
        }
    }

    fn check_state(&self, market: &MarketContext, date: Date, state: &[f64]) -> Result<()> {
        let observed = match self {
            Self::Equity { price_id, .. } => monetary_spot(market, price_id)?,
            Self::Fx { base, quote, .. } => {
                if base == quote {
                    return Err(Error::invalid_input(
                        "Exposure FX factor must use two distinct currencies",
                    ));
                }
                market
                    .fx_required()?
                    .rate(FxQuery::new(
                        *base,
                        *quote,
                        date,
                        FxConversionPolicy::CashflowDate,
                    ))?
                    .rate
            }
            Self::Rate {
                curve_kind: CurveKind::Discount,
                curve_id,
                ..
            } => {
                market.get_discount(curve_id.as_str())?;
                return Ok(());
            }
            Self::Rate {
                curve_kind: CurveKind::Forward,
                curve_id,
                ..
            } => {
                market.get_forward(curve_id.as_str())?;
                return Ok(());
            }
            Self::Rate { .. } => {
                return Err(Error::invalid_input(
                    "Exposure rate factor must reference a discount or forward curve",
                ));
            }
        };
        let expected = state.get(self.state_index()).copied().ok_or_else(|| {
            Error::invalid_input("Exposure factor state index is outside the process output")
        })?;
        if expected <= 0.0 || !agreement(observed, expected) {
            return Err(Error::invalid_input(format!(
                "Observation on {date} for {} does not match the simulated level",
                self.target()
            )));
        }
        Ok(())
    }

    fn operation(
        &self,
        market: &MarketContext,
        date: Date,
        previous: &[f64],
        next: &[f64],
    ) -> Result<OperationSpec> {
        let state = self.state_index();
        let previous = previous
            .get(state)
            .copied()
            .ok_or_else(|| Error::invalid_input("missing previous simulation state"))?;
        let next = next
            .get(state)
            .copied()
            .ok_or_else(|| Error::invalid_input("missing next simulation state"))?;
        let relative_move = |previous: f64| {
            if previous <= 0.0 || next <= 0.0 {
                return Err(Error::invalid_input(
                    "exposure FX and equity levels must be positive",
                ));
            }
            Ok(100.0 * ((next - previous) / previous))
        };
        Ok(match self {
            Self::Rate {
                curve_kind,
                curve_id,
                discount_curve_id,
                ..
            } => {
                if !matches!(curve_kind, CurveKind::Discount | CurveKind::Forward) {
                    return Err(Error::invalid_input(
                        "simulated rate must select a discount or forward curve",
                    ));
                }
                OperationSpec::CurveParallelBp {
                    curve_kind: *curve_kind,
                    curve_id: curve_id.clone(),
                    discount_curve_id: discount_curve_id.clone(),
                    bp: (next - previous) * 10_000.0,
                }
            }
            Self::Fx { base, quote, .. } => OperationSpec::MarketFxPct {
                policy: FxConversionPolicy::CashflowDate,
                base: *base,
                quote: *quote,
                // The date-selected source can differ from the previous path
                // quote even when the time roll preserves the FX matrix.
                pct: relative_move(
                    market
                        .fx_required()?
                        .rate(FxQuery::new(
                            *base,
                            *quote,
                            date,
                            FxConversionPolicy::CashflowDate,
                        ))?
                        .rate,
                )?,
            },
            Self::Equity { price_id, .. } => OperationSpec::EquityPricePct {
                ids: vec![price_id.to_string()],
                pct: relative_move(previous)?,
            },
        })
    }
}

/// Elected contractual cash VM and signed opening account balance.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExposureCashVm {
    /// Terms of the named bilateral agreement in the reporting currency.
    pub terms: finstack_quant_margin::types::CsaSpec,
    /// Settled cash at the valuation cut before the first modeled call.
    /// Positive means held and negative means posted.
    pub opening_settled: Money,
}

struct CashVmSchedule {
    calculator: finstack_quant_margin::calculators::VmCalculator,
    call_dates: BTreeSet<Date>,
    curve_id: CurveId,
    opening: Money,
}

impl CashVmSchedule {
    fn prepare(
        authored: &ExposureCashVm,
        scope: &NettingSetId,
        market: &MarketContext,
        currency: Currency,
        dates: &[Date],
    ) -> Result<Self> {
        let terms = &authored.terms;
        terms.validate()?;
        let matching_agreement =
            matches!(scope, NettingSetId::Bilateral { csa_id, .. } if *csa_id == terms.id);
        let cash_eligible = terms.eligible_collateral.eligible.iter().any(|row| {
            row.asset_class == finstack_quant_margin::types::CollateralAssetClass::Cash
                && row.haircut == 0.0
                && row.min_rating.is_none()
                && row.maturity_constraints.is_none()
                && row
                    .concentration_limit
                    .is_none_or(|limit| limit.total_cmp(&1.0).is_eq())
        });
        if !matching_agreement
            || terms.base_currency != currency
            || authored.opening_settled.currency() != currency
            || !cash_eligible
            || matches!(
                terms.vm_params.frequency,
                finstack_quant_margin::types::MarginTenor::OnDemand
            )
        {
            return Err(Error::invalid_input(
                "Exposure VM requires recurring same-currency cash terms under the admitted agreement",
            ));
        }
        let opening = dates[0];
        let interest_curve = market.get_discount(terms.collateral_curve_id.as_str())?;
        if interest_curve.base_date() > opening
            || interest_curve
                .rate_calibration()
                .is_some_and(|recipe| recipe.currency != currency)
        {
            return Err(Error::invalid_input(
                "Exposure VM collateral curve must cover the opening date in the agreement currency",
            ));
        }
        let calculator = finstack_quant_margin::calculators::VmCalculator::new(terms.clone());
        let horizon = dates[dates.len() - 1];
        let call_dates = calculator
            .margin_call_dates(opening, horizon)?
            .into_iter()
            .filter(|date| *date <= horizon)
            .collect::<BTreeSet<_>>();
        for &call in &call_dates {
            if dates.binary_search(&call).is_err() {
                return Err(Error::invalid_input(format!(
                    "Exposure dates omit scheduled VM call {call}"
                )));
            }
            let settlement = calculator
                .calculate(
                    Money::from((0_i64, currency)),
                    Money::from((0_i64, currency)),
                    call,
                )?
                .settlement_date;
            if settlement <= horizon && dates.binary_search(&settlement).is_err() {
                return Err(Error::invalid_input(format!(
                    "Exposure dates omit scheduled VM settlement {settlement}"
                )));
            }
        }
        Ok(Self {
            calculator,
            call_dates,
            curve_id: terms.collateral_curve_id.clone(),
            opening: authored.opening_settled,
        })
    }
}

struct PathCashVm<'a> {
    schedule: &'a CashVmSchedule,
    settled: Money,
    pending: std::collections::BTreeMap<Date, Money>,
}

impl<'a> PathCashVm<'a> {
    fn new(schedule: &'a CashVmSchedule) -> Self {
        Self {
            settled: schedule.opening,
            schedule,
            pending: std::collections::BTreeMap::new(),
        }
    }

    fn advance(&mut self, market: &MarketContext, previous: Date, next: Date) -> Result<()> {
        let curve = market.get_discount(self.schedule.curve_id.as_str())?;
        let factor = curve.df_on_date(next)? / curve.df_on_date(previous)?;
        if !factor.is_finite() || factor <= 0.0 {
            return Err(Error::invalid_input("Invalid collateral interest factor"));
        }
        self.settled = self.settled.checked_div_f64(factor)?;
        if let Some(cash) = self.pending.remove(&next) {
            self.settled = self.settled.checked_add(cash)?;
        }
        Ok(())
    }

    fn net_mark(&mut self, mark: Money, date: Date) -> Result<Money> {
        if self.schedule.call_dates.contains(&date) {
            let mut agreed = self.settled;
            for cash in self.pending.values() {
                agreed = agreed.checked_add(*cash)?;
            }
            let call = self.schedule.calculator.calculate(mark, agreed, date)?;
            let cash = call.net_margin().checked_neg();
            if call.settlement_date == date {
                self.settled = self.settled.checked_add(cash)?;
            } else if call.requires_call() {
                let due = self
                    .pending
                    .entry(call.settlement_date)
                    .or_insert(Money::from((0_i64, mark.currency())));
                *due = due.checked_add(cash)?;
            }
        }
        Ok(mark.checked_sub(self.settled)?)
    }
}
/// Explicit market risk exposures and dated paths for one admitted netting set.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExposureSimulationConfig {
    /// Structural counterparty and agreement scope for the supplied positions.
    pub netting_set: NettingSetId,
    /// Identifier of the authoritative record admitting the supplied book.
    pub netting_source_id: String,
    /// Exact position IDs in that netting record, qualified as one eligible set.
    pub position_ids: Vec<String>,
    /// Elected cash variation margin with scheduled calls, settlements and
    /// collateral interest. Omit for an uncollateralized calculation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cash_vm: Option<ExposureCashVm>,
    /// Explicit selection and units of each market factor to simulate.
    pub factors: Vec<ExposureFactor>,
    /// Observation calendar dates, including the portfolio valuation date.
    #[schemars(with = "Vec<finstack_quant_core::wire::DateWire>")]
    pub dates: Vec<Date>,
    /// Process initialized against the held market. It runs on the
    /// observation dates, as ACT/365 Fixed year fractions from the first date.
    /// Unmapped state channels remain internal to the process, such as
    /// variance driving the equity spot.
    pub simulation: ExposurePathSpec,
}

/// Process, random streams and starting state of an exposure simulation.
///
/// The time grid is not authored: the exposure engine simulates on its
/// observation dates, as ACT/365 Fixed year fractions from the first date.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExposurePathSpec {
    /// Process and parameters.
    pub process: ProcessSpec,
    /// Explicit transition admitted by the process.
    pub scheme: SchemeSpec,
    /// State at the valuation date, in the layout documented on the
    /// [`ProcessSpec`] variant. Mapped spot components must equal the
    /// opening market levels.
    pub initial_state: Vec<f64>,
    /// Number of independent random streams, in `1..=100_000`. Each stream
    /// yields one path, or two when `antithetic` is set.
    pub num_paths: usize,
    /// Root seed of the Philox generator. The same spec always reproduces the
    /// same paths bit for bit.
    #[serde(with = "finstack_quant_core::wire::seed")]
    #[schemars(with = "finstack_quant_core::wire::SeedWire")]
    pub seed: u64,
    /// Emit an antithetic partner after each path, driven by the negated
    /// normal draws of the same stream.
    pub antithetic: bool,
    /// Run independent groups on native workers. Must be false on WASM.
    pub use_parallel: bool,
}

impl ExposurePathSpec {
    /// Full simulation on explicit year-fraction times.
    fn on_times(&self, times: Vec<f64>) -> PathSimulationSpec {
        PathSimulationSpec {
            process: self.process.clone(),
            scheme: self.scheme,
            initial_state: self.initial_state.clone(),
            time_grid: TimeGridSpec::Times { times },
            num_paths: self.num_paths,
            seed: self.seed,
            antithetic: self.antithetic,
            use_parallel: self.use_parallel,
        }
    }
}

fn agreement(left: f64, right: f64) -> bool {
    (left - right).abs() <= 32.0 * f64::EPSILON * left.abs().max(right.abs()).max(1.0)
}

fn monetary_spot(market: &MarketContext, id: &PriceId) -> Result<f64> {
    let price = market.get_price(id.as_str())?.get_price().ok_or_else(|| {
        Error::invalid_input(format!("Exposure spot '{id}' must be a monetary scalar"))
    })?;
    let level = price.amount();
    if !level.is_finite() || level <= 0.0 {
        return Err(Error::invalid_input(format!(
            "Exposure spot '{id}' must be positive and finite"
        )));
    }
    Ok(level)
}

/// Instrument-held observations a path step crosses, recorded on the path.
///
/// Each position's instrument records the levels its own resets or
/// observations need over `[old_date, date)` at the path market as it stands
/// at `old_date` (for example an equity total-return swap's period-start
/// level). Returns the replacement positions, or `None` when no instrument
/// changed.
fn observe_crossed_levels(
    portfolio: &Portfolio,
    market: &MarketContext,
    old_date: Date,
    date: Date,
) -> Result<Option<Vec<crate::position::Position>>> {
    let mut positions = None::<Vec<crate::position::Position>>;
    for (index, position) in portfolio.positions().iter().enumerate() {
        let instrument = &position.instrument;
        if let Some(rolled) = instrument.horizon_observed_state(
            market,
            old_date,
            date,
            instrument.default_model(),
            HorizonHold {
                observations: true,
                volatility: false,
            },
        )? {
            let updated = positions.get_or_insert_with(|| portfolio.positions().to_vec());
            updated[index].instrument = rolled.into();
        }
    }
    Ok(positions)
}

/// Roll one path market from `old_date` to `date` and apply the step's factor moves.
///
/// The scenario engine stages every newly released benchmark reset at the
/// raw forward projected from the opening path market. Observations
/// already in the market, published or fixed on an earlier step, keep their
/// recorded values. The factor moves for the step then apply on the rolled
/// curves, so a crossed reset does not see the move simulated to `date`.
fn roll_market(
    market: &mut MarketContext,
    portfolio: &Portfolio,
    old_date: Date,
    date: Date,
    mut shocks: Vec<OperationSpec>,
    engine: &ScenarioEngine,
) -> Result<()> {
    let mut inventory = portfolio
        .positions()
        .iter()
        .map(|position| position.instrument.clone_box())
        .collect();
    shocks.insert(
        0,
        OperationSpec::TimeRollForward {
            period: date.to_string(),
            apply_shocks: true,
            roll_mode: TimeRollMode::ExactDate,
            policy: finstack_quant_scenarios::TimeRollPolicy {
                fixings: finstack_quant_scenarios::RollFixings::Project,
                volatility: finstack_quant_scenarios::RollVolatility::ConstantTenor,
                carry: false,
                hazard_rolls: vec![],
            },
        },
    );
    let shock = ScenarioSpec {
        id: "exposure-path-step".into(),
        name: None,
        description: None,
        operations: shocks,
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };
    let mut ctx = ExecutionContext {
        market,
        model: None,
        instruments: Some(&mut inventory),
        calendar: None,
        as_of: old_date,
    };
    let result = engine
        .apply(&shock, &mut ctx)
        .map_err(|err| Error::scenario(err.kind(), err.to_string()))?;
    if ctx.as_of != date || !result.warnings.is_empty() {
        return Err(Error::invalid_input(format!(
            "Exposure step ending {date} did not complete: {:?}",
            result.warnings
        )));
    }
    Ok(())
}

/// Compute dated expected positive and negative exposure with the elected collateral basis.
///
/// Rolls one market per path date, applies the elected factor moves, and
/// prices the admitted book in its reporting currency before taking positive
/// and negative parts. A rate state supplies successive changes in annual
/// decimal rates on its selected curve, on top of its deterministic roll.
/// A floating reset crossed between two path dates fixes at the forward
/// projected on that path's market at the earlier date; published and
/// earlier-fixed observations keep their recorded values. Likewise an
/// instrument-held observation crossed between two path dates (an equity
/// total-return swap's reset level, a variance swap's close) records the
/// path's level at the earlier date and stays with that path.
/// The process runs on the observation dates as ACT/365 Fixed year
/// fractions from the valuation date.
/// Spot states are absolute levels and must match the initial market.
///
/// # Arguments
/// * `portfolio` - Positions in one legally nettable set and its reporting currency.
/// * `market` - Immutable source market with the admitted risk factors, opening spot levels and pricing dependencies.
/// * `pricing` - Valuation and FX conversion basis shared by all path dates.
/// * `spec` - Calendar observation grid, netting record, exact market factor coordinates and process inputs.
///
/// # Errors
/// Returns an error for incompatible state/date grids, missing market data,
/// a failed roll, unavailable FX, or any incomplete instrument valuation.
pub fn portfolio_exposure_profile(
    portfolio: &Portfolio,
    market: &MarketContext,
    pricing: &FinstackConfig,
    spec: &ExposureSimulationConfig,
) -> Result<ExposureProfile> {
    let dates = &spec.dates;
    if dates.len() < 2
        || dates.first() != Some(&portfolio.as_of)
        || dates.windows(2).any(|pair| pair[0] >= pair[1])
    {
        return Err(Error::invalid_input(
            "Exposure dates must start at valuation and strictly increase",
        ));
    }
    let times: Vec<_> = dates
        .iter()
        .map(|date| (*date - portfolio.as_of).whole_days() as f64 / 365.0)
        .collect();
    let admitted: BTreeSet<_> = spec.position_ids.iter().map(String::as_str).collect();
    let actual: BTreeSet<_> = portfolio
        .positions()
        .iter()
        .map(|position| position.position_id.as_str())
        .collect();
    let named_scope = matches!(&spec.netting_set, NettingSetId::Bilateral { counterparty_id, csa_id }
        if !counterparty_id.trim().is_empty() && !csa_id.trim().is_empty());
    if !named_scope
        || spec.netting_source_id.trim().is_empty()
        || actual.is_empty()
        || admitted != actual
        || admitted.len() != spec.position_ids.len()
    {
        return Err(Error::invalid_input(
            "Exposure requires an explicit single netting scope for the exact position IDs",
        ));
    }
    let cash_vm = spec
        .cash_vm
        .as_ref()
        .map(|vm| {
            CashVmSchedule::prepare(
                vm,
                &spec.netting_set,
                market,
                portfolio.base_currency,
                dates,
            )
        })
        .transpose()?;
    let simulated = simulate_paths(&spec.simulation.on_times(times.clone()))?;
    let mut targets = BTreeSet::new();
    if spec.factors.is_empty() {
        return Err(Error::invalid_input(
            "Exposure simulation needs at least one factor mapping",
        ));
    }
    for factor in &spec.factors {
        if factor.state_index() >= simulated.dim || !targets.insert(factor.target()) {
            return Err(Error::invalid_input(
                "Exposure factor state index is invalid or its market target is duplicated",
            ));
        }
        factor.check_state(market, portfolio.as_of, &simulated.values[..simulated.dim])?;
    }

    let mut sums = vec![[NeumaierAccumulator::new(); 3]; dates.len()];
    let options = PortfolioValuationOptions {
        strict_risk: true,
        metrics: RequestedMetrics::Only(Vec::new()),
    };
    let opening = value_portfolio_at(portfolio, market, pricing, &options, portfolio.as_of)?
        .total_base_currency;
    let stride = dates
        .len()
        .checked_mul(simulated.dim)
        .ok_or_else(|| Error::invalid_input("Exposure simulation path stride overflowed"))?;
    let expected_values = simulated
        .num_simulated_paths
        .checked_mul(stride)
        .ok_or_else(|| Error::invalid_input("Exposure simulation buffer size overflowed"))?;
    if stride == 0 || simulated.values.len() != expected_values {
        return Err(Error::invalid_input(
            "Exposure simulation path buffer shape does not match dates and state dimension",
        ));
    }

    let run = ExposureRun {
        portfolio,
        market,
        pricing,
        spec,
        dates,
        dim: simulated.dim,
        opening,
        cash_vm: cash_vm.as_ref(),
        profile: EvaluationProfile::strict_metrics(&[]),
        position_execution: if simulated.num_simulated_paths >= PATH_PARALLEL_MIN_PATHS {
            PositionExecution::Serial
        } else {
            PositionExecution::Auto
        },
    };

    let batch_stride = PATH_BATCH_SIZE
        .checked_mul(stride)
        .ok_or_else(|| Error::invalid_input("Exposure simulation batch stride overflowed"))?;
    for batch in simulated.values.chunks(batch_stride) {
        let engine = ScenarioEngine::with_config(pricing.clone());
        let batch_paths: Vec<&[f64]> = batch.chunks_exact(stride).collect();
        let batch_results =
            finstack_quant_core::parallel::try_map_ordered(&batch_paths, |&path| {
                run.simulate_path(path, &engine)
            })?;
        for path_marks in batch_results {
            for (sum, [mtm, pos, neg]) in sums.iter_mut().zip(path_marks) {
                sum[0].add(mtm)?;
                sum[1].add(pos)?;
                sum[2].add(neg)?;
            }
        }
    }

    let source_id = content_hash(&(portfolio.to_spec(), market, pricing, spec))?;
    let path_count = simulated.num_simulated_paths;
    let basis = if cash_vm.is_some() {
        ExposureBasis::SimulatedCashVm {
            source_id,
            path_count,
        }
    } else {
        ExposureBasis::SimulatedUncollateralized {
            source_id,
            path_count,
        }
    };
    let mut profile = ExposureProfile {
        as_of: portfolio.as_of,
        currency: portfolio.base_currency,
        basis,
        dates: dates.clone(),
        times,
        mtm_values: Vec::with_capacity(dates.len()),
        epe: Vec::with_capacity(dates.len()),
        ene: Vec::with_capacity(dates.len()),
        diagnostics: ExposureDiagnostics {
            market_roll_failures: 0,
            valuation_failures: 0,
            total_time_points: dates.len(),
        },
    };
    let count = simulated.num_simulated_paths as f64;
    for [mtm, epe, ene] in sums {
        profile.mtm_values.push(mtm.get_total()? / count);
        profile.epe.push(epe.get_total()? / count);
        profile.ene.push(ene.get_total()? / count);
    }
    profile.validate()?;
    Ok(profile)
}

/// Read-only simulation context shared across Monte Carlo path evaluations.
struct ExposureRun<'a> {
    portfolio: &'a Portfolio,
    market: &'a MarketContext,
    pricing: &'a FinstackConfig,
    spec: &'a ExposureSimulationConfig,
    dates: &'a [Date],
    dim: usize,
    opening: Money,
    cash_vm: Option<&'a CashVmSchedule>,
    profile: EvaluationProfile,
    position_execution: PositionExecution,
}

impl ExposureRun<'_> {
    fn value_path_date(
        &self,
        portfolio: &Portfolio,
        market: &MarketContext,
        date: Date,
    ) -> Result<Money> {
        let mut plan = PortfolioEvaluationPlan::new(self.pricing);
        let market_state = plan.register_market(Cow::Borrowed(market), date);
        let portfolio_state = plan.register_portfolio(Cow::Borrowed(portfolio));
        let eval_id = plan.register_evaluation(
            market_state,
            portfolio_state,
            self.profile.clone(),
            self.position_execution,
        )?;
        Ok(plan.execute().take_valuation(eval_id)?.total_base_currency)
    }

    fn simulate_path(&self, path: &[f64], engine: &ScenarioEngine) -> Result<Vec<[f64; 3]>> {
        let mut path_market = self.market.clone();
        let mut path_book = Cow::Borrowed(self.portfolio);
        let mut path_vm = self.cash_vm.map(PathCashVm::new);
        let mut marks = Vec::with_capacity(self.dates.len());
        for (index, (state, &date)) in path.chunks_exact(self.dim).zip(self.dates).enumerate() {
            let mark = if index == 0 {
                self.opening
            } else {
                if let Some(vm) = &mut path_vm {
                    vm.advance(&path_market, self.dates[index - 1], date)?;
                }
                let previous = &path[(index - 1) * self.dim..index * self.dim];
                let shocks = self
                    .spec
                    .factors
                    .iter()
                    .map(|factor| factor.operation(&path_market, date, previous, state))
                    .collect::<Result<Vec<_>>>()?;
                let observed = observe_crossed_levels(
                    path_book.as_ref(),
                    &path_market,
                    self.dates[index - 1],
                    date,
                )?;
                roll_market(
                    &mut path_market,
                    path_book.as_ref(),
                    self.dates[index - 1],
                    date,
                    shocks,
                    engine,
                )?;
                if let Some(positions) = observed {
                    path_book.to_mut().set_positions(positions)?;
                }
                for factor in &self.spec.factors {
                    factor.check_state(&path_market, date, state)?;
                }
                self.value_path_date(path_book.as_ref(), &path_market, date)?
            };
            let net = match &mut path_vm {
                Some(vm) => vm.net_mark(mark, date)?,
                None => mark,
            }
            .amount();
            marks.push([mark.amount(), net.max(0.0), (-net).max(0.0)]);
        }
        Ok(marks)
    }
}

/// Simulate the dated exposure of one contractual instrument.
///
/// # Arguments
/// * `instrument` - Validated instrument to revalue at its contractual size and direction.
/// * `currency` - Reporting currency used by the exposure profile.
/// * `market` - Immutable market snapshot with the admitted factor dependencies.
/// * `pricing` - Shared valuation and reporting FX basis.
/// * `spec` - Dated path and netting evidence. Its one position ID equals the instrument ID.
///
/// # Errors
/// Rejects an empty grid or inconsistent identity, and propagates the same
/// path, data and revaluation checks as [`portfolio_exposure_profile`].
pub fn instrument_exposure_profile(
    instrument: &dyn finstack_quant_valuations::instruments::Instrument,
    currency: Currency,
    market: &MarketContext,
    pricing: &FinstackConfig,
    spec: &ExposureSimulationConfig,
) -> Result<ExposureProfile> {
    let date = spec.dates.first().copied().ok_or_else(|| {
        Error::invalid_input(
            "Instrument exposure requires the valuation date as its first observation",
        )
    })?;
    let position = crate::position::Position::new(
        instrument.id(),
        "instrument",
        instrument.id(),
        instrument.clone_box().into(),
        1.0,
        crate::position::PositionUnit::Units,
    )?;
    let portfolio = Portfolio::builder("instrument-exposure")
        .base_currency(currency)
        .as_of(date)
        .entity(crate::types::Entity::new("instrument"))
        .position(position)
        .build()?;
    portfolio_exposure_profile(&portfolio, market, pricing, spec)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::position::{Position, PositionUnit};
    use crate::types::Entity;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::money::Money;
    use finstack_quant_models::monte_carlo::process::gbm::GbmParams;
    use finstack_quant_models::monte_carlo::simulate::{ProcessSpec, SchemeSpec};
    use finstack_quant_valuations::instruments::{Instrument, equity::spot::Equity};
    use std::sync::Arc;
    use time::macros::date;

    #[test]
    fn exposure_reprices_each_date_and_keeps_the_signed_position_basis() {
        let as_of = date!(2025 - 01 - 02);
        let dates = vec![as_of, date!(2025 - 04 - 02), date!(2025 - 07 - 02)];
        // ACT/365F at days 0, 90 and 181.
        let times = vec![0., 0.2465753424657534, 0.4958904109589041];
        let equity =
            Equity::new("equity", "STOCK", Currency::USD, 1.0, "USD").with_spot_id("STOCK-SPOT");
        let position = Position::new(
            "short-stock",
            "entity",
            equity.id(),
            Arc::new(equity.clone()),
            -2.0,
            PositionUnit::Units,
        )
        .expect("signed position");
        let book = Portfolio::builder("test-paths")
            .entity(Entity::new("entity"))
            .base_currency(Currency::USD)
            .as_of(as_of)
            .position(position)
            .build()
            .expect("book");
        let market = MarketContext::new().insert_price(
            "STOCK-SPOT",
            MarketScalar::price(Money::new(100.0, Currency::USD).expect("fixed opening price")),
        );
        let mut spec = ExposureSimulationConfig {
            dates,
            position_ids: vec!["short-stock".into()],
            cash_vm: None,
            netting_set: NettingSetId::bilateral("counterparty", "scope"),
            netting_source_id: "approved-stochastic-fixture".into(),
            factors: vec![ExposureFactor::Equity {
                state: 0,
                price_id: "STOCK-SPOT".into(),
            }],
            simulation: ExposurePathSpec {
                process: ProcessSpec::Gbm(
                    GbmParams::new(0.05, 0.0, 0.0).expect("deterministic drift"),
                ),
                scheme: SchemeSpec::Exact,
                initial_state: vec![100.0],
                num_paths: 4,
                seed: 12,
                antithetic: true,
                use_parallel: false,
            },
        };
        let before = content_hash(&market).expect("opening market identity");
        let pricing = FinstackConfig::default();
        let profile =
            portfolio_exposure_profile(&book, &market, &pricing, &spec).expect("dated path prices");
        // The process runs on the observation dates as ACT/365F year fractions.
        assert_eq!(profile.times, times);
        assert_eq!(profile.epe, vec![0.0; 3]);
        assert_eq!(profile.mtm_values[0], -200.0);
        // Deterministic 5% continuous drift, two shares short.
        for (i, mtm, ene) in [
            (0, -200., 200.),
            (1, -202.48101593267728, 202.48101593267728),
            (2, -205.020892195825, 205.020892195825),
        ] {
            assert!((profile.mtm_values[i] - mtm).abs() < 1e-9);
            assert!((profile.ene[i] - ene).abs() < 1e-9);
        }
        assert_eq!(content_hash(&market).expect("immutable market"), before);
        spec.simulation.initial_state[0] = 90.0;
        assert!(portfolio_exposure_profile(&book, &market, &pricing, &spec).is_err());
        spec.simulation.initial_state[0] = 100.0;
        spec.position_ids = vec!["equity".into()];
        let single = instrument_exposure_profile(&equity, Currency::USD, &market, &pricing, &spec)
            .expect("standalone route uses the same factor paths");
        assert_eq!(single.ene, vec![0.; 3]);
        for (i, amount) in [100., 101.24050796633864, 102.5104460979125]
            .into_iter()
            .enumerate()
        {
            assert!((single.epe[i] - amount).abs() < 1e-9);
            assert!((single.mtm_values[i] - amount).abs() < 1e-9);
        }
    }

    #[test]
    fn fx_state_replaces_the_dated_quote_before_reporting_conversion() {
        use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};

        let as_of = date!(2025 - 01 - 02);
        let final_date = date!(2026 - 01 - 02);
        let fx = FxMatrix::new(Arc::new(SimpleFxProvider::new()), None);
        for (date, rate) in [(as_of, 1.2), (final_date, 1.4)] {
            fx.set_quote_on(
                Currency::EUR,
                Currency::USD,
                date,
                FxConversionPolicy::CashflowDate,
                rate,
            )
            .expect("dated EUR/USD fixing");
        }
        let equity =
            Equity::new("eur-equity", "STOCK", Currency::EUR, 1.0, "EUR").with_spot_id("EURO-SPOT");
        let market = MarketContext::new()
            .insert_price(
                "EURO-SPOT",
                MarketScalar::price(Money::from((100_i64, Currency::EUR))),
            )
            .insert_fx(fx);
        let spec = ExposureSimulationConfig {
            dates: vec![as_of, final_date],
            position_ids: vec!["eur-equity".into()],
            cash_vm: None,
            netting_set: NettingSetId::bilateral("currency-dealer", "scope"),
            netting_source_id: "approved-fx-fixture".into(),
            factors: vec![ExposureFactor::Fx {
                state: 0,
                base: Currency::EUR,
                quote: Currency::USD,
            }],
            simulation: ExposurePathSpec {
                process: ProcessSpec::Gbm(
                    GbmParams::new(0.10, 0.0, 0.0).expect("deterministic drift"),
                ),
                scheme: SchemeSpec::Exact,
                initial_state: vec![1.2],
                num_paths: 2,
                seed: 42,
                antithetic: false,
                use_parallel: false,
            },
        };
        let profile = instrument_exposure_profile(
            &equity,
            Currency::USD,
            &market,
            &FinstackConfig::default(),
            &spec,
        )
        .expect("dated FX should match the simulated level at every mark");
        // EUR 100 at USD 1.20, one year of 10% continuous FX drift.
        assert_eq!(profile.ene, vec![0.; 2]);
        for (i, amount) in [120., 132.62051016907773].into_iter().enumerate() {
            assert!((profile.epe[i] - amount).abs() < 1e-9);
            assert!((profile.mtm_values[i] - amount).abs() < 1e-9);
        }
    }

    #[test]
    fn rate_path_applies_decimal_changes_to_the_rolled_discount_curve() {
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_core::math::Compounding;
        use finstack_quant_valuations::instruments::fixed_income::bond::Bond;

        let as_of = date!(2025 - 01 - 02);
        let final_date = date!(2026 - 01 - 02);
        let maturity = date!(2027 - 01 - 04);
        let bond = Bond::zero_coupon(
            "bond",
            Money::from((1_000_i64, Currency::USD)),
            as_of,
            maturity,
            Compounding::Continuous,
            "discount",
        )
        .expect("fixed redemption");
        let market = MarketContext::new()
            .insert(
                DiscountCurve::flat("discount", as_of, 0.04, DayCount::Act365F)
                    .expect("flat discount curve"),
            )
            .expect("opening discount");
        let spec = ExposureSimulationConfig {
            dates: vec![as_of, final_date],
            position_ids: vec!["bond".into()],
            cash_vm: None,
            netting_set: NettingSetId::bilateral("cash-dealer", "scope"),
            netting_source_id: "admitted-rate-fixture".into(),
            factors: vec![ExposureFactor::Rate {
                state: 0,
                curve_kind: CurveKind::Discount,
                curve_id: "discount".into(),
                discount_curve_id: None,
            }],
            simulation: ExposurePathSpec {
                process: ProcessSpec::Gbm(
                    GbmParams::new(0.22314355131420976, 0., 0.)
                        .expect("deterministic annual increase from 4% to 5%"),
                ),
                scheme: SchemeSpec::Exact,
                initial_state: vec![0.04],
                num_paths: 2,
                seed: 42,
                antithetic: false,
                use_parallel: false,
            },
        };
        let profile = instrument_exposure_profile(
            &bond,
            Currency::USD,
            &market,
            &FinstackConfig::default(),
            &spec,
        )
        .expect("zero coupon reprices after the roll and 100 bp move");
        // USD 1,000 due in 732 and 367 ACT/365F days at continuous 4% and 5%.
        assert_eq!(profile.ene, vec![0.; 2]);
        for (i, amount) in [922.9140416873828, 950.9688493963306]
            .into_iter()
            .enumerate()
        {
            assert!((profile.epe[i] - amount).abs() < 1e-8);
            assert!((profile.mtm_values[i] - amount).abs() < 1e-8);
        }
    }

    #[test]
    fn floating_resets_crossed_on_a_path_fix_from_the_rolled_forward_curve() {
        use finstack_quant_core::dates::{DayCount, Tenor};
        use finstack_quant_core::market_data::scalars::{
            ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
        };
        use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
        use finstack_quant_valuations::instruments::rates::irs::InterestRateSwap;

        // USD 10m payer, 3M SOFR with a two-day reset lag, 2024-01-02 to
        // 2029-01-02. The first step crosses the 2023-12-28 and March 2024
        // resets into a published history, the second passes maturity and
        // the third starts after it.
        let swap = InterestRateSwap::example().expect("example swap");
        let as_of = date!(2023 - 12 - 01);
        let dates = vec![
            as_of,
            date!(2024 - 05 - 01),
            date!(2029 - 01 - 10),
            date!(2029 - 06 - 01),
        ];
        let discount =
            DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("flat OIS");
        let forward =
            ForwardCurve::from_discount_curve("USD-SOFR-3M", &discount, Some(Tenor::quarterly()));
        let market = MarketContext::new()
            .insert(discount)
            .expect("discount")
            .insert(forward)
            .expect("forward")
            .insert_series(
                ScalarTimeSeries::new(
                    "FIXING:USD-SOFR-3M",
                    vec![
                        (date!(2023 - 11 - 29), 0.053),
                        (date!(2023 - 11 - 30), 0.053),
                    ],
                    None,
                    SeriesInterpolation::Step,
                    SeriesExtrapolation::Error,
                )
                .expect("published fixings"),
            );
        let factor = ExposureFactor::Rate {
            state: 0,
            curve_kind: CurveKind::Forward,
            curve_id: "USD-SOFR-3M".into(),
            discount_curve_id: None,
        };
        let spec = ExposureSimulationConfig {
            dates: dates.clone(),
            position_ids: vec![swap.id().to_string()],
            cash_vm: None,
            netting_set: NettingSetId::bilateral("rates-dealer", "scope"),
            netting_source_id: "admitted-swap-fixture".into(),
            factors: vec![factor],
            simulation: ExposurePathSpec {
                // Zero drift and volatility: every step moves the rate by 0 bp.
                process: ProcessSpec::Gbm(GbmParams::new(0.0, 0.0, 0.0).expect("constant rate")),
                scheme: SchemeSpec::Exact,
                initial_state: vec![0.04],
                num_paths: 2,
                seed: 7,
                antithetic: false,
                use_parallel: false,
            },
        };
        let pricing = FinstackConfig::default();
        let profile = instrument_exposure_profile(&swap, Currency::USD, &market, &pricing, &spec)
            .expect("crossed resets fix on the path market");

        // SCENARIOS-013. Independent QuantLib 1.44.1 controls on the original
        // USD 10m swap. Allow 1e-6 USD for accumulated binary64 discount and
        // forward rounding across 30 payments. The two elapsed dates are
        // after final settlement, with no remaining exposure.
        for (index, mark, positive, negative) in [
            (0, 19908.136742235394, 19908.136742235394, 0.0),
            (1, -80301.44376485585, 0.0, 80301.44376485585),
            (2, 0.0, 0.0, 0.0),
            (3, 0.0, 0.0, 0.0),
        ] {
            assert!(
                (profile.mtm_values[index] - mark).abs() < 1e-6,
                "mark at {}: {} vs {mark}",
                dates[index],
                profile.mtm_values[index]
            );
            assert!((profile.epe[index] - positive).abs() < 1e-6);
            assert!((profile.ene[index] - negative).abs() < 1e-6);
        }
        // Keep the original exact transport check across the standalone
        // tenor interface and the path engine's absolute-date interface.
        let engine = ScenarioEngine::with_config(pricing);
        let mut reference = market.clone();
        let mut book: Vec<Box<dyn Instrument>> = vec![Box::new(swap.clone())];
        let mut expected = vec![swap.value(&market, as_of).expect("opening").amount()];
        // Elapsed civil days, independently counted on the stated dates.
        for (pair, period) in dates.windows(2).zip(["152D", "1715D", "142D"]) {
            let step = ScenarioSpec {
                id: "reference-roll".into(),
                name: None,
                description: None,
                operations: vec![
                    OperationSpec::TimeRollForward {
                        period: period.into(),
                        apply_shocks: true,
                        roll_mode: TimeRollMode::CalendarDays,
                        policy: finstack_quant_scenarios::TimeRollPolicy {
                            fixings: finstack_quant_scenarios::RollFixings::Project,
                            volatility: finstack_quant_scenarios::RollVolatility::ConstantTenor,
                            carry: false,
                            hazard_rolls: vec![],
                        },
                    },
                    OperationSpec::CurveParallelBp {
                        curve_kind: CurveKind::Forward,
                        curve_id: "USD-SOFR-3M".into(),
                        discount_curve_id: None,
                        bp: 0.0,
                    },
                ],
                priority: 0,
                template_lineage: Vec::new(),
                resolution_mode: Default::default(),
            };
            let mut ctx = ExecutionContext {
                market: &mut reference,
                model: None,
                instruments: Some(&mut book),
                calendar: None,
                as_of: pair[0],
            };
            engine.apply(&step, &mut ctx).expect("reference roll");
            assert_eq!(ctx.as_of, pair[1]);
            expected.push(swap.value(&reference, pair[1]).expect("rolled").amount());
        }
        // Before maturity the mark is live; past it the swap has no cash left.
        assert!(expected[1] != 0.0);
        assert_eq!(&expected[2..], &[0.0, 0.0]);
        assert_eq!(profile.mtm_values, expected);
        assert_eq!(profile.epe, [expected[0], 0.0, 0.0, 0.0]);
        assert_eq!(profile.ene.len(), 4);
        assert_eq!(profile.ene[0], 0.0);
        assert_eq!(profile.ene[1] + expected[1], 0.0);
        assert_eq!(&profile.ene[2..], &[0.0, 0.0]);
    }

    #[test]
    fn cash_vm_tracks_pending_calls_and_deducts_only_settled_cash() {
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_margin::types::CsaSpec;

        let dates = [
            date!(2025 - 01 - 02),
            date!(2025 - 01 - 03),
            date!(2025 - 01 - 06),
        ];
        let mut terms = CsaSpec::regulatory(Currency::USD, "test-cash-csa", "collateral", None)
            .expect("USD CSA");
        terms.vm_params.threshold = Money::from((50_i64, Currency::USD));
        terms.vm_params.mta = Money::from((0_i64, Currency::USD));
        terms.vm_params.rounding = Money::from((0_i64, Currency::USD));
        terms.vm_params.independent_amount = Money::from((0_i64, Currency::USD));
        terms.vm_params.settlement_lag = 1;
        let market = MarketContext::new()
            .insert(
                DiscountCurve::flat("collateral", dates[0], 0.0, DayCount::Act365F)
                    .expect("flat collateral discount"),
            )
            .expect("opening collateral market");
        let scope = NettingSetId::bilateral("counterparty", "test-cash-csa");
        let authored = ExposureCashVm {
            terms,
            opening_settled: Money::from((0_i64, Currency::USD)),
        };
        let schedule = CashVmSchedule::prepare(&authored, &scope, &market, Currency::USD, &dates)
            .expect("covered call and settlement grid");
        let mut account = PathCashVm::new(&schedule);
        let mark = Money::from((-200_i64, Currency::USD));
        assert_eq!(
            account.net_mark(mark, dates[0]).expect("pending call"),
            mark
        );
        account
            .advance(&market, dates[0], dates[1])
            .expect("dated settlement");
        assert_eq!(
            account
                .net_mark(mark, dates[1])
                .expect("settled margin")
                .amount(),
            -50.0
        );
        assert!(
            CashVmSchedule::prepare(
                &authored,
                &scope,
                &market,
                Currency::USD,
                &[dates[0], dates[2]]
            )
            .is_err()
        );
    }

    /// Exposure of `trs` at zero rates on one deterministic spot path from 100
    /// that grows at `drift` a year (ACT/365F). The financing fixings listed
    /// in `fixings` are zero.
    fn deterministic_trs_exposure(
        trs: &finstack_quant_valuations::instruments::equity::equity_trs::EquityTotalReturnSwap,
        dates: Vec<Date>,
        fixings: Vec<Date>,
        drift: f64,
    ) -> Vec<f64> {
        use finstack_quant_core::dates::{DayCount, Tenor};
        use finstack_quant_core::market_data::scalars::{
            ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
        };
        use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};

        let as_of = dates[0];
        let discount =
            DiscountCurve::flat("USD-OIS", as_of, 0.0, DayCount::Act365F).expect("zero OIS");
        let forward =
            ForwardCurve::from_discount_curve("USD-SOFR-3M", &discount, Some(Tenor::quarterly()));
        let market = MarketContext::new()
            .insert(discount)
            .expect("discount")
            .insert(forward)
            .expect("forward")
            .insert_price(
                "SPX-SPOT",
                MarketScalar::price(Money::new(100.0, Currency::USD).expect("spot")),
            )
            .insert_series(
                ScalarTimeSeries::new(
                    "FIXING:USD-SOFR-3M",
                    fixings.into_iter().map(|date| (date, 0.0)).collect(),
                    None,
                    SeriesInterpolation::Step,
                    SeriesExtrapolation::Error,
                )
                .expect("published fixings"),
            );
        let spec = ExposureSimulationConfig {
            dates,
            position_ids: vec![trs.id().to_string()],
            cash_vm: None,
            netting_set: NettingSetId::bilateral("equity-dealer", "scope"),
            netting_source_id: "admitted-trs-fixture".into(),
            factors: vec![ExposureFactor::Equity {
                state: 0,
                price_id: "SPX-SPOT".into(),
            }],
            simulation: ExposurePathSpec {
                process: ProcessSpec::Gbm(
                    GbmParams::new(drift, 0.0, 0.0).expect("deterministic drift"),
                ),
                scheme: SchemeSpec::Exact,
                initial_state: vec![100.0],
                num_paths: 2,
                seed: 3,
                antithetic: false,
                use_parallel: false,
            },
        };
        instrument_exposure_profile(
            trs,
            Currency::USD,
            &market,
            &FinstackConfig::default(),
            &spec,
        )
        .expect("the crossed reset records the path level")
        .mtm_values
    }

    /// Receive the USD 5m SPX total return, quarterly resets with no payment
    /// lag, zero financing spread and no dividends.
    fn zero_spread_trs(
        initial_level: f64,
    ) -> finstack_quant_valuations::instruments::equity::equity_trs::EquityTotalReturnSwap {
        let mut trs =
            finstack_quant_valuations::instruments::equity::equity_trs::EquityTotalReturnSwap::example()
                .expect("example TRS");
        trs.underlying.div_yield_id = None;
        trs.initial_level = Some(initial_level);
        trs.financing_leg.spread_bp = rust_decimal::Decimal::ZERO;
        trs
    }

    #[test]
    fn equity_trs_resets_crossed_on_a_path_record_the_path_level() {
        // Struck at 100 from 2024-01-01. Days 0, 87 and 91: the 2024-04-01
        // reset falls between the last two.
        let as_of = date!(2024 - 01 - 02);
        let values = deterministic_trs_exposure(
            &zero_spread_trs(100.0),
            vec![as_of, date!(2024 - 03 - 29), date!(2024 - 04 - 02)],
            (1..=7)
                .rev()
                .map(|days| as_of - time::Duration::days(days))
                .collect(),
            // Drift ln(1.1) * 365 / 87: spot is 110 on day 87 and
            // 110 * 1.1^(4/87) on day 91 on every path.
            0.3998645474549264,
        );
        // Day 87: 10% of USD 5m on the struck first period. Day 91: the first
        // period paid on 2024-04-01, and the second period is struck at the
        // day-87 path level 110, so its return is 1.1^(4/87) - 1 of USD 5m.
        let expected = [0.0, 500_000.0, 21_958.462_863_711_502];
        for (value, expected) in values.iter().zip(expected) {
            assert!((value - expected).abs() < 1e-6, "{value} vs {expected}");
        }
    }

    #[test]
    fn equity_trs_weekend_reset_reads_the_path_on_the_next_trading_day() {
        // Struck at 90 on 2024-11-15. The Saturday 2025-02-15 boundary resets
        // on Tuesday the 18th, after Presidents' Day, and pays that day.
        let mut trs = zero_spread_trs(90.0);
        trs.schedule.start = date!(2024 - 11 - 15);
        trs.schedule.end = date!(2025 - 11 - 15);
        trs.schedule
            .params
            .update(|input| input.calendar_id = Some("nyse".into()))
            .expect("valid schedule update");
        let values = deterministic_trs_exposure(
            &trs,
            vec![
                date!(2025 - 02 - 14),
                date!(2025 - 02 - 18),
                date!(2025 - 02 - 19),
            ],
            // The deposits of the two periods fix two business days earlier.
            vec![date!(2024 - 11 - 13), date!(2025 - 02 - 13)],
            // Drift ln(1.1) * 365 / 4: spot is 100, 110 and 110 * 1.1^(1/4).
            8.697_053_907_144_65,
        );
        // Friday: 100 / 90 - 1 of USD 5m. Tuesday: the first period has paid
        // and the second opens at that day's 110, so nothing is owed.
        // Wednesday: 1.1^(1/4) - 1 of USD 5m. A reset read at Friday's 100
        // would instead show 10% on Tuesday.
        let expected = [555_555.555_555_555_5, 0.0, 120_568.445_422_225_56];
        for (value, expected) in values.iter().zip(expected) {
            assert!((value - expected).abs() < 1e-6, "{value} vs {expected}");
        }
    }

    #[test]
    fn multi_batch_stochastic_exposure_is_deterministic_on_immutable_and_resetting_books() {
        use finstack_quant_core::dates::{DayCount, Tenor};
        use finstack_quant_core::market_data::scalars::{
            ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
        };
        use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
        use finstack_quant_core::math::Compounding;
        use finstack_quant_valuations::instruments::fixed_income::bond::Bond;

        // 150 antithetic streams = 300 simulated paths (> PATH_BATCH_SIZE = 256).
        let as_of = date!(2024 - 01 - 02);
        let dates = vec![as_of, date!(2024 - 03 - 29), date!(2024 - 04 - 02)];
        let discount = DiscountCurve::flat("USD-OIS", as_of, 0.03, DayCount::Act365F).expect("OIS");
        let forward =
            ForwardCurve::from_discount_curve("USD-SOFR-3M", &discount, Some(Tenor::quarterly()));
        let market = MarketContext::new()
            .insert(discount)
            .expect("discount")
            .insert(forward)
            .expect("forward")
            .insert_price(
                "SPX-SPOT",
                MarketScalar::price(Money::new(100.0, Currency::USD).expect("spot")),
            )
            .insert_series(
                ScalarTimeSeries::new(
                    "FIXING:USD-SOFR-3M",
                    (1..=7)
                        .rev()
                        .map(|days| (as_of - time::Duration::days(days), 0.03))
                        .collect(),
                    None,
                    SeriesInterpolation::Step,
                    SeriesExtrapolation::Error,
                )
                .expect("fixings"),
            );
        let pricing = FinstackConfig::default();
        let market_hash = content_hash(&market).expect("market hash");

        // 1. Non-mutating portfolio (Equity + Bond): exercises zero-clone Cow::Borrowed across 300 paths.
        let equity =
            Equity::new("spx-eq", "SPX", Currency::USD, 1.0, "USD-OIS").with_spot_id("SPX-SPOT");
        let bond = Bond::zero_coupon(
            "zc-bond",
            Money::from((1_000_i64, Currency::USD)),
            as_of,
            date!(2025 - 01 - 02),
            Compounding::Continuous,
            "USD-OIS",
        )
        .expect("bond");
        let immutable_book = Portfolio::builder("immutable-stochastic")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("DESK"))
            .position(
                Position::new(
                    "eq",
                    "DESK",
                    equity.id().to_owned(),
                    Arc::new(equity),
                    10.0,
                    PositionUnit::Units,
                )
                .expect("eq"),
            )
            .position(
                Position::new(
                    "bond",
                    "DESK",
                    bond.id().to_owned(),
                    Arc::new(bond),
                    -1.0,
                    PositionUnit::Units,
                )
                .expect("bond"),
            )
            .build()
            .expect("immutable book");

        let immutable_spec = ExposureSimulationConfig {
            dates: dates.clone(),
            position_ids: vec!["eq".into(), "bond".into()],
            cash_vm: None,
            netting_set: NettingSetId::bilateral("dealer", "csa-1"),
            netting_source_id: "multi-batch-immutable".into(),
            factors: vec![ExposureFactor::Equity {
                state: 0,
                price_id: "SPX-SPOT".into(),
            }],
            simulation: ExposurePathSpec {
                process: ProcessSpec::Gbm(GbmParams::new(0.03, 0.0, 0.25).expect("gbm")),
                scheme: SchemeSpec::Exact,
                initial_state: vec![100.0],
                num_paths: 150,
                seed: 2025,
                antithetic: true,
                use_parallel: false,
            },
        };
        let run1 = portfolio_exposure_profile(&immutable_book, &market, &pricing, &immutable_spec)
            .expect("first immutable run");
        let run2 = portfolio_exposure_profile(&immutable_book, &market, &pricing, &immutable_spec)
            .expect("second immutable run");
        assert_eq!(run1.mtm_values, run2.mtm_values);
        assert_eq!(run1.epe, run2.epe);
        assert_eq!(run1.ene, run2.ene);
        assert!(run1.epe.iter().all(|v| v.is_finite() && *v >= 0.0));
        assert!(run1.ene.iter().all(|v| v.is_finite() && *v >= 0.0));
        assert!(run1.epe[2] > 0.0 && run1.ene[2] > 0.0);
        assert_eq!(content_hash(&market).expect("unchanged hash"), market_hash);

        // 2. Path-stateful resetting portfolio (EquityTotalReturnSwap crossing 2024-04-01 reset):
        // exercises lazy Cow::to_mut() across 300 parallel paths without cross-path bleed.
        let trs = zero_spread_trs(100.0);
        let trs_spec = ExposureSimulationConfig {
            dates,
            position_ids: vec![trs.id().to_string()],
            cash_vm: None,
            netting_set: NettingSetId::bilateral("dealer", "csa-trs"),
            netting_source_id: "multi-batch-resetting".into(),
            factors: vec![ExposureFactor::Equity {
                state: 0,
                price_id: "SPX-SPOT".into(),
            }],
            simulation: ExposurePathSpec {
                process: ProcessSpec::Gbm(GbmParams::new(0.03, 0.0, 0.25).expect("gbm")),
                scheme: SchemeSpec::Exact,
                initial_state: vec![100.0],
                num_paths: 150,
                seed: 2025,
                antithetic: true,
                use_parallel: false,
            },
        };
        let trs1 = instrument_exposure_profile(&trs, Currency::USD, &market, &pricing, &trs_spec)
            .expect("first resetting run");
        let trs2 = instrument_exposure_profile(&trs, Currency::USD, &market, &pricing, &trs_spec)
            .expect("second resetting run");
        assert_eq!(trs1.mtm_values, trs2.mtm_values);
        assert_eq!(trs1.epe, trs2.epe);
        assert_eq!(trs1.ene, trs2.ene);
        assert!(trs1.epe[1] > 0.0 && trs1.ene[1] > 0.0);
        assert!(trs1.epe[2] > 0.0 && trs1.ene[2] > 0.0);
        assert_eq!(content_hash(&market).expect("unchanged hash"), market_hash);
    }

    #[test]
    fn parallel_exposure_returns_deterministic_lowest_index_path_error() {
        let as_of = date!(2025 - 01 - 02);
        let dates = vec![as_of, date!(2025 - 01 - 12), date!(2025 - 07 - 02)];
        let equity =
            Equity::new("equity", "STOCK", Currency::USD, 1.0, "USD").with_spot_id("STOCK-SPOT");
        let market = MarketContext::new().insert_price(
            "STOCK-SPOT",
            MarketScalar::price(Money::new(1_000.0, Currency::USD).expect("spot")),
        );
        // Short 10-day first step + long 171-day second step at sigma = 18.0:
        // path 0 survives 2025-01-12 and underflows Decimal to zero on
        // 2025-07-02 ("Exposure spot 'STOCK-SPOT' must be positive and finite"),
        // whereas later paths fail faster on 2025-01-12 ("Observation on
        // 2025-01-12..."). Lowest-index ordering must always report path 0's
        // slower error on the 3-date grid.
        let make_spec = |dates: Vec<Date>| ExposureSimulationConfig {
            dates,
            position_ids: vec![equity.id().to_string()],
            cash_vm: None,
            netting_set: NettingSetId::bilateral("dealer", "csa-err"),
            netting_source_id: "deterministic-error-fixture".into(),
            factors: vec![ExposureFactor::Equity {
                state: 0,
                price_id: "STOCK-SPOT".into(),
            }],
            simulation: ExposurePathSpec {
                process: ProcessSpec::Gbm(GbmParams::new(0.0, 0.0, 18.0).expect("extreme vol")),
                scheme: SchemeSpec::Exact,
                initial_state: vec![1_000.0],
                num_paths: 32,
                seed: 99,
                antithetic: true,
                use_parallel: false,
            },
        };
        let pricing = FinstackConfig::default();

        // Confirm at least one later path fails on step 1 (2025-01-12).
        let step1_err = instrument_exposure_profile(
            &equity,
            Currency::USD,
            &market,
            &pricing,
            &make_spec(vec![as_of, date!(2025 - 01 - 12)]),
        )
        .expect_err("a later path must fail on 2025-01-12");
        assert!(
            step1_err.to_string().contains(
                "Observation on 2025-01-12 for equity:STOCK-SPOT does not match the simulated level"
            ),
            "unexpected step-1 error: {step1_err}"
        );

        // On the full 3-date grid, path 0's slower step-2 error must still win deterministically.
        let full_spec = make_spec(dates);
        let expected = "Exposure spot 'STOCK-SPOT' must be positive and finite";
        for _ in 0..4 {
            let err =
                instrument_exposure_profile(&equity, Currency::USD, &market, &pricing, &full_spec)
                    .expect_err("extreme vol paths must fail");
            assert!(
                err.to_string().contains(expected),
                "expected lowest-index path error '{expected}', got: {err}"
            );
        }
    }
}

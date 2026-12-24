//! Historical VaR calculation engine implementation.

use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use super::super::{
    MarketHistory, MarketScenario, RiskFactorShift, RiskFactorType, UnshiftedHazardPolicy,
    apply_market_scenario, lookup_historical_vol_node, same_grid_coordinate,
};
use crate::instruments::Instrument;
use crate::pricer::PricingDispatch;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::stats::quantile_and_tail_mean_sorted;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxConversionPolicy, FxQuery};
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{FxHashMap, Result};

use finstack_quant_valuations_core::metrics::risk::{VarConfig, VarMethod};

/// VaR calculation results.
///
/// VaR and Expected Shortfall are both computed from the sorted signed
/// reporting-currency scenario P&L distribution: R-7 quantile at `p = 1 - c`
/// for VaR, and the empirical mean of exactly the lowest `p` mass for ES
/// (see [`VarResult::from_distribution`]). Empty distributions yield `None`
/// for both tail measures.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[schemars(!try_from, deny_unknown_fields)]
#[serde(try_from = "RawVarResult")]
pub struct VarResult {
    /// Value-at-Risk at specified confidence level (`None` when the scenario
    /// distribution is empty).
    ///
    /// Follows the signed P&L convention without zero clipping: negative
    /// values represent losses, and positive values are preserved on all-gain
    /// distributions.
    pub var: Option<f64>,

    /// Expected Shortfall (CVaR) at specified confidence level (`None` when the
    /// scenario distribution is empty).
    ///
    /// Same signed P&L convention as [`Self::var`], computed as the mean of
    /// exactly the lowest `1 - confidence_level` empirical mass without zero
    /// clipping. By construction `expected_shortfall <= var`.
    pub expected_shortfall: Option<f64>,

    /// Full P&L distribution from historical simulation (sorted ascending, worst first)
    pub pnl_distribution: Vec<f64>,

    /// Number of scenarios used in calculation
    pub num_scenarios: usize,

    /// Confidence level used, strictly in `(0.5, 1)`
    pub confidence_level: f64,

    /// Tail mass `(1 - confidence_level) * num_scenarios` in observation units
    pub tail_mass: f64,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RawVarResult {
    var: Option<f64>,
    expected_shortfall: Option<f64>,
    pnl_distribution: Vec<f64>,
    num_scenarios: usize,
    confidence_level: f64,
    tail_mass: f64,
}

impl TryFrom<RawVarResult> for VarResult {
    type Error = finstack_quant_core::Error;

    fn try_from(raw: RawVarResult) -> Result<Self> {
        if raw.num_scenarios != raw.pnl_distribution.len() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "VarResult num_scenarios ({}) does not match pnl_distribution length ({})",
                raw.num_scenarios,
                raw.pnl_distribution.len()
            )));
        }
        if raw.pnl_distribution.iter().any(|v| !v.is_finite())
            || raw.pnl_distribution.windows(2).any(|w| w[0] > w[1])
        {
            return Err(finstack_quant_core::Error::Validation(
                "VarResult pnl_distribution must be finite and sorted ascending".to_string(),
            ));
        }
        let rebuilt = Self::from_distribution(raw.pnl_distribution, raw.confidence_level)?;
        let carried = (raw.var, raw.expected_shortfall, raw.tail_mass);
        let expected = (rebuilt.var, rebuilt.expected_shortfall, rebuilt.tail_mass);
        if carried != expected {
            return Err(finstack_quant_core::Error::Validation(format!(
                "VarResult aggregates (var, expected_shortfall, tail_mass) = {carried:?} \
                 do not match pnl_distribution, which gives {expected:?}"
            )));
        }
        Ok(rebuilt)
    }
}

impl VarResult {
    /// Export the signed scenario P&Ls in ascending order, one value per row.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table rejects its P&L column.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![TableColumn::new(
                "pnl",
                TableColumnData::Float64(self.pnl_distribution.clone()),
            )],
            Default::default(),
        )
    }

    /// Create VaR result from P&L distribution.
    ///
    /// # Arguments
    ///
    /// * `pnl_distribution` - Unsorted P&L values from historical simulation
    /// * `confidence_level` - Confidence level in `(0.5, 1)` for VaR/ES calculation
    pub fn from_distribution(
        mut pnl_distribution: Vec<f64>,
        confidence_level: f64,
    ) -> Result<Self> {
        VarConfig::new(confidence_level).validate()?;

        pnl_distribution.sort_unstable_by(f64::total_cmp);

        let num_scenarios = pnl_distribution.len();

        if num_scenarios == 0 {
            return Ok(Self {
                var: None,
                expected_shortfall: None,
                pnl_distribution,
                num_scenarios,
                confidence_level,
                tail_mass: 0.0,
            });
        }

        // `f64::total_cmp` places -NaN/-Inf at index 0 and +Inf/+NaN at index len-1.
        if !pnl_distribution[0].is_finite() || !pnl_distribution[num_scenarios - 1].is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "VaR P&L distribution contains non-finite values (NaN or inf)".to_string(),
            ));
        }

        let p = 1.0 - confidence_level;
        let (var, expected_shortfall) = quantile_and_tail_mean_sorted(&pnl_distribution, p)?;
        let tail_mass = p * (num_scenarios as f64);

        Ok(Self {
            var: Some(var),
            expected_shortfall: Some(expected_shortfall),
            pnl_distribution,
            num_scenarios,
            confidence_level,
            tail_mass,
        })
    }
}

fn validate_history_requests(history: &MarketHistory) -> Result<()> {
    for scenario in &history.scenarios {
        for shift in &scenario.shifts {
            if !shift.shift.is_finite() {
                return Err(finstack_quant_core::Error::Validation(
                    "historical scenario shifts must be finite".to_string(),
                ));
            }
            match &shift.factor {
                RiskFactorType::DiscountRate {
                    curve_id,
                    tenor_years,
                    grid_years,
                }
                | RiskFactorType::ForwardRate {
                    curve_id,
                    tenor_years,
                    grid_years,
                } => {
                    if curve_id.as_str().trim().is_empty()
                        || !tenor_years.is_finite()
                        || *tenor_years <= 0.0
                        || grid_years.is_empty()
                    {
                        return Err(finstack_quant_core::Error::Validation(
                            "rate shift factor requires non-blank curve_id, positive finite tenor_years, and non-empty grid_years".to_string(),
                        ));
                    }
                }
                RiskFactorType::CreditSpread {
                    curve_id,
                    tenor_years,
                } => {
                    if curve_id.as_str().trim().is_empty()
                        || !tenor_years.is_finite()
                        || *tenor_years <= 0.0
                    {
                        return Err(finstack_quant_core::Error::Validation(
                            "credit spread shift requires non-blank curve_id and positive finite tenor_years".to_string(),
                        ));
                    }
                }
                RiskFactorType::EquitySpot { ticker } => {
                    if ticker.trim().is_empty() {
                        return Err(finstack_quant_core::Error::Validation(
                            "equity spot shift requires a non-blank ticker".to_string(),
                        ));
                    }
                }
                RiskFactorType::FxSpot { base, quote } => {
                    if base == quote {
                        return Err(finstack_quant_core::Error::Validation(
                            "FX spot shift requires distinct base and quote currencies".to_string(),
                        ));
                    }
                }
                RiskFactorType::ImpliedVol {
                    vol_surface_id,
                    expiry_years,
                    strike,
                } => {
                    if vol_surface_id.as_str().trim().is_empty()
                        || !expiry_years.is_finite()
                        || *expiry_years <= 0.0
                        || !strike.is_finite()
                    {
                        return Err(finstack_quant_core::Error::Validation(
                            "implied volatility shift requires non-blank vol_surface_id, positive finite expiry_years, and finite strike".to_string(),
                        ));
                    }
                }
            }
        }
    }
    Ok(())
}

/// Calculate historical portfolio VaR and expected shortfall.
///
/// Every supplied instrument is revalued under every scenario in
/// [`MarketHistory`] and the P&Ls are aggregated into one reporting-currency
/// distribution. An empty instrument list requires an explicit reporting
/// currency and validated scenarios (yielding exact zero P&L per scenario, or
/// `None` tails if `history` is also empty). A non-empty portfolio requires at
/// least one scenario; missing history returns an error.
///
/// # Arguments
///
/// * `instruments` - Instrument references to reprice under every scenario.
/// * `base_market` - Unshocked market context used for baseline valuations and
///   as the source market that each scenario perturbs.
/// * `history` - Ordered market scenarios or return history for the loss
///   distribution.
/// * `as_of` - Valuation date applied consistently to baseline and scenarios.
/// * `config` - VaR method, confidence level strictly in `(0.5, 1)`, and
///   reporting currency controlling the returned risk measures.
/// * `dispatch` - Pricing path reused for baseline, bumped, and scenario
///   valuations. [`PricingDispatch::InstrumentDefault`] uses each instrument's
///   canonical default; [`PricingDispatch::Registered`] preserves one explicit
///   model-registry pair throughout the calculation.
/// * `provider` - Quote recalibration service forwarded to historical credit
///   shocks and nested quote sensitivities; required when those operations run.
///
/// # Returns
///
/// VaR result including signed R-7 VaR, exact fractional empirical ES,
/// tail mass in observation units, and the full P&L distribution.
pub fn calculate_var_with_dispatch(
    instruments: &[&dyn Instrument],
    base_market: &MarketContext,
    history: &MarketHistory,
    as_of: Date,
    config: &VarConfig,
    dispatch: PricingDispatch,
    provider: Option<Arc<dyn crate::recalibration::RecalibrationProvider>>,
) -> Result<VarResult> {
    config.validate()?;
    if !matches!(
        config.method,
        VarMethod::FullRevaluation | VarMethod::TaylorApproximation
    ) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "unsupported VaR calculation method: {:?}",
            config.method
        )));
    }
    validate_history_requests(history)?;

    let _span = tracing::debug_span!(
        "historical_var.calculate",
        instrument_count = instruments.len(),
        scenario_count = history.len(),
        method = ?config.method,
        confidence_level = config.confidence_level,
    )
    .entered();

    if instruments.is_empty() {
        let Some(_reporting_currency) = config.reporting_currency else {
            return Err(finstack_quant_core::Error::Validation(
                "Historical VaR requires an explicit reporting currency for an empty portfolio"
                    .to_string(),
            ));
        };
        if history.is_empty() {
            return VarResult::from_distribution(Vec::new(), config.confidence_level);
        }
        let pnls = aggregate_scenario_pnls_par(history, base_market, as_of, |_| Ok(0.0), provider)?;
        return VarResult::from_distribution(pnls, config.confidence_level);
    }
    if history.is_empty() {
        return Err(finstack_quant_core::Error::Validation(
            "Historical VaR requires at least one market scenario for a non-empty portfolio"
                .to_string(),
        ));
    }

    match config.method {
        VarMethod::FullRevaluation => calculate_var_full_revaluation(
            instruments,
            base_market,
            history,
            as_of,
            config,
            &dispatch,
            provider,
        ),
        VarMethod::TaylorApproximation => calculate_var_taylor(
            instruments,
            base_market,
            history,
            as_of,
            config,
            &dispatch,
            provider,
        ),
        other => Err(finstack_quant_core::Error::Validation(format!(
            "unsupported VaR calculation method: {other:?}"
        ))),
    }
}

pub(super) fn reprice_with_dispatch(
    instrument: &dyn Instrument,
    market: &MarketContext,
    as_of: Date,
    dispatch: &PricingDispatch,
) -> Result<Money> {
    dispatch.price_money(instrument, market, as_of, Default::default())
}

pub(super) fn aggregate_scenario_pnls_par<F>(
    history: &MarketHistory,
    base_market: &MarketContext,
    as_of: Date,
    scenario_pnl: F,
    provider: Option<Arc<dyn crate::recalibration::RecalibrationProvider>>,
) -> Result<Vec<f64>>
where
    F: Fn(&MarketContext) -> Result<f64> + Send + Sync,
{
    let map_scenario = |scenario: &super::super::MarketScenario| {
        let scenario = scenario.clone().at_date(as_of);
        let scenario_market = apply_market_scenario(&scenario, base_market, provider.as_deref())?;
        scenario_pnl(&scenario_market)
    };

    finstack_quant_core::parallel::try_map_ordered(&history.scenarios, map_scenario)
}

pub(super) fn calculate_var_full_revaluation(
    instruments: &[&dyn Instrument],
    base_market: &MarketContext,
    history: &MarketHistory,
    as_of: Date,
    config: &VarConfig,
    dispatch: &PricingDispatch,
    provider: Option<Arc<dyn crate::recalibration::RecalibrationProvider>>,
) -> Result<VarResult> {
    let _span = tracing::debug_span!(
        "historical_var.full_revaluation",
        instrument_count = instruments.len(),
        scenario_count = history.len(),
    )
    .entered();

    let base_values_money: Vec<Money> = instruments
        .iter()
        .map(|inst| reprice_with_dispatch(*inst, base_market, as_of, dispatch))
        .collect::<Result<_>>()?;
    let reporting_currency = resolve_reporting_currency_from_values(
        &base_values_money,
        config.reporting_currency,
        "Historical VaR",
    )?;
    let base_values: Vec<f64> = base_values_money
        .iter()
        .map(|value| {
            convert_amount_to_reporting(
                value.amount(),
                value.currency(),
                reporting_currency,
                base_market,
                as_of,
                "Historical VaR",
            )
        })
        .collect::<Result<_>>()?;

    let scenario_pnl = move |scenario_market: &MarketContext| {
        let mut acc = NeumaierAccumulator::new();
        for (inst, base_amount) in instruments.iter().zip(base_values.iter()) {
            let priced = reprice_with_dispatch(*inst, scenario_market, as_of, dispatch)?;
            let scenario_amount = convert_amount_to_reporting(
                priced.amount(),
                priced.currency(),
                reporting_currency,
                scenario_market,
                as_of,
                "Historical VaR",
            )?;
            acc.add(scenario_amount - base_amount)?;
        }
        acc.get_total()
    };

    let pnls = aggregate_scenario_pnls_par(history, base_market, as_of, scenario_pnl, provider)?;

    VarResult::from_distribution(pnls, config.confidence_level)
}

pub(super) fn resolve_reporting_currency_from_values(
    values: &[Money],
    requested: Option<Currency>,
    context_name: &str,
) -> Result<Currency> {
    if let Some(currency) = requested {
        return Ok(currency);
    }

    let mut observed: Option<Currency> = None;
    for value in values {
        match observed {
            None => observed = Some(value.currency()),
            Some(existing) if existing == value.currency() => {}
            Some(_) => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{context_name} requires an explicit reporting currency for mixed-currency portfolios"
                )));
            }
        }
    }

    observed.ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "{context_name} requires at least one instrument to infer reporting currency"
        ))
    })
}

pub(super) fn convert_amount_to_reporting(
    amount: f64,
    from_currency: Currency,
    reporting_currency: Currency,
    market: &MarketContext,
    on: Date,
    context_name: &str,
) -> Result<f64> {
    if from_currency == reporting_currency {
        return Ok(amount);
    }

    let fx = market.fx().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "{context_name} requires FX data to convert {from_currency} into reporting currency {reporting_currency}"
        ))
    })?;
    let rate = fx
        .rate(FxQuery::new(
            from_currency,
            reporting_currency,
            on,
            FxConversionPolicy::CashflowDate,
        ))?
        .rate;
    Ok(amount * rate)
}

/// Pre-resolved instrument market dependencies and FX pairs (including
/// triangulation legs) used to filter Taylor scenarios without per-scenario
/// dependency discovery.
pub(super) struct TaylorInstrumentDeps {
    deps: crate::instruments::MarketDependencies,
    single_discount_curve: Option<CurveId>,
    has_vol_deps: bool,
    fx_directions: Vec<(Currency, Currency)>,
}

impl TaylorInstrumentDeps {
    fn resolve_single(
        instrument: &dyn Instrument,
        currency: Currency,
        reporting_currency: Currency,
        history: &MarketHistory,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<Self> {
        let deps = instrument.market_dependencies_at(market, as_of)?;
        let has_fx_shift = (currency != reporting_currency || !deps.fx_pairs.is_empty())
            && history.iter().any(|scenario| {
                scenario
                    .shifts
                    .iter()
                    .any(|shift| matches!(shift.factor, RiskFactorType::FxSpot { .. }))
            });
        Self::from_deps(
            deps,
            currency,
            reporting_currency,
            has_fx_shift,
            market,
            as_of,
        )
    }

    fn resolve(
        instrument: &dyn Instrument,
        currency: Currency,
        reporting_currency: Currency,
        has_fx_shift: bool,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<Self> {
        let deps = instrument.market_dependencies_at(market, as_of)?;
        Self::from_deps(
            deps,
            currency,
            reporting_currency,
            has_fx_shift,
            market,
            as_of,
        )
    }

    fn from_deps(
        deps: crate::instruments::MarketDependencies,
        currency: Currency,
        reporting_currency: Currency,
        has_fx_shift: bool,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<Self> {
        let single_discount_curve = if deps.curves.discount_curves.len() == 1 {
            deps.curves.discount_curves.iter().next().cloned()
        } else {
            None
        };
        let has_vol_deps = !deps.volatility_dependencies.is_empty();
        let mut fx_directions = Vec::new();
        if has_fx_shift {
            let queries = deps
                .fx_pairs
                .iter()
                .map(|pair| (pair.base, pair.quote))
                .chain((currency != reporting_currency).then_some((currency, reporting_currency)));
            for (base, quote) in queries.filter(|(base, quote)| base != quote) {
                fx_directions.push((base, quote));
                let fx = market.fx_required()?;
                let rate = fx.rate(FxQuery::new(
                    base,
                    quote,
                    as_of,
                    FxConversionPolicy::CashflowDate,
                ))?;
                if rate.triangulated
                    && let Some(pivot) = fx.config().pivot_currency
                {
                    fx_directions.extend([(base, pivot), (pivot, quote)]);
                }
            }
        }
        Ok(Self {
            deps,
            single_discount_curve,
            has_vol_deps,
            fx_directions,
        })
    }

    #[inline]
    fn is_relevant(&self, factor: &RiskFactorType) -> bool {
        match factor {
            RiskFactorType::DiscountRate { curve_id, .. } => {
                if let Some(single) = &self.single_discount_curve {
                    single == curve_id
                } else {
                    self.deps.curves.discount_curves.contains(curve_id)
                }
            }
            RiskFactorType::ForwardRate { curve_id, .. } => {
                self.deps.curves.forward_curves.contains(curve_id)
            }
            RiskFactorType::CreditSpread { curve_id, .. } => {
                self.deps.curves.credit_curves.contains(curve_id)
            }
            RiskFactorType::EquitySpot { ticker } => self.deps.market_scalar_ids.contains(ticker),
            RiskFactorType::ImpliedVol { vol_surface_id, .. } => self
                .deps
                .volatility_dependencies
                .iter()
                .any(|d| &d.vol_surface_id == vol_surface_id),
            RiskFactorType::FxSpot { base, quote } => self
                .fx_directions
                .iter()
                .any(|&(from, to)| (from, to) == (*base, *quote) || (from, to) == (*quote, *base)),
        }
    }

    fn net_relevant_shifts<'a>(
        &self,
        scenario: &'a MarketScenario,
        net: &mut Vec<(&'a RiskFactorType, f64)>,
    ) {
        net.clear();
        for shift in scenario
            .shifts
            .iter()
            .filter(|shift| self.is_relevant(&shift.factor))
        {
            // Only repeated volatility nodes are netted before applying gamma.
            // Factor equality compares both exact coordinates and the surface ID.
            if matches!(shift.factor, RiskFactorType::ImpliedVol { .. })
                && let Some((_, amount)) =
                    net.iter_mut().find(|(factor, _)| *factor == &shift.factor)
            {
                *amount += shift.shift;
            } else {
                net.push((&shift.factor, shift.shift));
            }
        }
    }
}

/// Keep only dependencies of this instrument. FX conversion into the reporting
/// currency is itself a dependency, even for a fixed local-currency cash claim.
#[cfg(test)]
pub(super) fn relevant_taylor_scenario(
    instrument: &dyn Instrument,
    currency: Currency,
    reporting_currency: Currency,
    scenario: &MarketScenario,
    market: &MarketContext,
    as_of: Date,
) -> Result<MarketScenario> {
    let has_fx_shift = scenario
        .shifts
        .iter()
        .any(|shift| matches!(shift.factor, RiskFactorType::FxSpot { .. }));
    let deps = TaylorInstrumentDeps::resolve(
        instrument,
        currency,
        reporting_currency,
        has_fx_shift,
        market,
        as_of,
    )?;
    let mut net = Vec::new();
    deps.net_relevant_shifts(scenario, &mut net);
    Ok(MarketScenario {
        shifts: net
            .into_iter()
            .map(|(factor, shift)| RiskFactorShift {
                factor: factor.clone(),
                shift,
            })
            .collect(),
        ..scenario.clone()
    })
}

fn canonical_f64_bits(value: f64) -> u64 {
    if value == 0.0 {
        0.0_f64.to_bits()
    } else {
        value.to_bits()
    }
}

/// Borrow the historical rate grid without allocating a vector of bits per shift.
/// Use the same bitwise identity as scalar coordinates, normalizing signed zero.
#[derive(Debug, Clone, Copy)]
struct TaylorGrid<'a>(&'a [f64]);

impl PartialEq for TaylorGrid<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.0.iter().copied().map(canonical_f64_bits).eq(other
            .0
            .iter()
            .copied()
            .map(canonical_f64_bits))
    }
}

impl Eq for TaylorGrid<'_> {}

impl Hash for TaylorGrid<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.len().hash(state);
        for &year in self.0 {
            canonical_f64_bits(year).hash(state);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum TaylorFactorKey<'a> {
    DiscountRate {
        curve_id: &'a CurveId,
        tenor_bits: u64,
        grid: TaylorGrid<'a>,
        policies: &'a BTreeMap<CurveId, UnshiftedHazardPolicy>,
    },
    ForwardRate {
        curve_id: &'a CurveId,
        tenor_bits: u64,
        grid: TaylorGrid<'a>,
    },
    CreditSpread {
        curve_id: &'a CurveId,
        tenor_bits: u64,
    },
    EquitySpot {
        ticker: &'a str,
    },
    FxSpot {
        base: Currency,
        quote: Currency,
    },
    ImpliedVol {
        vol_surface_id: &'a CurveId,
        expiry_bits: u64,
        strike_bits: u64,
    },
}

impl<'a> TaylorFactorKey<'a> {
    fn from_factor(
        factor: &'a RiskFactorType,
        unshifted_hazard_policies: &'a BTreeMap<CurveId, UnshiftedHazardPolicy>,
    ) -> Self {
        match factor {
            RiskFactorType::DiscountRate {
                curve_id,
                tenor_years,
                grid_years,
            } => Self::DiscountRate {
                curve_id,
                tenor_bits: canonical_f64_bits(*tenor_years),
                grid: TaylorGrid(grid_years),
                policies: unshifted_hazard_policies,
            },
            RiskFactorType::ForwardRate {
                curve_id,
                tenor_years,
                grid_years,
            } => Self::ForwardRate {
                curve_id,
                tenor_bits: canonical_f64_bits(*tenor_years),
                grid: TaylorGrid(grid_years),
            },
            RiskFactorType::CreditSpread {
                curve_id,
                tenor_years,
            } => Self::CreditSpread {
                curve_id,
                tenor_bits: canonical_f64_bits(*tenor_years),
            },
            RiskFactorType::EquitySpot { ticker } => Self::EquitySpot { ticker },
            RiskFactorType::FxSpot { base, quote } => Self::FxSpot {
                base: *base,
                quote: *quote,
            },
            RiskFactorType::ImpliedVol {
                vol_surface_id,
                expiry_years,
                strike,
            } => Self::ImpliedVol {
                vol_surface_id,
                expiry_bits: canonical_f64_bits(*expiry_years),
                strike_bits: canonical_f64_bits(*strike),
            },
        }
    }
}

/// Validate a single Taylor shift against `market` and return the symmetric
/// bump limit in factor units (`f64::INFINITY` if unbounded below).
fn validate_taylor_shift_and_limit(
    factor: &RiskFactorType,
    shift: f64,
    market: &MarketContext,
) -> Result<f64> {
    if !shift.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "Taylor scenario shifts must be finite".into(),
        ));
    }
    match factor {
        RiskFactorType::ImpliedVol {
            vol_surface_id,
            expiry_years,
            strike,
        } => {
            let surface = market.get_surface(vol_surface_id)?;
            let vol = lookup_historical_vol_node(
                surface.as_ref(),
                vol_surface_id,
                *expiry_years,
                *strike,
                "Taylor",
            )?;
            if vol + shift < 0.0 {
                return Err(finstack_quant_core::Error::Validation(
                    "Taylor volatility scenario would be negative".into(),
                ));
            }
            Ok(vol)
        }
        RiskFactorType::EquitySpot { .. } | RiskFactorType::FxSpot { .. } => {
            if shift <= -1.0 {
                return Err(finstack_quant_core::Error::Validation(
                    "Taylor relative-price scenario must leave a positive price".into(),
                ));
            }
            Ok(1.0)
        }
        RiskFactorType::DiscountRate { .. }
        | RiskFactorType::ForwardRate { .. }
        | RiskFactorType::CreditSpread { .. } => Ok(f64::INFINITY),
    }
}

/// Compute first- and second-order finite-difference sensitivities `(delta, gamma)`
/// for a single risk factor at `base_market`, in reporting currency per unit of shift.
pub(super) fn compute_factor_sensitivity(
    factor: &RiskFactorType,
    symmetric_limit: f64,
    base_value: f64,
    mut price_shift: impl FnMut(f64) -> Result<f64>,
) -> Result<(f64, f64)> {
    let unit: f64 = match factor {
        RiskFactorType::DiscountRate { .. }
        | RiskFactorType::ForwardRate { .. }
        | RiskFactorType::CreditSpread { .. } => 1e-4,
        RiskFactorType::EquitySpot { .. }
        | RiskFactorType::FxSpot { .. }
        | RiskFactorType::ImpliedVol { .. } => 0.01,
    };

    if symmetric_limit > 0.0 {
        let h = unit.min(symmetric_limit * 0.5);
        let up = price_shift(h)?;
        let down = price_shift(-h)?;
        let delta = (up - down) / (2.0 * h);
        let gamma = (up - 2.0 * base_value + down) / (h * h);
        Ok((delta, gamma))
    } else {
        let h = unit / 3.0;
        let p1 = price_shift(h)?;
        let p2 = price_shift(2.0 * h)?;
        let p3 = price_shift(3.0 * h)?;
        let delta = (-11.0 * base_value + 18.0 * p1 - 9.0 * p2 + 2.0 * p3) / (6.0 * h);
        let gamma = (2.0 * base_value - 5.0 * p1 + 4.0 * p2 - p3) / (h * h);
        Ok((delta, gamma))
    }
}

struct FastRateFactorEntry<'a> {
    tenor_bits: u64,
    is_discount: bool,
    policies_empty: bool,
    curve_id: &'a CurveId,
    grid: &'a [f64],
    policies: &'a BTreeMap<CurveId, UnshiftedHazardPolicy>,
    sensitivity: (f64, f64),
}

#[inline]
fn canonical_grid_eq(left: &[f64], right: &[f64]) -> bool {
    left == right
}

struct FixedBondDiscountCache {
    discount_curve_id: CurveId,
    base_curve: Arc<finstack_quant_core::market_data::term_structures::DiscountCurve>,
    cashflows: Vec<(Date, f64)>,
    base_cashflows: Option<Vec<(f64, f64)>>,
    can_fast_key_rate: bool,
}

impl FixedBondDiscountCache {
    fn try_prepare_with_base(
        instrument: &dyn Instrument,
        base_market: &MarketContext,
        as_of: Date,
        dispatch: &PricingDispatch,
        reporting_currency: Option<Currency>,
        expected_base_value: Option<f64>,
    ) -> Option<(f64, Currency, Self)> {
        use crate::instruments::fixed_income::bond::{Bond, CashflowSpec};
        use crate::pricer::ModelKey;
        use finstack_quant_cashflows::CashflowProvider;
        use finstack_quant_core::cashflow::CFKind;
        use finstack_quant_core::market_data::traits::Discounting;
        use finstack_quant_core::math::interp::ExtrapolationPolicy;

        if dispatch.model().is_some_and(|m| m != ModelKey::Discounting) {
            return None;
        }
        let bond = instrument.as_any().downcast_ref::<Bond>()?;
        let currency = bond.notional.currency();
        if reporting_currency.is_some_and(|rc| rc != currency) {
            return None;
        }
        if bond.call_put.is_some()
            || bond.return_floor.is_some()
            || bond.credit_curve_id.is_some()
            || bond.custom_cashflows.is_some()
            || !matches!(bond.cashflow_spec, CashflowSpec::Fixed(_))
            || bond
                .instrument_pricing_overrides
                .market_quotes
                .has_price_driver()
            || bond
                .instrument_pricing_overrides
                .market_quotes
                .quoted_oas
                .is_some()
            || bond
                .scenario_pricing_overrides
                .scenario_spread_shock_bp
                .is_some()
            || bond
                .scenario_pricing_overrides
                .scenario_price_shock_decimal
                .is_some()
            || bond
                .settlement_convention
                .as_ref()
                .is_some_and(|s| s.ex_coupon_days > 0)
            || bond
                .instrument_pricing_overrides
                .model_config
                .hazard_sigma
                .is_some()
            || bond
                .instrument_pricing_overrides
                .model_config
                .hazard_mean_reversion
                .is_some()
            || bond
                .instrument_pricing_overrides
                .model_config
                .rate_credit_correlation
                .is_some()
            || bond
                .instrument_pricing_overrides
                .market_quotes
                .validate()
                .is_err()
        {
            return None;
        }
        let schedule = bond.cashflow_schedule(base_market, as_of).ok()?;
        let mut cashflows = Vec::with_capacity(schedule.get_flows().len());
        for cf in schedule.get_flows() {
            if cf.get_date() > as_of
                && cf.get_kind().is_cash_settlement()
                && !(cf.get_kind() == CFKind::Notional && cf.get_amount().amount() < 0.0)
            {
                let amt = cf.get_amount();
                if amt.currency() != currency {
                    return None;
                }
                cashflows.push((cf.get_date(), amt.amount()));
            }
        }
        let base_curve = base_market
            .get_discount(bond.discount_curve_id.as_str())
            .ok()?;
        let same_origin = as_of == base_curve.base_date()
            && base_curve.source_base_date() == base_curve.base_date()
            && base_curve.day_count_context().calendar.is_none();

        let mut acc = NeumaierAccumulator::new();
        let (base_cashflows, can_fast_key_rate) = if same_origin {
            let day_count = base_curve.day_count();
            let ctx = base_curve.day_count_context();
            let mut flows = Vec::with_capacity(cashflows.len());
            for &(date, amt) in &cashflows {
                let t = day_count.year_fraction(as_of, date, ctx).ok()?;
                let base_df = base_curve.df(t).ok()?;
                let base_pv = amt * base_df;
                acc.add(base_pv).ok()?;
                flows.push((t, base_pv));
            }
            let fast_kr = base_curve.extrapolation() != ExtrapolationPolicy::Error;
            (Some(flows), fast_kr)
        } else {
            for &(date, amt) in &cashflows {
                acc.add(amt * base_curve.df_between_dates(as_of, date).ok()?)
                    .ok()?;
            }
            (None, false)
        };
        let check_pv = acc.get_total().ok()?;
        if let Some(base_value) = expected_base_value
            && (check_pv - base_value).abs() > 1e-12 * base_value.abs().max(1.0)
        {
            return None;
        }
        // Validate Money::from_model_value succeeds just like BondPricer.
        let base_money = Money::from_model_value(check_pv, currency).ok()?;
        Some((
            base_money.amount(),
            currency,
            Self {
                discount_curve_id: bond.discount_curve_id.clone(),
                base_curve,
                cashflows,
                base_cashflows,
                can_fast_key_rate,
            },
        ))
    }

    fn try_prepare(
        instrument: &dyn Instrument,
        base_market: &MarketContext,
        as_of: Date,
        dispatch: &PricingDispatch,
        currency: Currency,
        reporting_currency: Currency,
        base_value: f64,
    ) -> Option<Self> {
        if currency != reporting_currency {
            return None;
        }
        let (_, _, cache) = Self::try_prepare_with_base(
            instrument,
            base_market,
            as_of,
            dispatch,
            Some(reporting_currency),
            Some(base_value),
        )?;
        Some(cache)
    }

    fn price_bumped_curve(
        &self,
        curve_bump: finstack_quant_core::market_data::bumps::BumpSpec,
        as_of: Date,
    ) -> Result<f64> {
        use finstack_quant_core::market_data::bumps::Bumpable;
        use finstack_quant_core::market_data::traits::Discounting;

        let bumped = self.base_curve.apply_bump(curve_bump)?;
        let mut acc = NeumaierAccumulator::new();
        for &(date, amt) in &self.cashflows {
            acc.add(amt * bumped.df_between_dates(as_of, date)?)?;
        }
        acc.get_total()
    }

    fn fast_key_rate_sensitivity(
        &self,
        curve_id: &CurveId,
        tenor_years: f64,
        grid_years: &[f64],
        base_value: f64,
    ) -> Result<Option<(f64, f64)>> {
        if !self.can_fast_key_rate {
            return Ok(None);
        }
        let Some(base_cashflows) = self.base_cashflows.as_deref() else {
            return Ok(None);
        };
        if grid_years.iter().any(|&t| !t.is_finite() || t <= 0.0) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "historical rate grid for '{curve_id}' requires finite positive coordinates"
            )));
        }
        crate::metrics::validate_buckets_strictly_increasing(grid_years)?;
        let index = grid_years
            .iter()
            .position(|&t| same_grid_coordinate(t, tenor_years))
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "historical rate tenor {tenor_years} must be an exact grid coordinate for '{curve_id}'"
                ))
            })?;
        let prev = grid_years[..index].last().copied();
        let next = grid_years.get(index + 1).copied();
        let h = 1e-4_f64;

        let mut up_delta_acc = NeumaierAccumulator::new();
        let mut dn_delta_acc = NeumaierAccumulator::new();
        for &(t_i, base_pv_i) in base_cashflows {
            if prev.is_some_and(|p| t_i <= p) || next.is_some_and(|n| t_i >= n) {
                continue;
            }
            let w = if t_i < tenor_years {
                match prev {
                    Some(p) => (t_i - p) / (tenor_years - p),
                    None => 1.0,
                }
            } else {
                match next {
                    Some(n) => (n - t_i) / (n - tenor_years),
                    None => 1.0,
                }
            };
            let arg = -h * w * t_i;
            up_delta_acc.add(base_pv_i * arg.exp_m1())?;
            dn_delta_acc.add(base_pv_i * (-arg).exp_m1())?;
        }
        let _ = base_value;
        let up_delta = up_delta_acc.get_total()?;
        let dn_delta = dn_delta_acc.get_total()?;
        let delta = (up_delta - dn_delta) / (2.0 * h);
        let gamma = (up_delta + dn_delta) / (h * h);
        Ok(Some((delta, gamma)))
    }
}

struct TaylorProcessCtx<'a, 'b> {
    instrument: &'b dyn Instrument,
    base_market: &'a MarketContext,
    as_of: Date,
    dispatch: &'b PricingDispatch,
    provider: Option<&'b dyn crate::recalibration::RecalibrationProvider>,
    currency: Currency,
    reporting_currency: Currency,
    base_value: f64,
    has_calibrated_hazards: bool,
    fixed_bond: Option<FixedBondDiscountCache>,
    fast_rate_cache: Vec<FastRateFactorEntry<'a>>,
    sensitivities: FxHashMap<TaylorFactorKey<'a>, (f64, f64)>,
}

#[inline(always)]
fn entry_matches<'a>(
    entry: &FastRateFactorEntry<'a>,
    is_discount: bool,
    curve_id: &CurveId,
    tenor_bits: u64,
    grid: &[f64],
    policies: &BTreeMap<CurveId, UnshiftedHazardPolicy>,
) -> bool {
    entry.tenor_bits == tenor_bits
        && entry.is_discount == is_discount
        && ((entry.policies_empty && policies.is_empty()) || entry.policies == policies)
        && entry.curve_id == curve_id
        && canonical_grid_eq(entry.grid, grid)
}

#[inline]
fn eval_taylor_factor<'a>(
    ctx: &mut TaylorProcessCtx<'a, '_>,
    scenario: &'a MarketScenario,
    factor: &'a RiskFactorType,
    dx: f64,
    hint_idx: usize,
) -> Result<(f64, f64)> {
    if dx == 0.0 {
        validate_taylor_shift_and_limit(factor, dx, ctx.base_market)?;
        return Ok((0.0, 0.0));
    }
    if !dx.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "Taylor scenario shifts must be finite".into(),
        ));
    }

    let fast_lookup = match factor {
        RiskFactorType::DiscountRate {
            curve_id,
            tenor_years,
            grid_years,
        } => Some((
            true,
            curve_id,
            canonical_f64_bits(*tenor_years),
            grid_years.as_slice(),
        )),
        RiskFactorType::ForwardRate {
            curve_id,
            tenor_years,
            grid_years,
        } => Some((
            false,
            curve_id,
            canonical_f64_bits(*tenor_years),
            grid_years.as_slice(),
        )),
        _ => None,
    };

    if let Some((is_discount, curve_id, tenor_bits, grid)) = fast_lookup {
        if let Some(entry) = ctx.fast_rate_cache.get(hint_idx)
            && entry_matches(
                entry,
                is_discount,
                curve_id,
                tenor_bits,
                grid,
                &scenario.unshifted_hazard_policies,
            )
        {
            return Ok(entry.sensitivity);
        }
        if let Some(entry) = ctx.fast_rate_cache.iter().find(|entry| {
            entry_matches(
                entry,
                is_discount,
                curve_id,
                tenor_bits,
                grid,
                &scenario.unshifted_hazard_policies,
            )
        }) {
            return Ok(entry.sensitivity);
        }
    }

    eval_taylor_factor_cold(ctx, scenario, factor, dx, fast_lookup)
}

#[cold]
#[inline(never)]
fn eval_taylor_factor_cold<'a>(
    ctx: &mut TaylorProcessCtx<'a, '_>,
    scenario: &'a MarketScenario,
    factor: &'a RiskFactorType,
    dx: f64,
    fast_lookup: Option<(bool, &'a CurveId, u64, &'a [f64])>,
) -> Result<(f64, f64)> {
    let symmetric_limit = validate_taylor_shift_and_limit(factor, dx, ctx.base_market)?;
    let key = TaylorFactorKey::from_factor(factor, &scenario.unshifted_hazard_policies);
    if let Some(&cached) = ctx.sensitivities.get(&key) {
        return Ok(cached);
    }

    let computed = if let Some(bond_cache) = ctx.fixed_bond.as_ref()
        && !ctx.has_calibrated_hazards
        && let RiskFactorType::DiscountRate {
            curve_id,
            tenor_years,
            grid_years,
        } = factor
        && *curve_id == bond_cache.discount_curve_id
    {
        if let Some(sens) = bond_cache.fast_key_rate_sensitivity(
            curve_id,
            *tenor_years,
            grid_years,
            ctx.base_value,
        )? {
            sens
        } else {
            compute_factor_sensitivity(factor, symmetric_limit, ctx.base_value, |bump_size| {
                let (_, spec) = super::super::market_history::key_rate_bp_bump(
                    curve_id,
                    *tenor_years,
                    grid_years,
                    bump_size,
                )?;
                bond_cache.price_bumped_curve(spec, ctx.as_of)
            })?
        }
    } else {
        compute_factor_sensitivity(factor, symmetric_limit, ctx.base_value, |bump_size| {
            let mut single_factor_scenario = MarketScenario::new(
                ctx.as_of,
                vec![RiskFactorShift {
                    factor: factor.clone(),
                    shift: bump_size,
                }],
            );
            if matches!(factor, RiskFactorType::DiscountRate { .. }) {
                single_factor_scenario.unshifted_hazard_policies =
                    scenario.unshifted_hazard_policies.clone();
            }
            let bumped_market =
                apply_market_scenario(&single_factor_scenario, ctx.base_market, ctx.provider)?;
            let raw = ctx
                .dispatch
                .price_raw(ctx.instrument, &bumped_market, ctx.as_of)?;
            convert_amount_to_reporting(
                raw,
                ctx.currency,
                ctx.reporting_currency,
                &bumped_market,
                ctx.as_of,
                "Historical VaR",
            )
        })?
    };

    if let Some((is_discount, curve_id, tenor_bits, grid)) = fast_lookup
        && ctx.fast_rate_cache.len() < 32
    {
        ctx.fast_rate_cache.push(FastRateFactorEntry {
            tenor_bits,
            is_discount,
            policies_empty: scenario.unshifted_hazard_policies.is_empty(),
            curve_id,
            grid,
            policies: &scenario.unshifted_hazard_policies,
            sensitivity: computed,
        });
    } else {
        ctx.sensitivities.insert(key, computed);
    }
    Ok(computed)
}

#[inline]
fn process_taylor_factor<'a>(
    ctx: &mut TaylorProcessCtx<'a, '_>,
    scenario: &'a MarketScenario,
    factor: &'a RiskFactorType,
    dx: f64,
    hint_idx: usize,
    total: &mut NeumaierAccumulator,
) -> Result<()> {
    if dx == 0.0 {
        validate_taylor_shift_and_limit(factor, dx, ctx.base_market)?;
        return Ok(());
    }
    let (delta, gamma) = eval_taylor_factor(ctx, scenario, factor, dx, hint_idx)?;
    total.add(delta.mul_add(dx, 0.5 * gamma * dx * dx))
}

fn admit_taylor_history_vol_shift(
    factor: &RiskFactorType,
    shift: f64,
    market: &MarketContext,
) -> Result<()> {
    if !shift.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "Taylor scenario shifts must be finite".into(),
        ));
    }
    if let RiskFactorType::ImpliedVol {
        vol_surface_id,
        expiry_years,
        strike,
    } = factor
    {
        let surface = market.get_surface(vol_surface_id)?;
        lookup_historical_vol_node(
            surface.as_ref(),
            vol_surface_id,
            *expiry_years,
            *strike,
            "Taylor",
        )?;
    }
    Ok(())
}

pub(super) fn calculate_var_taylor(
    instruments: &[&dyn Instrument],
    base_market: &MarketContext,
    history: &MarketHistory,
    as_of: Date,
    config: &VarConfig,
    dispatch: &PricingDispatch,
    provider: Option<Arc<dyn crate::recalibration::RecalibrationProvider>>,
) -> Result<VarResult> {
    for scenario in history.iter() {
        for shift in &scenario.shifts {
            admit_taylor_history_vol_shift(&shift.factor, shift.shift, base_market)?;
        }
    }
    let has_calibrated_hazards = base_market.iter_curves().any(|(_, storage)| {
        storage
            .hazard()
            .is_some_and(|h| h.hazard_calibration().is_some())
    });

    let pnls: Vec<f64> = if instruments.len() == 1 {
        let instrument = instruments[0];
        let (base_value, currency, reporting_currency, fixed_bond) =
            if matches!(dispatch, PricingDispatch::InstrumentDefault)
                && let Some((bv, ccy, cache)) = FixedBondDiscountCache::try_prepare_with_base(
                    instrument,
                    base_market,
                    as_of,
                    dispatch,
                    config.reporting_currency,
                    None,
                )
            {
                (bv, ccy, ccy, Some(cache))
            } else {
                let base_money = reprice_with_dispatch(instrument, base_market, as_of, dispatch)?;
                let currency = base_money.currency();
                let reporting_currency = config.reporting_currency.unwrap_or(currency);
                let base_value = convert_amount_to_reporting(
                    base_money.amount(),
                    currency,
                    reporting_currency,
                    base_market,
                    as_of,
                    "Historical VaR",
                )?;
                let fixed_bond = if matches!(dispatch, PricingDispatch::InstrumentDefault) {
                    None
                } else {
                    FixedBondDiscountCache::try_prepare(
                        instrument,
                        base_market,
                        as_of,
                        dispatch,
                        currency,
                        reporting_currency,
                        base_value,
                    )
                };
                (base_value, currency, reporting_currency, fixed_bond)
            };

        let deps = TaylorInstrumentDeps::resolve_single(
            instrument,
            currency,
            reporting_currency,
            history,
            base_market,
            as_of,
        )?;

        let mut ctx = TaylorProcessCtx {
            instrument,
            base_market,
            as_of,
            dispatch,
            provider: provider.as_deref(),
            currency,
            reporting_currency,
            base_value,
            has_calibrated_hazards,
            fixed_bond,
            fast_rate_cache: Vec::with_capacity(16),
            sensitivities: FxHashMap::default(),
        };
        let mut net_shifts = Vec::new();
        let mut pnls = Vec::with_capacity(history.len());
        for scenario in history.iter() {
            if !deps.has_vol_deps {
                if scenario.shifts.len() == 1 {
                    let shift = &scenario.shifts[0];
                    if deps.is_relevant(&shift.factor) {
                        if shift.shift != 0.0 {
                            let (delta, gamma) = eval_taylor_factor(
                                &mut ctx,
                                scenario,
                                &shift.factor,
                                shift.shift,
                                0,
                            )?;
                            pnls.push(
                                delta.mul_add(shift.shift, 0.5 * gamma * shift.shift * shift.shift),
                            );
                        } else {
                            validate_taylor_shift_and_limit(
                                &shift.factor,
                                shift.shift,
                                ctx.base_market,
                            )?;
                            pnls.push(0.0);
                        }
                    } else {
                        pnls.push(0.0);
                    }
                    continue;
                }
                let mut acc = NeumaierAccumulator::new();
                for (shift_idx, shift) in scenario.shifts.iter().enumerate() {
                    if deps.is_relevant(&shift.factor) {
                        process_taylor_factor(
                            &mut ctx,
                            scenario,
                            &shift.factor,
                            shift.shift,
                            shift_idx,
                            &mut acc,
                        )?;
                    }
                }
                pnls.push(acc.get_total()?);
            } else {
                let mut acc = NeumaierAccumulator::new();
                deps.net_relevant_shifts(scenario, &mut net_shifts);
                for (shift_idx, &(factor, dx)) in net_shifts.iter().enumerate() {
                    process_taylor_factor(&mut ctx, scenario, factor, dx, shift_idx, &mut acc)?;
                }
                pnls.push(acc.get_total()?);
            }
        }
        pnls
    } else {
        let mut has_fx_shift = false;
        for scenario in history.iter() {
            for shift in &scenario.shifts {
                if matches!(shift.factor, RiskFactorType::FxSpot { .. }) {
                    has_fx_shift = true;
                }
            }
        }
        let base_values_money: Vec<Money> = instruments
            .iter()
            .map(|instrument| reprice_with_dispatch(*instrument, base_market, as_of, dispatch))
            .collect::<Result<_>>()?;
        let reporting_currency = resolve_reporting_currency_from_values(
            &base_values_money,
            config.reporting_currency,
            "Historical VaR",
        )?;
        let base_values: Vec<f64> = base_values_money
            .iter()
            .map(|value| {
                convert_amount_to_reporting(
                    value.amount(),
                    value.currency(),
                    reporting_currency,
                    base_market,
                    as_of,
                    "Historical VaR",
                )
            })
            .collect::<Result<_>>()?;
        let mut scenario_totals: Vec<NeumaierAccumulator> = (0..history.len())
            .map(|_| NeumaierAccumulator::new())
            .collect();

        for ((instrument, base_money), &base_value) in
            instruments.iter().zip(&base_values_money).zip(&base_values)
        {
            let currency = base_money.currency();
            let deps = TaylorInstrumentDeps::resolve(
                *instrument,
                currency,
                reporting_currency,
                has_fx_shift,
                base_market,
                as_of,
            )?;
            let fixed_bond = FixedBondDiscountCache::try_prepare(
                *instrument,
                base_market,
                as_of,
                dispatch,
                currency,
                reporting_currency,
                base_value,
            );

            let mut ctx = TaylorProcessCtx {
                instrument: *instrument,
                base_market,
                as_of,
                dispatch,
                provider: provider.as_deref(),
                currency,
                reporting_currency,
                base_value,
                has_calibrated_hazards,
                fixed_bond,
                fast_rate_cache: Vec::with_capacity(16),
                sensitivities: FxHashMap::default(),
            };
            let mut net_shifts = Vec::new();
            for (total, scenario) in scenario_totals.iter_mut().zip(history.iter()) {
                if !deps.has_vol_deps {
                    for (shift_idx, shift) in scenario.shifts.iter().enumerate() {
                        if deps.is_relevant(&shift.factor) {
                            process_taylor_factor(
                                &mut ctx,
                                scenario,
                                &shift.factor,
                                shift.shift,
                                shift_idx,
                                total,
                            )?;
                        }
                    }
                } else {
                    deps.net_relevant_shifts(scenario, &mut net_shifts);
                    for (shift_idx, &(factor, dx)) in net_shifts.iter().enumerate() {
                        process_taylor_factor(&mut ctx, scenario, factor, dx, shift_idx, total)?;
                    }
                }
            }
        }

        scenario_totals
            .into_iter()
            .map(|acc| acc.get_total())
            .collect::<Result<_>>()?
    };
    VarResult::from_distribution(pnls, config.confidence_level)
}

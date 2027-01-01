//! Historical VaR calculation engine implementation.

use std::sync::Arc;

use super::super::{
    MarketHistory, MarketScenario, RiskFactorType, apply_market_scenario,
    lookup_historical_vol_node, validate_scenario_metadata, validate_scenario_shifts,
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
use finstack_quant_core::{FxHashSet, Result};

use finstack_quant_valuations_core::metrics::risk::{VarConfig, VarMethod};

fn is_false(value: &bool) -> bool {
    !*value
}

/// One scenario's reporting-currency P&L in original chronological input order.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VarScenarioPnl {
    /// Zero-based position in the supplied `MarketHistory::scenarios`.
    pub index: usize,
    /// Optional unique scenario identifier copied from the input scenario.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Historical observation date copied from the input scenario.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Signed reporting-currency P&L for this scenario.
    pub pnl: f64,
}

/// Request provenance recorded on a [`VarResult`].
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VarRequestProvenance {
    /// Valuation date applied consistently to baseline and all scenario repricings.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub as_of: Date,
    /// Reporting currency in which scenario P&Ls, VaR, and ES are expressed.
    pub reporting_currency: Currency,
    /// VaR calculation method executed.
    pub method: VarMethod,
    /// Explicit dimensionless Taylor step amplitude when `method` is `TaylorApproximation`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taylor_step: Option<f64>,
    /// Whether the opt-in cubic Newton forward volatility-edge stencil was permitted.
    #[serde(default, skip_serializing_if = "is_false")]
    pub allow_vol_edge_stencil: bool,
}

impl VarRequestProvenance {
    fn from_config(config: &VarConfig, as_of: Date, reporting_currency: Currency) -> Self {
        Self {
            as_of,
            reporting_currency,
            method: config.method,
            taylor_step: config.taylor_step,
            allow_vol_edge_stencil: config.allow_vol_edge_stencil,
        }
    }

    fn validate(&self, confidence_level: f64) -> Result<()> {
        let mut config = VarConfig::new(confidence_level, self.method);
        if let Some(step) = self.taylor_step {
            config = config.with_taylor_step(step);
        }
        config = config.with_vol_edge_stencil(self.allow_vol_edge_stencil);
        config.validate()
    }
}

/// VaR calculation results.
///
/// VaR and Expected Shortfall are both computed from the sorted signed
/// reporting-currency scenario P&L distribution: R-7 quantile at `p = 1 - c`
/// for VaR, and the empirical mean of exactly the lowest `p` mass for ES
/// (see [`VarResult::from_distribution`]). Empty distributions yield `None`
/// for both tail measures. Chronological scenario P&Ls and request provenance
/// are preserved alongside the ranked view.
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

    /// Scenario P&Ls in original chronological input order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scenario_pnls: Vec<VarScenarioPnl>,

    /// Request provenance (as-of date, reporting currency, method, stencil controls).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance: Option<VarRequestProvenance>,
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
    #[serde(default)]
    scenario_pnls: Vec<VarScenarioPnl>,
    #[serde(default)]
    provenance: Option<VarRequestProvenance>,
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
        if let Some(provenance) = &raw.provenance {
            provenance.validate(raw.confidence_level)?;
        }
        let rebuilt = if raw.scenario_pnls.is_empty() {
            let mut result = Self::from_distribution(raw.pnl_distribution, raw.confidence_level)?;
            result.provenance = raw.provenance;
            result
        } else {
            let result =
                Self::from_scenario_pnls(raw.scenario_pnls, raw.confidence_level, raw.provenance)?;
            let matches_ranked = result.pnl_distribution.len() == raw.pnl_distribution.len()
                && result
                    .pnl_distribution
                    .iter()
                    .zip(&raw.pnl_distribution)
                    .all(|(a, b)| a.total_cmp(b).is_eq());
            if !matches_ranked {
                return Err(finstack_quant_core::Error::Validation(
                    "VarResult scenario_pnls do not match sorted pnl_distribution".to_string(),
                ));
            }
            result
        };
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

    /// Create VaR result from P&L distribution without scenario provenance rows.
    ///
    /// # Arguments
    ///
    /// * `pnl_distribution` - Unsorted P&L values from historical simulation.
    /// * `confidence_level` - Confidence level strictly in `(0.5, 1)` for VaR/ES calculation.
    pub fn from_distribution(
        mut pnl_distribution: Vec<f64>,
        confidence_level: f64,
    ) -> Result<Self> {
        VarConfig::new(confidence_level, VarMethod::FullRevaluation).validate()?;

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
                scenario_pnls: Vec::new(),
                provenance: None,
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
            scenario_pnls: Vec::new(),
            provenance: None,
        })
    }

    /// Create VaR result preserving chronological scenario rows and request provenance.
    ///
    /// # Arguments
    ///
    /// * `scenario_pnls` - Scenario P&Ls in original input order (`index == 0..len`).
    /// * `confidence_level` - Confidence level strictly in `(0.5, 1)`.
    /// * `provenance` - Optional request provenance validated against `confidence_level`.
    pub fn from_scenario_pnls(
        scenario_pnls: Vec<VarScenarioPnl>,
        confidence_level: f64,
        provenance: Option<VarRequestProvenance>,
    ) -> Result<Self> {
        if let Some(prov) = &provenance {
            prov.validate(confidence_level)?;
        }
        let mut seen_ids = FxHashSet::default();
        let mut distribution = Vec::with_capacity(scenario_pnls.len());
        for (expected_idx, entry) in scenario_pnls.iter().enumerate() {
            if entry.index != expected_idx {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "VarResult scenario_pnls index mismatch: expected {expected_idx}, got {}",
                    entry.index
                )));
            }
            if !entry.pnl.is_finite() {
                return Err(finstack_quant_core::Error::Validation(
                    "VaR P&L distribution contains non-finite values (NaN or inf)".to_string(),
                ));
            }
            if let Some(prov) = &provenance
                && entry.date > prov.as_of
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "VarResult scenario date ({}) exceeds provenance as_of ({})",
                    entry.date, prov.as_of
                )));
            }
            if let Some(id) = entry.id.as_deref() {
                if id.trim().is_empty() {
                    return Err(finstack_quant_core::Error::Validation(
                        "VarResult scenario id must not be blank".to_string(),
                    ));
                }
                if !seen_ids.insert(id) {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "duplicate scenario id '{id}' in VarResult"
                    )));
                }
            }
            distribution.push(entry.pnl);
        }
        let mut result = Self::from_distribution(distribution, confidence_level)?;
        result.scenario_pnls = scenario_pnls;
        result.provenance = provenance;
        Ok(result)
    }
}

fn validate_history_requests(history: &MarketHistory, as_of: Date) -> Result<()> {
    let mut seen_ids: FxHashSet<&str> = FxHashSet::default();
    for scenario in &history.scenarios {
        validate_scenario_metadata(scenario, Some(as_of))?;
        if let Some(id) = scenario.id.as_deref()
            && !seen_ids.insert(id)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "duplicate historical scenario id '{id}'"
            )));
        }
        validate_scenario_shifts(scenario)?;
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
/// * `history` - Ordered market scenarios for the loss distribution.
/// * `as_of` - Valuation date applied consistently to baseline and scenarios.
/// * `config` - Explicit VaR method, confidence level strictly in `(0.5, 1)`,
///   reporting currency, and directional Taylor controls.
/// * `dispatch` - Pricing path reused for baseline, bumped, and scenario
///   valuations. [`PricingDispatch::FamilyDefault`] uses each instrument's
///   registered family default; [`PricingDispatch::Registered`] preserves one explicit
///   model-registry pair throughout the calculation.
/// * `provider` - Quote recalibration service forwarded to historical credit
///   shocks and nested quote sensitivities; required when those operations run.
///
/// # Returns
///
/// VaR result including signed R-7 VaR, exact fractional empirical ES,
/// tail mass in observation units, the ranked P&L distribution, chronological
/// scenario P&Ls, and request provenance.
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
    validate_history_requests(history, as_of)?;

    let _span = tracing::debug_span!(
        "historical_var.calculate",
        instrument_count = instruments.len(),
        scenario_count = history.len(),
        method = ?config.method,
        confidence_level = config.confidence_level,
    )
    .entered();

    if instruments.is_empty() {
        let Some(reporting_currency) = config.reporting_currency else {
            return Err(finstack_quant_core::Error::Validation(
                "Historical VaR requires an explicit reporting currency for an empty portfolio"
                    .to_string(),
            ));
        };
        let provenance = VarRequestProvenance::from_config(config, as_of, reporting_currency);
        if history.is_empty() {
            return VarResult::from_scenario_pnls(
                Vec::new(),
                config.confidence_level,
                Some(provenance),
            );
        }
        let pnls =
            aggregate_scenario_pnls_par(history, base_market, as_of, |_, _| Ok(0.0), provider)?;
        let rows = build_scenario_rows(history, pnls);
        return VarResult::from_scenario_pnls(rows, config.confidence_level, Some(provenance));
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

fn build_scenario_rows(history: &MarketHistory, pnls: Vec<f64>) -> Vec<VarScenarioPnl> {
    history
        .scenarios
        .iter()
        .enumerate()
        .zip(pnls)
        .map(|((index, scenario), pnl)| VarScenarioPnl {
            index,
            id: scenario.id.clone(),
            date: scenario.date,
            pnl,
        })
        .collect()
}

pub(super) fn reprice_with_dispatch(
    instrument: &dyn Instrument,
    market: &MarketContext,
    as_of: Date,
    dispatch: &PricingDispatch,
) -> Result<Money> {
    dispatch.price_money(instrument, market, as_of, Default::default())
}

fn reprice_raw_checked(
    instrument: &dyn Instrument,
    market: &MarketContext,
    as_of: Date,
    dispatch: &PricingDispatch,
) -> Result<f64> {
    let raw = dispatch.price_raw(instrument, market, as_of)?;
    if !raw.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "non-finite raw price {raw} for instrument '{}'",
            instrument.id()
        )));
    }
    Ok(raw)
}

fn scaled_scenario(
    scenario: &MarketScenario,
    amplitude: f64,
    as_of: Date,
) -> Result<MarketScenario> {
    if !amplitude.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "Taylor scenario amplitude must be finite".to_string(),
        ));
    }
    let mut scaled = scenario.clone().at_date(as_of);
    for shift in &mut scaled.shifts {
        let value = shift.shift * amplitude;
        if !value.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "scaled scenario shift must be finite".to_string(),
            ));
        }
        shift.shift = value;
    }
    Ok(scaled)
}

/// Apply an instrument-level FX quote override shock matching `scenario` scaled
/// by `amplitude`, preserving reciprocal orientation by dividing by the move factor.
fn apply_fx_quote_overrides(
    instrument: &dyn Instrument,
    scenario: &MarketScenario,
    amplitude: f64,
    as_of: Date,
) -> Result<Option<Box<dyn Instrument>>> {
    let Some((base, quote)) = instrument.fx_exposure() else {
        return Ok(None);
    };
    for shift in &scenario.shifts {
        let RiskFactorType::FxSpot {
            base: s_base,
            quote: s_quote,
        } = &shift.factor
        else {
            continue;
        };
        let relative = if (*s_base, *s_quote) == (base, quote) {
            amplitude * shift.shift
        } else if (*s_base, *s_quote) == (quote, base) {
            let factor = 1.0 + amplitude * shift.shift;
            if !factor.is_finite() || factor <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "FX scenario shift for {s_base}/{s_quote} leaves non-positive rate factor at amplitude {amplitude}"
                )));
            }
            1.0 / factor - 1.0
        } else {
            continue;
        };
        if !relative.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "oriented FX quote override shift must be finite".to_string(),
            ));
        }
        if relative == 0.0 {
            return Ok(None);
        }
        return Ok(instrument.with_bumped_fx_quote(relative, as_of));
    }
    Ok(None)
}

struct PreparedBook<'a> {
    instruments: &'a [&'a dyn Instrument],
    currencies: Vec<Currency>,
    reporting_currency: Currency,
    base_amounts: Vec<f64>,
    as_of: Date,
    dispatch: &'a PricingDispatch,
}

impl<'a> PreparedBook<'a> {
    fn prepare(
        instruments: &'a [&'a dyn Instrument],
        base_market: &MarketContext,
        as_of: Date,
        requested_currency: Option<Currency>,
        dispatch: &'a PricingDispatch,
    ) -> Result<Self> {
        let base_values_money: Vec<Money> = instruments
            .iter()
            .map(|inst| reprice_with_dispatch(*inst, base_market, as_of, dispatch))
            .collect::<Result<_>>()?;
        let reporting_currency = resolve_reporting_currency_from_values(
            &base_values_money,
            requested_currency,
            "Historical VaR",
        )?;
        let currencies: Vec<Currency> = base_values_money.iter().map(Money::currency).collect();
        let base_amounts: Vec<f64> = instruments
            .iter()
            .zip(&currencies)
            .map(|(inst, &currency)| {
                let raw = reprice_raw_checked(*inst, base_market, as_of, dispatch)?;
                convert_amount_to_reporting(
                    raw,
                    currency,
                    reporting_currency,
                    base_market,
                    as_of,
                    "Historical VaR",
                )
            })
            .collect::<Result<_>>()?;
        Ok(Self {
            instruments,
            currencies,
            reporting_currency,
            base_amounts,
            as_of,
            dispatch,
        })
    }

    fn delta_raw_reporting(
        &self,
        market: &MarketContext,
        scenario: &MarketScenario,
        amplitude: f64,
    ) -> Result<f64> {
        let mut acc = NeumaierAccumulator::new();
        for ((inst, &currency), &base_amount) in self
            .instruments
            .iter()
            .zip(&self.currencies)
            .zip(&self.base_amounts)
        {
            let overridden = if amplitude != 0.0 {
                apply_fx_quote_overrides(*inst, scenario, amplitude, self.as_of)?
            } else {
                None
            };
            let active_inst = overridden.as_deref().unwrap_or(*inst);
            let raw = reprice_raw_checked(active_inst, market, self.as_of, self.dispatch)?;
            let amount = convert_amount_to_reporting(
                raw,
                currency,
                self.reporting_currency,
                market,
                self.as_of,
                "Historical VaR",
            )?;
            acc.add(amount - base_amount)?;
        }
        acc.get_total()
    }
}

pub(super) fn aggregate_scenario_pnls_par<F>(
    history: &MarketHistory,
    base_market: &MarketContext,
    as_of: Date,
    scenario_pnl: F,
    provider: Option<Arc<dyn crate::recalibration::RecalibrationProvider>>,
) -> Result<Vec<f64>>
where
    F: Fn(&MarketScenario, &MarketContext) -> Result<f64> + Send + Sync,
{
    let map_scenario = |scenario: &MarketScenario| {
        let scenario = scenario.clone().at_date(as_of);
        let scenario_market = apply_market_scenario(&scenario, base_market, provider.as_deref())?;
        scenario_pnl(&scenario, &scenario_market)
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

    let book = PreparedBook::prepare(
        instruments,
        base_market,
        as_of,
        config.reporting_currency,
        dispatch,
    )?;

    let scenario_pnl = |scenario: &MarketScenario, scenario_market: &MarketContext| {
        book.delta_raw_reporting(scenario_market, scenario, 1.0)
    };

    let pnls = aggregate_scenario_pnls_par(history, base_market, as_of, scenario_pnl, provider)?;
    let rows = build_scenario_rows(history, pnls);
    let provenance = VarRequestProvenance::from_config(config, as_of, book.reporting_currency);
    VarResult::from_scenario_pnls(rows, config.confidence_level, Some(provenance))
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
    let converted = amount * rate;
    if !converted.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{context_name} produced non-finite FX-converted amount for {from_currency}->{reporting_currency}"
        )));
    }
    Ok(converted)
}

/// Unequal-width central second-order directional Taylor approximation at unit
/// scenario amplitude using actual amplitudes `-c, 0, +a` with `a, c > 0`.
///
/// Evaluates `f'(0) + 0.5 * f''(0)` of the quadratic interpolant:
/// `(c * d+ + a * d-) / (a + c) + (d+ - d-) / (a + c)`.
pub(super) fn unequal_central_taylor(
    f0: f64,
    f_pos: f64,
    f_neg: f64,
    a: f64,
    c: f64,
) -> Result<f64> {
    if !a.is_finite() || !c.is_finite() || a <= 0.0 || c <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "central Taylor stencil requires finite positive amplitudes, got a={a}, c={c}"
        )));
    }
    let d_pos = (f_pos - f0) / a;
    let d_neg = (f0 - f_neg) / c;
    let span = a + c;
    let first = (c * d_pos + a * d_neg) / span;
    let half_second = (d_pos - d_neg) / span;
    let result = first + half_second;
    if !d_pos.is_finite()
        || !d_neg.is_finite()
        || !first.is_finite()
        || !half_second.is_finite()
        || !result.is_finite()
    {
        return Err(finstack_quant_core::Error::Validation(
            "central directional Taylor evaluation produced a non-finite result".to_string(),
        ));
    }
    Ok(result)
}

/// Irregular cubic Newton forward second-order directional Taylor approximation
/// at unit scenario amplitude through `0 < e1 < e2 < e3`.
///
/// Returns `D01 + (1 - e1) * D012 + (e1 * e2 - e1 - e2) * D0123`, the opening
/// first derivative plus half the second derivative at `0`.
pub(super) fn irregular_forward_taylor(
    f0: f64,
    f1: f64,
    f2: f64,
    f3: f64,
    e1: f64,
    e2: f64,
    e3: f64,
) -> Result<f64> {
    if !e1.is_finite() || !e2.is_finite() || !e3.is_finite() || !(0.0 < e1 && e1 < e2 && e2 < e3) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "forward cubic Taylor stencil requires strictly increasing finite positive amplitudes, got ({e1}, {e2}, {e3})"
        )));
    }
    let d01 = (f1 - f0) / e1;
    let d12 = (f2 - f1) / (e2 - e1);
    let d23 = (f3 - f2) / (e3 - e2);
    let d012 = (d12 - d01) / e2;
    let d123 = (d23 - d12) / (e3 - e1);
    let d0123 = (d123 - d012) / e3;
    let result = d01 + (1.0 - e1) * d012 + (e1 * e2 - e1 - e2) * d0123;
    if !d01.is_finite()
        || !d12.is_finite()
        || !d23.is_finite()
        || !d012.is_finite()
        || !d123.is_finite()
        || !d0123.is_finite()
        || !result.is_finite()
    {
        return Err(finstack_quant_core::Error::Validation(
            "forward cubic directional Taylor evaluation produced a non-finite result".to_string(),
        ));
    }
    Ok(result)
}

/// Check whether the negative stencil amplitude `-h` crosses a volatility `>= 0`
/// boundary (or an invalid spot/FX boundary).
fn negative_step_needs_vol_edge_stencil(
    scenario: &MarketScenario,
    base_market: &MarketContext,
    h: f64,
) -> Result<bool> {
    let mut needs_vol_edge = false;
    for shift in &scenario.shifts {
        match &shift.factor {
            RiskFactorType::EquitySpot { ticker } => {
                let factor = 1.0 - h * shift.shift;
                if !factor.is_finite() || factor <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Taylor negative step (-{h}) leaves a non-positive equity_spot factor for '{ticker}'"
                    )));
                }
            }
            RiskFactorType::FxSpot { base, quote } => {
                let factor = 1.0 - h * shift.shift;
                if !factor.is_finite() || factor <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Taylor negative step (-{h}) leaves a non-positive fx_spot factor for {base}/{quote}"
                    )));
                }
            }
            RiskFactorType::ImpliedVol {
                vol_surface_id,
                expiry_years,
                strike,
            } => {
                let surface = base_market.get_surface(vol_surface_id)?;
                let base_vol = lookup_historical_vol_node(
                    surface.as_ref(),
                    vol_surface_id,
                    *expiry_years,
                    *strike,
                    "Taylor",
                )?;
                let neg_vol = base_vol - h * shift.shift;
                if !neg_vol.is_finite() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Taylor negative step (-{h}) produced non-finite volatility on '{vol_surface_id}'"
                    )));
                }
                if neg_vol < 0.0 {
                    needs_vol_edge = true;
                }
            }
            RiskFactorType::DiscountRate { .. }
            | RiskFactorType::ForwardRate { .. }
            | RiskFactorType::CreditSpread { .. } => {}
        }
    }
    Ok(needs_vol_edge)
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
    let h = config.taylor_step.ok_or_else(|| {
        finstack_quant_core::Error::Validation(
            "VarMethod::TaylorApproximation requires an explicit finite taylor_step in (0, 1]"
                .to_string(),
        )
    })?;
    let _span = tracing::debug_span!(
        "historical_var.directional_taylor",
        instrument_count = instruments.len(),
        scenario_count = history.len(),
        taylor_step = h,
        allow_vol_edge_stencil = config.allow_vol_edge_stencil,
    )
    .entered();

    let book = PreparedBook::prepare(
        instruments,
        base_market,
        as_of,
        config.reporting_currency,
        dispatch,
    )?;

    let map_scenario = |scenario: &MarketScenario| -> Result<f64> {
        let provider_ref = provider.as_deref();
        // Stage and validate the literal full joint move (x = 1.0) first, even
        // though its final price is not consumed by the local Taylor stencil.
        let full_scenario = scaled_scenario(scenario, 1.0, as_of)?;
        let _staged_full = apply_market_scenario(&full_scenario, base_market, provider_ref)?;

        if scenario.shifts.iter().all(|s| s.shift == 0.0) {
            return Ok(0.0);
        }

        let needs_vol_edge = negative_step_needs_vol_edge_stencil(&full_scenario, base_market, h)?;

        if !needs_vol_edge {
            let pos_scenario = scaled_scenario(scenario, h, as_of)?;
            let neg_scenario = scaled_scenario(scenario, -h, as_of)?;
            let pos_market = apply_market_scenario(&pos_scenario, base_market, provider_ref)?;
            let neg_market = apply_market_scenario(&neg_scenario, base_market, provider_ref)?;
            let d_pos = book.delta_raw_reporting(&pos_market, scenario, h)?;
            let d_neg = book.delta_raw_reporting(&neg_market, scenario, -h)?;
            return unequal_central_taylor(0.0, d_pos, d_neg, h, h);
        }

        if !config.allow_vol_edge_stencil {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Taylor negative step (-{h}) crosses a volatility >= 0 boundary; \
                 set allow_vol_edge_stencil=true to opt in to the cubic Newton forward stencil"
            )));
        }

        let (e1, e2, e3) = (h / 3.0, 2.0 * h / 3.0, h);
        if !(0.0 < e1 && e1 < e2 && e2 < e3 && e3 <= 1.0) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "forward volatility-edge amplitudes are not strictly ordered for taylor_step={h}"
            )));
        }
        // Pre-stage all three positive stencil markets before pricing.
        let s1 = scaled_scenario(scenario, e1, as_of)?;
        let s2 = scaled_scenario(scenario, e2, as_of)?;
        let s3 = scaled_scenario(scenario, e3, as_of)?;
        let m1 = apply_market_scenario(&s1, base_market, provider_ref)?;
        let m2 = apply_market_scenario(&s2, base_market, provider_ref)?;
        let m3 = apply_market_scenario(&s3, base_market, provider_ref)?;

        let d1 = book.delta_raw_reporting(&m1, scenario, e1)?;
        let d2 = book.delta_raw_reporting(&m2, scenario, e2)?;
        let d3 = book.delta_raw_reporting(&m3, scenario, e3)?;
        irregular_forward_taylor(0.0, d1, d2, d3, e1, e2, e3)
    };

    let pnls = finstack_quant_core::parallel::try_map_ordered(&history.scenarios, map_scenario)?;
    let rows = build_scenario_rows(history, pnls);
    let provenance = VarRequestProvenance::from_config(config, as_of, book.reporting_currency);
    VarResult::from_scenario_pnls(rows, config.confidence_level, Some(provenance))
}

//! Historical scenario application and tabular export for `MarketHistory`.

use super::{MarketHistory, MarketScenario, RiskFactorType, UnshiftedHazardPolicy};
use crate::metrics::validate_buckets_strictly_increasing;
use crate::recalibration::{
    HazardRecalibrationAction, HazardRecalibrationRequest, QuoteBump, RecalibrationProvider,
    provider_missing,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::bumps::{BumpSpec, MarketBump, MarketDataTarget};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{FxHashSet, Result};
use std::cmp::Ordering;
use std::sync::Arc;

// Coordinates use exact numeric equality: signed zeros coincide, adjacent
// floating-point values remain distinct, and NaN never matches a grid node.
fn same_grid_coordinate(left: f64, right: f64) -> bool {
    left.partial_cmp(&right) == Some(Ordering::Equal)
}

/// Normalize `-0.0` to `+0.0` while preserving exact IEEE-754 identity of all
/// other finite coordinates.
pub(crate) fn canonical_f64_bits(value: f64) -> u64 {
    if value == 0.0 {
        0.0_f64.to_bits()
    } else {
        value.to_bits()
    }
}

fn unordered_fx_pair(base: Currency, quote: Currency) -> (Currency, Currency) {
    if base <= quote {
        (base, quote)
    } else {
        (quote, base)
    }
}

/// Validate optional metadata on a scenario and enforce `as_of` cutoffs when supplied.
pub(crate) fn validate_scenario_metadata(
    scenario: &MarketScenario,
    as_of: Option<Date>,
) -> Result<()> {
    if let Some(id) = scenario.id.as_deref()
        && id.trim().is_empty()
    {
        return Err(finstack_quant_core::Error::Validation(
            "historical scenario id must not be blank".to_string(),
        ));
    }
    if let Some(phase) = scenario.phase.as_deref()
        && phase.trim().is_empty()
    {
        return Err(finstack_quant_core::Error::Validation(
            "historical scenario phase must not be blank".to_string(),
        ));
    }
    if let Some(provenance) = scenario.provenance.as_deref()
        && provenance.trim().is_empty()
    {
        return Err(finstack_quant_core::Error::Validation(
            "historical scenario provenance must not be blank".to_string(),
        ));
    }
    match (scenario.interval_start, scenario.interval_end) {
        (Some(start), Some(end)) => {
            if start > end {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "historical scenario interval_start ({start}) must be <= interval_end ({end})"
                )));
            }
            if end > scenario.date {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "historical scenario interval_end ({end}) must be <= scenario date ({})",
                    scenario.date
                )));
            }
            if let Some(cutoff) = as_of
                && end > cutoff
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "historical scenario interval_end ({end}) exceeds valuation cutoff ({cutoff})"
                )));
            }
        }
        (Some(_), None) | (None, Some(_)) => {
            return Err(finstack_quant_core::Error::Validation(
                "historical scenario interval_start and interval_end must be provided together"
                    .to_string(),
            ));
        }
        (None, None) => {}
    }
    if let Some(cutoff) = as_of
        && scenario.date > cutoff
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "historical scenario date ({}) exceeds valuation cutoff ({cutoff})",
            scenario.date
        )));
    }
    Ok(())
}

/// Validate all shifts in a single scenario: domain bounds, exact rate grids,
/// no duplicate factor coordinates, and no reciprocal FX pairs.
pub(crate) fn validate_scenario_shifts(scenario: &MarketScenario) -> Result<()> {
    let mut seen_discount: FxHashSet<(&CurveId, u64, Vec<u64>)> = FxHashSet::default();
    let mut seen_forward: FxHashSet<(&CurveId, u64, Vec<u64>)> = FxHashSet::default();
    let mut seen_credit: FxHashSet<(&CurveId, u64)> = FxHashSet::default();
    let mut seen_equity: FxHashSet<&str> = FxHashSet::default();
    let mut seen_fx: FxHashSet<(Currency, Currency)> = FxHashSet::default();
    let mut seen_vol: FxHashSet<(&CurveId, u64, u64)> = FxHashSet::default();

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
            } => {
                validate_rate_factor(curve_id, *tenor_years, grid_years, shift.shift)?;
                let grid_bits: Vec<u64> =
                    grid_years.iter().copied().map(canonical_f64_bits).collect();
                if !seen_discount.insert((curve_id, canonical_f64_bits(*tenor_years), grid_bits)) {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "duplicate historical discount_rate coordinate for '{curve_id}' at tenor {tenor_years}"
                    )));
                }
            }
            RiskFactorType::ForwardRate {
                curve_id,
                tenor_years,
                grid_years,
            } => {
                validate_rate_factor(curve_id, *tenor_years, grid_years, shift.shift)?;
                let grid_bits: Vec<u64> =
                    grid_years.iter().copied().map(canonical_f64_bits).collect();
                if !seen_forward.insert((curve_id, canonical_f64_bits(*tenor_years), grid_bits)) {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "duplicate historical forward_rate coordinate for '{curve_id}' at tenor {tenor_years}"
                    )));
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
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "historical credit tenor for '{curve_id}' must be non-blank, finite, and positive"
                    )));
                }
                if !seen_credit.insert((curve_id, canonical_f64_bits(*tenor_years))) {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "duplicate historical credit_spread coordinate for '{curve_id}' at tenor {tenor_years}"
                    )));
                }
            }
            RiskFactorType::EquitySpot { ticker } => {
                if ticker.trim().is_empty() {
                    return Err(finstack_quant_core::Error::Validation(
                        "equity spot shift requires a non-blank ticker".to_string(),
                    ));
                }
                let factor = 1.0 + shift.shift;
                if !factor.is_finite() || factor <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "historical equity_spot shift for '{ticker}' must leave a positive finite price factor, got {}",
                        shift.shift
                    )));
                }
                if !seen_equity.insert(ticker.as_str()) {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "duplicate historical equity_spot coordinate for '{ticker}'"
                    )));
                }
            }
            RiskFactorType::FxSpot { base, quote } => {
                if base == quote {
                    return Err(finstack_quant_core::Error::Validation(
                        "FX spot shift requires distinct base and quote currencies".to_string(),
                    ));
                }
                let factor = 1.0 + shift.shift;
                if !factor.is_finite() || factor <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "historical fx_spot shift for {base}/{quote} must leave a positive finite rate factor, got {}",
                        shift.shift
                    )));
                }
                if !seen_fx.insert(unordered_fx_pair(*base, *quote)) {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "duplicate or reciprocal historical fx_spot pair {base}/{quote}"
                    )));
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
                if !seen_vol.insert((
                    vol_surface_id,
                    canonical_f64_bits(*expiry_years),
                    canonical_f64_bits(*strike),
                )) {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "duplicate historical implied_vol coordinate for '{vol_surface_id}' at ({expiry_years}, {strike})"
                    )));
                }
            }
        }
    }
    Ok(())
}

fn validate_rate_factor(
    curve_id: &CurveId,
    tenor_years: f64,
    grid_years: &[f64],
    shift: f64,
) -> Result<()> {
    if curve_id.as_str().trim().is_empty() {
        return Err(finstack_quant_core::Error::Validation(
            "historical rate shift requires a non-blank curve_id".to_string(),
        ));
    }
    if grid_years.is_empty() || grid_years.iter().any(|&t| !t.is_finite() || t <= 0.0) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "historical rate grid for '{curve_id}' requires non-empty finite positive coordinates"
        )));
    }
    validate_buckets_strictly_increasing(grid_years)?;
    if !grid_years
        .iter()
        .any(|&t| same_grid_coordinate(t, tenor_years))
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "historical rate tenor {tenor_years} must be an exact grid coordinate for '{curve_id}'"
        )));
    }
    let bp = shift * 10_000.0;
    if !bp.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "historical rate shock is outside the basis-point range for '{curve_id}'"
        )));
    }
    Ok(())
}

/// Resolve an exact historical/Taylor volatility grid node and reject flat or
/// off-grid surfaces.
pub(crate) fn lookup_historical_vol_node(
    surface: &finstack_quant_core::market_data::surfaces::VolSurface,
    surface_id: &CurveId,
    expiry: f64,
    strike: f64,
    context: &str,
) -> Result<f64> {
    // A history point names a grid node. The one stored node of a flat
    // surface is its whole level, so a point that happened to share its
    // coordinates would move every expiry and strike.
    if surface.is_flat() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{context} volatility points cannot be applied to flat surface '{surface_id}': \
             it has one level and no grid nodes"
        )));
    }
    let row = surface
        .expiries()
        .iter()
        .position(|value| same_grid_coordinate(*value, expiry));
    let column = surface
        .secondary_values()
        .iter()
        .position(|value| same_grid_coordinate(*value, strike));
    let (Some(row), Some(column)) = (row, column) else {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{context} volatility point ({expiry}, {strike}) must exactly match a grid node on '{surface_id}'"
        )));
    };
    Ok(surface.vols()[row * surface.secondary_values().len() + column])
}

struct VolPointShift {
    expiry: f64,
    strike: f64,
    amount: f64,
}

/// Apply `scenario` to a base market context.
///
/// Creates a new `MarketContext` with all risk factor shifts applied.
/// Rate shifts use triangular key-rate bumps. Credit spreads are additive
/// par-quote changes, replayed together for each hazard curve through the
/// supplied calibration provider against the staged non-credit market.
/// Equity and volatility shifts are multiplicative and additive, respectively.
/// Volatility coordinates must exactly match source-surface expiry and strike
/// nodes; every other node is unchanged. Duplicate exact coordinates (across
/// all factor types) and reciprocal FX pairs are rejected instead of netted or
/// overwritten. Off-grid coordinates and shifts producing negative volatility
/// or non-positive spot/FX factors are rejected rather than mapped or floored.
///
/// # Arguments
///
/// * `scenario` - Historical market scenario carrying the effective date, shifts,
///   optional metadata, and hazard replay policies.
/// * `base_market` - Current market state, including the source hazard recipes
///   and discount curves needed to verify and replay credit spread quotes.
/// * `provider` - Quote-recalibration service. Required for a nonzero credit
///   spread shock or unshifted calibrated hazard whose discount curve moved;
///   other scenarios accept `None`.
///
/// # Errors
///
/// Returns an error for invalid scenario metadata, non-finite shifts, duplicate
/// coordinates or reciprocal FX pairs, non-positive spot/FX factors, invalid
/// credit tenors, missing dependencies or providers, invalid volatility
/// coordinates or resulting volatilities, or failed quote recalibration.
pub fn apply_market_scenario(
    scenario: &MarketScenario,
    base_market: &MarketContext,
    provider: Option<&dyn RecalibrationProvider>,
) -> Result<MarketContext> {
    validate_scenario_metadata(scenario, None)?;
    validate_scenario_shifts(scenario)?;

    let mut bumps: Vec<MarketBump> = Vec::with_capacity(scenario.shifts.len());

    let mut vol_shifts_by_surface: Vec<(CurveId, Vec<VolPointShift>)> = Vec::new();
    let mut credit_shifts: Vec<(CurveId, Vec<(f64, f64)>)> = Vec::new();

    for shift in &scenario.shifts {
        let bump = match &shift.factor {
            RiskFactorType::DiscountRate {
                curve_id,
                tenor_years,
                grid_years,
            } => {
                let (id, spec) = key_rate_bp_bump(curve_id, *tenor_years, grid_years, shift.shift)?;
                MarketDataTarget::DiscountCurve(id).into_bump(spec)
            }
            RiskFactorType::ForwardRate {
                curve_id,
                tenor_years,
                grid_years,
            } => {
                let (id, spec) = key_rate_bp_bump(curve_id, *tenor_years, grid_years, shift.shift)?;
                MarketDataTarget::ForwardCurve(id).into_bump(spec)
            }
            RiskFactorType::CreditSpread {
                curve_id,
                tenor_years,
            } => {
                if shift.shift == 0.0 {
                    continue;
                }
                let target = (*tenor_years, shift.shift * 10_000.0);
                if let Some((_, targets)) = credit_shifts.iter_mut().find(|(id, _)| id == curve_id)
                {
                    targets.push(target);
                } else {
                    credit_shifts.push((curve_id.clone(), vec![target]));
                }
                continue;
            }
            RiskFactorType::EquitySpot { ticker } => {
                let id = CurveId::from(ticker.as_str());
                let spec = BumpSpec::multiplier(1.0 + shift.shift);
                if base_market.get_price(id.as_str())?.is_price() {
                    MarketDataTarget::PriceScalar(id).into_bump(spec)
                } else {
                    MarketDataTarget::UnitlessScalar(id).into_bump(spec)
                }
            }
            RiskFactorType::FxSpot { base, quote } => MarketBump::FxPct {
                base: *base,
                quote: *quote,
                pct: shift.shift * 100.0,
                as_of: scenario.date,
                policy: finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
            },
            RiskFactorType::ImpliedVol {
                vol_surface_id,
                expiry_years,
                strike,
            } => {
                let point = VolPointShift {
                    expiry: *expiry_years,
                    strike: *strike,
                    amount: shift.shift,
                };
                match vol_shifts_by_surface
                    .iter_mut()
                    .find(|(id, _)| id == vol_surface_id)
                {
                    Some((_, shifts)) => shifts.push(point),
                    None => vol_shifts_by_surface.push((vol_surface_id.clone(), vec![point])),
                }
                continue;
            }
        };

        bumps.push(bump);
    }

    let mut bumped_market = base_market.clone();
    let mut remaining = bumps;
    while !remaining.is_empty() {
        let mut round: Vec<MarketBump> = Vec::with_capacity(remaining.len());
        let mut deferred: Vec<MarketBump> = Vec::new();
        let mut seen: Vec<CurveId> = Vec::new();
        for bump in remaining {
            match bump_curve_id(&bump) {
                Some(id) if seen.contains(&id) => deferred.push(bump),
                Some(id) => {
                    seen.push(id);
                    round.push(bump);
                }
                None => round.push(bump),
            }
        }
        bumped_market = bumped_market.bump(round)?;
        remaining = deferred;
    }

    for (surface_id, shifts) in vol_shifts_by_surface {
        let mut surface = base_market.get_surface(&surface_id)?.as_ref().clone();
        for VolPointShift {
            expiry,
            strike,
            amount,
        } in shifts
        {
            let base_vol =
                lookup_historical_vol_node(&surface, &surface_id, expiry, strike, "historical")?;
            let new_vol = base_vol + amount;
            if !new_vol.is_finite() || new_vol < 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "historical volatility point ({expiry}, {strike}) on '{surface_id}' must remain finite and nonnegative"
                )));
            }
            surface.bump_point_absolute_in_place(expiry, strike, amount)?;
        }
        bumped_market = bumped_market.insert_surface(surface);
    }

    let discount_changes: std::collections::BTreeSet<_> = scenario
        .shifts
        .iter()
        .filter_map(|shift| match &shift.factor {
            RiskFactorType::DiscountRate { curve_id, .. } if shift.shift != 0.0 => Some(curve_id),
            _ => None,
        })
        .collect();
    let mut rebuilt_hazards = Vec::new();
    let staged_noncredit = (!discount_changes.is_empty() || !credit_shifts.is_empty())
        .then(|| Arc::new(bumped_market.clone()));
    if !discount_changes.is_empty() {
        let hazards: Vec<_> = base_market
            .curve_ids()
            .into_iter()
            .filter_map(|id| base_market.get_hazard(id).ok())
            .filter(|hazard| hazard.hazard_calibration().is_some())
            .filter(|hazard| !credit_shifts.iter().any(|(id, _)| id == hazard.id()))
            .collect();
        if !hazards.is_empty() {
            let provider =
                provider.ok_or_else(|| provider_missing("historical_hazard_rate_dependency"))?;
            let source_market = Arc::new(base_market.clone());
            let target_market = staged_noncredit.as_ref().ok_or_else(|| {
                finstack_quant_core::Error::Internal("missing staged noncredit market".to_string())
            })?;
            for hazard in hazards {
                let discount_curve_id = provider.get_hazard_discount_curve_id(&hazard)?;
                if !discount_changes.contains(&discount_curve_id) {
                    continue;
                }
                let policy = scenario.unshifted_hazard_policies.get(hazard.id()).ok_or_else(|| {
                    finstack_quant_core::Error::Validation(format!(
                        "historical scenario requires an explicit hazard replay policy for '{}' after discount curve '{}' moves",
                        hazard.id(), discount_curve_id
                    ))
                })?;
                if *policy == UnshiftedHazardPolicy::RefitOriginalQuotes {
                    let rebuilt = provider.rebuild_hazard_curve(&HazardRecalibrationRequest {
                        hazard,
                        source_market: Arc::clone(&source_market),
                        target_market: Arc::clone(target_market),
                        discount_curve_id,
                        doc_clause: None,
                        cds_valuation_convention: None,
                        deal_quote_override: None,
                        action: HazardRecalibrationAction::DependencyMarketReplay,
                    })?;
                    rebuilt_hazards.push(rebuilt);
                }
            }
        }
    }

    if !credit_shifts.is_empty() {
        let provider = provider.ok_or_else(|| provider_missing("historical_credit_spread"))?;
        let source_market = Arc::new(base_market.clone());
        let target_market = staged_noncredit.as_ref().ok_or_else(|| {
            finstack_quant_core::Error::Internal("missing staged noncredit market".to_string())
        })?;
        for (curve_id, targets) in credit_shifts {
            let hazard = base_market.get_hazard(&curve_id)?;
            let discount_curve_id = provider.get_hazard_discount_curve_id(&hazard)?;
            let rebuilt = provider.rebuild_hazard_curve(&HazardRecalibrationRequest {
                hazard,
                source_market: Arc::clone(&source_market),
                target_market: Arc::clone(target_market),
                discount_curve_id,
                doc_clause: None,
                cds_valuation_convention: None,
                deal_quote_override: None,
                action: HazardRecalibrationAction::SpreadBump(QuoteBump::TenorsBp(targets)),
            })?;
            rebuilt_hazards.push(rebuilt);
        }
    }
    for rebuilt in rebuilt_hazards {
        bumped_market.insert_mut(rebuilt.as_ref().clone())?;
    }
    Ok(bumped_market)
}

pub(super) fn key_rate_bp_bump(
    curve_id: &CurveId,
    tenor_years: f64,
    grid_years: &[f64],
    shift: f64,
) -> Result<(CurveId, BumpSpec)> {
    if grid_years.iter().any(|&t| !t.is_finite() || t <= 0.0) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "historical rate grid for '{curve_id}' requires finite positive coordinates"
        )));
    }
    validate_buckets_strictly_increasing(grid_years)?;
    let index = grid_years
        .iter()
        .position(|&t| same_grid_coordinate(t, tenor_years))
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "historical rate tenor {tenor_years} must be an exact grid coordinate for '{curve_id}'"
            ))
        })?;
    let bp = shift * 10_000.0;
    if !bp.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "historical rate shock is outside the basis-point range for '{curve_id}'"
        )));
    }
    let spec = BumpSpec::triangular_key_rate_bucket_bp(
        grid_years[..index].last().copied(),
        tenor_years,
        grid_years.get(index + 1).copied(),
        bp,
    );
    Ok((curve_id.clone(), spec))
}

fn bump_curve_id(bump: &MarketBump) -> Option<CurveId> {
    bump.curve_id().cloned()
}

/// Project one table row per risk-factor shift in `history` in scenario and shift order.
///
/// Dates are ISO strings, shifts retain each factor's native units, and
/// coordinates absent for a factor are nullable. Scenarios with no shifts
/// (zero-shift identity scenarios) are preserved as a single row with null
/// factor type and coordinate columns and a `0.0` shift. Empty histories keep
/// all columns.
///
/// # Arguments
///
/// * `history` - Historical scenario sequence whose risk-factor shifts are flattened.
pub fn market_history_to_table(
    history: &MarketHistory,
) -> Result<finstack_quant_core::table::TableEnvelope> {
    use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};

    let row_count: usize = history
        .scenarios
        .iter()
        .map(|s| s.shifts.len().max(1))
        .sum();
    let mut dates = Vec::with_capacity(row_count);
    let mut factor_types = Vec::with_capacity(row_count);
    let mut curve_ids = Vec::with_capacity(row_count);
    let mut tenor_years_col = Vec::with_capacity(row_count);
    let mut tickers = Vec::with_capacity(row_count);
    let mut bases = Vec::with_capacity(row_count);
    let mut quotes = Vec::with_capacity(row_count);
    let mut vol_surface_ids = Vec::with_capacity(row_count);
    let mut expiry_years_col = Vec::with_capacity(row_count);
    let mut strikes = Vec::with_capacity(row_count);
    let mut shifts = Vec::with_capacity(row_count);

    for scenario in &history.scenarios {
        let date_str = scenario.date.to_string();
        if scenario.shifts.is_empty() {
            dates.push(date_str);
            factor_types.push(None);
            curve_ids.push(None);
            tenor_years_col.push(None);
            tickers.push(None);
            bases.push(None);
            quotes.push(None);
            vol_surface_ids.push(None);
            expiry_years_col.push(None);
            strikes.push(None);
            shifts.push(0.0);
            continue;
        }
        for shift in &scenario.shifts {
            dates.push(date_str.clone());
            shifts.push(shift.shift);
            let mut curve_id = None;
            let mut tenor_years = None;
            let mut ticker = None;
            let mut base = None;
            let mut quote = None;
            let mut vol_surface_id = None;
            let mut expiry_years = None;
            let mut strike = None;

            let factor_type = match &shift.factor {
                RiskFactorType::DiscountRate {
                    curve_id: cid,
                    tenor_years: t,
                    ..
                } => {
                    curve_id = Some(cid.as_str().to_owned());
                    tenor_years = Some(*t);
                    "discount_rate"
                }
                RiskFactorType::ForwardRate {
                    curve_id: cid,
                    tenor_years: t,
                    ..
                } => {
                    curve_id = Some(cid.as_str().to_owned());
                    tenor_years = Some(*t);
                    "forward_rate"
                }
                RiskFactorType::CreditSpread {
                    curve_id: cid,
                    tenor_years: t,
                } => {
                    curve_id = Some(cid.as_str().to_owned());
                    tenor_years = Some(*t);
                    "credit_spread"
                }
                RiskFactorType::EquitySpot { ticker: tkr } => {
                    ticker = Some(tkr.clone());
                    "equity_spot"
                }
                RiskFactorType::FxSpot { base: b, quote: q } => {
                    base = Some(b.to_string());
                    quote = Some(q.to_string());
                    "fx_spot"
                }
                RiskFactorType::ImpliedVol {
                    vol_surface_id: vid,
                    expiry_years: e,
                    strike: k,
                } => {
                    vol_surface_id = Some(vid.as_str().to_owned());
                    expiry_years = Some(*e);
                    strike = Some(*k);
                    "implied_vol"
                }
            };

            factor_types.push(Some(factor_type.to_owned()));
            curve_ids.push(curve_id);
            tenor_years_col.push(tenor_years);
            tickers.push(ticker);
            bases.push(base);
            quotes.push(quote);
            vol_surface_ids.push(vol_surface_id);
            expiry_years_col.push(expiry_years);
            strikes.push(strike);
        }
    }

    let columns = vec![
        TableColumn::new("date", TableColumnData::String(dates)),
        TableColumn::new("type", TableColumnData::NullableString(factor_types)),
        TableColumn::new("curve_id", TableColumnData::NullableString(curve_ids)),
        TableColumn::new(
            "tenor_years",
            TableColumnData::NullableFloat64(tenor_years_col),
        ),
        TableColumn::new("ticker", TableColumnData::NullableString(tickers)),
        TableColumn::new("base", TableColumnData::NullableString(bases)),
        TableColumn::new("quote", TableColumnData::NullableString(quotes)),
        TableColumn::new(
            "vol_surface_id",
            TableColumnData::NullableString(vol_surface_ids),
        ),
        TableColumn::new(
            "expiry_years",
            TableColumnData::NullableFloat64(expiry_years_col),
        ),
        TableColumn::new("strike", TableColumnData::NullableFloat64(strikes)),
        TableColumn::new("shift", TableColumnData::Float64(shifts)),
    ];
    TableEnvelope::new(columns, Default::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics::risk::RiskFactorShift;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::fx::{FxMatrix, FxQuery, SimpleFxProvider};
    use std::sync::Arc;
    use time::macros::date;

    #[test]
    fn test_market_scenario_allows_multiple_key_rates() -> Result<()> {
        let base_date = date!(2024 - 01 - 01);
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(base_date)
            .day_count(DayCount::Act365F)
            .knots(vec![(0.0, 1.0), (5.0, 0.85)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()?;
        let base_market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve");

        let scenario = MarketScenario::new(
            date!(2024 - 01 - 02),
            vec![
                RiskFactorShift {
                    factor: RiskFactorType::DiscountRate {
                        curve_id: CurveId::from("USD-OIS"),
                        tenor_years: 5.0,
                        grid_years: crate::metrics::STANDARD_BUCKETS_YEARS.to_vec(),
                    },
                    shift: 0.0010,
                },
                RiskFactorShift {
                    factor: RiskFactorType::DiscountRate {
                        curve_id: CurveId::from("USD-OIS"),
                        tenor_years: 10.0,
                        grid_years: crate::metrics::STANDARD_BUCKETS_YEARS.to_vec(),
                    },
                    shift: -0.0005,
                },
            ],
        );

        let bumped = apply_market_scenario(&scenario, &base_market, None)?;
        assert!(bumped.get_discount("USD-OIS").is_ok());

        Ok(())
    }

    #[test]
    fn test_scenario_apply_creates_bumped_market() -> Result<()> {
        let base_date = date!(2024 - 01 - 01);

        let base_curve = DiscountCurve::builder("USD-OIS")
            .base_date(base_date)
            .day_count(DayCount::Act365F)
            .knots(vec![(0.0, 1.0), (5.0, 0.85), (10.0, 0.70)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()?;

        let base_market = MarketContext::new()
            .insert(base_curve)
            .expect("insert market curve");

        let scenario = MarketScenario::new(
            date!(2024 - 01 - 02),
            vec![RiskFactorShift {
                factor: RiskFactorType::DiscountRate {
                    curve_id: CurveId::from("USD-OIS"),
                    tenor_years: 5.0,
                    grid_years: crate::metrics::STANDARD_BUCKETS_YEARS.to_vec(),
                },
                shift: 0.0010, // +10bp
            }],
        );

        let bumped_market = apply_market_scenario(&scenario, &base_market, None)?;
        assert!(bumped_market.get_discount("USD-OIS").is_ok());

        Ok(())
    }

    #[test]
    fn test_equity_spot_shift_applied() -> Result<()> {
        use finstack_quant_core::market_data::scalars::MarketScalar;

        let base_market = MarketContext::new().insert_price("AAPL", MarketScalar::unitless(100.0)?);

        let scenario = MarketScenario::new(
            date!(2024 - 01 - 02),
            vec![RiskFactorShift {
                factor: RiskFactorType::EquitySpot {
                    ticker: "AAPL".to_string(),
                },
                shift: 0.10, // +10%
            }],
        );

        let bumped = apply_market_scenario(&scenario, &base_market, None)?;
        let v = bumped
            .get_price("AAPL")?
            .get_unitless()
            .expect("unexpected scalar variant");
        assert!((v - 110.0).abs() < 1e-9);

        Ok(())
    }

    #[test]
    fn test_fx_spot_shift_applied() -> Result<()> {
        let provider = SimpleFxProvider::new();
        provider.set_quotes(&[(Currency::EUR, Currency::USD, 1.20)])?;
        let base_market = MarketContext::new().insert_fx(FxMatrix::new(Arc::new(provider), None));

        let scenario = MarketScenario::new(
            date!(2024 - 01 - 02),
            vec![RiskFactorShift {
                factor: RiskFactorType::FxSpot {
                    base: Currency::EUR,
                    quote: Currency::USD,
                },
                shift: 0.10,
            }],
        );

        let bumped = apply_market_scenario(&scenario, &base_market, None)?;
        let rate = bumped
            .fx()
            .expect("FX matrix should be present")
            .rate(FxQuery::new(
                Currency::EUR,
                Currency::USD,
                date!(2024 - 01 - 02),
                finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
            ))?
            .rate;

        assert!((rate - 1.32).abs() < 1e-12);

        Ok(())
    }

    #[test]
    fn test_same_surface_vol_points_preserve_distinct_shocks() -> Result<()> {
        use finstack_quant_core::market_data::surfaces::{
            VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
        };

        let surface = VolSurface::builder("EQ-VOL")
            .expiries(&[0.5, 1.0])
            .secondary_values(&[100.0, 110.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.20, 0.20])
            .row(&[0.20, 0.20])
            .build()?;
        let base_market = MarketContext::new().insert_surface(surface);

        let scenario = MarketScenario::new(
            date!(2024 - 01 - 02),
            vec![
                RiskFactorShift {
                    factor: RiskFactorType::ImpliedVol {
                        vol_surface_id: CurveId::from("EQ-VOL"),
                        expiry_years: 0.5,
                        strike: 100.0,
                    },
                    shift: 0.02,
                },
                RiskFactorShift {
                    factor: RiskFactorType::ImpliedVol {
                        vol_surface_id: CurveId::from("EQ-VOL"),
                        expiry_years: 1.0,
                        strike: 110.0,
                    },
                    shift: -0.02,
                },
            ],
        );

        let bumped = apply_market_scenario(&scenario, &base_market, None)?;
        let surface = bumped.get_surface("EQ-VOL")?;
        for (actual, expected) in surface.vols().iter().zip([0.22, 0.20, 0.20, 0.18]) {
            assert!((actual - expected).abs() < 1e-12);
        }
        assert_eq!(base_market.get_surface("EQ-VOL")?.vols(), &[0.20; 4]);
        Ok(())
    }

    #[test]
    fn test_distinct_surface_vol_shifts_stay_independent() -> Result<()> {
        use finstack_quant_core::market_data::surfaces::{
            VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
        };

        let eq = VolSurface::builder("EQ-VOL")
            .expiries(&[1.0])
            .secondary_values(&[100.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.20])
            .build()?;
        let fx = VolSurface::builder("FX-VOL")
            .expiries(&[1.0])
            .secondary_values(&[1.10])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.10])
            .build()?;
        let base_market = MarketContext::new().insert_surface(eq).insert_surface(fx);

        let scenario = MarketScenario::new(
            date!(2024 - 01 - 02),
            vec![
                RiskFactorShift {
                    factor: RiskFactorType::ImpliedVol {
                        vol_surface_id: CurveId::from("EQ-VOL"),
                        expiry_years: 1.0,
                        strike: 100.0,
                    },
                    shift: 0.02,
                },
                RiskFactorShift {
                    factor: RiskFactorType::ImpliedVol {
                        vol_surface_id: CurveId::from("FX-VOL"),
                        expiry_years: 1.0,
                        strike: 1.10,
                    },
                    shift: -0.01,
                },
            ],
        );

        let bumped = apply_market_scenario(&scenario, &base_market, None)?;
        let eq_surface = bumped.get_surface("EQ-VOL")?;
        let eq_vol = finstack_quant_models::volatility::get_surface_vol(&eq_surface, 1.0, 100.0)
            .expect("grid point");
        let fx_surface = bumped.get_surface("FX-VOL")?;
        let fx_vol = finstack_quant_models::volatility::get_surface_vol(&fx_surface, 1.0, 1.10)
            .expect("grid point");
        assert!((eq_vol - 0.22).abs() < 1e-9, "EQ surface: got {eq_vol}");
        assert!((fx_vol - 0.09).abs() < 1e-9, "FX surface: got {fx_vol}");
        Ok(())
    }

    #[test]
    fn test_implied_vol_shift_applied() -> Result<()> {
        use finstack_quant_core::market_data::surfaces::{
            VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
        };

        let surface = VolSurface::builder("EQ-VOL")
            .expiries(&[0.5, 1.0])
            .secondary_values(&[100.0, 110.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.20, 0.22])
            .row(&[0.21, 0.23])
            .build()?;

        let base_market = MarketContext::new().insert_surface(surface);

        let scenario = MarketScenario::new(
            date!(2024 - 01 - 02),
            vec![RiskFactorShift {
                factor: RiskFactorType::ImpliedVol {
                    vol_surface_id: CurveId::from("EQ-VOL"),
                    expiry_years: 1.0,
                    strike: 100.0,
                },
                shift: 0.02, // +2 vol points
            }],
        );

        let bumped = apply_market_scenario(&scenario, &base_market, None)?;
        let bumped_surface = bumped.get_surface("EQ-VOL")?;
        let vol = finstack_quant_models::volatility::get_surface_vol(&bumped_surface, 1.0, 100.0)
            .expect("grid point lookup should succeed");
        assert!((vol - 0.23).abs() < 1e-9);
        assert_eq!(bumped_surface.vols()[0], 0.20);
        assert_eq!(bumped_surface.vols()[1], 0.22);
        assert_eq!(bumped_surface.vols()[3], 0.23);
        assert_eq!(
            base_market.get_surface("EQ-VOL")?.vols(),
            &[0.20, 0.22, 0.21, 0.23]
        );

        Ok(())
    }

    #[test]
    fn test_vol_point_coordinate_and_duplicate_policy() -> Result<()> {
        use finstack_quant_core::market_data::surfaces::{
            VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
        };

        assert!(same_grid_coordinate(0.0, -0.0));
        assert!(!same_grid_coordinate(f64::NAN, f64::NAN));
        let surface = VolSurface::builder("VOL")
            .expiries(&[0.5, 1.0])
            .secondary_values(&[100.0, 110.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.2, 0.2])
            .row(&[0.2, 0.2])
            .build()?;
        let market = MarketContext::new().insert_surface(surface);
        let point = |id: &str, expiry_years, strike, shift| RiskFactorShift {
            factor: RiskFactorType::ImpliedVol {
                vol_surface_id: id.into(),
                expiry_years,
                strike,
            },
            shift,
        };
        let duplicate = MarketScenario::new(
            date!(2024 - 01 - 02),
            vec![
                point("VOL", 0.5, 100.0, -0.3),
                point("VOL", 0.5, 100.0, 0.2),
            ],
        );
        let duplicate_err = apply_market_scenario(&duplicate, &market, None)
            .expect_err("duplicate vol coordinates must be rejected instead of netted");
        assert!(
            duplicate_err
                .to_string()
                .contains("duplicate historical implied_vol"),
            "unexpected duplicate error: {duplicate_err}"
        );
        assert_eq!(market.get_surface("VOL")?.vols(), &[0.2; 4]);

        for invalid in [
            point("VOL", 0.6, 100.0, 0.01),
            point("VOL", 0.5, 105.0, 0.01),
            point("VOL", 0.5, 100.0_f64.next_up(), 0.01),
            point("MISSING", 0.5, 100.0, 0.01),
            point("VOL", f64::NAN, 100.0, 0.01),
            point("VOL", 0.5, 100.0, -0.21),
        ] {
            let scenario = MarketScenario::new(
                date!(2024 - 01 - 02),
                vec![point("VOL", 1.0, 110.0, 0.05), invalid],
            );
            assert!(apply_market_scenario(&scenario, &market, None).is_err());
            assert_eq!(market.get_surface("VOL")?.vols(), &[0.2; 4]);
        }

        // A history point is refused on a flat surface even at the coordinates
        // of its one stored node, which would otherwise move the whole level.
        let flat = VolSurface::flat(
            "FLAT",
            0.2,
            VolSurfaceAxis::Strike,
            VolQuoteType::BlackLognormal,
        )?;
        let (node_expiry, node_strike, _) = flat
            .grid_points()
            .next()
            .ok_or_else(|| finstack_quant_core::Error::Validation("no node".into()))?;
        let flat_market = MarketContext::new().insert_surface(flat);
        for (expiry, strike) in [(node_expiry, node_strike), (0.5, 100.0)] {
            let scenario = MarketScenario::new(
                date!(2024 - 01 - 02),
                vec![point("FLAT", expiry, strike, 0.01)],
            );
            let error = apply_market_scenario(&scenario, &flat_market, None)
                .expect_err("a flat surface has no nodes for a history point");
            assert!(error.to_string().contains("flat surface 'FLAT'"), "{error}");
        }
        assert_eq!(flat_market.get_surface("FLAT")?.vols(), &[0.2]);
        Ok(())
    }

    #[test]
    fn market_history_to_table_matches_all_factor_columns() -> Result<()> {
        use finstack_quant_core::table::TableColumnData;
        let as_of = date!(2024 - 01 - 02);
        let history = MarketHistory::new(
            as_of,
            vec![MarketScenario::new(
                as_of,
                vec![
                    RiskFactorShift {
                        factor: RiskFactorType::DiscountRate {
                            curve_id: "USD-OIS".into(),
                            tenor_years: 5.0,
                            grid_years: vec![5.0],
                        },
                        shift: 0.001,
                    },
                    RiskFactorShift {
                        factor: RiskFactorType::EquitySpot {
                            ticker: "AAPL".into(),
                        },
                        shift: -0.02,
                    },
                    RiskFactorShift {
                        factor: RiskFactorType::FxSpot {
                            base: Currency::EUR,
                            quote: Currency::USD,
                        },
                        shift: 0.01,
                    },
                    RiskFactorShift {
                        factor: RiskFactorType::ImpliedVol {
                            vol_surface_id: "SPX-VOL".into(),
                            expiry_years: 1.0,
                            strike: 100.0,
                        },
                        shift: 0.005,
                    },
                ],
            )],
        );
        let table = market_history_to_table(&history)?;
        assert_eq!(table.get_columns().len(), 11);
        assert_eq!(table.get_columns()[1].name, "type");
        assert_eq!(
            table.get_columns()[1].data,
            TableColumnData::NullableString(vec![
                Some("discount_rate".into()),
                Some("equity_spot".into()),
                Some("fx_spot".into()),
                Some("implied_vol".into()),
            ])
        );
        assert_eq!(table.get_columns()[5].name, "base");
        assert_eq!(
            table.get_columns()[5].data,
            TableColumnData::NullableString(vec![None, None, Some("EUR".into()), None])
        );
        Ok(())
    }

    #[test]
    fn duplicate_coordinates_and_reciprocal_fx_pairs_are_rejected() -> Result<()> {
        use finstack_quant_core::market_data::scalars::MarketScalar;

        let base_date = date!(2024 - 01 - 01);
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(base_date)
            .day_count(DayCount::Act365F)
            .knots(vec![(0.0, 1.0), (5.0, 0.85)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()?;
        let provider = SimpleFxProvider::new();
        provider.set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])?;
        let market = MarketContext::new()
            .insert(curve)?
            .insert_price("AAPL", MarketScalar::unitless(100.0)?)
            .insert_fx(FxMatrix::new(Arc::new(provider), None));

        let dup_rate = MarketScenario::new(
            base_date,
            vec![
                RiskFactorShift {
                    factor: RiskFactorType::DiscountRate {
                        curve_id: "USD-OIS".into(),
                        tenor_years: 5.0,
                        grid_years: vec![1.0, 5.0, 10.0],
                    },
                    shift: 0.001,
                },
                RiskFactorShift {
                    factor: RiskFactorType::DiscountRate {
                        curve_id: "USD-OIS".into(),
                        tenor_years: 5.0,
                        grid_years: vec![1.0, 5.0, 10.0],
                    },
                    shift: -0.001,
                },
            ],
        );
        assert!(
            apply_market_scenario(&dup_rate, &market, None)
                .expect_err("duplicate discount rate coordinate")
                .to_string()
                .contains("duplicate historical discount_rate")
        );

        let distinct_shape = MarketScenario::new(
            base_date,
            vec![
                RiskFactorShift {
                    factor: RiskFactorType::DiscountRate {
                        curve_id: "USD-OIS".into(),
                        tenor_years: 5.0,
                        grid_years: vec![1.0, 5.0, 10.0],
                    },
                    shift: 0.001,
                },
                RiskFactorShift {
                    factor: RiskFactorType::DiscountRate {
                        curve_id: "USD-OIS".into(),
                        tenor_years: 5.0,
                        grid_years: vec![2.0, 5.0, 15.0],
                    },
                    shift: 0.0005,
                },
            ],
        );
        assert!(apply_market_scenario(&distinct_shape, &market, None).is_ok());

        let dup_credit = MarketScenario::new(
            base_date,
            vec![
                RiskFactorShift {
                    factor: RiskFactorType::CreditSpread {
                        curve_id: "ACME".into(),
                        tenor_years: 5.0,
                    },
                    shift: 0.0,
                },
                RiskFactorShift {
                    factor: RiskFactorType::CreditSpread {
                        curve_id: "ACME".into(),
                        tenor_years: 5.0,
                    },
                    shift: 0.001,
                },
            ],
        );
        assert!(
            apply_market_scenario(&dup_credit, &market, None)
                .expect_err("duplicate credit spread coordinate")
                .to_string()
                .contains("duplicate historical credit_spread")
        );

        let dup_spot = MarketScenario::new(
            base_date,
            vec![
                RiskFactorShift {
                    factor: RiskFactorType::EquitySpot {
                        ticker: "AAPL".into(),
                    },
                    shift: 0.05,
                },
                RiskFactorShift {
                    factor: RiskFactorType::EquitySpot {
                        ticker: "AAPL".into(),
                    },
                    shift: -0.02,
                },
            ],
        );
        assert!(
            apply_market_scenario(&dup_spot, &market, None)
                .expect_err("duplicate equity spot")
                .to_string()
                .contains("duplicate historical equity_spot")
        );

        let dup_fx = MarketScenario::new(
            base_date,
            vec![
                RiskFactorShift {
                    factor: RiskFactorType::FxSpot {
                        base: Currency::EUR,
                        quote: Currency::USD,
                    },
                    shift: 0.02,
                },
                RiskFactorShift {
                    factor: RiskFactorType::FxSpot {
                        base: Currency::USD,
                        quote: Currency::EUR,
                    },
                    shift: -0.01,
                },
            ],
        );
        assert!(
            apply_market_scenario(&dup_fx, &market, None)
                .expect_err("reciprocal FX pair")
                .to_string()
                .contains("duplicate or reciprocal historical fx_spot pair")
        );
        Ok(())
    }

    #[test]
    fn duplicate_unshifted_hazard_policy_json_keys_are_rejected() {
        let json = r#"{
            "date": "2024-01-02",
            "shifts": [],
            "unshifted_hazard_policies": {
                "ACME": "frozen_intensity",
                "ACME": "refit_original_quotes"
            }
        }"#;
        let err = serde_json::from_str::<MarketScenario>(json)
            .expect_err("duplicate unshifted_hazard_policies keys must fail");
        assert!(
            err.to_string()
                .contains("duplicate unshifted_hazard_policies key 'ACME'"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn market_history_to_table_preserves_zero_shift_identity_scenarios() -> Result<()> {
        use finstack_quant_core::table::TableColumnData;

        let d1 = date!(2024 - 01 - 02);
        let d2 = date!(2024 - 01 - 03);
        let history = MarketHistory::new(
            d2,
            vec![
                MarketScenario::new(d1, vec![]),
                MarketScenario::new(
                    d2,
                    vec![RiskFactorShift {
                        factor: RiskFactorType::EquitySpot {
                            ticker: "AAPL".into(),
                        },
                        shift: 0.05,
                    }],
                ),
            ],
        );
        let table = market_history_to_table(&history)?;
        assert_eq!(
            table.get_columns()[0].data,
            TableColumnData::String(vec!["2024-01-02".into(), "2024-01-03".into()])
        );
        assert_eq!(
            table.get_columns()[1].data,
            TableColumnData::NullableString(vec![None, Some("equity_spot".into())])
        );
        assert_eq!(
            table.get_columns()[10].data,
            TableColumnData::Float64(vec![0.0, 0.05])
        );
        Ok(())
    }
}

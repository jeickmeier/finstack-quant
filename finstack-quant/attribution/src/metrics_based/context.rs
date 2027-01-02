use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::diff::{
    FxQuoteDiffMeasurement, FxQuoteDiffParams, HazardDiffQuery, HazardDiffScale,
    ProportionalDiffScale, measure_fx_quote_diff, measure_hazard_intensity_diff,
    measure_scalar_proportional_diff,
};
use finstack_quant_core::money::fx::FxConversionPolicy;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{Error, InputError, Result};
use finstack_quant_models::volatility::measure_vol_surface_shift;
use finstack_quant_valuations::instruments::{Instrument, MarketDependencies};
use finstack_quant_valuations::results::ValuationResult;
use std::sync::Arc;

use super::shifts::{
    CreditKeyRateBucket, CreditMoveBasis, DIAGNOSTIC_RATE_TENORS_YEARS, RateCurveFamily,
    average_over, extract_credit_keyrates, extract_keyrate_per_curve,
    measure_credit_curve_shift_bp, measure_per_tenor_credit_curve_shift_bp,
    measure_per_tenor_rate_shift, measure_rate_curve_shift_bp, measure_scalar_native_amount_diff,
};

const PARALLEL_SHIFT_TOL: f64 = 1e-6;

/// Necessary opening declarations for a nonzero MetricsBased movement.
/// A credit index can supply its constituent hazards. A forward's storage
/// and any independent instrument FX exposure require the live state.
pub(crate) fn can_measure(deps: &MarketDependencies, factor: &crate::AttributionFactor) -> bool {
    use crate::AttributionFactor as Factor;
    let curves = &deps.curves;
    match factor {
        Factor::RatesCurves => curves
            .discount_curves
            .iter()
            .chain(&curves.forward_curves)
            .any(|id| !curves.credit_curves.contains(id)),
        Factor::CreditCurves => {
            !curves.credit_curves.is_empty() || !deps.credit_index_ids.is_empty()
        }
        Factor::InflationCurves => !curves.inflation_curves.is_empty(),
        Factor::Volatility => !deps.volatility_dependencies.is_empty(),
        Factor::MarketScalars => !deps.market_scalar_ids.is_empty(),
        Factor::Fx | Factor::Carry => true,
        Factor::ModelParameters | Factor::Correlations => false,
    }
}

pub(super) struct MarketShifts {
    pub(super) avg_rate_shift_bp: Option<f64>,
    pub(super) rate_curves_measured: usize,
    /// True iff every active rate curve moved uniformly across the diagnostic
    /// tenor grid within [`PARALLEL_SHIFT_TOL`] of `avg_rate_shift_bp`.
    pub(super) rate_shift_is_parallel: bool,
    pub(super) avg_credit_shift_bp: Option<f64>,
    pub(super) credit_curves_measured: usize,
    /// True iff every active credit curve moved uniformly across its pillars or
    /// diagnostic tenor grid within [`PARALLEL_SHIFT_TOL`] of `avg_credit_shift_bp`.
    pub(super) credit_shift_is_parallel: bool,
    /// Elected parallel sensitivity and its verified common intensity move in bp.
    pub(super) unmeasured_hazard_moved: bool,
    pub(super) avg_vol_shift_abs: Option<f64>,
    /// True iff every active volatility source moved uniformly (full-surface
    /// parallel shift, never merely a single-point skew shift).
    pub(super) vol_shift_is_parallel: bool,
    pub(super) vol_shift_error: Option<String>,
    /// Percentage move of the primary FX pair (`fx_exposure()`, else the
    /// first declared FX pair).
    pub(super) fx_shift_pct: Option<f64>,
    /// Absolute move of that pair's rate (quote per base), paired with an FX
    /// option's spot Delta.
    pub(super) fx_spot_diff: Option<f64>,
    pub(super) avg_spot_shift_pct: Option<f64>,
}

pub(super) struct MetricsContext<'a> {
    pub(super) instrument: &'a Arc<dyn Instrument>,
    pub(super) market_t0: &'a MarketContext,
    /// The opening market conditioned to T₁ (forwards realized, as theta
    /// rolls it). Rate moves are measured from it so a curve that only rolls
    /// down its forwards shows no rate move.
    pub(super) market_t0_rolled: MarketContext,
    pub(super) market_t1: &'a MarketContext,
    pub(super) val_t0: &'a ValuationResult,
    pub(super) time_period_days: f64,
    /// Opening valuation date of the attribution window.
    pub(super) as_of_t0: Date,
    /// Closing valuation date of the attribution window.
    pub(super) as_of_t1: Date,
    pub(super) ccy: Currency,
    pub(super) market_deps: MarketDependencies,
    pub(super) rates_curve_ids: Vec<CurveId>,
    pub(super) rates_curves: Vec<(CurveId, RateCurveFamily)>,
    pub(super) rate_keyrates: finstack_quant_core::FxHashMap<CurveId, Vec<(f64, f64, f64)>>,
    pub(super) credit_keyrates: finstack_quant_core::FxHashMap<CurveId, Vec<CreditKeyRateBucket>>,
    pub(super) shifts: MarketShifts,
}

impl<'a> MetricsContext<'a> {
    /// Where this window's credit moves are measured.
    pub(super) fn credit_basis(&self) -> CreditMoveBasis<'_> {
        CreditMoveBasis {
            opening: self.market_t0,
            rolled: &self.market_t0_rolled,
            closing: self.market_t1,
            as_of: self.as_of_t1,
        }
    }

    /// Factor P&L in the attribution currency. A non-finite `amount` is noted
    /// on `attribution`, sets `invalid`, and yields zero.
    pub(super) fn money(
        &self,
        amount: f64,
        label: &str,
        attribution: &mut crate::PnlAttribution,
        invalid: &mut bool,
    ) -> finstack_quant_core::money::Money {
        crate::pnl_support::factor_money_or_invalid(
            amount,
            self.ccy,
            label,
            &mut attribution.meta.notes,
            invalid,
        )
    }

    /// Percentage move of the `quote` per `base` rate, `None` when a market
    /// has no such rate.
    pub(super) fn fx_quote_move(
        &self,
        base: Currency,
        quote: Currency,
    ) -> Result<Option<FxQuoteDiffMeasurement>> {
        fx_quote_move(
            (base, quote),
            (self.market_t0, self.market_t1),
            (self.as_of_t0, self.as_of_t1),
        )
    }

    pub(super) fn new(
        instrument: &'a Arc<dyn Instrument>,
        market_t0: &'a MarketContext,
        market_t1: &'a MarketContext,
        val_t0: &'a ValuationResult,
        val_t1: &'a ValuationResult,
        (as_of_t0, as_of_t1): (Date, Date),
        pre_shock: Option<&MarketContext>,
    ) -> Result<Self> {
        let market_deps =
            crate::pnl_support::attribution_dependencies(instrument.as_ref(), market_t0)?;

        // Discount first, then forward; first occurrence wins so a curve that
        // is both discount and projection is measured once, while preserving
        // its explicit RateCurveFamily (no cross-family fallback).
        let total_rate_len =
            market_deps.curves.discount_curves.len() + market_deps.curves.forward_curves.len();
        let mut rates_curve_ids: Vec<CurveId> = Vec::with_capacity(total_rate_len);
        let mut rates_curves: Vec<(CurveId, RateCurveFamily)> = Vec::with_capacity(total_rate_len);
        for (id, family) in market_deps
            .curves
            .discount_curves
            .iter()
            .map(|id| (id, RateCurveFamily::Discount))
            .chain(
                crate::pnl_support::rate_forwards(&market_deps, market_t0)
                    .map(|id| (id, RateCurveFamily::Forward)),
            )
        {
            if !market_deps.curves.credit_curves.contains(id) && !rates_curve_ids.contains(id) {
                rates_curve_ids.push(id.clone());
                rates_curves.push((id.clone(), family));
            }
        }
        let market_t0_rolled = match pre_shock {
            Some(state) => state.clone(),
            None => crate::pnl_support::opening_rolled_to(market_t0, as_of_t0, as_of_t1)?,
        };
        let mut rate_shifts = Vec::with_capacity(rates_curves.len());
        for (id, family) in &rates_curves {
            if let Some(shift) = crate::pnl_support::measured_unless_missing(
                measure_rate_curve_shift_bp(id.as_str(), *family, &market_t0_rolled, market_t1),
            )? {
                rate_shifts.push(shift);
            }
        }
        let (avg_rate_shift_bp, rate_curves_measured) = average_over(rate_shifts, Some);
        let mut rate_keyrates =
            extract_keyrate_per_curve(val_t0.get_measures(), &rates_curve_ids, "bucketed_dv01")?;
        let mut paired_rate_keyrates = finstack_quant_core::FxHashMap::default();
        for (curve_id, buckets) in rate_keyrates.drain() {
            let (_, family) = rates_curves
                .iter()
                .find(|(id, _)| id == &curve_id)
                .ok_or_else(|| Error::Internal("missing declared rate curve family".into()))?;
            let tenors: Vec<_> = buckets.iter().map(|(tenor, _)| *tenor).collect();
            let moves = match measure_per_tenor_rate_shift(
                curve_id.as_str(),
                *family,
                &market_t0_rolled,
                market_t1,
                &tenors,
            ) {
                Ok(moves) if moves.iter().all(|movement| movement.is_finite()) => moves,
                Ok(_)
                | Err(Error::Input(
                    InputError::MissingCurve { .. } | InputError::NotFound { .. },
                )) => {
                    return Err(Error::Validation(format!(
                        "bucketed_dv01 for '{curve_id}' has no complete measurable curve movement"
                    )));
                }
                Err(error) => return Err(error),
            };
            paired_rate_keyrates.insert(
                curve_id,
                buckets
                    .into_iter()
                    .zip(moves)
                    .map(|((tenor, sensitivity), movement)| (tenor, sensitivity, movement))
                    .collect(),
            );
        }
        let credit_basis = CreditMoveBasis {
            opening: market_t0,
            rolled: &market_t0_rolled,
            closing: market_t1,
            as_of: as_of_t1,
        };
        let credit_keyrates = extract_credit_keyrates(
            val_t0.get_measures(),
            &market_deps.curves.credit_curves,
            market_t0,
            &credit_basis,
            &finstack_quant_calibration::recalibration::CachedRecalibrationProvider::default(),
        )?;
        let require_par_spread = val_t0
            .get_measures()
            .contains_key(finstack_quant_valuations::metrics::MetricId::Cs01.as_str())
            || !credit_keyrates.is_empty()
            || val_t0
                .get_measures()
                .contains_key(finstack_quant_valuations::metrics::MetricId::SpreadGamma.as_str())
            || val_t0.get_measures().contains_key(
                finstack_quant_valuations::metrics::MetricId::CrossGammaRatesCredit.as_str(),
            )
            || val_t0.get_measures().contains_key(
                finstack_quant_valuations::metrics::MetricId::CrossGammaSpotCredit.as_str(),
            )
            || val_t0.get_measures().contains_key(
                finstack_quant_valuations::metrics::MetricId::CrossGammaCreditVol.as_str(),
            );
        let (avg_credit_shift_bp, credit_curves_measured) =
            average_credit(&market_deps, &credit_basis, require_par_spread)?;
        // Credit P&L is attributed in quote space only. A hazard curve that
        // moved with no CS01 to pair it with is reported, not attributed.
        let unmeasured_hazard_moved = credit_keyrates.is_empty()
            && !val_t0
                .get_measures()
                .contains_key(finstack_quant_valuations::metrics::MetricId::Cs01.as_str())
            && market_deps.curves.credit_curves.iter().any(|id| {
                market_t0.get_hazard(id.as_str()).is_ok_and(|opening| {
                    let knots: Vec<_> = opening.iter_source_knots().map(|(t, _)| t).collect();
                    let query = HazardDiffQuery::new(id.as_str(), &knots, HazardDiffScale::Decimal);
                    measure_hazard_intensity_diff(&query, market_t0, market_t1)
                        .is_ok_and(|moves| moves.rows().iter().any(|row| row.diff != 0.0))
                })
            });
        let (avg_vol_shift_abs, vol_shift_error) = match volatility_shift(
            instrument.as_ref(),
            &market_deps,
            pre_shock.unwrap_or(market_t0),
            market_t1,
            as_of_t0,
            as_of_t1,
        ) {
            Ok(movement) => (movement, None),
            Err(error) => (None, Some(error.to_string())),
        };
        let rate_shift_is_parallel = check_rate_curves_parallel(
            &rates_curves,
            rate_curves_measured,
            avg_rate_shift_bp,
            &market_t0_rolled,
            market_t1,
        );
        let credit_shift_is_parallel = check_credit_curves_parallel(
            &market_deps.curves.credit_curves,
            credit_curves_measured,
            avg_credit_shift_bp,
            &credit_basis,
        );
        let vol_shift_is_parallel = check_vol_sources_parallel(
            instrument.as_ref(),
            &market_deps,
            pre_shock.unwrap_or(market_t0),
            market_t1,
            as_of_t1,
            avg_vol_shift_abs,
        );
        // `fx_exposure()` names the pair explicitly; instruments whose FX
        // risk is declared only as a dependency (FX options, cross-currency
        // swaps, quantos) use their first declared pair.
        let primary_pair = instrument.fx_exposure().or_else(|| {
            market_deps
                .fx_pairs
                .first()
                .map(|pair| (pair.base, pair.quote))
        });
        let fx_measurement = match primary_pair {
            Some(pair) => fx_quote_move(pair, (market_t0, market_t1), (as_of_t0, as_of_t1))?,
            None => None,
        };
        let fx_shift_pct = fx_measurement.as_ref().map(|m| m.diff);
        let fx_spot_diff = fx_measurement.as_ref().map(|m| m.rate_t1 - m.rate_t0);
        let avg_spot_shift_pct = average_spot(&market_deps, market_t0, market_t1)?;
        Ok(Self {
            instrument,
            market_t0,
            market_t0_rolled,
            market_t1,
            val_t0,
            time_period_days: (as_of_t1 - as_of_t0).whole_days() as f64,
            as_of_t0,
            as_of_t1,
            ccy: val_t1.value.currency(),
            market_deps,
            rates_curve_ids,
            rates_curves,
            rate_keyrates: paired_rate_keyrates,
            credit_keyrates,
            shifts: MarketShifts {
                avg_rate_shift_bp,
                rate_curves_measured,
                rate_shift_is_parallel,
                avg_credit_shift_bp,
                credit_curves_measured,
                credit_shift_is_parallel,
                unmeasured_hazard_moved,
                avg_vol_shift_abs,
                vol_shift_is_parallel,
                vol_shift_error,
                fx_shift_pct,
                fx_spot_diff,
                avg_spot_shift_pct,
            },
        })
    }
}

fn fx_quote_move(
    (base, quote): (Currency, Currency),
    (market_t0, market_t1): (&MarketContext, &MarketContext),
    (as_of_t0, as_of_t1): (Date, Date),
) -> Result<Option<FxQuoteDiffMeasurement>> {
    crate::pnl_support::measured_unless_missing(measure_fx_quote_diff(
        &FxQuoteDiffParams {
            base,
            quote,
            date_t0: as_of_t0,
            policy_t0: FxConversionPolicy::CashflowDate,
            date_t1: as_of_t1,
            policy_t1: FxConversionPolicy::CashflowDate,
            scale: ProportionalDiffScale::Percent,
        },
        market_t0,
        market_t1,
    ))
}

fn average_credit(
    deps: &MarketDependencies,
    basis: &CreditMoveBasis<'_>,
    require_par_spread: bool,
) -> finstack_quant_core::Result<(Option<f64>, usize)> {
    let mut shifts = Vec::with_capacity(deps.curves.credit_curves.len());
    for id in &deps.curves.credit_curves {
        if !require_par_spread
            && let Ok(h0) = basis.opening.get_hazard(id.as_str())
            && h0.hazard_calibration().is_none()
        {
            continue;
        }
        if let Some(shift) = crate::pnl_support::measured_unless_missing(
            measure_credit_curve_shift_bp(id.as_str(), basis),
        )? {
            shifts.push(shift);
        }
    }
    Ok(average_over(shifts, Some))
}

fn average_spot(
    deps: &MarketDependencies,
    t0: &MarketContext,
    t1: &MarketContext,
) -> Result<Option<f64>> {
    let Some(id) = deps.market_scalar_ids.first() else {
        return Ok(None);
    };
    crate::pnl_support::measured_unless_missing(measure_scalar_proportional_diff(
        id,
        id,
        t0,
        t1,
        ProportionalDiffScale::Percent,
    ))
}

fn volatility_shift(
    instrument: &dyn Instrument,
    deps: &MarketDependencies,
    t0: &MarketContext,
    t1: &MarketContext,
    as_of_t0: Date,
    as_of_t1: Date,
) -> Result<Option<f64>> {
    // An instrument that expires inside the window has no volatility exposure
    // at T₁, and its expiry cannot be placed on the closing surface's clock:
    // its vega pairs with no move.
    if instrument.expiry().is_some_and(|expiry| expiry <= as_of_t1) {
        return Ok(Some(0.0));
    }
    let mut result: Option<f64> = None;
    for id in deps.unique_vol_surface_ids() {
        let dependency = deps
            .volatility_dependencies
            .iter()
            .find(|d| d.vol_surface_id == id)
            .ok_or_else(|| {
                finstack_quant_core::Error::Internal("missing volatility dependency".into())
            })?;
        let shift = if let Ok(surface) = t0.get_surface(id.as_str()) {
            let closing_surface = t1.get_surface(id.as_str())?;
            if let Some((expiry, strike)) = instrument.expiry().zip(dependency.reference_strike)
                && surface.secondary_axis()
                    == finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike
            {
                let (opening, closing) = crate::pnl_support::volatility_expiry_times(
                    &surface,
                    &closing_surface,
                    expiry,
                    as_of_t0,
                )?;
                measure_vol_surface_shift(id.as_str(), t0, t1, opening, closing, strike)?
            } else {
                // Aggregate Vega without a contractual reference requires a parallel move.
                crate::pnl_support::uniform_vol_surface_shift(id.as_str(), t0, t1)?
            }
        } else if t0.get_price(id.as_str()).is_ok() {
            // Scalar volatility has the same decimal convention as surface values.
            measure_scalar_native_amount_diff(id.as_str(), t0, t1)?
        } else {
            continue;
        };
        // The reported Vega is cash per 0.01 native sigma for both scalars and surfaces.
        let shift = 100.0 * shift;
        if !shift.is_finite() {
            return Err(Error::Validation(format!(
                "volatility shift overflowed for '{id}'"
            )));
        }
        if result.is_some_and(|first| (first - shift).abs() > 1e-9) {
            return Err(finstack_quant_core::Error::Validation(
                "Aggregate Vega cannot distinguish different moves on multiple volatility sources; supply per-source risk".into()
            ));
        }
        result = Some(shift);
    }
    Ok(result)
}

fn check_rate_curves_parallel(
    rates_curves: &[(CurveId, RateCurveFamily)],
    rate_curves_measured: usize,
    avg_rate_shift_bp: Option<f64>,
    market_t0_rolled: &MarketContext,
    market_t1: &MarketContext,
) -> bool {
    if rates_curves.is_empty() || rate_curves_measured != rates_curves.len() {
        return false;
    }
    let Some(avg) = avg_rate_shift_bp else {
        return false;
    };
    let scale = avg.abs().max(1.0);
    rates_curves.iter().all(|(id, family)| {
        measure_per_tenor_rate_shift(
            id.as_str(),
            *family,
            market_t0_rolled,
            market_t1,
            &DIAGNOSTIC_RATE_TENORS_YEARS,
        )
        .is_ok_and(|moves| {
            !moves.is_empty()
                && moves
                    .iter()
                    .all(|m| m.is_finite() && (m - avg).abs() <= PARALLEL_SHIFT_TOL * scale)
        })
    })
}

fn check_credit_curves_parallel(
    credit_curves: &[CurveId],
    credit_curves_measured: usize,
    avg_credit_shift_bp: Option<f64>,
    basis: &CreditMoveBasis<'_>,
) -> bool {
    if credit_curves.is_empty() || credit_curves_measured != credit_curves.len() {
        return false;
    }
    let Some(avg) = avg_credit_shift_bp else {
        return false;
    };
    let scale = avg.abs().max(1.0);
    credit_curves.iter().all(|id| {
        if let Ok(opening) = basis.opening.get_hazard(id.as_str())
            && opening.hazard_calibration().is_some()
        {
            return basis.hazard_pillar_moves(id.as_str()).is_ok_and(|pillars| {
                let live: Vec<f64> = pillars.iter().filter_map(|p| p.move_bp).collect();
                !live.is_empty()
                    && live
                        .iter()
                        .all(|m| m.is_finite() && (m - avg).abs() <= PARALLEL_SHIFT_TOL * scale)
            });
        }
        measure_per_tenor_credit_curve_shift_bp(id.as_str(), basis, &DIAGNOSTIC_RATE_TENORS_YEARS)
            .is_ok_and(|moves| {
                !moves.is_empty()
                    && moves
                        .iter()
                        .all(|m| m.is_finite() && (m - avg).abs() <= PARALLEL_SHIFT_TOL * scale)
            })
    })
}

fn check_vol_sources_parallel(
    instrument: &dyn Instrument,
    deps: &MarketDependencies,
    t0: &MarketContext,
    t1: &MarketContext,
    as_of_t1: Date,
    avg_vol_shift_abs: Option<f64>,
) -> bool {
    let Some(avg) = avg_vol_shift_abs else {
        return false;
    };
    if instrument.expiry().is_some_and(|expiry| expiry <= as_of_t1) {
        return true;
    }
    let ids = deps.unique_vol_surface_ids();
    if ids.is_empty() {
        return false;
    }
    let scale = avg.abs().max(1.0);
    let mut verified_any = false;
    for id in ids {
        let shift = if t0.get_surface(id.as_str()).is_ok() {
            let Ok(raw) = crate::pnl_support::uniform_vol_surface_shift(id.as_str(), t0, t1) else {
                return false;
            };
            100.0 * raw
        } else if t0.get_price(id.as_str()).is_ok() {
            let Ok(raw) = measure_scalar_native_amount_diff(id.as_str(), t0, t1) else {
                return false;
            };
            100.0 * raw
        } else {
            return false;
        };
        if !shift.is_finite() || (shift - avg).abs() > PARALLEL_SHIFT_TOL * scale {
            return false;
        }
        verified_any = true;
    }
    verified_any
}

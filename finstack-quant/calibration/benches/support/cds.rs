//! USD senior credit default swap quotes at 40% recovery, and the hazard curve step.
use finstack_quant_calibration::CalibrationMethod;
use finstack_quant_calibration::api::schema::{HazardCurveParams, StepParams};
use finstack_quant_calibration::quotes::{CdsQuote, MarketQuote, Pillar, QuoteId};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::term_structures::Seniority;
use finstack_quant_valuations_core::market::conventions::ids::{CdsConventionKey, CdsDocClause};

pub(super) const RECOVERY: f64 = 0.40;

pub(super) fn convention() -> CdsConventionKey {
    CdsConventionKey {
        currency: Currency::USD,
        doc_clause: CdsDocClause::IsdaNa,
    }
}

/// Par spreads in basis points, one per pillar.
pub(super) fn par_spreads<const N: usize>(
    entity: &str,
    quotes: [(Pillar, f64); N],
) -> Vec<MarketQuote> {
    quotes
        .into_iter()
        .enumerate()
        .map(|(i, (pillar, spread_bp))| {
            MarketQuote::Cds(CdsQuote::CdsParSpread {
                id: QuoteId::new(format!("{entity}-{i}")),
                entity: entity.into(),
                pillar,
                spread_bp,
                recovery_rate: RECOVERY,
                convention: convention(),
            })
        })
        .collect()
}

pub(super) fn hazard_step(
    curve_id: &str,
    entity: &str,
    base_date: Date,
    discount_curve_id: &str,
    method: CalibrationMethod,
) -> StepParams {
    StepParams::Hazard(HazardCurveParams {
        curve_id: curve_id.into(),
        entity: entity.into(),
        seniority: Seniority::Senior,
        currency: Currency::USD,
        base_date,
        discount_curve_id: discount_curve_id.into(),
        recovery_rate: RECOVERY,
        notional: 1.0,
        method,
        doc_clause: None,
        cds_valuation_convention: None,
    })
}

//! Initial-margin orchestration over priceable instruments.

use crate::instruments::Instrument;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::{Error, Result};
use finstack_quant_margin::SimmVersion;
use finstack_quant_margin::calculators::ImResult;
use finstack_quant_margin::calculators::im::SimmCalculator;
use finstack_quant_margin::types::{ClearingStatus, NettingSetId, OtcMarginSpec};

/// Compute approximate SIMM for an explicitly selected netting set of instruments.
///
/// Each trade must price successfully on the selected market before its
/// product-specific SIMM sensitivity estimator contributes to margin.
/// Product sensitivity approximations carry through to the result.
///
/// # Arguments
/// * `instruments` - Contracts in one netting set. Each instrument contributes
///   at its own contractual notional and direction, without position scaling.
/// * `market` - Market snapshot containing the curves and risk factors the
///   instruments' SIMM estimators require.
/// * `as_of` - Valuation date used for trade sensitivities and the result.
/// * `version` - Embedded SIMM rule set. `None` uses its registered default.
/// * `mpor_days` - Positive margin period of risk in business days. `None`
///   uses the rule set's default.
/// * `currency` - USD calculation currency; `None` resolves to USD.
///   Trades must produce sensitivities in the selected currency.
///
/// # Errors
/// Rejects an empty set, a trade without a SIMM margin implementation,
/// zero MPOR, unsupported calculation currencies or inconsistent sensitivity
/// currencies. Base-price failures and errors returned by the sensitivity
/// estimator propagate.
pub fn calculate_simm(
    instruments: &[&dyn Instrument],
    market: &MarketContext,
    as_of: Date,
    version: Option<SimmVersion>,
    mpor_days: Option<u32>,
    currency: Option<Currency>,
) -> Result<ImResult> {
    let currency = currency.unwrap_or(Currency::USD);
    let marginable = instruments
        .iter()
        .map(|instrument| {
            let trade = instrument.as_marginable().ok_or_else(|| {
                Error::Validation(format!(
                    "Instrument '{}' does not support SIMM margin",
                    instrument.id()
                ))
            })?;
            instrument.value(market, as_of)?;
            Ok(trade)
        })
        .collect::<Result<Vec<_>>>()?;
    let mut calculator = SimmCalculator::new(version.unwrap_or_default())?;
    if let Some(days) = mpor_days {
        if days == 0 {
            return Err(Error::Validation("SIMM MPOR must be positive".into()));
        }
        calculator = calculator.with_mpor(days);
    }
    calculator.calculate_netting_set(marginable, market, as_of, currency)
}

/// ISDA SIMM interest-rate vertices as `(label, years)`.
const SIMM_IR_VERTICES: [(&str, f64); 12] = [
    ("2W", 14.0 / 365.0),
    ("1M", 1.0 / 12.0),
    ("3M", 0.25),
    ("6M", 0.5),
    ("1Y", 1.0),
    ("2Y", 2.0),
    ("3Y", 3.0),
    ("5Y", 5.0),
    ("10Y", 10.0),
    ("15Y", 15.0),
    ("20Y", 20.0),
    ("30Y", 30.0),
];

/// ISDA SIMM credit (qualifying and non-qualifying) vertices as `(label, years)`.
const SIMM_CREDIT_VERTICES: [(&str, f64); 5] = [
    ("1Y", 1.0),
    ("2Y", 2.0),
    ("3Y", 3.0),
    ("5Y", 5.0),
    ("10Y", 10.0),
];

/// Split a sensitivity at `years` linearly between the two bracketing
/// vertices of `vertices`, flat beyond the first and last.
///
/// Returns `[(lower, w), (upper, 1 − w)]`; a tenor on a vertex (or outside
/// the grid) puts weight 1 on that vertex and 0 on the other entry.
fn split_on_vertices(years: f64, vertices: &[(&'static str, f64)]) -> [(&'static str, f64); 2] {
    let (first, last) = (vertices[0], vertices[vertices.len() - 1]);
    if years <= first.1 {
        return [(first.0, 1.0), (first.0, 0.0)];
    }
    if years >= last.1 {
        return [(last.0, 1.0), (last.0, 0.0)];
    }
    for pair in vertices.windows(2) {
        let ((lo, lo_years), (hi, hi_years)) = (pair[0], pair[1]);
        if years <= hi_years {
            let upper = (years - lo_years) / (hi_years - lo_years);
            return [(lo, 1.0 - upper), (hi, upper)];
        }
    }
    [(last.0, 1.0), (last.0, 0.0)]
}

/// Split a key-rate sensitivity at `years_to_maturity` across the ISDA SIMM
/// IR vertices (2W … 30Y), linearly between the two bracketing vertices.
///
/// A 7Y DV01 is booked 60% to "5Y" and 40% to "10Y"; a 0.25Y DV01 lands
/// wholly on "3M". Tenors outside the grid go to the nearest end vertex.
///
/// # Arguments
///
/// * `years_to_maturity` - Key-rate tenor in years using the caller's day-count convention.
///
/// # Returns
///
/// Two `(vertex label, weight)` pairs whose weights sum to one; the second
/// weight is zero when the tenor sits on a vertex.
#[must_use]
pub fn split_ir_tenor(years_to_maturity: f64) -> [(&'static str, f64); 2] {
    split_on_vertices(years_to_maturity, &SIMM_IR_VERTICES)
}

/// Split a credit sensitivity at `years_to_maturity` across the ISDA SIMM
/// credit vertices (1Y, 2Y, 3Y, 5Y, 10Y), linearly between the two
/// bracketing vertices; a 4Y CDS is booked half to "3Y" and half to "5Y".
///
/// # Arguments
///
/// * `years_to_maturity` - Remaining protection tenor in years.
///
/// # Returns
///
/// Two `(vertex label, weight)` pairs whose weights sum to one.
#[must_use]
pub fn split_credit_tenor(years_to_maturity: f64) -> [(&'static str, f64); 2] {
    split_on_vertices(years_to_maturity, &SIMM_CREDIT_VERTICES)
}

/// Derive a netting set ID from an OTC margin specification.
///
/// Maps clearing status to the appropriate netting set identifier.
///
/// # Arguments
///
/// * `spec` - OTC margin specification carrying clearing status and bilateral CSA identifier.
#[must_use]
pub fn netting_set_id_from_spec(spec: &OtcMarginSpec) -> NettingSetId {
    match &spec.clearing_status {
        ClearingStatus::Cleared { ccp } => NettingSetId::cleared(ccp),
        _ => NettingSetId::bilateral(&spec.csa.id, &spec.csa.id),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// S8 (audit F3-6, owner decision D8). Hand values: 0.25Y is the SIMM
    /// "3M" vertex (it used to be rounded up to "6M": RW 71 instead of 90, so
    /// a 10,000 DV01 weighed 710k instead of 900k); 7Y is 2/5 of the way from
    /// 5Y to 10Y, so 60% / 40% (it used to go wholly to "10Y").
    #[test]
    fn ir_tenor_split_uses_every_simm_vertex_linearly() {
        let weight = |years: f64, vertex: &str| -> f64 {
            split_ir_tenor(years)
                .iter()
                .filter(|(label, _)| *label == vertex)
                .map(|(_, w)| w)
                .sum()
        };
        assert!((weight(0.25, "3M") - 1.0).abs() < 1e-12);
        assert!((weight(7.0, "5Y") - 0.6).abs() < 1e-12);
        assert!((weight(7.0, "10Y") - 0.4).abs() < 1e-12);
        assert!((weight(1.0, "1Y") - 1.0).abs() < 1e-12);
        assert!((weight(0.01, "2W") - 1.0).abs() < 1e-12);
        assert!((weight(40.0, "30Y") - 1.0).abs() < 1e-12);
        // 0.75Y sits halfway between 6M and 1Y.
        assert!((weight(0.75, "6M") - 0.5).abs() < 1e-12);
        assert!((weight(0.75, "1Y") - 0.5).abs() < 1e-12);
    }

    #[test]
    fn credit_tenor_split_uses_credit_vertices() {
        let weight = |years: f64, vertex: &str| -> f64 {
            split_credit_tenor(years)
                .iter()
                .filter(|(label, _)| *label == vertex)
                .map(|(_, w)| w)
                .sum()
        };
        // Hand values: 4Y is halfway from 3Y to 5Y; 12Y is beyond 10Y.
        assert!((weight(4.0, "3Y") - 0.5).abs() < 1e-12);
        assert!((weight(4.0, "5Y") - 0.5).abs() < 1e-12);
        assert!((weight(12.0, "10Y") - 1.0).abs() < 1e-12);
        assert!((weight(0.5, "1Y") - 1.0).abs() < 1e-12);
    }

    #[test]
    fn netting_set_id_tracks_clearing_status() {
        let bilateral = OtcMarginSpec::usd_bilateral().expect("bilateral spec");
        assert_eq!(
            netting_set_id_from_spec(&bilateral),
            NettingSetId::bilateral(&bilateral.csa.id, &bilateral.csa.id)
        );

        let cleared = OtcMarginSpec::cleared("LCH", Currency::USD).expect("cleared spec");
        assert_eq!(
            netting_set_id_from_spec(&cleared),
            NettingSetId::cleared("LCH")
        );
    }
}

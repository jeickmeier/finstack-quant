//! Initial-margin orchestration over priceable instruments.

use crate::instruments::Instrument;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use finstack_quant_margin::SimmVersion;
use finstack_quant_margin::calculators::ImResult;
use finstack_quant_margin::calculators::im::{
    ScheduleAssetClass, ScheduleImCalculator, ScheduleNettingPosition, SimmCalculator,
};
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
        calculator = calculator.with_mpor(days)?;
    }
    calculator.calculate_netting_set(marginable, market, as_of, currency)
}

/// Regulatory-schedule terms of one instrument: its regulatory notional, the
/// schedule asset class and its residual maturity.
///
/// The notional is the instrument's stated regulatory notional
/// ([`Marginable::regulatory_notional`](finstack_quant_margin::Marginable::regulatory_notional))
/// in its own currency, at its contractual size. The residual maturity runs
/// from `as_of` to the instrument's contractual expiry on Act/365F
/// (whole days over 365). Interest-rate swaps and fixed-income index total
/// return swaps are `InterestRate`, single-name and index CDS `Credit`, and
/// equity total return swaps `Equity`.
///
/// # Arguments
///
/// * `instrument` - Contract to classify; it must support margin and carry a
///   regulatory notional and a contractual expiry.
/// * `as_of` - Date the residual maturity is measured from.
///
/// # Returns
///
/// `(notional, asset_class, years_to_expiry)`, or `None` once the instrument
/// has expired on or before `as_of`.
///
/// # Errors
///
/// Rejects an instrument that does not support margin, has no regulatory
/// notional or contractual expiry, or has no approved schedule asset class.
pub fn schedule_im_terms(
    instrument: &dyn Instrument,
    as_of: Date,
) -> Result<Option<(Money, ScheduleAssetClass, f64)>> {
    use crate::pricer::InstrumentType;
    let id = instrument.id();
    let marginable = instrument.as_marginable().ok_or_else(|| {
        Error::Validation(format!(
            "Instrument '{id}' does not support schedule margin"
        ))
    })?;
    let notional = marginable.regulatory_notional()?.ok_or_else(|| {
        Error::Validation(format!(
            "Schedule instrument '{id}' requires regulatory notional"
        ))
    })?;
    let expiry = instrument.expiry().ok_or_else(|| {
        Error::Validation(format!(
            "Schedule instrument '{id}' requires contractual expiry"
        ))
    })?;
    if expiry <= as_of {
        return Ok(None);
    }
    let years = (expiry - as_of).whole_days() as f64 / 365.0;
    let class = match instrument.key() {
        InstrumentType::Irs | InstrumentType::FiIndexTotalReturnSwap => {
            ScheduleAssetClass::InterestRate
        }
        InstrumentType::Cds | InstrumentType::CdsIndex => ScheduleAssetClass::Credit,
        InstrumentType::EquityTotalReturnSwap => ScheduleAssetClass::Equity,
        other => {
            return Err(Error::Validation(format!(
                "No approved schedule classification for {other:?}"
            )));
        }
    };
    Ok(Some((notional, class, years)))
}

/// Compute BCBS-IOSCO regulatory-schedule initial margin for an explicitly
/// selected netting set of instruments.
///
/// Each trade is priced on `market` for its mark and classified by
/// [`schedule_im_terms`]; gross schedule IM is the sum of notional times the
/// schedule rate for its asset class and residual maturity, scaled by
/// `0.4 + 0.6 × NGR` (net-to-gross ratio of the marks) as in
/// [`ScheduleImCalculator::calculate_netting_set_with_ngr`]. The schedule is
/// the embedded `"bcbs_iosco"` registry entry, at its own MPOR. Expired trades
/// contribute nothing.
///
/// # Arguments
/// * `instruments` - Contracts in one netting set, each at its own
///   contractual notional and direction, without position scaling.
/// * `market` - Market snapshot the trades are priced on.
/// * `as_of` - Valuation date for the marks, maturities and result.
/// * `currency` - Calculation currency; `None` resolves to USD. Every mark
///   and notional must be in it (no FX conversion is applied).
///
/// # Errors
/// Rejects an empty set, a set with no live trade, a trade that cannot be
/// classified (see [`schedule_im_terms`]) or whose mark or notional is in
/// another currency. Pricing errors propagate.
pub fn calculate_schedule_im(
    instruments: &[&dyn Instrument],
    market: &MarketContext,
    as_of: Date,
    currency: Option<Currency>,
) -> Result<ImResult> {
    if instruments.is_empty() {
        return Err(Error::Validation(
            "Schedule IM requires at least one instrument".into(),
        ));
    }
    let currency = currency.unwrap_or(Currency::USD);
    let mut inputs = Vec::with_capacity(instruments.len());
    for instrument in instruments {
        let mark = instrument.value(market, as_of)?;
        let Some((notional, class, years)) = schedule_im_terms(*instrument, as_of)? else {
            continue;
        };
        if mark.currency() != currency || notional.currency() != currency {
            return Err(Error::Validation(format!(
                "Schedule IM for '{}' is in {} but the calculation currency is {currency}",
                instrument.id(),
                notional.currency()
            )));
        }
        inputs.push(ScheduleNettingPosition::new(mark, notional, class, years));
    }
    ScheduleImCalculator::from_registry_id("bcbs_iosco")?
        .calculate_netting_set_with_ngr(&inputs, as_of)?
        .ok_or_else(|| {
            Error::Validation("Schedule IM requires at least one live trade with notional".into())
        })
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
///
/// # Errors
///
/// Returns [`Error::Validation`] if `years` is not finite or `vertices` is empty.
fn split_on_vertices(
    years: f64,
    vertices: &[(&'static str, f64)],
) -> Result<[(&'static str, f64); 2]> {
    if !years.is_finite() {
        return Err(Error::Validation(format!(
            "SIMM tenor years must be finite, got {years}"
        )));
    }
    let (Some(&first), Some(&last)) = (vertices.first(), vertices.last()) else {
        return Err(Error::Validation(
            "SIMM vertex grid must be non-empty".into(),
        ));
    };
    if years <= first.1 {
        return Ok([(first.0, 1.0), (first.0, 0.0)]);
    }
    if years >= last.1 {
        return Ok([(last.0, 1.0), (last.0, 0.0)]);
    }
    for pair in vertices.windows(2) {
        let ((lo, lo_years), (hi, hi_years)) = (pair[0], pair[1]);
        if years <= hi_years {
            let upper = (years - lo_years) / (hi_years - lo_years);
            return Ok([(lo, 1.0 - upper), (hi, upper)]);
        }
    }
    Ok([(last.0, 1.0), (last.0, 0.0)])
}

/// Split a key-rate sensitivity at `years_to_maturity` across the ISDA SIMM
/// IR vertices (2W … 30Y), linearly between the two bracketing vertices.
///
/// A 7Y DV01 is booked 60% to "5Y" and 40% to "10Y"; a 0.25Y DV01 lands
/// wholly on "3M". Tenors outside the grid go to the nearest end vertex.
///
/// # Arguments
///
/// * `years_to_maturity` - Finite key-rate tenor in years using the caller's day-count convention.
///
/// # Returns
///
/// Two `(vertex label, weight)` pairs whose weights sum to one; the second
/// weight is zero when the tenor sits on a vertex.
///
/// # Errors
///
/// Returns [`Error::Validation`] if `years_to_maturity` is `NaN` or infinite.
pub fn split_ir_tenor(years_to_maturity: f64) -> Result<[(&'static str, f64); 2]> {
    split_on_vertices(years_to_maturity, &SIMM_IR_VERTICES)
}

/// Split a credit sensitivity at `years_to_maturity` across the ISDA SIMM
/// credit vertices (1Y, 2Y, 3Y, 5Y, 10Y), linearly between the two
/// bracketing vertices; a 4Y CDS is booked half to "3Y" and half to "5Y".
///
/// # Arguments
///
/// * `years_to_maturity` - Finite remaining protection tenor in years.
///
/// # Returns
///
/// Two `(vertex label, weight)` pairs whose weights sum to one.
///
/// # Errors
///
/// Returns [`Error::Validation`] if `years_to_maturity` is `NaN` or infinite.
pub fn split_credit_tenor(years_to_maturity: f64) -> Result<[(&'static str, f64); 2]> {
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
        assert_eq!(split_ir_tenor(0.25).unwrap(), [("1M", 0.0), ("3M", 1.0)]);
        assert_eq!(split_ir_tenor(7.0).unwrap(), [("5Y", 0.6), ("10Y", 0.4)]);
        assert_eq!(split_ir_tenor(1.0).unwrap(), [("6M", 0.0), ("1Y", 1.0)]);
        assert_eq!(split_ir_tenor(0.01).unwrap(), [("2W", 1.0), ("2W", 0.0)]);
        assert_eq!(split_ir_tenor(40.0).unwrap(), [("30Y", 1.0), ("30Y", 0.0)]);
        assert_eq!(split_ir_tenor(0.75).unwrap(), [("6M", 0.5), ("1Y", 0.5)]);
    }

    #[test]
    fn credit_tenor_split_uses_credit_vertices() {
        // Hand values: 4Y is halfway from 3Y to 5Y; 12Y is beyond 10Y.
        assert_eq!(split_credit_tenor(4.0).unwrap(), [("3Y", 0.5), ("5Y", 0.5)]);
        assert_eq!(
            split_credit_tenor(12.0).unwrap(),
            [("10Y", 1.0), ("10Y", 0.0)]
        );
        assert_eq!(split_credit_tenor(0.5).unwrap(), [("1Y", 1.0), ("1Y", 0.0)]);
    }

    #[test]
    fn tenor_split_rejects_non_finite_values() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(
                split_ir_tenor(bad).is_err(),
                "split_ir_tenor({bad}) must fail instead of falling through to 30Y"
            );
            assert!(
                split_credit_tenor(bad).is_err(),
                "split_credit_tenor({bad}) must fail instead of falling through to 10Y"
            );
        }
    }

    #[test]
    fn netting_set_id_tracks_clearing_status() {
        let bilateral = OtcMarginSpec::usd_bilateral("USD-OIS").expect("bilateral spec");
        assert_eq!(
            netting_set_id_from_spec(&bilateral),
            NettingSetId::bilateral(&bilateral.csa.id, &bilateral.csa.id)
        );

        let cleared =
            OtcMarginSpec::cleared("LCH", Currency::USD, "USD-OIS").expect("cleared spec");
        assert_eq!(
            netting_set_id_from_spec(&cleared),
            NettingSetId::cleared("LCH")
        );
    }
}

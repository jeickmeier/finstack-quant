//! Initial-margin orchestration over priceable instruments.

use crate::instruments::Instrument;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::bumps::BumpSpec;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{Error, Result};
use finstack_quant_margin::SimmVersion;
use finstack_quant_margin::calculators::ImResult;
use finstack_quant_margin::calculators::im::{
    ScheduleAssetClass, ScheduleImCalculator, ScheduleNettingPosition, SimmCalculator,
};
use finstack_quant_margin::types::{
    ClearingStatus, NettingSetId, OtcMarginSpec, SimmSensitivities,
};

/// Compute SIMM for an explicitly selected netting set of instruments on their
/// default pricing models.
///
/// For an explicit prepared valuation model/basis, use
/// [`calculate_simm_with_model`].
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
    calculate_simm_with_model(
        instruments,
        market,
        as_of,
        version,
        mpor_days,
        currency,
        None,
    )
}

/// Compute SIMM for an explicitly selected netting set using an explicit
/// prepared valuation model basis.
///
/// Each instrument is validated and priced via the selected [`crate::pricer::ModelKey`]
/// (or its registered default when `model` is `None`) before its product
/// `Marginable::simm_sensitivities` rows are merged and aggregated.
///
/// # Arguments
/// * `instruments` - Contracts in one netting set.
/// * `market` - Market snapshot supplying curves and risk factors.
/// * `as_of` - Valuation date used for trade sensitivities and the result.
/// * `version` - Embedded SIMM rule set (`None` uses its registered default).
/// * `mpor_days` - Positive margin period of risk in business days.
/// * `currency` - USD calculation currency (`None` resolves to USD).
/// * `model` - Optional explicit pricing model selecting the prepared valuation
///   basis for each instrument.
///
/// # Errors
/// Rejects an empty set, non-marginable trades, zero MPOR, non-USD currency,
/// inconsistent sensitivity currencies, missing curves, or failed reprices.
pub fn calculate_simm_with_model(
    instruments: &[&dyn Instrument],
    market: &MarketContext,
    as_of: Date,
    version: Option<SimmVersion>,
    mpor_days: Option<u32>,
    currency: Option<Currency>,
    model: Option<crate::pricer::ModelKey>,
) -> Result<ImResult> {
    let currency = currency.unwrap_or(Currency::USD);
    if currency != Currency::USD {
        return Err(Error::Validation(format!(
            "SIMM calculation currency must be USD, got {currency}"
        )));
    }
    if instruments.is_empty() {
        return Err(Error::Validation("SIMM netting set is empty".into()));
    }
    let mut merged = SimmSensitivities::new(currency);
    for instrument in instruments {
        let trade = instrument.as_marginable().ok_or_else(|| {
            Error::Validation(format!(
                "Instrument '{}' does not support SIMM margin",
                instrument.id()
            ))
        })?;
        // Validate the prepared valuation basis on every instrument before
        // accepting its sensitivity rows. `Marginable::simm_sensitivities`
        // runs on the instrument's default pricing model, so reject a
        // non-default model override rather than mixing bases (Record 18 §1).
        if let Some(selected_model) = model {
            let default_model = instrument.default_model();
            if selected_model != default_model {
                return Err(Error::Validation(format!(
                    "SIMM sensitivity extraction for '{}' runs on default model '{default_model}'; \
                     cannot mix non-default selected model '{selected_model}'",
                    instrument.id()
                )));
            }
            let options = crate::instruments::PricingOptions::default().with_model(selected_model);
            instrument.price_with_metrics(market, as_of, &[], options)?;
        } else {
            instrument.value(market, as_of)?;
        }
        let sens = trade.simm_sensitivities(market, as_of)?;
        merged.merge(&sens)?;
    }
    let mut calculator = SimmCalculator::new(version.unwrap_or_default())?;
    if let Some(days) = mpor_days {
        calculator = calculator.with_mpor(days)?;
    }
    calculator.calculate_from_sensitivities(&merged, currency, as_of)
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
pub const SIMM_IR_VERTICES: [(&str, f64); 12] = [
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
pub const SIMM_CREDIT_VERTICES: [(&str, f64); 5] = [
    ("1Y", 1.0),
    ("2Y", 2.0),
    ("3Y", 3.0),
    ("5Y", 5.0),
    ("10Y", 10.0),
];

/// Compute signed **upward +1 bp** ISDA SIMM IR delta on every exact SIMM
/// vertex (`2W`..`30Y`) for each distinct curve subcurve in `curve_ids`.
///
/// Uses `V(vertex + 1 bp) - V(vertex)` directly on each curve's exact SIMM
/// triangular vertex without scanning `STANDARD_BUCKET_LABELS` or linearly
/// interpolating between unrelated tenors. Distinct curve IDs are preserved as
/// separate subcurves so SIMM applies `ir_subcurve_correlation`.
///
/// # Arguments
///
/// * `instrument` - Instrument to reprice on `market`.
/// * `market` - Base market snapshot containing every active curve in `curve_ids`.
/// * `as_of` - Valuation date.
/// * `curve_ids` - Active discount and forward curve IDs (deduplicated internally).
///
/// # Errors
///
/// Propagates missing-curve, bump, and repricing failures, and rejects any
/// non-finite delta or empty `curve_ids`.
pub fn simm_ir_subcurve_deltas(
    instrument: &dyn Instrument,
    market: &MarketContext,
    as_of: Date,
    curve_ids: &[CurveId],
) -> Result<Vec<(CurveId, &'static str, f64)>> {
    if curve_ids.is_empty() {
        return Err(Error::Validation(format!(
            "SIMM IR delta for '{}' requires at least one active rate curve",
            instrument.id()
        )));
    }
    let mut unique_curves: Vec<CurveId> = curve_ids.to_vec();
    unique_curves.sort();
    unique_curves.dedup();

    let base_raw = instrument.value_raw(market, as_of)?;
    if !base_raw.is_finite() {
        return Err(Error::Validation(format!(
            "SIMM IR delta base PV for '{}' is non-finite: {base_raw}",
            instrument.id()
        )));
    }

    let vertices_years: [f64; 12] = SIMM_IR_VERTICES.map(|(_, y)| y);
    let mut out = Vec::with_capacity(unique_curves.len() * SIMM_IR_VERTICES.len());
    for curve_id in unique_curves {
        for (idx, &(label, target_years)) in SIMM_IR_VERTICES.iter().enumerate() {
            let prev = idx.checked_sub(1).map(|p| vertices_years[p]);
            let next = vertices_years.get(idx + 1).copied();
            let bump_spec = BumpSpec::triangular_key_rate_bucket_bp(prev, target_years, next, 1.0);
            let bumped = market.bump([market.curve_target(&curve_id)?.into_bump(bump_spec)])?;
            let up_raw = instrument.value_raw(&bumped, as_of)?;
            let delta = up_raw - base_raw;
            if !delta.is_finite() {
                return Err(Error::Validation(format!(
                    "SIMM IR delta for '{}' on {curve_id}::{label} is non-finite: {delta}",
                    instrument.id()
                )));
            }
            if delta != 0.0 {
                out.push((curve_id.clone(), label, delta));
            }
        }
    }
    Ok(out)
}

/// Derive a netting set ID from an OTC margin specification.
///
/// Maps cleared trades to their CCP and optional member/account/service
/// partition. Bilateral trades require an explicit
/// [`OtcMarginSpec::counterparty_id`]; `csa.id` is never substituted for the
/// counterparty identifier. Returns `None` when a bilateral spec omits
/// `counterparty_id`.
///
/// # Arguments
///
/// * `spec` - OTC margin specification carrying clearing status, bilateral CSA
///   identifier, and (for bilateral trades) explicit counterparty identifier.
#[must_use]
pub fn netting_set_id_from_spec(spec: &OtcMarginSpec) -> Option<NettingSetId> {
    match &spec.clearing_status {
        ClearingStatus::Cleared {
            ccp,
            clearing_member_id,
            account_id,
            service_id,
        } => Some(NettingSetId::cleared_partitioned(
            ccp,
            clearing_member_id.clone(),
            account_id.clone(),
            service_id.clone(),
        )),
        ClearingStatus::Bilateral => {
            let cpty = spec
                .counterparty_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())?;
            Some(NettingSetId::bilateral(cpty, &spec.csa.id))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn netting_set_id_tracks_clearing_status_and_requires_counterparty() {
        let missing_cpty = OtcMarginSpec::usd_bilateral("USD-OIS").expect("bilateral spec");
        assert_eq!(
            netting_set_id_from_spec(&missing_cpty),
            None,
            "bilateral spec without counterparty_id must not repeat csa.id"
        );

        let bilateral = missing_cpty.with_counterparty_id("ACME-BANK");
        assert_eq!(
            netting_set_id_from_spec(&bilateral),
            Some(NettingSetId::bilateral("ACME-BANK", &bilateral.csa.id))
        );

        let cleared =
            OtcMarginSpec::cleared("LCH", Currency::USD, "USD-OIS").expect("cleared spec");
        assert_eq!(
            netting_set_id_from_spec(&cleared),
            Some(NettingSetId::cleared("LCH"))
        );

        let mut partitioned_a = cleared;
        partitioned_a.clearing_status = ClearingStatus::Cleared {
            ccp: "LCH".into(),
            clearing_member_id: Some("CM-1".into()),
            account_id: Some("CLIENT-A".into()),
            service_id: Some("SwapClear".into()),
        };
        let mut partitioned_b = partitioned_a.clone();
        if let ClearingStatus::Cleared { account_id, .. } = &mut partitioned_b.clearing_status {
            *account_id = Some("CLIENT-B".into());
        }
        assert_ne!(
            netting_set_id_from_spec(&partitioned_a),
            netting_set_id_from_spec(&partitioned_b)
        );
    }

    #[test]
    fn calculate_simm_with_model_rejects_non_default_model() {
        #[derive(Clone)]
        struct DefaultOnlyMarginable {
            attrs: finstack_quant_core::types::Attributes,
        }
        crate::impl_empty_cashflow_provider!(
            DefaultOnlyMarginable,
            finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
        );
        impl Instrument for DefaultOnlyMarginable {
            fn includes_valuation_date_cashflows(&self) -> bool {
                true
            }
            fn id(&self) -> &str {
                "MARGIN-MODEL-TEST"
            }
            fn key(&self) -> crate::pricer::InstrumentType {
                crate::pricer::InstrumentType::Irs
            }
            fn default_model(&self) -> crate::pricer::ModelKey {
                crate::pricer::ModelKey::Discounting
            }
            fn as_any(&self) -> &dyn std::any::Any {
                self
            }
            fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
                self
            }
            fn attributes(&self) -> &finstack_quant_core::types::Attributes {
                &self.attrs
            }
            fn attributes_mut(&mut self) -> &mut finstack_quant_core::types::Attributes {
                &mut self.attrs
            }
            fn market_dependencies(&self) -> Result<crate::instruments::MarketDependencies> {
                Ok(crate::instruments::MarketDependencies::new())
            }
            fn base_value(
                &self,
                _: &MarketContext,
                _: Date,
            ) -> Result<finstack_quant_core::money::Money> {
                Ok(finstack_quant_core::money::Money::zero(Currency::USD))
            }
            fn as_marginable(&self) -> Option<&dyn finstack_quant_margin::Marginable> {
                Some(self)
            }
            fn clone_box(&self) -> Box<dyn Instrument> {
                Box::new(self.clone())
            }
        }
        impl finstack_quant_margin::Marginable for DefaultOnlyMarginable {
            fn id(&self) -> &str {
                "MARGIN-MODEL-TEST"
            }
            fn margin_spec(&self) -> Option<&OtcMarginSpec> {
                None
            }
            fn netting_set_id(&self) -> Option<NettingSetId> {
                None
            }
            fn simm_sensitivities(&self, _: &MarketContext, _: Date) -> Result<SimmSensitivities> {
                Ok(SimmSensitivities::new(Currency::USD))
            }
            fn mtm_for_vm(
                &self,
                _: &MarketContext,
                _: Date,
            ) -> Result<finstack_quant_core::money::Money> {
                Ok(finstack_quant_core::money::Money::zero(Currency::USD))
            }
        }

        let trade = DefaultOnlyMarginable {
            attrs: Default::default(),
        };
        let err = calculate_simm_with_model(
            &[&trade],
            &MarketContext::new(),
            time::macros::date!(2025 - 01 - 01),
            None,
            None,
            Some(Currency::USD),
            Some(crate::pricer::ModelKey::HazardRate),
        )
        .expect_err("non-default model must not mix with default-model SIMM sensitivities");
        assert!(
            err.to_string()
                .contains("cannot mix non-default selected model"),
            "unexpected error: {err}"
        );
    }
}

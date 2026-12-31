//! The credit family: single-name CDS, CDS indices, index tranches and CDS
//! options.

use finstack_quant_valuations_core::metrics::{DuplicateMetricRegistration, MetricRegistry};
use finstack_quant_valuations_core::pricer::{
    Family, InstrumentType, ModelKey, PricerRegistry, PricingError,
};
use finstack_quant_valuations_core::register_generic;
use finstack_quant_valuations_core::results::{CreditDerivativeValuationDetails, ValuationDetails};

/// Registration unit for the credit-derivative instruments.
pub static CREDIT: Family = Family::new("credit", register_pricers, register_metrics);

fn register_pricers(registry: &mut PricerRegistry) -> Result<(), PricingError> {
    register_generic!(
        registry,
        InstrumentType::Cds,
        crate::cds::CreditDefaultSwap,
        ModelKey::HazardRate
    );
    register_generic!(
        registry,
        InstrumentType::CdsIndex,
        crate::cds_index::CdsIndex,
        ModelKey::HazardRate
    );
    registry.register(crate::cds_tranche::pricing::TrancheHazardPricer)?;
    register_generic!(
        registry,
        InstrumentType::CdsOption,
        crate::cds_option::CdsOption,
        ModelKey::CdsSpreadQuadrature
    );
    Ok(())
}

fn register_metrics(registry: &mut MetricRegistry) -> Result<(), DuplicateMetricRegistration> {
    crate::cds::metrics::register_cds_metrics(registry)?;
    crate::cds_index::metrics::register_cds_index_metrics(registry)?;
    crate::cds_tranche::metrics::register_cds_tranche_metrics(registry)?;
    crate::cds_option::metrics::register_cds_option_metrics(registry)?;
    Ok(())
}

/// Valuation details stamped on every credit-derivative result.
///
/// Each credit instrument has exactly one registered pricer, so its
/// [`Instrument::valuation_details`](finstack_quant_valuations_core::instruments::Instrument::valuation_details) hook can name that pricer's model.
///
/// # Arguments
///
/// * `model_key` - Registered model key of the instrument's pricer.
/// * `integration_method` - CDS leg integration or daily finite-pool projection
///   used for the active claim. Absent on the option quadrature route.
pub(crate) fn credit_derivative_details(
    model_key: ModelKey,
    integration_method: Option<&str>,
) -> Option<ValuationDetails> {
    Some(ValuationDetails::CreditDerivative(
        CreditDerivativeValuationDetails {
            model_key,
            integration_method: integration_method.map(str::to_string),
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::pricer::PricerKey;
    use finstack_quant_valuations_core::results::ValuationResult;
    use finstack_quant_valuations_test_support::date::date;
    use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount_with_tenor;

    /// Price `instrument` through the credit registry adapter for `key` against
    /// a market holding only the `USD-OIS` discount curve (no hazard curve).
    fn price_without_hazard(
        instrument: &dyn Instrument,
        key: PricerKey,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let as_of = date(2024, 1, 2);
        let market = MarketContext::new()
            .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.03, 10.0))
            .expect("insert market curve");
        CREDIT
            .pricers()
            .get_pricer(key)
            .expect("credit pricer registered")
            .price_dyn(instrument, &market, as_of)
    }

    fn assert_missing_market_data(
        result: std::result::Result<ValuationResult, PricingError>,
        instrument_id: &str,
        model: ModelKey,
    ) {
        match result {
            Err(PricingError::MissingMarketData {
                missing_id,
                context,
            }) => {
                assert!(
                    missing_id.contains("CDX.NA.IG.HAZARD") || missing_id.contains("CORP-HAZARD"),
                    "missing id should name the hazard curve: {missing_id}"
                );
                assert_eq!(context.instrument_id.as_deref(), Some(instrument_id));
                assert_eq!(context.model, Some(model));
            }
            other => panic!("expected MissingMarketData for {instrument_id}, got {other:?}"),
        }
    }

    #[test]
    fn single_name_and_option_raw_dispatch_do_not_finalize_money() {
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::term_structures::HazardCurve;
        let as_of = date(2024, 1, 2);
        let cds = crate::cds::CreditDefaultSwap::example().expect("CDS");
        let mut option = crate::cds_option::CdsOption::example().expect("CDS option");
        option
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.35);
        let market = MarketContext::new()
            .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.03, 10.0))
            .expect("discount")
            .insert(
                HazardCurve::flat("CORP-HAZARD", as_of, 0.02, 0.4, DayCount::Act365F)
                    .expect("hazard"),
            )
            .expect("hazard market");
        for instrument in [&cds as &dyn Instrument, &option as &dyn Instrument] {
            let raw = instrument.value_raw(&market, as_of).expect("native raw PV");
            let registered = CREDIT
                .pricers()
                .price_raw(instrument, instrument.default_model(), &market, as_of)
                .expect("registered raw PV");
            assert_eq!(registered.to_bits(), raw.to_bits());
        }
    }

    #[test]
    fn cds_index_adapter_reports_missing_hazard_curve_as_missing_market_data() {
        let mut index = crate::cds_index::CdsIndex::example().expect("example index");
        index.settlement = Some(crate::cds_index::CdsIndexSettlement {
            as_of: date(2024, 1, 2),
            events: vec![],
            earned: vec![],
        });
        let result = price_without_hazard(
            &index,
            PricerKey::new(InstrumentType::CdsIndex, ModelKey::HazardRate),
        );
        assert_missing_market_data(result, index.id(), ModelKey::HazardRate);
    }

    #[test]
    fn cds_option_adapter_reports_missing_hazard_curve_as_missing_market_data() {
        let mut option = crate::cds_option::CdsOption::example().expect("example option");
        // Quote σ directly so the vol surface is not needed and the hazard
        // curve is the missing input.
        option
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.3);
        let result = price_without_hazard(
            &option,
            PricerKey::new(InstrumentType::CdsOption, ModelKey::CdsSpreadQuadrature),
        );
        assert_missing_market_data(result, option.id(), ModelKey::CdsSpreadQuadrature);
    }

    #[test]
    fn cds_tranche_adapter_reports_missing_hazard_curve_as_missing_market_data() {
        let tranche = crate::cds_tranche::CdsTranche::example().expect("example tranche");
        let result = price_without_hazard(
            &tranche,
            PricerKey::new(InstrumentType::CdsTranche, ModelKey::HazardRate),
        );
        assert_missing_market_data(result, tranche.id(), ModelKey::HazardRate);
    }
}

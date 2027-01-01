//! The structured-credit family: deal-level securitisations and their
//! tranche views.

use indexmap::IndexMap;
use std::sync::Arc;

use crate::structured_credit::{StructuredCredit, StructuredCreditTranche};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::{
    DuplicateMetricRegistration, MetricId, MetricRegistry, PricerPublishedMetric,
};
use finstack_quant_valuations_core::pricer::{
    Family, InstrumentType, ModelKey, Pricer, PricerKey, PricerRegistry, PricingError,
    PricingErrorContext, expect_inst,
};
use finstack_quant_valuations_core::register_generic;
use finstack_quant_valuations_core::results::structured_credit::StochasticPricingResult;
use finstack_quant_valuations_core::results::{ValuationDetails, ValuationResult};

/// Registration unit for the structured-credit instruments.
pub static STRUCTURED_CREDIT: Family =
    Family::new("structured_credit", register_pricers, register_metrics);

fn register_pricers(registry: &mut PricerRegistry) -> Result<(), PricingError> {
    registry.register(StructuredCreditDiscountingPricer)?;
    registry.register(StructuredCreditTrancheDiscountingPricer)?;
    registry.register(StructuredCreditStochasticPricer)?;
    register_generic!(registry, InstrumentType::AgencyCmo, crate::cmo::AgencyCmo);
    register_generic!(
        registry,
        InstrumentType::AssetBackedFacility,
        crate::asset_backed_facility::AssetBackedFacility
    );
    Ok(())
}

fn register_metrics(registry: &mut MetricRegistry) -> Result<(), DuplicateMetricRegistration> {
    crate::structured_credit::metrics::register_structured_credit_metrics(registry)?;
    crate::cmo::metrics::register_cmo_metrics(registry)?;
    crate::asset_backed_facility::metrics::register_asset_backed_facility_metrics(registry)?;
    // `StructuredCreditStochasticPricer` publishes `expected_loss` and
    // `expected_shortfall` from the deal Monte Carlo pass. The entries record
    // that ownership: `expected_shortfall` has a universal historical-
    // simulation owner, so the instrument-specific entry points at the
    // published value instead.
    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::StructuredCredit,
        metrics: [
            (ExpectedLoss, PricerPublishedMetric::new(MetricId::ExpectedLoss), PositionOnly),
            (ExpectedShortfall, PricerPublishedMetric::new(MetricId::ExpectedShortfall)),
        ]
    }
    Ok(())
}

/// Deterministic waterfall pricer that hands its simulation run to metric
/// evaluation, so `price_with_metrics` runs the waterfall once.
struct StructuredCreditDiscountingPricer;

impl Pricer for StructuredCreditDiscountingPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::StructuredCredit, ModelKey::Discounting)
    }

    #[tracing::instrument(
        name = "structured_credit.discounting.price_dyn",
        level = "debug",
        skip(self, instrument, market),
        fields(inst_id = %instrument.id(), as_of = %as_of),
        err,
    )]
    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let structured_credit =
            expect_inst::<StructuredCredit>(instrument, InstrumentType::StructuredCredit)?;
        let (value, seed) = structured_credit
            .price_with_seed(market, as_of)
            .map_err(|e| {
                PricingError::from_core(
                    e,
                    PricingErrorContext::from_instrument(structured_credit)
                        .model(ModelKey::Discounting),
                )
            })?;
        let mut result = ValuationResult::stamped(structured_credit.id(), as_of, value);
        if let Some(details) = structured_credit.valuation_details(market, as_of) {
            result = result.with_details(details);
        }
        Ok(result.with_metric_seed(Arc::new(seed)))
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let structured_credit =
            expect_inst::<StructuredCredit>(instrument, InstrumentType::StructuredCredit)?;
        structured_credit
            .base_value_raw_with_currency(market, as_of)
            .map_err(|e| {
                PricingError::from_core(
                    e,
                    PricingErrorContext::from_instrument(structured_credit)
                        .model(ModelKey::Discounting),
                )
            })
    }
}

/// Deterministic pricing and per-note metric inputs from one waterfall pass.
struct StructuredCreditTrancheDiscountingPricer;

impl Pricer for StructuredCreditTrancheDiscountingPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(
            InstrumentType::StructuredCreditTranche,
            ModelKey::Discounting,
        )
    }

    #[tracing::instrument(
        name = "structured_credit_tranche.discounting.price_dyn",
        level = "debug",
        skip(self, instrument, market),
        fields(inst_id = %instrument.id(), as_of = %as_of),
        err,
    )]
    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> Result<ValuationResult, PricingError> {
        let note = expect_inst::<StructuredCreditTranche>(
            instrument,
            InstrumentType::StructuredCreditTranche,
        )?;
        let (value, seed) = note.pricing_inputs(market, as_of).map_err(|error| {
            PricingError::from_core(
                error,
                PricingErrorContext::from_instrument(note).model(ModelKey::Discounting),
            )
        })?;
        Ok(ValuationResult::stamped(note.id(), as_of, value).with_metric_seed(Arc::new(seed)))
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let note = expect_inst::<StructuredCreditTranche>(
            instrument,
            InstrumentType::StructuredCreditTranche,
        )?;
        note.base_value_raw_with_currency(market, as_of)
            .map_err(|error| {
                PricingError::from_core(
                    error,
                    PricingErrorContext::from_instrument(note).model(ModelKey::Discounting),
                )
            })
    }
}

/// Registry adapter for the deal Monte Carlo engine.
struct StructuredCreditStochasticPricer;

impl Pricer for StructuredCreditStochasticPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(
            InstrumentType::StructuredCredit,
            ModelKey::StructuredCreditStochastic,
        )
    }

    #[tracing::instrument(
        name = "structured_credit.stochastic.price_dyn",
        level = "debug",
        skip(self, instrument, market),
        fields(inst_id = %instrument.id(), as_of = %as_of),
        err,
    )]
    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let structured_credit =
            expect_inst::<StructuredCredit>(instrument, InstrumentType::StructuredCredit)?;
        let to_pricing_error = |e: finstack_quant_core::Error| {
            PricingError::from_core(
                e,
                PricingErrorContext::from_instrument(structured_credit)
                    .model(ModelKey::StructuredCreditStochastic),
            )
        };
        let stochastic = structured_credit
            .price_stochastic_base(market, as_of)
            .map_err(to_pricing_error)?;
        // The registry applies the scenario price shock to the headline value
        // at the valuation boundary, so the headline stays unshocked here. The
        // detail payload and its summary measures are shocked once, the same
        // way `price_stochastic_with_mode` shocks them, so they agree with the
        // published value.
        let unshocked_npv = stochastic.npv;
        let stochastic = structured_credit
            .apply_stochastic_price_scenario(stochastic)
            .map_err(to_pricing_error)?;

        let measures = stochastic_summary_measures(&stochastic);
        Ok(
            ValuationResult::stamped(structured_credit.id(), as_of, unshocked_npv)
                .with_measures(measures)
                .map_err(to_pricing_error)?
                .with_details(ValuationDetails::StructuredCreditStochastic(stochastic)),
        )
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let structured_credit =
            expect_inst::<StructuredCredit>(instrument, InstrumentType::StructuredCredit)?;
        let to_pricing_error = |e: finstack_quant_core::Error| {
            PricingError::from_core(
                e,
                PricingErrorContext::from_instrument(structured_credit)
                    .model(ModelKey::StructuredCreditStochastic),
            )
        };
        let stochastic = structured_credit
            .price_stochastic_base(market, as_of)
            .map_err(to_pricing_error)?;
        Ok((stochastic.npv.amount(), stochastic.npv.currency()))
    }
}

fn stochastic_summary_measures(result: &StochasticPricingResult) -> IndexMap<MetricId, f64> {
    let mut measures = IndexMap::new();
    measures.insert(
        MetricId::custom("expected_loss"),
        result.expected_loss.amount(),
    );
    measures.insert(
        MetricId::custom("unexpected_loss"),
        result.unexpected_loss.amount(),
    );
    measures.insert(
        MetricId::custom("expected_shortfall"),
        result.expected_shortfall.amount(),
    );
    measures.insert(MetricId::custom("pv_std_error"), result.pv_std_error);

    for tranche in &result.tranche_results {
        measures.insert(
            MetricId::composite(
                &MetricId::custom("tranche_npv"),
                &[tranche.tranche_id.as_str()],
            ),
            tranche.npv.amount(),
        );
        measures.insert(
            MetricId::composite(
                &MetricId::custom("tranche_expected_loss"),
                &[tranche.tranche_id.as_str()],
            ),
            tranche.expected_loss.amount(),
        );
        if let Some(wal) = tranche.wal {
            measures.insert(
                MetricId::composite(
                    &MetricId::custom("tranche_wal"),
                    &[tranche.tranche_id.as_str()],
                ),
                wal,
            );
        }
    }

    measures
}

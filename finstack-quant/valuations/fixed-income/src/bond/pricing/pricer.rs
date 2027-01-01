//! Registry adapter preserving the caller-selected bond pricing model.

use crate::bond::Bond;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing::monte_carlo::attach_mc_diagnostics;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext, expect_inst,
};
use finstack_quant_valuations_core::results::{
    MonteCarloValuationDetails, ValuationDetails, ValuationResult,
};

/// Registry adapter that preserves the caller-selected bond model.
pub(crate) struct BondPricer {
    model: ModelKey,
}

impl BondPricer {
    /// Create an adapter for one supported bond model.
    pub(crate) const fn new(model: ModelKey) -> Self {
        Self { model }
    }

    fn error_context(&self, bond: &Bond) -> PricingErrorContext {
        let mut context = PricingErrorContext::from_instrument(bond)
            .model(self.model)
            .curve_id(bond.discount_curve_id.as_str());
        if let Some(credit_curve_id) = &bond.credit_curve_id {
            context = context.curve_id(credit_curve_id.as_str());
        }
        context
    }
}

impl Pricer for BondPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::Bond, self.model)
    }

    fn is_canonical_kernel(&self) -> bool {
        true
    }

    fn price_for_metrics_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
        metrics: &[MetricId],
    ) -> std::result::Result<ValuationResult, PricingError> {
        use crate::bond::metrics::dv01::BondRateView;
        let bond = expect_inst::<Bond>(instrument, InstrumentType::Bond)?;
        if self.model != ModelKey::Discounting
            || !(metrics.contains(&MetricId::BucketedDv01) || metrics.contains(&MetricId::Dv01))
            || bond.has_custom_cashflows()
            || bond.cached_schedule.is_some()
            || bond
                .instrument_pricing_overrides
                .market_quotes
                .has_price_driver()
            || bond
                .scenario_pricing_overrides
                .scenario_spread_shock_bp
                .is_some()
        {
            return self.price_dyn(instrument, market, as_of);
        }
        let (base_pv, view) = bond
            .validate_model_contract(self.model, market)
            .and_then(|()| bond.instrument_pricing_overrides.market_quotes.validate())
            .and_then(|()| BondRateView::prepare_with_pv(bond, market, as_of))
            .map_err(|error| PricingError::from_core(error, self.error_context(bond)))?;
        let pv = Money::from_model_value(base_pv, bond.notional.currency())
            .map_err(|error| PricingError::from_core(error, self.error_context(bond)))?;
        Ok(ValuationResult::stamped(bond.id(), as_of, pv)
            .with_metric_seed(std::sync::Arc::new(view)))
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let bond = expect_inst::<Bond>(instrument, InstrumentType::Bond)?;
        let context = self.error_context(bond);
        let outcome = bond
            .price_for_model_outcome(self.model, market, as_of)
            .map_err(|error| PricingError::from_core(error, context))?;
        let mut result = ValuationResult::stamped(
            bond.id(),
            as_of,
            Money::from_model_value(outcome.amount, bond.notional.currency()).map_err(|error| {
                finstack_quant_valuations_core::pricer::PricingError::from_core(
                    error,
                    finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(
                        bond,
                    ),
                )
            })?,
        );
        if let Some(lsmc) = outcome.lsmc {
            attach_mc_diagnostics(&mut result, &lsmc.estimate)?;
            result =
                result.with_details(ValuationDetails::MonteCarlo(MonteCarloValuationDetails {
                    model_key: self.model,
                    standard_error: lsmc.estimate.stderr,
                    training_paths: lsmc.training_paths,
                    training_simulated_paths: lsmc.training_simulated_paths,
                    make_whole_training_paths: lsmc.make_whole_training_paths,
                    make_whole_training_simulated_paths: lsmc.make_whole_training_simulated_paths,
                    estimator_paths: lsmc.estimate.num_paths,
                    simulated_paths: lsmc.pricing_simulated_paths,
                    seed: lsmc.seed,
                    time_grid: lsmc.time_grid,
                    sampling: lsmc.estimate.sampling,
                }));
        }
        Ok(result)
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let bond = expect_inst::<Bond>(instrument, InstrumentType::Bond)?;
        let raw = bond
            .price_for_model_raw(self.model, market, as_of)
            .map_err(|error| PricingError::from_core(error, self.error_context(bond)))?;
        Ok((raw, bond.notional.currency()))
    }
}

#[cfg(test)]
impl BondPricer {
    // Keep the registry's custom-dispatch path observable while delegating
    // all model validation and pricing to the ordinary bond adapter.
    pub(crate) fn record_dates(
        self,
        dates: std::sync::Arc<std::sync::Mutex<Vec<Date>>>,
    ) -> impl Pricer {
        struct Recording(BondPricer, std::sync::Arc<std::sync::Mutex<Vec<Date>>>);
        impl Pricer for Recording {
            fn key(&self) -> PricerKey {
                self.0.key()
            }
            fn price_dyn(
                &self,
                instrument: &dyn Instrument,
                market: &MarketContext,
                as_of: Date,
            ) -> std::result::Result<ValuationResult, PricingError> {
                self.1.lock().unwrap().push(as_of);
                self.0.price_dyn(instrument, market, as_of)
            }
            fn price_raw_with_currency_dyn(
                &self,
                instrument: &dyn Instrument,
                market: &MarketContext,
                as_of: Date,
            ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError>
            {
                self.1.lock().unwrap().push(as_of);
                self.0
                    .price_raw_with_currency_dyn(instrument, market, as_of)
            }
        }
        Recording(self, dates)
    }
}

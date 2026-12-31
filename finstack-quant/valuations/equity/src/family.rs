//! The equity family: cash equity, listed equity derivatives, volatility
//! products, private markets and equity-linked structures.

use finstack_quant_valuations_core::metrics::{DuplicateMetricRegistration, MetricRegistry};
use finstack_quant_valuations_core::pricer::{
    Family, InstrumentType, PricerRegistry, PricingError,
};
use finstack_quant_valuations_core::register_generic;

/// Registration unit for the equity instruments.
pub static EQUITY: Family = Family::new("equity", register_pricers, register_metrics);

fn register_pricers(registry: &mut PricerRegistry) -> Result<(), PricingError> {
    register_generic!(registry, InstrumentType::Equity, crate::spot::Equity);
    register_generic!(
        registry,
        InstrumentType::EquityFuture,
        crate::equity_future::EquityFuture
    );
    register_generic!(
        registry,
        InstrumentType::EquityTotalReturnFuture,
        crate::equity_total_return_future::EquityTotalReturnFuture
    );
    register_generic!(
        registry,
        InstrumentType::EquityFutureOption,
        crate::equity_future_option::EquityFutureOption
    );
    register_generic!(
        registry,
        InstrumentType::VolatilityIndexFutureOption,
        crate::vol_index_future_option::VolatilityIndexFutureOption
    );
    register_generic!(
        registry,
        InstrumentType::EquityTotalReturnSwap,
        crate::equity_trs::EquityTotalReturnSwap
    );
    register_generic!(
        registry,
        InstrumentType::VarianceSwap,
        crate::variance_swap::VarianceSwap
    );
    register_generic!(
        registry,
        InstrumentType::VolatilityIndexFuture,
        crate::vol_index_future::VolatilityIndexFuture
    );

    // Equity options: closed-form, tree, Fourier, PDE and Monte Carlo engines.
    registry.register(crate::equity_option::pricing::SimpleEquityOptionBlackScholesPricer)?;
    registry.register(crate::equity_option::pricing::EquityOptionTreePricer)?;
    registry.register(crate::equity_option::pricing::EquityOptionHestonFourierPricer)?;
    registry.register(crate::equity_option::pricing::EquityOptionPdePricer::default())?;
    registry.register(crate::equity_option::pricing::EquityOptionHestonPdePricer::default())?;
    registry.register(crate::equity_option::pricing::EquityOptionHestonMcPricer::default())?;
    registry.register(crate::equity_option::pricing::EquityOptionRoughHestonFourierPricer)?;
    registry.register(crate::equity_option::pricing::EquityOptionRoughHestonMcPricer)?;
    registry.register(crate::equity_option::pricing::EquityOptionRoughBergomiMcPricer)?;

    // Equity-linked structures.
    registry.register(crate::autocallable::pricer::AutocallableMcPricer::default())?;
    registry.register(crate::cliquet_option::pricer::CliquetOptionMcPricer::default())?;

    // Corporate and private-markets valuation.
    registry.register(crate::dcf_equity::pricer::DcfPricer)?;
    register_generic!(
        registry,
        InstrumentType::PrivateMarketsFund,
        crate::private_markets_fund::PrivateMarketsFund
    );
    register_generic!(
        registry,
        InstrumentType::RealEstateAsset,
        crate::real_estate::RealEstateAsset
    );
    Ok(())
}

fn register_metrics(registry: &mut MetricRegistry) -> Result<(), DuplicateMetricRegistration> {
    crate::spot::metrics::register_equity_metrics(registry)?;
    crate::equity_option::metrics::register_equity_option_metrics(registry)?;
    crate::equity_future::metrics::register_equity_future_metrics(registry)?;
    crate::equity_total_return_future::metrics::register_equity_total_return_future_metrics(
        registry,
    )?;
    crate::equity_future_option::register_equity_future_option_metrics(registry)?;
    crate::vol_index_future_option::register_vol_index_future_option_metrics(registry)?;
    crate::equity_trs::metrics::register_equity_trs_metrics(registry)?;
    crate::variance_swap::metrics::register_variance_swap_metrics(registry)?;
    crate::private_markets_fund::metrics::register_private_markets_fund_metrics(registry)?;
    crate::real_estate::metrics::register_real_estate_metrics(registry)?;
    crate::dcf_equity::metrics::register_dcf_metrics(registry)?;
    crate::vol_index_future::metrics::register_vol_index_future_metrics(registry)?;
    crate::autocallable::metrics::register_autocallable_metrics(registry)?;
    crate::cliquet_option::metrics::register_cliquet_option_metrics(registry)?;
    Ok(())
}

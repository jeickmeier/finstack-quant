//! Market fixtures shared by calibration unit tests, integration tests and benchmarks.

use finstack_quant_calibration::api::market_datum::{FxSpotDatum, MarketDatum, PriceDatum};
use finstack_quant_calibration::api::prior_market::PriorMarketObject;
use finstack_quant_calibration::quotes::MarketQuote;
use finstack_quant_calibration::quotes::QuoteId;
use finstack_quant_core::market_data::context::{CurveState, MarketContext, MarketContextState};

/// Quoted SPX level and continuous dividend yield for option surfaces.
pub(crate) fn spx_market() -> MarketContext {
    use finstack_quant_core::market_data::scalars::MarketScalar;

    MarketContext::new()
        .insert_price("SPX", MarketScalar::unitless(100.0).expect("index points"))
        .insert_price(
            "SPX-DIVYIELD",
            MarketScalar::unitless(0.0).expect("zero yield"),
        )
}

pub(crate) const STANDARD_NOTIONAL: f64 = 1_000_000.0;
/// Absolute tolerance for forward rates in decimal units.
pub(crate) const FWD_RATE_ABS_TOL: f64 = 1e-8;

pub(crate) fn quote_set_ids(quotes: &[MarketQuote]) -> Vec<QuoteId> {
    quotes
        .iter()
        .map(|quote| QuoteId::new(quote.id()))
        .collect()
}

pub(crate) fn extend_market_data(market_data: &mut Vec<MarketDatum>, quotes: &[MarketQuote]) {
    market_data.extend(quotes.iter().cloned().map(MarketDatum::from));
}

pub(crate) fn split_market_context_state(
    state: MarketContextState,
) -> (Vec<PriorMarketObject>, Vec<MarketDatum>) {
    let mut prior = state
        .curves
        .into_iter()
        .map(|curve| match curve {
            CurveState::Discount(c) => PriorMarketObject::DiscountCurve(c),
            CurveState::Forward(c) => PriorMarketObject::ForwardCurve(c),
            CurveState::Hazard(c) => PriorMarketObject::HazardCurve(c),
            CurveState::Inflation(c) => PriorMarketObject::InflationCurve(c),
            CurveState::BaseCorrelation(c) => PriorMarketObject::BaseCorrelationCurve(c),
            CurveState::Parametric(c) => PriorMarketObject::ParametricCurve(c),
            CurveState::Price(c) if c.kind() == finstack_quant_core::market_data::term_structures::PriceCurveKind::VolIndex => {
                PriorMarketObject::VolatilityIndexCurve(c)
            }
            CurveState::Price(c) => PriorMarketObject::PriceCurve(c),
        })
        .collect::<Vec<_>>();
    prior.extend(
        state
            .surfaces
            .into_iter()
            .map(PriorMarketObject::VolSurface),
    );
    prior.extend(
        state
            .cap_floor_hw1f_models
            .into_iter()
            .map(PriorMarketObject::CapFloorHullWhiteModel),
    );
    prior.extend(
        state
            .student_t_fits
            .into_iter()
            .map(PriorMarketObject::StudentTFit),
    );

    let mut data = Vec::new();
    if let Some(fx) = state.fx {
        data.extend(fx.quotes.into_iter().map(|(from, to, rate)| {
            MarketDatum::FxSpot(FxSpotDatum {
                id: format!("{from}/{to}"),
                from,
                to,
                rate,
            })
        }));
    }
    data.extend(
        state
            .prices
            .into_iter()
            .map(|(id, scalar)| MarketDatum::Price(PriceDatum { id, scalar })),
    );
    data.extend(state.series.into_iter().map(MarketDatum::FixingSeries));
    data.extend(
        state
            .inflation_indices
            .into_iter()
            .map(MarketDatum::InflationFixings),
    );
    data.extend(
        state
            .dividends
            .into_iter()
            .map(MarketDatum::DividendSchedule),
    );
    data.extend(
        state
            .credit_indices
            .into_iter()
            .map(MarketDatum::CreditIndex),
    );
    data.extend(
        state
            .fx_delta_vol_surfaces
            .into_iter()
            .map(MarketDatum::FxVolSurface),
    );
    data.extend(state.vol_cubes.into_iter().map(MarketDatum::VolCube));
    (prior, data)
}

pub(crate) fn split_market_context(
    ctx: &MarketContext,
) -> (Vec<PriorMarketObject>, Vec<MarketDatum>) {
    split_market_context_state(MarketContextState::try_from(ctx).expect("coherent market snapshot"))
}

//! Calibration of an equity volatility surface with one SABR fit per expiry, from
//! the quotes to a rebuilt market. Four expiries are quoted on 5, 21 and 41 strikes.

#[path = "support/plan.rs"]
mod plan;
#[path = "support/prior.rs"]
mod prior;

use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_calibration::api::market_datum::{MarketDatum, PriceDatum};
use finstack_quant_calibration::api::prior_market::PriorMarketObject;
use finstack_quant_calibration::api::schema::{
    FittedExpiryExtrapolation, StepParams, VolSurfaceParams,
};
use finstack_quant_calibration::quotes::{MarketQuote, QuoteId, VolQuote};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_models::volatility::VolatilityConvention;
use finstack_quant_models::volatility::sabr::{SabrFitControls, SabrFitMode, SabrParameters};
use plan::{calibrate, plan};
use prior::discount_curve;
use std::hint::black_box;
use time::macros::date;

const BASE_DATE: Date = date!(2025 - 01 - 01);
const SPOT: f64 = 100.0;
const EXPIRY_DAYS: [i32; 4] = [91, 182, 365, 730];

fn bench_sabr_slice(c: &mut Criterion) {
    let discount = discount_curve(BASE_DATE);
    // About 20% at the money, with higher volatility at low strikes.
    let smile = SabrParameters::new(2.0, 0.5, 0.6, -0.5, None).expect("smile parameters");
    let years = EXPIRY_DAYS.map(|days| f64::from(days) / 365.0);

    let mut group = c.benchmark_group("sabr_slice_calibration");
    for strikes_per_expiry in [5, 21, 41] {
        let strikes: Vec<f64> = (0..strikes_per_expiry)
            .map(|i| 80.0 + 40.0 * f64::from(i) / f64::from(strikes_per_expiry - 1))
            .collect();
        let mut quotes = vec![];
        for (days, t) in EXPIRY_DAYS.into_iter().zip(years) {
            let expiry = BASE_DATE + time::Duration::days(days.into());
            let forward = SPOT / discount.df_on_date(expiry).expect("discount factor");
            for &strike in &strikes {
                quotes.push(MarketQuote::Vol(VolQuote::OptionVol {
                    id: QuoteId::new(format!("SPY-{days}D-{strike}")),
                    underlying: "SPY".into(),
                    expiry,
                    strike,
                    vol: smile
                        .implied_vol(forward, strike, t, VolatilityConvention::Lognormal)
                        .expect("quoted volatility"),
                }));
            }
        }
        let step = StepParams::VolSurface(VolSurfaceParams {
            sabr_controls: SabrFitControls {
                residual_tolerance: 1e-12,
                step_tolerance: 1e-12,
                max_iterations: 2000,
                nu_bounds: [0.001, 2.0],
                rho_bounds: [-0.99, 0.99],
            },
            sabr_mode: SabrFitMode::Free,
            vol_surface_id: "SPY-VOL".into(),
            base_date: BASE_DATE,
            underlying_ticker: "SPY".into(),
            discount_curve_id: Some("USD-OIS".into()),
            beta: 0.5,
            target_expiries: years.to_vec(),
            target_strikes: strikes,
            spot_override: None,
            dividend_yield_override: None,
            expiry_extrapolation: FittedExpiryExtrapolation::Error,
        });
        let mut envelope = plan("sabr_slice", [("smile", quotes, step)]);
        envelope.prior_market = vec![PriorMarketObject::DiscountCurve(discount.clone())];
        for (id, value) in [("SPY", SPOT), ("SPY-DIVYIELD", 0.0)] {
            envelope.market_data.push(MarketDatum::Price(PriceDatum {
                id: id.into(),
                scalar: MarketScalar::unitless(value).expect("quoted scalar"),
            }));
        }
        group.bench_function(format!("4x{strikes_per_expiry}"), |b| {
            b.iter(|| {
                MarketContext::try_from(calibrate(black_box(&envelope)).result.final_market)
                    .expect("calibrated market")
            })
        });
    }
    group.finish();
}

criterion_group!(benches, bench_sabr_slice);
criterion_main!(benches);

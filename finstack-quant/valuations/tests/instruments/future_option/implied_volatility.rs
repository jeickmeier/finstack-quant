//! Futures options read their flat volatility from
//! `instrument_pricing_overrides.market_quotes.implied_volatility`.
//!
//! Every wrapper is priced against Black-76 and Bachelier closed forms coded
//! here. Both sides evaluate the same closed form in f64, so they agree to
//! rounding; 1e-10 relative leaves only floating-point residue.

use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::special_functions::{norm_cdf, norm_pdf};
use finstack_quant_models::types::ExerciseStyle;
use finstack_quant_valuations::instruments::commodity::commodity_future_option::CommodityFutureOption;
use finstack_quant_valuations::instruments::equity::equity_future_option::EquityFutureOption;
use finstack_quant_valuations::instruments::equity::vol_index_future_option::VolatilityIndexFutureOption;
use finstack_quant_valuations::instruments::fx::fx_future_option::FxFutureOption;
use finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations::instruments::rates::ir_future_option::InterestRateFutureOption;
use finstack_quant_valuations::instruments::{
    FutureOptionModel, FutureOptionPremiumStyle, FutureOptionSettlement, FutureOptionTerms,
    Instrument,
};
use time::macros::date;

const RATE: f64 = 0.03;
const TOLERANCE: f64 = 1e-10;

fn as_of() -> Date {
    date!(2026 - 01 - 02)
}

fn market(curve_id: &str) -> MarketContext {
    MarketContext::new()
        .insert(
            DiscountCurve::builder(curve_id)
                .base_date(as_of())
                .day_count(DayCount::Act365F)
                .knots([(0.0, 1.0), (2.0, (-2.0 * RATE).exp())])
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount curve"),
        )
        .expect("insert market curve")
}

/// European, premium-paid, cash-settled call terms shared by every wrapper.
fn european_terms(terms: &FutureOptionTerms, model: FutureOptionModel) -> FutureOptionTerms {
    FutureOptionTerms {
        exercise_style: ExerciseStyle::European,
        premium_style: FutureOptionPremiumStyle::PremiumPaid,
        settlement: FutureOptionSettlement::Cash {
            payment_date: terms.expiry,
        },
        exercise: None,
        model,
        ..terms.clone()
    }
}

/// Closed-form PV coded independently of the pricer.
fn closed_form(terms: &FutureOptionTerms, market: &MarketContext, sigma: f64) -> f64 {
    let t = terms
        .day_count
        .year_fraction(as_of(), terms.expiry, DayCountContext::default())
        .expect("year fraction");
    let df = market
        .get_discount(&terms.discount_curve_id)
        .expect("curve")
        .df_between_dates(as_of(), terms.expiry)
        .expect("df");
    let (f, k) = (terms.futures_price, terms.strike);
    let call = match terms.model {
        FutureOptionModel::Black76 => {
            let std_dev = sigma * t.sqrt();
            let d1 = ((f / k).ln() + 0.5 * std_dev * std_dev) / std_dev;
            f * norm_cdf(d1).expect("valid normal variate")
                - k * norm_cdf(d1 - std_dev).expect("valid normal variate")
        }
        FutureOptionModel::Normal => {
            let std_dev = sigma * t.sqrt();
            let d = (f - k) / std_dev;
            (f - k) * norm_cdf(d).expect("valid normal variate")
                + std_dev * norm_pdf(d).expect("valid normal variate")
        }
    };
    df * call * terms.contracts * terms.multiplier
}

macro_rules! check_wrapper {
    ($ty:ty) => {{
        let example = <$ty>::example().expect("example");
        let market = market(example.terms.discount_curve_id.as_str());
        for (model, sigma) in [
            (FutureOptionModel::Black76, 0.25),
            (FutureOptionModel::Normal, 6.0),
        ] {
            let mut option = example.clone();
            option.terms = european_terms(&example.terms, model);
            option.instrument_pricing_overrides =
                InstrumentPricingOverrides::default().with_implied_volatility(sigma);
            let pv = option.value(&market, as_of()).expect("pv").amount();
            let expected = closed_form(&option.terms, &market, sigma);
            assert!(
                (pv - expected).abs() <= TOLERANCE * expected.abs().max(1.0),
                "{} {:?}: pv {pv} vs closed form {expected}",
                stringify!($ty),
                model
            );

            option.instrument_pricing_overrides = InstrumentPricingOverrides::default();
            let error = option
                .value(&market, as_of())
                .expect_err("a live option needs market_quotes.implied_volatility");
            assert!(
                error
                    .to_string()
                    .contains("instrument_pricing_overrides.market_quotes.implied_volatility"),
                "{}: {error}",
                stringify!($ty)
            );
        }
    }};
}

#[test]
fn every_future_option_prices_from_market_quote_implied_volatility() {
    check_wrapper!(InterestRateFutureOption);
    check_wrapper!(EquityFutureOption);
    check_wrapper!(FxFutureOption);
    check_wrapper!(CommodityFutureOption);
    check_wrapper!(VolatilityIndexFutureOption);
}

macro_rules! check_sizing {
    ($ty:ty) => {{
        use finstack_quant_valuations::instruments::Instrument;
        use finstack_quant_valuations::metrics::{MetricAggregation, MetricId};

        let mut option = <$ty>::example().expect("example");
        let market = market(option.terms.discount_curve_id.as_str());
        option.terms = european_terms(&option.terms, FutureOptionModel::Black76);
        option.instrument_pricing_overrides =
            InstrumentPricingOverrides::default().with_implied_volatility(0.25);
        let result = option
            .price_with_metrics(
                &market,
                as_of(),
                &[MetricId::Theta, MetricId::Delta, MetricId::Vega],
                finstack_quant_valuations::instruments::PricingOptions::default(),
            )
            .expect("price with metrics");
        let bases = option.family().metrics().metric_bases_in_market(
            result.measures.keys(),
            &option,
            &market,
        );
        let aggregation = |id: &MetricId| bases.get(id).map(|basis| basis.aggregation);
        assert_eq!(
            aggregation(&MetricId::Theta),
            Some(MetricAggregation::ThetaPeriodMoney),
            "{}",
            stringify!($ty)
        );
        // A portfolio totals theta only with the horizon it was measured over.
        assert_eq!(result.measures.get(&MetricId::ThetaPeriodDays), Some(&1.0));
        for greek in [MetricId::Delta, MetricId::Vega] {
            assert_eq!(aggregation(&greek), Some(MetricAggregation::PositionOnly));
        }
    }};
}

#[test]
fn every_future_option_sizes_theta_as_period_money_and_greeks_per_position() {
    check_sizing!(InterestRateFutureOption);
    check_sizing!(EquityFutureOption);
    check_sizing!(FxFutureOption);
    check_sizing!(CommodityFutureOption);
    check_sizing!(VolatilityIndexFutureOption);
}

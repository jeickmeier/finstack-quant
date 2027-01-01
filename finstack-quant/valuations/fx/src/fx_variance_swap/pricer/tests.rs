//! Fixed analytical references for the public FX variance pricing path.
//! The flat-Black log contract gives integrated variance σ²T. At a 0.0005
//! strike step the trapezoidal forward kink contributes about 4.17e-8 to
//! integrated variance at unit spot. The 1e-7 absolute budget includes both
//! boundaries, the modeled wings and floating-point roundoff.

use super::*;
use crate::fx_variance_swap::FxVarianceSwap;
use crate::fx_variance_swap::metrics::{
    ExpectedVarianceCalculator, VarianceVegaCalculator, VegaCalculator,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor, VolatilityClock};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::stats::RealizedVarMethod;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing::variance_observations::{
    VariancePhase, VariancePublication,
};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
use std::sync::Arc;
use time::macros::date;

const OPEN: Date = date!(2025 - 01 - 06);
const YEAR: Date = date!(2026 - 01 - 06);
const TWO_YEARS: Date = date!(2027 - 01 - 06);

fn contract(start: Date, maturity: Date, cutoff: Date, frequency: Tenor) -> FxVarianceSwap {
    let mut swap = FxVarianceSwap::example().expect("example");
    swap.start_date = start;
    swap.maturity = maturity;
    swap.settlement_date = maturity;
    swap.publication = VariancePublication::released(cutoff);
    swap.observation_frequency = frequency;
    swap.trading_days_per_year = match frequency.unit() {
        finstack_quant_core::dates::TenorUnit::Days => 252.0 / f64::from(frequency.count()),
        finstack_quant_core::dates::TenorUnit::Weeks => 52.0 / f64::from(frequency.count()),
        finstack_quant_core::dates::TenorUnit::Months => 12.0 / f64::from(frequency.count()),
        finstack_quant_core::dates::TenorUnit::Years => 1.0 / f64::from(frequency.count()),
    };
    swap
}

fn series(id: &str, data: Vec<(Date, f64)>) -> ScalarTimeSeries {
    ScalarTimeSeries::new(
        id,
        data,
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("series")
    .with_authority(VariancePublication::released(OPEN).authority())
    .expect("authority")
}

fn strip(first: f64, second: f64) -> VolSurface {
    let strikes: Vec<_> = (1..=8000).map(|i| f64::from(i) * 0.0005).collect();
    VolSurface::builder("EURUSD-VOL")
        .expiries(&[1.0 / 365.0, 1.0, 2.0])
        .secondary_values(&strikes)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&vec![first; strikes.len()])
        .row(&vec![first; strikes.len()])
        .row(&vec![second; strikes.len()])
        .build()
        .expect("surface")
}

fn live(spot: f64) -> FxMatrix {
    let provider = SimpleFxProvider::new();
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, spot)])
        .expect("spot");
    FxMatrix::new(Arc::new(provider), None)
}

fn zero_rate_market(as_of: Date, volatility: f64) -> MarketContext {
    let mut market = MarketContext::new();
    for id in ["USD-OIS", "EUR-OIS"] {
        market = market
            .insert(
                DiscountCurve::builder(id)
                    .base_date(as_of)
                    .knots([(0.0, 1.0), (5.0, 1.0)])
                    .day_count(DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("curve"),
            )
            .expect("insert market curve");
    }
    market
        .insert_fx(live(1.0))
        .insert_surface(strip(volatility, volatility))
}

#[test]
fn replication_rejects_non_black_and_non_strike_surfaces() {
    use finstack_quant_core::market_data::surfaces::VolSurface;
    let mut swap = FxVarianceSwap::example().expect("swap");
    swap.publication.as_of = swap.start_date;
    swap.publication.phase = VariancePhase::BeforeClose;
    let market = zero_rate_market(swap.start_date, 0.2);
    let base = market
        .get_surface(swap.vol_surface_id.as_str())
        .expect("surface");
    for surface in [
        VolSurface::from_grid(
            base.id(),
            base.expiries(),
            base.secondary_values(),
            base.vols(),
            finstack_quant_core::market_data::surfaces::VolGridOpts {
                secondary_axis: base.secondary_axis(),
                quote_type: VolQuoteType::ShiftedBlackLognormal,
                interpolation_mode: base.interpolation_mode(),
            },
            Some(&[0.1; 3]),
        )
        .expect("shifted surface"),
        finstack_quant_valuations_test_support::volatility::relabel_quote_type(
            base.as_ref(),
            VolQuoteType::Normal,
        )
        .unwrap(),
        VolSurface::from_grid(
            base.id(),
            base.expiries(),
            base.secondary_values(),
            base.vols(),
            finstack_quant_core::market_data::surfaces::VolGridOpts {
                secondary_axis: VolSurfaceAxis::Tenor,
                quote_type: base.quote_type(),
                interpolation_mode: base.interpolation_mode(),
            },
            None,
        )
        .expect("tenor surface"),
    ] {
        let context = market.clone().insert_surface(surface);
        let error = swap
            .value(&context, swap.start_date)
            .expect_err("Carr-Madan Black replication must enforce surface metadata");
        let text = error.to_string();
        assert!(
            text.contains("quotes") || text.contains("secondary axis"),
            "{text}"
        );
    }
}

#[test]
fn multi_day_tenor_steps_in_business_observations() {
    use finstack_quant_core::dates::{Tenor, TenorUnit};

    let mut swap = FxVarianceSwap::example().expect("example");
    swap.start_date = date!(2025 - 01 - 03); // Friday
    swap.maturity = date!(2025 - 01 - 15);
    swap.settlement_date = swap.maturity;
    swap.observation_frequency = Tenor::new(2, TenorUnit::Days).expect("valid tenor fixture");

    let dates = observation_dates(&swap).expect("observation schedule");
    // Explicit annualization factor is used directly without tenor division.
    assert_eq!(annualization_factor(&swap), 252.0);
    assert_eq!(dates[0], date!(2025 - 01 - 03));
    assert_eq!(dates[1], date!(2025 - 01 - 07));
    assert!(
        dates
            .iter()
            .all(|d| !matches!(d.weekday(), time::Weekday::Saturday | time::Weekday::Sunday))
    );

    swap.trading_days_per_year = 26.0;
    swap.observation_frequency = Tenor::new(2, TenorUnit::Weeks).expect("valid tenor fixture");
    assert_eq!(annualization_factor(&swap), 26.0);
}

#[test]
fn fixed_closes_use_the_elected_cadence_and_independent_annualization() {
    // Each path has one exact 1% close move. Annualized uncentered log square
    // evaluated independently for 252, 365, 52 and 12 observations per year.
    for (end, frequency, sessions, target) in [
        (
            date!(2025 - 01 - 07),
            Tenor::daily(),
            252.0,
            0.024950289190052228,
        ),
        (
            date!(2025 - 01 - 07),
            Tenor::daily(),
            365.0,
            0.03613831569194073,
        ),
        (
            date!(2025 - 01 - 13),
            Tenor::weekly(),
            52.0,
            0.00514847237255046,
        ),
        (
            date!(2025 - 02 - 06),
            Tenor::monthly(),
            12.0,
            0.0011881090090501063,
        ),
    ] {
        let mut swap = contract(OPEN, end, end, frequency);
        swap.trading_days_per_year = sessions;
        let market =
            MarketContext::new().insert_series(series("EURUSD", vec![(OPEN, 1.0), (end, 1.01)]));
        let actual = swap
            .partial_realized_variance(&market, end)
            .unwrap()
            .unwrap();
        assert!((actual - target).abs() < 1e-14, "{actual}");
        assert_eq!(swap.remaining_forward_variance(&market, end).unwrap(), None);
    }
}

#[test]
fn forward_start_variation_includes_the_discrete_mean_and_vega() {
    let swap = contract(YEAR, TWO_YEARS, OPEN, Tenor::annual());
    let market = zero_rate_market(OPEN, 0.2);
    let pv = swap.value(&market, OPEN).expect("forward-start PV");
    // W(2) - W(1) = .04, annual mean -0.02. Central +/-1 vol point
    // differences of the same normal second moment give USD 4080.2.
    assert!((pv.amount() - 400.0).abs() < 0.1, "{pv:?}");
    let mut ctx = MetricContext::new(
        Arc::new(swap),
        Arc::new(market),
        OPEN,
        pv,
        MetricContext::default_config(),
    );
    let expected = ExpectedVarianceCalculator.calculate(&mut ctx).unwrap();
    assert!((expected - 0.0404).abs() < 1e-7, "{expected}");
    let vega = VegaCalculator.calculate(&mut ctx).unwrap();
    assert!((vega - 4080.2).abs() < 0.1, "{vega}");
    assert_eq!(
        VarianceVegaCalculator.calculate(&mut ctx).unwrap(),
        1_000_000.0
    );
}

#[test]
fn negative_forward_variation_is_rejected() {
    let swap = contract(YEAR, TWO_YEARS, OPEN, Tenor::annual());
    let market = zero_rate_market(OPEN, 0.1).insert_surface(strip(0.4, 0.1));
    let err = swap.value(&market, OPEN).expect_err("calendar arbitrage");
    assert!(
        matches!(err, finstack_quant_core::Error::Validation(_)),
        "{err}"
    );
}

#[test]
fn opening_phase_controls_the_partial_move_and_never_substitutes_live_spot() {
    let mut swap = contract(OPEN, YEAR, OPEN, Tenor::annual());
    let missing = zero_rate_market(OPEN, 0.2).insert_fx(live(1.02));
    assert!(swap.value(&missing, OPEN).is_err());
    assert!(
        swap.realized_fraction_by_observations(&missing, OPEN)
            .is_err()
    );
    let market = missing.insert_series(series("EURUSD", vec![(OPEN, 1.0)]));
    assert_eq!(swap.partial_realized_variance(&market, OPEN).unwrap(), None);
    assert_eq!(
        swap.realized_fraction_by_observations(&market, OPEN)
            .unwrap(),
        0.0
    );
    // ln(1.02) offsets most of the -0.02 drift after official publication.
    let released = swap
        .remaining_forward_variance(&market, OPEN)
        .unwrap()
        .unwrap();
    assert!((released - 0.04000003895598422).abs() < 1e-7, "{released}");
    swap.publication.phase = VariancePhase::Unpublished;
    assert!(swap.remaining_forward_variance(&market, OPEN).is_err());
    swap.publication.phase = VariancePhase::BeforeClose;
    let future = swap
        .remaining_forward_variance(&market, OPEN)
        .unwrap()
        .unwrap();
    assert!((future - 0.0404).abs() < 1e-7, "{future}");
}

#[test]
fn seasoned_contract_keeps_completed_and_remaining_sample_denominators_distinct() {
    let mut swap = contract(OPEN, TWO_YEARS, YEAR, Tenor::annual());
    let market = zero_rate_market(YEAR, 0.2)
        .insert_fx(live(1.01))
        .insert_series(series(
            "EURUSD",
            vec![(OPEN, 1.0), (YEAR, 1.01), (TWO_YEARS, 1.01)],
        ));
    // The first log square is fixed. One full-year normal second moment
    // remains. The final stored fixing is unavailable at the middle cutoff.
    assert_eq!(
        swap.realized_fraction_by_observations(&market, YEAR)
            .unwrap(),
        0.5
    );
    let completed = swap
        .partial_realized_variance(&market, YEAR)
        .unwrap()
        .unwrap();
    assert!((completed - 0.00009900908408750885).abs() < 1e-16);
    let pending = swap
        .remaining_forward_variance(&market, YEAR)
        .unwrap()
        .unwrap();
    assert!((pending - 0.0404).abs() < 1e-7, "{pending}");
    let pv = swap.value(&market, YEAR).unwrap();
    assert!((pv.amount() + 19750.495457956247).abs() < 0.1, "{pv:?}");
    let mut ctx = MetricContext::new(
        Arc::new(swap.clone()),
        Arc::new(market.clone()),
        YEAR,
        pv,
        MetricContext::default_config(),
    );
    assert_eq!(
        VarianceVegaCalculator.calculate(&mut ctx).unwrap(),
        500000.0
    );
    let expected = ExpectedVarianceCalculator.calculate(&mut ctx).unwrap();
    assert!((expected - 0.020249504542043755).abs() < 1e-7);
    swap.publication = VariancePublication::released(TWO_YEARS);
    assert_eq!(
        swap.realized_fraction_by_observations(&market, TWO_YEARS)
            .unwrap(),
        1.0
    );
    let realized = swap
        .partial_realized_variance(&market, TWO_YEARS)
        .unwrap()
        .unwrap();
    assert!((realized - 0.000049504542043754425).abs() < 1e-16);
}

#[test]
fn value_dates_drive_carry_and_fixing_dates_drive_the_smile_clock() {
    // Fri Jan 3 to adjusted Mon Jan 5 spans 367 days. T+2 value dates
    // are Jan 7 in both years, giving exactly one year of 10% carry.
    let start = date!(2025 - 01 - 03);
    let mut swap = contract(start, date!(2026 - 01 - 03), start, Tenor::annual());
    swap.settlement_date = date!(2026 - 01 - 05);
    swap.fixing_value_lag_days = 2;
    swap.day_count = DayCount::Act360;
    let dom = DiscountCurve::builder("USD-OIS")
        .base_date(date!(2025 - 01 - 01))
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (1.0, 0.9048374180359595),
            (2.0, 0.8187307530779818),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let clock = VolatilityClock::new(start, DayCount::Act365F, Default::default()).unwrap();
    let market = zero_rate_market(start, 0.2)
        .insert(dom)
        .unwrap()
        .insert_surface(strip(0.2, 0.2).with_expiry_clock(clock))
        .insert_series(series("EURUSD", vec![(start, 1.0)]));
    let pending = swap
        .remaining_forward_variance(&market, start)
        .unwrap()
        .unwrap();
    assert!((pending - 0.04660165584537437).abs() < 1e-7, "{pending}");
}

#[test]
fn realized_ohlc_uses_target_bars_and_an_external_yang_zhang_anchor() {
    let friday = date!(2025 - 01 - 03);
    let tuesday = date!(2025 - 01 - 07);
    let wednesday = date!(2025 - 01 - 08);
    let end = date!(2025 - 01 - 09);
    let mut swap = contract(OPEN, end, OPEN, Tenor::daily());
    swap.open_series_id = Some("OPEN".into());
    swap.high_series_id = Some("HIGH".into());
    swap.low_series_id = Some("LOW".into());
    let market = MarketContext::new()
        .insert_series(series(
            "OPEN",
            vec![(OPEN, 1.), (tuesday, 1.), (wednesday, 1.), (end, 1.)],
        ))
        .insert_series(series(
            "HIGH",
            vec![(OPEN, 1.2), (tuesday, 1.01), (wednesday, 1.01), (end, 1.01)],
        ))
        .insert_series(series(
            "LOW",
            vec![(OPEN, 0.8), (tuesday, 0.99), (wednesday, 0.99), (end, 0.99)],
        ))
        .insert_series(series(
            "EURUSD",
            vec![
                (friday, 1.),
                (OPEN, 1.),
                (tuesday, 1.),
                (wednesday, 1.),
                (end, 1.),
            ],
        ));
    // Four independent range-estimator values at 252 bars/year. Flat
    // openings and closes make the gap and open-to-close terms zero.
    for (method, anchor, variance, cash) in [
        (
            RealizedVarMethod::Parkinson,
            None,
            3.762883420815407,
            3722883.420815407,
        ),
        (
            RealizedVarMethod::GarmanKlass,
            None,
            5.216464067827923,
            5176464.067827923,
        ),
        (
            RealizedVarMethod::RogersSatchell,
            None,
            5.268957722875704,
            5228957.722875704,
        ),
        (
            RealizedVarMethod::YangZhang,
            Some(friday),
            4.673133235366478,
            4633133.235366479,
        ),
    ] {
        swap.publication = VariancePublication::released(OPEN);
        swap.realized_var_method = method;
        swap.previous_close_date = anchor;
        assert_eq!(
            swap.realized_fraction_by_observations(&market, OPEN)
                .unwrap(),
            0.25
        );
        assert!(swap.value(&market, OPEN).is_err());
        swap.publication = VariancePublication::released(end);
        let actual = swap
            .partial_realized_variance(&market, end)
            .unwrap()
            .unwrap();
        assert!((actual - variance).abs() < 1e-12, "{method:?}: {actual}");
        let pv = swap.value(&market, end).unwrap();
        assert!((pv.amount() - cash).abs() < 1e-7, "{method:?}: {pv:?}");
    }
    swap.publication = VariancePublication::released(OPEN);
    assert_eq!(swap.partial_realized_variance(&market, OPEN).unwrap(), None);
    swap.previous_close_date = None;
    assert!(swap.partial_realized_variance(&market, OPEN).is_err());
    swap.realized_var_method = RealizedVarMethod::Parkinson;
    let first = swap
        .partial_realized_variance(&market, OPEN)
        .unwrap()
        .unwrap();
    assert!((first - 14.942458666429914).abs() < 1e-12);
}

#[test]
fn dense_long_forward_schedule_rejects_before_replication() {
    let swap = contract(YEAR, TWO_YEARS, OPEN, Tenor::daily());
    let market = zero_rate_market(OPEN, 0.2);
    let error = swap.value(&market, OPEN).expect_err("aggregate work cap");
    assert!(error.to_string().contains("work"), "{error}");
}

#[test]
fn theta_simulates_only_newly_crossed_closes() {
    let middle = date!(2025 - 01 - 07);
    let end = date!(2025 - 01 - 08);
    let swap = contract(OPEN, end, OPEN, Tenor::daily());
    let market = MarketContext::new()
        .insert_fx(live(1.0))
        .insert_series(series(
            "EURUSD",
            vec![(OPEN, 1.0), (middle, 2.0), (end, 3.0)],
        ));
    let model = swap.default_model();
    assert!(
        swap.theta_observed_state(&market, OPEN, OPEN, model)
            .unwrap()
            .is_none()
    );
    let rolled = swap
        .theta_observed_state(&market, OPEN, end, model)
        .unwrap()
        .unwrap();
    assert_eq!(rolled.value(&market, end).unwrap().amount(), -40000.0);
    assert!(rolled.cashflow_export_terms(&market, end).is_err());
    let cash = finstack_quant_valuations_core::metrics::collect_period_cash(
        &swap,
        &market,
        OPEN,
        date!(2025 - 01 - 09),
        Currency::USD,
    )
    .unwrap();
    assert_eq!(cash.total.amount(), -40000.0);
    assert_eq!(cash.income.amount(), 0.0);
    let paid = swap
        .theta_observed_state(&market, OPEN, date!(2025 - 01 - 09), model)
        .unwrap()
        .unwrap();
    assert_eq!(
        paid.value(&market, date!(2025 - 01 - 09)).unwrap().amount(),
        0.0
    );
    assert_eq!(
        market
            .get_series("EURUSD")
            .unwrap()
            .get_value_exact(middle)
            .unwrap(),
        2.0
    );
    let missing = MarketContext::new().insert_fx(live(1.0));
    assert!(
        swap.theta_observed_state(&missing, OPEN, end, model)
            .is_err()
    );
}

/// Independent "FX variance swap" decision, seasoned three-return case.
/// The contractual April 6 close rolls to Monday April 7. March and April
/// Black quotes have 27 and 59 ACT/365 days to expiry from February 7.
/// The USD curve supplies log carries .01 and .005 against a flat EUR curve
/// and the payment is on May 7. The absolute-strike mesh contributes O(h²)
/// to the forward kink, with h=0.0001 and at most two strip endpoints.
#[test]
fn seasoned_three_return_decision_prices_the_market_and_signed_risk() {
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_core::metrics::sensitivities::dv01::{
        Dv01CalculatorConfig, UnifiedDv01Calculator,
    };
    let as_of = date!(2025 - 02 - 07);
    let mut swap = contract(OPEN, date!(2025 - 04 - 06), as_of, Tenor::monthly());
    swap.settlement_date = date!(2025 - 05 - 07);
    swap.notional = Money::from((1_000_i64, Currency::USD));
    swap.strike_variance = 0.03;
    let domestic = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.07397260273972603, 0.9900498337491681),
            (0.16164383561643836, 0.9851119396030626),
            (0.24383561643835616, 0.94),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let foreign = DiscountCurve::builder("EUR-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 1.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let strikes: Vec<_> = (3500..=23500).map(|i| f64::from(i) * 0.0001).collect();
    let surface = VolSurface::builder("EURUSD-VOL")
        .expiries(&[0.07397260273972603, 0.16164383561643836])
        .secondary_values(&strikes)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&vec![0.36767538017276213; strikes.len()])
        .row(&vec![0.3517510676022491; strikes.len()])
        .build()
        .unwrap();
    let market = MarketContext::new()
        .insert(domestic)
        .unwrap()
        .insert(foreign)
        .unwrap()
        .insert_fx(live(1.0725081812542165))
        .insert_surface(surface)
        .insert_series(series(
            "EURUSD",
            vec![(OPEN, 1.0), (date!(2025 - 02 - 06), 1.030454533953517)],
        ));
    let realized = swap
        .partial_realized_variance(&market, as_of)
        .unwrap()
        .unwrap();
    assert!((realized - 0.0108).abs() < 1e-15);
    let remaining = swap
        .remaining_forward_variance(&market, as_of)
        .unwrap()
        .unwrap();
    assert!((remaining - 0.13215).abs() < 1e-7, "{remaining}");
    let pv = swap.value(&market, as_of).unwrap();
    assert!((pv.amount() - 57.998).abs() < 0.0001, "{pv:?}");
    let mut ctx = MetricContext::new(
        Arc::new(swap),
        Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );
    let expected = ExpectedVarianceCalculator.calculate(&mut ctx).unwrap();
    assert!((expected - 0.0917).abs() < 1e-7, "{expected}");
    let variance_vega = VarianceVegaCalculator.calculate(&mut ctx).unwrap();
    assert!((variance_vega - 626.6666666666666).abs() < 1e-10);
    // Analytical one-point parallel smile shock PV pair, USD 62.2418662021
    // and 53.8744048186. Matched +/-1bp curve shifts leave FX carry fixed.
    let smile_vega = VegaCalculator.calculate(&mut ctx).unwrap();
    assert!(
        (smile_vega - 4.183730691734578).abs() < 0.0001,
        "{smile_vega}"
    );
    let dv01 = UnifiedDv01Calculator::new(Dv01CalculatorConfig::parallel_combined())
        .calculate(&mut ctx)
        .unwrap();
    assert!((dv01 + 0.001414197808359315).abs() < 1e-8, "{dv01}");
}

#[test]
fn unexpired_theta_rebases_only_the_held_quote_clock_even_before_the_first_close() {
    let origin = date!(2025 - 01 - 03);
    let swap = contract(
        date!(2025 - 01 - 07),
        date!(2026 - 01 - 07),
        origin,
        Tenor::annual(),
    );
    let clock = VolatilityClock::new(origin, DayCount::Act365F, Default::default()).unwrap();
    let market =
        zero_rate_market(origin, 0.2).insert_surface(strip(0.2, 0.2).with_expiry_clock(clock));
    let conditioned = market.condition_from(origin, OPEN).unwrap();
    // A stale standalone quote must fail. The held scenario preserves a
    // full year of 20% volatility on the rebased grid, PV USD 400.
    assert!(swap.value(&conditioned, OPEN).is_err());
    let rolled = swap
        .theta_observed_state(&market, origin, OPEN, swap.default_model())
        .unwrap()
        .expect("held source origin");
    let pv = rolled.value(&conditioned, OPEN).unwrap();
    assert!((pv.amount() - 400.0).abs() < 0.1, "{pv:?}");
}

#[test]
fn every_price_must_use_the_ordered_pair_quote_leg() {
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::money::Money;
    let swap = contract(OPEN, YEAR, OPEN, Tenor::annual());
    let wrong = ScalarTimeSeries::new(
        "EURUSD",
        vec![(OPEN, 1.0)],
        Some(Currency::EUR),
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .unwrap()
    .with_authority(swap.publication.authority())
    .unwrap();
    let wrong_history = MarketContext::new().insert_series(wrong);
    assert!(
        swap.partial_realized_variance(&wrong_history, OPEN)
            .is_err()
    );
    let wrong_live = MarketContext::new()
        .insert_series(series("EURUSD", vec![(OPEN, 1.0)]))
        .insert_price(
            "EURUSD",
            MarketScalar::price(Money::from((1_i64, Currency::EUR))),
        );
    assert!(
        swap.theta_observed_state(&wrong_live, OPEN, YEAR, swap.default_model())
            .is_err()
    );
}

#[test]
fn implied_volatility_override_used_by_price_vega_and_dependencies() {
    let mut swap = contract(OPEN, YEAR, OPEN, Tenor::annual());
    swap.publication.phase = VariancePhase::BeforeClose;
    swap.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.25);
    // Surface quotes 10% vol, which must be ignored when the 25% override is set.
    let market = zero_rate_market(OPEN, 0.10);
    let deps = swap.market_dependencies_at(&market, OPEN).unwrap();
    assert!(deps.volatility_dependencies.is_empty());
    let pv = swap.value(&market, OPEN).unwrap();
    // Discrete log-return variance at zero carry: Q = 0.25^2 = 0.0625,
    // E[RV] = Q + Q^2 / 4 = 0.0634765625, PV = 1e6 * (0.0634765625 - 0.04) = 23_476.5625.
    assert!((pv.amount() - 23476.5625).abs() < 1e-6, "{pv:?}");
    let mut ctx = MetricContext::new(
        Arc::new(swap),
        Arc::new(market),
        OPEN,
        pv,
        MetricContext::default_config(),
    );
    // Central FD (h = 0.01) on 1e6 * (sigma^2 + sigma^4/4 - 0.04) per +0.01 vol:
    // (0.26^2 + 0.26^4/4 - 0.24^2 - 0.24^4/4) / 2 * 1e6 = 5_156.5.
    let vega = VegaCalculator.calculate(&mut ctx).unwrap();
    assert!((vega - 5_156.5).abs() < 1e-6, "{vega}");
    assert_eq!(
        VarianceVegaCalculator.calculate(&mut ctx).unwrap(),
        1_000_000.0
    );
}

#[test]
fn residual_payment_before_completion_rejected_by_fx_vega() {
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_core::instruments::pricing::variance_observations::VariancePayment;
    let mut swap = contract(OPEN, YEAR, OPEN, Tenor::annual());
    swap.publication.phase = VariancePhase::BeforeClose;
    swap.payment = VariancePayment::Residual {
        amount: Money::from((100_i64, Currency::USD)),
        due: YEAR,
    };
    let market = MarketContext::new();
    let mut ctx = MetricContext::new(
        Arc::new(swap),
        Arc::new(market),
        OPEN,
        Money::from((0_i64, Currency::USD)),
        MetricContext::default_config(),
    );
    assert!(VarianceVegaCalculator.calculate(&mut ctx).is_err());
    assert!(VegaCalculator.calculate(&mut ctx).is_err());
}

#[test]
fn one_sided_strike_grid_returns_validation_error() {
    let swap = contract(YEAR, TWO_YEARS, OPEN, Tenor::annual());
    let one_sided = VolSurface::builder("EURUSD-VOL")
        .expiries(&[1.0, 2.0])
        .secondary_values(&[1.20, 1.25, 1.30])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.20, 0.20, 0.20])
        .row(&[0.20, 0.20, 0.20])
        .build()
        .expect("surface");
    let market = zero_rate_market(OPEN, 0.20).insert_surface(one_sided);
    let err = swap
        .value(&market, OPEN)
        .expect_err("one-sided strike grid must fail");
    assert!(
        matches!(err, finstack_quant_core::Error::Validation(ref msg) if msg.contains("Carr-Madan replication failed")),
        "{err:?}"
    );
}

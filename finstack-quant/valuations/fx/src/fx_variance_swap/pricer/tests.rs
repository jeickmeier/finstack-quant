use super::replication::{cumulative_variation, replicated_variance_to};
use super::*;
use crate::fx_variance_swap::FxVarianceSwap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{VolQuoteType, VolSurfaceAxis};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_valuations_core::instruments::Instrument;
use std::sync::Arc;
use time::macros::date;

fn build_market(as_of: Date) -> MarketContext {
    let usd_curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 0.970_445_533_548_508_2)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("usd curve");
    let eur_curve = DiscountCurve::builder("EUR-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 0.990_049_833_749_168_1)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("eur curve");
    let provider = SimpleFxProvider::new();
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
        .expect("valid rate");
    let fx = FxMatrix::new(Arc::new(provider), None);
    MarketContext::new()
        .insert(usd_curve)
        .expect("insert market curve")
        .insert(eur_curve)
        .expect("insert market curve")
        .insert_fx(fx)
}

fn zero_rate_market(as_of: Date, volatility: f64) -> MarketContext {
    use finstack_quant_core::market_data::surfaces::{VolInterpolationMode, VolSurface};
    let mut market = build_market(as_of);
    for id in ["USD-OIS", "EUR-OIS"] {
        market = market
            .insert(
                DiscountCurve::builder(id)
                    .base_date(as_of)
                    .knots([(0.0, 1.0), (5.0, 1.0)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("curve"),
            )
            .expect("insert market curve");
    }
    let provider = SimpleFxProvider::new();
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.0)])
        .expect("spot");
    let strikes: Vec<_> = (1..=400).map(|i| f64::from(i) * 0.01).collect();
    let vols = vec![volatility; strikes.len()];
    market
        .insert_fx(FxMatrix::new(Arc::new(provider), None))
        .insert_surface(
            VolSurface::builder("EURUSD-VOL")
                .expiries(&[1.0, 3.0])
                .secondary_values(&strikes)
                .secondary_axis(VolSurfaceAxis::Strike)
                .quote_type(VolQuoteType::BlackLognormal)
                .interpolation_mode(VolInterpolationMode::Vol)
                .row(&vols)
                .row(&vols)
                .build()
                .expect("surface"),
        )
}

#[test]
fn replication_rejects_non_black_and_non_strike_surfaces() {
    use finstack_quant_core::market_data::surfaces::VolSurface;
    let swap = FxVarianceSwap::example().expect("swap");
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
            Some(&[0.1; 2]),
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
        let error = replicated_variance_to(&swap, &context, swap.start_date, swap.maturity)
            .expect_err("Carr-Madan Black replication must enforce surface metadata");
        let text = error.to_string();
        assert!(
            text.contains("quotes") || text.contains("secondary axis"),
            "{text}"
        );
    }
}

#[test]
fn fixed_returns_keep_the_same_denominator_before_final_fixing() {
    use finstack_quant_core::dates::Tenor;
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    // Two nonzero log returns, ±1%. Three daily, eighteen weekly
    // (short final stub), or four monthly returns in the denominator.
    // Offline Black quadrature on 0.01-spaced strikes. At a 1e-5
    // volatility only the ATM quote contributes in the final one-day cell.
    // Columns give annualized partial history, outstanding contract
    // including that final forecast, flat-history control and settlement.
    for (frequency, annualization, partial, open, flat, exact) in [
        (
            Tenor::daily(),
            252.0,
            0.0252,
            0.016_800_350_810_768_302,
            3.508_107_683_015_390_5e-7,
            0.0168,
        ),
        (
            Tenor::daily(),
            365.0,
            0.0365,
            0.024_333_841_452_104_88,
            5.081_187_715_478_642e-7,
            0.024_333_333_333_333_335,
        ),
        (
            Tenor::weekly(),
            252.0,
            0.000_611_764_705_882_353,
            0.000_577_789_842_698_380_7,
            1.206_492_060_296_298_4e-8,
            0.000_577_777_777_777_777_9,
        ),
        (
            Tenor::weekly(),
            365.0,
            0.000_611_764_705_882_353,
            0.000_577_789_842_698_380_7,
            1.206_492_060_296_298_4e-8,
            0.000_577_777_777_777_777_9,
        ),
        (
            Tenor::monthly(),
            252.0,
            0.0008,
            0.000_600_012_528_956_010_7,
            1.252_895_601_076_925_3e-8,
            0.0006,
        ),
        (
            Tenor::monthly(),
            365.0,
            0.0008,
            0.000_600_012_528_956_010_7,
            1.252_895_601_076_925_3e-8,
            0.0006,
        ),
    ] {
        let mut swap = FxVarianceSwap::example().expect("example");
        swap.start_date = date!(2025 - 01 - 08);
        swap.maturity = if frequency == Tenor::daily() {
            date!(2025 - 01 - 13)
        } else {
            date!(2025 - 05 - 08)
        };
        swap.observation_frequency = frequency;
        swap.trading_days_per_year = annualization;
        swap.strike_variance = 0.0;
        let dates = observation_dates(&swap).expect("dates");
        let final_date = *dates.last().expect("last");
        let as_of = final_date - time::Duration::days(1);
        let market = zero_rate_market(as_of, 0.00001);
        // Exactly two known returns, +1% then -1%; all remaining
        // historical closes and the final close are 1.0.
        let observations: Vec<_> = dates
            .iter()
            .enumerate()
            .map(|(i, &date)| (date, if i == 1 { 1.010_050_167_084_168 } else { 1.0 }))
            .collect();
        let control_observations = dates.iter().map(|&date| (date, 1.0)).collect();
        let known = market.clone().insert_series(
            ScalarTimeSeries::new(
                "EURUSD",
                observations,
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .expect("series"),
        );
        let control = market.insert_series(
            ScalarTimeSeries::new(
                "EURUSD",
                control_observations,
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .expect("series"),
        );
        let observed = partial_realized_variance(&swap, &known, as_of).expect("history");
        assert!((observed - partial).abs() < 1e-12);
        let before = expected_variance(&swap, &known, as_of).expect("known");
        assert!(
            (before - open).abs() < 1e-12,
            "expected {open}, got {before}"
        );
        let baseline = expected_variance(&swap, &control, as_of).expect("control");
        assert!((baseline - flat).abs() < 1e-12);
        let settled = expected_variance(&swap, &known, final_date).expect("settled");
        assert!((settled - exact).abs() < 1e-12);
    }
}

#[test]
fn forward_start_uses_only_the_observed_window_and_discrete_mean_correction() {
    use finstack_quant_core::dates::Tenor;
    use finstack_quant_core::market_data::surfaces::{VolInterpolationMode, VolSurface};
    let as_of = date!(2025 - 01 - 06);
    let mut swap = FxVarianceSwap::example().expect("example");
    swap.start_date = date!(2026 - 01 - 06);
    swap.maturity = date!(2027 - 01 - 06);
    swap.observation_frequency = Tenor::monthly();
    // Joint TARGET/Fed following schedule, ACT/365F. Each row gives
    // expiry and Black vol for 1% instantaneous variance in year one
    // followed by 17% in year two, calculated offline.
    let (times, vols): (Vec<_>, Vec<_>) = [
        (1.0, 0.1),
        (1.084_931_506_849_315, 0.150_084_151_479_270_2),
        (1.161_643_835_616_438_2, 0.179_622_245_124_027_47),
        (1.249_315_068_493_150_7, 0.204_767_733_203_753_35),
        (1.328_767_123_287_671_2, 0.222_682_798_765_372_5),
        (1.419_178_082_191_780_8, 0.239_287_875_285_579_93),
        (1.495_890_410_958_904_2, 0.251_078_260_787_932_5),
        (1.580_821_917_808_219_2, 0.262_272_431_686_742_36),
        (1.671_232_876_712_328_8, 0.272_511_091_667_783_7),
        (1.747_945_205_479_452, 0.280_114_172_871_099_46),
        (1.832_876_712_328_767, 0.287_585_692_694_804_2),
        (1.917_808_219_178_082, 0.294_230_230_553_266_86),
        (2.0, 0.3),
    ]
    .into_iter()
    .unzip();
    let strikes: Vec<_> = (1..=800).map(|i| f64::from(i) * 0.005).collect();
    let mut surface = VolSurface::builder("EURUSD-VOL")
        .expiries(&times)
        .secondary_values(&strikes)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol);
    for vol in vols {
        surface = surface.row(&vec![vol; strikes.len()]);
    }
    let market = zero_rate_market(as_of, 0.1).insert_surface(surface.build().expect("surface"));
    // Sum of the twelve lognormal second moments, allowing strip quadrature error.
    let expected = 0.170_604_085_381_872_8;
    let actual = expected_variance(&swap, &market, as_of).expect("forward variance");
    assert!(
        (actual - expected).abs() < 0.00005,
        "{actual} vs {expected}"
    );
    let mut earlier = swap;
    earlier.start_date = as_of;
    let earlier_value = expected_variance(&earlier, &market, as_of).expect("earlier start");
    assert!(actual > earlier_value + 0.04);
}

#[test]
fn fx_variance_vega_reprices_the_same_sample_normalized_model() {
    use crate::fx_variance_swap::metrics::VegaCalculator;
    use finstack_quant_core::dates::Tenor;
    use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
    let as_of = date!(2025 - 01 - 06);
    let mut swap = FxVarianceSwap::example().expect("example");
    swap.start_date = date!(2026 - 01 - 06);
    swap.maturity = date!(2027 - 01 - 06);
    swap.observation_frequency = Tenor::monthly();
    let market = zero_rate_market(as_of, 0.2);
    // USD per vol point from offline QuantLib Black strips at 19% and 21%
    // on each monthly boundary. Micro-dollar tolerance for summation error.
    let expected = 4_006.705_617_454_253_6;
    let base = swap.value(&market, as_of).expect("base");
    let mut context = MetricContext::new(
        Arc::new(swap),
        Arc::new(market),
        as_of,
        base,
        MetricContext::default_config(),
    );
    let actual = VegaCalculator.calculate(&mut context).expect("vega");
    assert!((actual - expected).abs() < 1e-6);
}

#[test]
fn negative_forward_variation_is_rejected() {
    use finstack_quant_core::dates::Tenor;
    use finstack_quant_core::market_data::surfaces::{VolInterpolationMode, VolSurface};
    let as_of = date!(2025 - 01 - 06);
    let mut swap = FxVarianceSwap::example().expect("example");
    swap.start_date = date!(2026 - 01 - 06);
    swap.maturity = date!(2027 - 01 - 06);
    swap.observation_frequency = Tenor::annual();
    let strikes: Vec<_> = (1..=400).map(|i| f64::from(i) * 0.01).collect();
    let high = vec![0.4; strikes.len()];
    let low = vec![0.1; strikes.len()];
    let surface = VolSurface::builder("EURUSD-VOL")
        .expiries(&[1.0, 2.0])
        .secondary_values(&strikes)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&high)
        .row(&low)
        .build()
        .expect("surface");
    let market = zero_rate_market(as_of, 0.1).insert_surface(surface);
    assert!(
        expected_variance(&swap, &market, as_of)
            .expect_err("calendar arbitrage")
            .to_string()
            .contains("negative forward variation")
    );
}

#[test]
fn ohlc_forecast_is_explicitly_unsupported_but_single_bar_realization_works() {
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    use finstack_quant_core::math::stats::RealizedVarMethod;
    let as_of = date!(2025 - 01 - 06);
    let mut swap = FxVarianceSwap::example().expect("example");
    swap.start_date = as_of;
    swap.maturity = date!(2025 - 01 - 08);
    swap.realized_var_method = RealizedVarMethod::Parkinson;
    swap.open_series_id = Some("OPEN".into());
    swap.high_series_id = Some("HIGH".into());
    swap.low_series_id = Some("LOW".into());
    let mut market = zero_rate_market(as_of, 0.2);
    for (name, value) in [
        ("OPEN", 1.0),
        ("HIGH", 1.01),
        ("LOW", 0.99),
        ("EURUSD", 1.0),
    ] {
        market = market.insert_series(
            ScalarTimeSeries::new(
                name,
                vec![(as_of, value)],
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .expect("series"),
        );
    }
    let realized = partial_realized_variance(&swap, &market, as_of).expect("single bar");
    let exact = 0.036_358_338_943_904_61; // Parkinson variance, one bar annualized at 252
    assert!((realized - exact).abs() < 1e-12);
    assert!(
        expected_variance(&swap, &market, as_of)
            .expect_err("no OHLC model")
            .to_string()
            .contains("estimator-specific")
    );
}

#[test]
fn realized_fraction_uses_each_estimators_sample_count() {
    use finstack_quant_core::math::stats::RealizedVarMethod;
    let mut swap = FxVarianceSwap::example().expect("example");
    swap.start_date = date!(2025 - 01 - 06);
    swap.maturity = date!(2025 - 01 - 13);
    let dates = observation_dates(&swap).expect("six business dates");
    assert_eq!(dates.len(), 6);
    for method in [
        RealizedVarMethod::CloseToClose,
        RealizedVarMethod::YangZhang,
        RealizedVarMethod::Parkinson,
        RealizedVarMethod::GarmanKlass,
        RealizedVarMethod::RogersSatchell,
    ] {
        swap.realized_var_method = method;
        let expected_fractions = match method {
            RealizedVarMethod::CloseToClose => [0.0, 0.2, 0.4, 0.6, 0.8, 1.0],
            _ => [
                0.166_666_666_666_666_66,
                0.333_333_333_333_333_3,
                0.5,
                0.666_666_666_666_666_6,
                0.833_333_333_333_333_4,
                1.0,
            ],
        };
        for (&date, expected) in dates.iter().zip(expected_fractions) {
            let actual = realized_fraction_by_observations(&swap, date).expect("fraction");
            assert!(
                (actual - expected).abs() < 1e-12,
                "{method:?}: {actual} vs {expected}"
            );
        }
    }
}

#[test]
fn unfinished_return_includes_the_move_since_the_last_fixing() {
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    let as_of = date!(2025 - 01 - 12);
    let mut swap = FxVarianceSwap::example().expect("example");
    swap.start_date = date!(2025 - 01 - 08);
    swap.maturity = date!(2025 - 01 - 13);
    let dates = observation_dates(&swap).expect("dates");
    let observations = dates
        .iter()
        .copied()
        .filter(|&date| date <= as_of)
        .map(|date| (date, 1.0))
        .collect();
    let provider = SimpleFxProvider::new();
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.02)])
        .expect("spot");
    let market = zero_rate_market(as_of, 0.2)
        .insert_fx(FxMatrix::new(Arc::new(provider), None))
        .insert_series(
            ScalarTimeSeries::new(
                "EURUSD",
                observations,
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .expect("series"),
        );
    let q = cumulative_variation(&swap, &market, as_of, swap.maturity).expect("future variation");
    // Offline QuantLib 1.43 one-day Black strip on 0.01 strike spacing.
    // Three contractual returns, final interval includes the 2% partial move.
    assert!((q - 0.000_125_608_058_896_054).abs() < 1e-12);
    let expected = 0.043_282_569_245_819_93;
    let actual = expected_variance(&swap, &market, as_of).expect("variance");
    assert!((actual - expected).abs() < 1e-12);
    let without_partial_move = 0.010_551_408_272_342_187;
    assert!((actual - without_partial_move).abs() > 0.01);
}

#[test]
fn fully_observed_ohlc_settlement_preserves_estimator_definitions() {
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    use finstack_quant_core::math::stats::RealizedVarMethod;
    let mut swap = FxVarianceSwap::example().expect("example");
    swap.start_date = date!(2025 - 01 - 06);
    swap.maturity = date!(2025 - 01 - 09);
    swap.open_series_id = Some("OPEN".into());
    swap.high_series_id = Some("HIGH".into());
    swap.low_series_id = Some("LOW".into());
    let dates = observation_dates(&swap).expect("four bars");
    assert_eq!(dates.len(), 4);
    let mut market = zero_rate_market(swap.start_date, 0.2);
    for (id, first, later) in [
        ("OPEN", 1.0, 1.0),
        ("EURUSD", 1.0, 1.0),
        ("HIGH", 1.2, 1.01),
        ("LOW", 0.8, 0.99),
    ] {
        let mut observations: Vec<_> = dates
            .iter()
            .enumerate()
            .map(|(i, &date)| (date, if i == 0 { first } else { later }))
            .collect();
        if id == "EURUSD" {
            observations.insert(0, (date!(2025 - 01 - 03), 1.0));
        }
        market = market.insert_series(
            ScalarTimeSeries::new(
                id,
                observations,
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .expect("series"),
        );
    }
    // Four-bar analytical estimates, annualized at 252, and USD settlement
    // for EUR/USD variance received at 0.04 on USD 1m. Yang-Zhang also
    // uses the Friday close. Tolerances allow only numerical roundoff.
    for (method, expected, settlement) in [
        (
            RealizedVarMethod::Parkinson,
            3.762_883_420_815_407,
            3_722_883.420_815_407,
        ),
        (
            RealizedVarMethod::GarmanKlass,
            5.216_464_067_827_923,
            5_176_464.067_827_923,
        ),
        (
            RealizedVarMethod::RogersSatchell,
            5.268_957_722_875_704,
            5_228_957.722_875_704,
        ),
        (
            RealizedVarMethod::YangZhang,
            4.673_133_235_366_478,
            4_633_133.235_366_479,
        ),
    ] {
        swap.realized_var_method = method;
        swap.previous_close_date =
            (method == RealizedVarMethod::YangZhang).then_some(date!(2025 - 01 - 03));
        let actual = expected_variance(&swap, &market, swap.maturity).expect("settlement variance");
        assert!(
            (actual - expected).abs() < 1e-12,
            "{method:?}: {actual} vs {expected}"
        );
        let pv = swap
            .value(&market, swap.maturity)
            .expect("settlement PV")
            .amount();
        assert!((pv - settlement).abs() < 1e-7);
    }
}

#[test]
fn fx_variance_swap_pricer_compute_pv_matches_instrument_value() {
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    let swap = FxVarianceSwap::example().expect("example");
    let as_of = date!(2025 - 01 - 02);
    let observations = observation_dates(&swap)
        .expect("observation schedule")
        .into_iter()
        .map(|date| (date, 1.10))
        .collect();
    let series = ScalarTimeSeries::new(
        "EURUSD",
        observations,
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("series");
    let market = build_market(as_of).insert_series(series);

    let via_pricer = compute_pv(&swap, &market, as_of).expect("pricer pv");
    let via_instrument = swap.value(&market, as_of).expect("instrument pv");

    assert_eq!(via_pricer, via_instrument);
}

#[test]
fn multi_day_tenor_steps_in_business_observations() {
    use finstack_quant_core::dates::{Tenor, TenorUnit};

    let mut swap = FxVarianceSwap::example().expect("example");
    swap.start_date = date!(2025 - 01 - 03); // Friday
    swap.maturity = date!(2025 - 01 - 15);
    swap.observation_frequency = Tenor::new(2, TenorUnit::Days).expect("valid tenor fixture");

    let dates = observation_dates(&swap).expect("observation schedule");
    assert_eq!(annualization_factor(&swap), 126.0);
    assert_eq!(dates[0], date!(2025 - 01 - 03));
    assert_eq!(dates[1], date!(2025 - 01 - 07));
    assert!(
        dates
            .iter()
            .all(|d| !matches!(d.weekday(), time::Weekday::Saturday | time::Weekday::Sunday))
    );

    swap.observation_frequency = Tenor::new(2, TenorUnit::Weeks).expect("valid tenor fixture");
    assert_eq!(annualization_factor(&swap), 26.0);
}

/// The full sample denominator is identical before and at settlement;
/// calendar-time weights do not change already fixed return contributions.
#[test]
fn fx_seasoned_mtm_uses_contractual_sample_normalization() {
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    use finstack_quant_core::market_data::surfaces::{VolInterpolationMode, VolSurface};
    use finstack_quant_core::math::stats::RealizedVarMethod;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_valuations_core::instruments::PayReceive;

    let start = date!(2025 - 01 - 06); // Monday
    let maturity = date!(2025 - 06 - 30); // Monday
    let as_of = date!(2025 - 06 - 27); // Friday, near maturity

    let swap = FxVarianceSwap::builder()
        .id(InstrumentId::new("FXVAR-SEASONED"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .spot_id("EURUSD".into())
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .strike_variance(0.04)
        .start_date(start)
        .maturity(maturity)
        .observation_frequency(Tenor::daily())
        .base_calendar_id("TARGET2".into())
        .quote_calendar_id("USNY".into())
        .realized_var_method(RealizedVarMethod::CloseToClose)
        .side(PayReceive::Receive)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
        .vol_surface_id(CurveId::new("EURUSD-VOL"))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("seasoned fx swap");

    let count_w = realized_fraction_by_observations(&swap, as_of).expect("observation fraction");
    // 117 of 118 joint-calendar returns have fixed.
    assert!((count_w - 0.991_525_423_728_813_6).abs() < 1e-12);

    // Close series over every past observation date with a non-trivial
    // return path so realized variance != forward variance.
    let past: Vec<Date> = observation_dates(&swap)
        .expect("observation schedule")
        .into_iter()
        .filter(|&d| d <= as_of)
        .collect();
    let obs: Vec<(Date, f64)> = past
        .iter()
        .enumerate()
        .map(|(i, &d)| (d, [1.0978, 1.10, 1.1022][i % 3]))
        .collect();
    let series = ScalarTimeSeries::new(
        "EURUSD",
        obs,
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("series");
    let surface = VolSurface::builder("EURUSD-VOL")
        .expiries(&[1.0])
        .secondary_values(&[0.9, 1.1, 1.3])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.12, 0.10, 0.12])
        .build()
        .expect("surface");
    let market = build_market(as_of)
        .insert_series(series)
        .insert_surface(surface);

    let pv = compute_pv(&swap, &market, as_of).expect("seasoned fx pv");

    // Offline QuantLib 1.43 Black strip over the last three calendar days,
    // annualized over all 118 returns. Calendar weighting would give
    // USD -32,317.83. Allow one micro-dollar for numerical integration error.
    assert!(
        (pv.amount() + 35_178.187_037_487_86).abs() < 1e-6,
        "seasoned FX PV {pv:?}"
    );
}

/// Replication must use the forward from valuation date to maturity.
/// Non-flat curves with a stale base date distinguish the curve clock
/// from the remaining option life.
#[test]
fn fx_variance_swap_forward_recovery_is_date_based() {
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::surfaces::{VolInterpolationMode, VolSurface};
    use finstack_quant_core::math::stats::RealizedVarMethod;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_valuations_core::instruments::PayReceive;

    // Reversing the domestic and foreign rate slopes makes the smile
    // replication sensitive to the interval used for discounting.
    let curve_base = date!(2025 - 01 - 02);
    let as_of = date!(2025 - 07 - 01);
    let start = date!(2025 - 07 - 02);
    let maturity = date!(2026 - 01 - 02);

    // ACT/365F discount pillars for 10% then 0% continuous domestic
    // interest, with the opposite pattern on the foreign curve.
    let t_near = 0.4932;
    let t_mat = 1.0;
    let df_near_dom = 0.9518764804834754;
    let df_mat_dom = df_near_dom;
    let df_near_for = 1.0;
    let df_mat_for = 0.9505828083664555;

    let usd_curve = DiscountCurve::builder("USD-OIS")
        .base_date(curve_base)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (t_near, df_near_dom), (t_mat, df_mat_dom)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("usd curve");
    let eur_curve = DiscountCurve::builder("EUR-OIS")
        .base_date(curve_base)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (t_near, df_near_for), (t_mat, df_mat_for)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("eur curve");
    let provider = SimpleFxProvider::new();
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
        .expect("valid rate");
    // Dense wings support Carr-Madan replication while preserving a strong slope.
    let surface = VolSurface::builder("EURUSD-VOL")
        .expiries(&[1.0])
        .secondary_values(&[0.80, 0.90, 1.00, 1.10, 1.20, 1.30])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.34, 0.30, 0.24, 0.18, 0.10, 0.05])
        .build()
        .expect("surface");
    let market = MarketContext::new()
        .insert(usd_curve)
        .expect("insert market curve")
        .insert(eur_curve)
        .expect("insert market curve")
        .insert_fx(FxMatrix::new(Arc::new(provider), None))
        .insert_surface(surface);

    let swap = FxVarianceSwap::builder()
        .id(InstrumentId::new("FXVAR-FWD-W39"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .spot_id("EURUSD".into())
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .strike_variance(0.04)
        .start_date(start)
        .maturity(maturity)
        .observation_frequency(Tenor::daily())
        .base_calendar_id("TARGET2".into())
        .quote_calendar_id("USNY".into())
        .realized_var_method(RealizedVarMethod::CloseToClose)
        .side(PayReceive::Receive)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
        .vol_surface_id(CurveId::new("EURUSD-VOL"))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("pre-start fx swap");

    // Independent Hagan-West curves give a forward of 1.04564116009554.
    // QuantLib 1.43 Black premiums on the six strikes, with the exact log
    // anchor and 64 trapezoids per 3x flat wing, give annualized variance.
    // The tolerance covers quadrature arithmetic, well below the axis error.
    let actual =
        replicated_variance_to(&swap, &market, as_of, maturity).expect("smile replication");
    assert!(
        (actual - 0.062_143_187_809_342_8).abs() < 1e-10,
        "date-based variance {actual}"
    );
}

/// Item 4 regression: the terminal PV discount must be date-based. When the
/// discount curve's `base_date` precedes `as_of`, `dom.df(yf(as_of, mat))`
/// reads the curve at the wrong point on its time axis; the correct factor
/// is `dom.df_between_dates(as_of, maturity)`.
#[test]
fn fx_variance_swap_terminal_discount_is_date_based() {
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::surfaces::{VolInterpolationMode, VolSurface};
    use finstack_quant_core::math::stats::RealizedVarMethod;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_valuations_core::instruments::PayReceive;

    // Curve base date is well before the valuation date (a stale-but-valid
    // curve). `df(t)` is anchored at base_date, so feeding it
    // `yf(as_of, maturity)` mis-discounts.
    let curve_base = date!(2025 - 01 - 02);
    let as_of = date!(2025 - 07 - 01);
    let start = date!(2025 - 07 - 02);
    let maturity = date!(2026 - 01 - 02);

    let usd_curve = DiscountCurve::builder("USD-OIS")
        .base_date(curve_base)
        .day_count(DayCount::Act360)
        .knots([(0.0, 1.0), (2.0, 0.941_764_533_584_248_7)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("usd curve");
    let eur_curve = DiscountCurve::builder("EUR-OIS")
        .base_date(curve_base)
        .day_count(DayCount::Act360)
        .knots([(0.0, 1.0), (2.0, 0.980_198_673_306_755_3)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("eur curve");
    let provider = SimpleFxProvider::new();
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
        .expect("valid rate");
    let surface = VolSurface::builder("EURUSD-VOL")
        .expiries(&[1.0])
        .secondary_values(&[0.9, 1.1, 1.3])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.12, 0.10, 0.12])
        .build()
        .expect("surface");
    let market = MarketContext::new()
        .insert(usd_curve)
        .expect("insert market curve")
        .insert(eur_curve)
        .expect("insert market curve")
        .insert_fx(FxMatrix::new(Arc::new(provider), None))
        .insert_surface(surface);

    let swap = FxVarianceSwap::builder()
        .id(InstrumentId::new("FXVAR-DISC"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .spot_id("EURUSD".into())
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .strike_variance(0.04)
        .start_date(start)
        .maturity(maturity)
        .observation_frequency(Tenor::daily())
        .base_calendar_id("TARGET2".into())
        .quote_calendar_id("USNY".into())
        .realized_var_method(RealizedVarMethod::CloseToClose)
        .side(PayReceive::Receive)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
        .vol_surface_id(CurveId::new("EURUSD-VOL"))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("pre-start fx swap");

    let pv = compute_pv(&swap, &market, as_of).expect("pre-start pv");

    // Offline QuantLib 1.43 Black premiums with ACT/360 carry and ACT/365F
    // vol time on 124 joint-calendar returns. Discount over 185 ACT/360
    // days. The micro-dollar tolerance excludes a curve-axis mismatch.
    let forward = remaining_forward_variance(&swap, &market, as_of).expect("forward");
    assert!(
        (forward - 0.020_129_788_714_772_168).abs() < 1e-12,
        "forward variance {forward}"
    );
    assert!(
        (pv.amount() + 19_566.228_085_784_493).abs() < 1e-6,
        "terminal FX PV {pv:?}"
    );
}

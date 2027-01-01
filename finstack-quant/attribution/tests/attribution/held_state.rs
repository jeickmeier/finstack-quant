//! State held at the horizon, and moves a method cannot measure (review
//! 2026-12-22, M2 to M6).
//!
//! Levels observed inside the window are not carry, a Taylor volatility bump
//! follows the quote's own unit, and a metrics-based result that leaves a
//! moved source out says so.

use super::window_settlement::{every_method, flat_vol, price, usd};
use finstack_quant_attribution::{
    AttributionMethod, AttributionRequest, PnlAttribution, TaylorAttributionConfig, attribute_pnl,
    default_waterfall_order,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, VolatilityClock};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    MarketScalar, ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::surfaces::{
    FxDeltaVolSurface, FxDeltaVolSurfaceParams, SabrParameterData, VolCube, VolQuoteType,
};
use finstack_quant_core::market_data::term_structures::{
    DiscountCurve, HazardCurve, PriceCurve, PriceCurveKind,
};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{CurrencyPair, FxMatrix, SimpleFxProvider};
use finstack_quant_core::types::Rate;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::commodity::commodity_spot_option::CommoditySpotOption;
use finstack_quant_valuations::instruments::equity::equity_option::EquityOption;
use finstack_quant_valuations::instruments::equity::variance_swap::VarianceSwap;
use finstack_quant_valuations::instruments::exotics::asian_option::AsianOption;
use finstack_quant_valuations::instruments::fixed_income::BondConvention;
use finstack_quant_valuations::instruments::fx::fx_barrier_option::FxBarrierOption;
use finstack_quant_valuations::instruments::fx::fx_digital_option::FxDigitalOption;
use finstack_quant_valuations::instruments::fx::fx_option::FxOption;
use finstack_quant_valuations::instruments::fx::fx_touch_option::FxTouchOption;
use finstack_quant_valuations::instruments::fx::fx_variance_swap::FxVarianceSwap;
use finstack_quant_valuations::instruments::fx::ndf::Ndf;
use finstack_quant_valuations::instruments::pricing::variance_observations::{
    VariancePayment, VariancePublication,
};
use finstack_quant_valuations::instruments::rates::VolatilityModel;
use finstack_quant_valuations::instruments::rates::swaption::Swaption;
use finstack_quant_valuations::metrics::MetricId;
use std::sync::Arc;
use time::macros::date;

fn attribute(
    method: &AttributionMethod,
    instrument: &Arc<dyn Instrument>,
    (opening, closing): (&MarketContext, &MarketContext),
    (t0, t1): (Date, Date),
    strict_validation: bool,
) -> finstack_quant_core::Result<PnlAttribution> {
    let config = FinstackConfig::default();
    let request = AttributionRequest {
        strict_validation,
        ..AttributionRequest::new(instrument, opening, closing, t0, t1, &config)
    };
    attribute_pnl(method, &request)
}

fn repricing_methods() -> [AttributionMethod; 3] {
    [
        AttributionMethod::Parallel,
        AttributionMethod::Waterfall(default_waterfall_order()),
        AttributionMethod::Taylor(TaylorAttributionConfig::default()),
    ]
}

fn eurusd(as_of: Date, spot: f64) -> MarketContext {
    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, spot)])
        .unwrap();
    usd(as_of)
        .insert(DiscountCurve::flat("EUR-OIS", as_of, 0.02, DayCount::Act365F).unwrap())
        .unwrap()
        .insert_fx(FxMatrix::new(provider, None))
}

fn clock(as_of: Date) -> VolatilityClock {
    VolatilityClock::new(as_of, DayCount::Act365F, Default::default()).unwrap()
}

/// An Asian call struck at 100 on 1,000 units fixes at 108 inside the window,
/// against an opening spot of 100.
///
/// Holding the opening market, the fixing is 100, and an independent
/// simulation of the remaining average gives a carry of -61.0 with a standard
/// error of 1.7. Using the 108 fixing instead gives +712.3, which is what the
/// carry reported before.
#[test]
fn a_fixing_inside_the_window_is_not_carry() {
    let (t0, t1) = (date!(2024 - 02 - 28), date!(2024 - 03 - 01));
    let market = |as_of: Date, spot: f64| {
        usd(as_of)
            .insert_surface(flat_vol(
                "SPX-VOL",
                as_of,
                0.2,
                &[50.0, 100.0, 150.0],
                VolQuoteType::BlackLognormal,
            ))
            .insert_price("SPX-SPOT", price(spot))
    };
    let mut option = AsianOption::example().unwrap();
    option.strike = 100.0;
    option.quantity = 1_000.0;
    option.div_yield_id = None;
    option.past_fixings = vec![
        (date!(2024 - 01 - 31), 101.0),
        (date!(2024 - 02 - 29), 108.0),
    ];
    let option: Arc<dyn Instrument> = Arc::new(option);
    for method in every_method() {
        let pnl = attribute(
            &method,
            &option,
            (&market(t0, 100.0), &market(t1, 110.0)),
            (t0, t1),
            true,
        )
        .unwrap();
        assert!(
            (pnl.carry.amount() + 61.0).abs() <= 5.2,
            "{method:?}: carry {} is outside three standard errors",
            pnl.carry
        );
        assert_eq!(pnl.rates_curves_pnl.amount(), 0.0, "{method:?}");
    }
}

/// `AttributionSpec::execute` with `rounding_scale: Some(...)` reuses the
/// opening rounding probe as `prepared_endpoints.0`, so it must restate the
/// contract at `as_of_t0` instead of leaking `(t0, t1]` observations.
#[test]
fn spec_execute_with_rounding_scale_restates_opening_asian_option() {
    use finstack_quant_attribution::{
        AttributionInputs, AttributionMethod, AttributionOptions, AttributionSpec,
    };
    use finstack_quant_core::market_data::context::MarketContextState;
    use finstack_quant_valuations::instruments::json_loader::InstrumentJson;

    let (t0, t1) = (date!(2024 - 02 - 28), date!(2024 - 03 - 01));
    let market = |as_of: Date, spot: f64| {
        usd(as_of)
            .insert_surface(flat_vol(
                "SPX-VOL",
                as_of,
                0.2,
                &[50.0, 100.0, 150.0],
                VolQuoteType::BlackLognormal,
            ))
            .insert_price("SPX-SPOT", price(spot))
    };
    let mut option = AsianOption::example().unwrap();
    option.strike = 100.0;
    option.quantity = 1_000.0;
    option.div_yield_id = None;
    option.past_fixings = vec![
        (date!(2024 - 01 - 31), 101.0),
        (date!(2024 - 02 - 29), 108.0),
    ];
    let market_t0: MarketContextState =
        serde_json::from_value(serde_json::to_value(market(t0, 100.0)).unwrap()).unwrap();
    let market_t1: MarketContextState =
        serde_json::from_value(serde_json::to_value(market(t1, 110.0)).unwrap()).unwrap();
    let spec = AttributionSpec {
        instrument: InstrumentJson::AsianOption(option),
        inputs: AttributionInputs {
            market_t0,
            market_t1,
            options: AttributionOptions {
                rounding_scale: Some(2),
                ..AttributionOptions::new(t0, t1, AttributionMethod::Parallel)
            },
        },
    };
    let result = spec
        .execute()
        .expect("spec execute with rounding_scale must restate opening AsianOption at t0");
    assert!(
        (result.attribution.carry.amount() + 61.0).abs() <= 5.2,
        "carry {} is outside three standard errors",
        result.attribution.carry
    );
    assert_eq!(result.attribution.rates_curves_pnl.amount(), 0.0);
}

/// Three closes of 1.10, 1.11 and 1.12, stamped as the official release.
fn closes(id: &str, through: Date, scale: f64) -> ScalarTimeSeries {
    let rows = [
        (date!(2025 - 01 - 06), 1.10 * scale),
        (date!(2025 - 01 - 07), 1.11 * scale),
        (date!(2025 - 01 - 08), 1.12 * scale),
    ];
    ScalarTimeSeries::new(
        id,
        rows.into_iter().filter(|(on, _)| *on <= through).collect(),
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .unwrap()
    .with_authority(VariancePublication::released(through).authority())
    .unwrap()
}

/// Strikes from 0.2 to 3 times `spot`.
fn strike_strip(spot: f64) -> Vec<f64> {
    (4..=60).map(|step| spot * 0.05 * f64::from(step)).collect()
}

/// A 1m receive-variance claim struck at 0.01 with 126 samples a year.
///
/// The returns ln(1.11/1.10) and ln(1.12/1.11) give an annualized variance of
/// 0.0102272035, so the swap pays 227.2035444258 on 10 January. The window
/// opens after the first return and closes after the payment.
#[test]
fn a_variance_swap_paid_inside_the_window_is_in_total_pnl() {
    let (t0, last, paid, t1) = (
        date!(2025 - 01 - 07),
        date!(2025 - 01 - 08),
        date!(2025 - 01 - 10),
        date!(2025 - 01 - 13),
    );
    let mut equity = VarianceSwap::example().unwrap();
    equity.start_date = date!(2025 - 01 - 06);
    equity.maturity = last;
    equity.settlement_date = paid;
    equity.publication = VariancePublication::released(t1);
    equity.payment = VariancePayment::Discharged { date: paid };
    equity.strike_variance = 0.01;
    equity.trading_days_per_year = 126.0;
    equity.div_yield_id = None;
    equity.close_series_id = Some("SPX-CLOSE".into());
    let equity_market = |as_of: Date, spot: f64| {
        usd(as_of)
            .insert_price("SPX", price(spot))
            .insert_surface(flat_vol(
                "SPX-VOL",
                as_of,
                0.1,
                &strike_strip(111.0),
                VolQuoteType::BlackLognormal,
            ))
            .insert_series(closes("SPX-CLOSE", as_of, 100.0))
    };

    let mut fx = FxVarianceSwap::example().unwrap();
    fx.start_date = date!(2025 - 01 - 06);
    fx.maturity = last;
    fx.settlement_date = paid;
    fx.publication = VariancePublication::released(t1);
    fx.payment = VariancePayment::Discharged { date: paid };
    fx.strike_variance = 0.01;
    fx.trading_days_per_year = 126.0;
    let fx_market = |as_of: Date, spot: f64| {
        eurusd(as_of, spot)
            .insert_surface(flat_vol(
                "EURUSD-VOL",
                as_of,
                0.1,
                &strike_strip(1.11),
                VolQuoteType::BlackLognormal,
            ))
            .insert_series(closes("EURUSD", as_of, 1.0))
    };

    let cases: [(&str, Arc<dyn Instrument>, MarketContext, MarketContext); 2] = [
        (
            "equity",
            Arc::new(equity),
            equity_market(t0, 111.0),
            equity_market(t1, 112.0),
        ),
        ("fx", Arc::new(fx), fx_market(t0, 1.11), fx_market(t1, 1.12)),
    ];
    for (label, swap, opening, closing) in &cases {
        for method in every_method() {
            let pnl = attribute(&method, swap, (opening, closing), (t0, t1), false)
                .unwrap_or_else(|error| panic!("{label} {method:?}: {error}"));
            assert_eq!(pnl.pv_t1.unwrap().amount(), 0.0, "{label} {method:?}");
            let cash = pnl.total_pnl.amount() + pnl.pv_t0.unwrap().amount();
            assert!(
                (cash - 227.203_544_425_8).abs() < 1e-6,
                "{label} {method:?}: cash {cash}"
            );
            assert!(
                pnl.rates_curves_pnl.amount().abs() < 1e-9,
                "{label} {method:?}: rates did not move, got {}",
                pnl.rates_curves_pnl
            );
        }
    }
}

/// FX exotics on a volatility surface that carries its own expiry clock.
/// Only the spot moves, so carry and FX explain the whole day.
#[test]
fn fx_exotics_with_a_clocked_surface_attribute_the_spot_move() {
    let (t0, t1) = (date!(2025 - 03 - 13), date!(2025 - 03 - 14));
    let expiry = date!(2025 - 12 - 19);
    let market = |as_of: Date, spot: f64| {
        eurusd(as_of, spot).insert_surface(flat_vol(
            "EURUSD-VOL",
            as_of,
            0.1,
            &[0.8, 1.1, 1.4],
            VolQuoteType::BlackLognormal,
        ))
    };
    let mut digital = FxDigitalOption::example().unwrap();
    digital.expiry = expiry;
    let mut touch = FxTouchOption::example().unwrap();
    touch.expiry = expiry;
    touch.payment_date = expiry;
    touch.barrier_observation = Some(
        finstack_quant_valuations::instruments::fx::fx_barrier_option::FxBarrierObservation::not_breached(
            t1,
            "WM/Refinitiv",
            "4pm London",
        ),
    );
    let mut barrier = FxBarrierOption::example().unwrap();
    barrier.expiry = expiry;
    barrier.payment_date = expiry;
    barrier.barrier_observation = Some(
        finstack_quant_valuations::instruments::fx::fx_barrier_option::FxBarrierObservation::not_breached(
            t1,
            "WM/Refinitiv",
            "4pm London",
        ),
    );
    barrier.fx_spot_id = None;
    let cases: [Arc<dyn Instrument>; 3] = [Arc::new(digital), Arc::new(touch), Arc::new(barrier)];
    for instrument in &cases {
        for method in repricing_methods() {
            let pnl = attribute(
                &method,
                instrument,
                (&market(t0, 1.10), &market(t1, 1.11)),
                (t0, t1),
                true,
            )
            .unwrap_or_else(|error| panic!("{} {method:?}: {error}", instrument.id()));
            let label = format!("{} {method:?}", instrument.id());
            assert!(pnl.fx_pnl.amount().abs() > 1.0, "{label}: no FX P&L");
            for (name, line) in [
                ("rates", &pnl.rates_curves_pnl),
                ("volatility", &pnl.vol_pnl),
                ("residual", &pnl.residual),
            ] {
                assert!(line.amount().abs() < 1e-6, "{label}: {name} {line}");
            }
        }
    }
}

/// A five-year semiannual bond issued at par and held for 90 of 181 days.
///
/// With the Street yield equal to the coupon `c` and no market move, the
/// pull to par is `(1 + c/2)^(90/181) - 1 - (c/2)(90/181)` of face, whatever
/// part of the coupon pays for credit. The three coupons are the par rates of
/// a 4% curve with hazard rates of 0, 3.33% and 8.33% at 40% recovery. Before
/// the fix the risky bonds reported about +2,900 and +4,800.
#[test]
fn a_par_bond_does_not_pull_to_par_because_of_its_credit_spread() {
    let (t0, t1) = (date!(2025 - 01 - 15), date!(2025 - 04 - 15));
    for (coupon, hazard, expected) in [
        (0.040_423_992_6, None, -50.553_484),
        (0.061_144_384_2, Some(0.1 / 3.0), -115.073_162),
        (0.092_875_490_3, Some(0.25 / 3.0), -263.456_082),
    ] {
        let mut bond = {
    let __issue = t0;
    let __maturity = date!(2030 - 01 - 15);
    let __conv: finstack_quant_valuations::instruments::fixed_income::BondConvention = BondConvention::UsTreasury;
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(coupon).unwrap();
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: __conv.frequency(),
                day_count: __conv.day_count(),
                business_day_convention: __conv.business_day_convention(),
                calendar_id: Some(__conv.calendar_id().unwrap_or(finstack_quant_core::dates::WEEKENDS_ONLY_ID).into()),
                stub: __conv.stub_convention(),
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("PAR".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(__conv.quote_compounding())
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: __conv.settlement_days(),
                settlement_calendar_id: match __conv {
                    finstack_quant_valuations::instruments::fixed_income::BondConvention::UsTreasury | finstack_quant_valuations::instruments::fixed_income::BondConvention::UsAgency => Some("ficc_gsd".into()),
                    _ => None,
                },
                ex_coupon_days: __conv.ex_coupon_days().unwrap_or(0),
                ex_coupon_after_record: __conv == finstack_quant_valuations::instruments::fixed_income::BondConvention::UkGilt,
                ex_coupon_calendar_id: __conv.calendar_id().map(Into::into),
            })
            .build()
    })
}
        .unwrap();
        bond.settlement_convention = Some(
            finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: None,
            },
        );
        bond.credit_curve_id = hazard.map(|_| "ISSUER".into());
        let bond: Arc<dyn Instrument> = Arc::new(bond);
        let market = |as_of: Date| {
            let rates = usd(as_of);
            match hazard {
                Some(level) => rates
                    .insert(
                        HazardCurve::flat("ISSUER", as_of, level, 0.4, DayCount::Act365F).unwrap(),
                    )
                    .unwrap(),
                None => rates,
            }
        };
        let pnl = attribute(
            &AttributionMethod::Parallel,
            &bond,
            (&market(t0), &market(t1)),
            (t0, t1),
            true,
        )
        .unwrap();
        let pull = pnl.carry_detail.unwrap().pull_to_par.unwrap().amount();
        assert!(
            (pull - expected).abs() < 1e-3,
            "coupon {coupon}: pull to par {pull} vs {expected}"
        );
    }
}

fn payer_swaption(vol_model: VolatilityModel) -> Arc<dyn Instrument> {
    let mut swaption = Swaption::example().unwrap();
    swaption.vol_model = vol_model;
    Arc::new(swaption)
}

/// A 1Y into 5Y payer swaption on a normal volatility that rises 5 bp.
///
/// The Bachelier vega written from the contract terms gives 7,111.55,
/// 8,444.75 and 9,188.09 for the 5 bp at 80, 101 and 120 bp. The default bump
/// used to be 100 bp for every quote type, which failed below 100 bp and lost
/// a fifth of the vega above it.
#[test]
fn taylor_bumps_a_normal_volatility_in_its_own_unit() {
    let (t0, t1) = (date!(2025 - 03 - 13), date!(2025 - 03 - 14));
    let swaption = payer_swaption(VolatilityModel::Normal);
    let market = |as_of: Date, vol: f64| {
        usd(as_of).insert_surface(flat_vol(
            "USD-SWPNVOL",
            as_of,
            vol,
            &[0.005, 0.03, 0.1],
            VolQuoteType::Normal,
        ))
    };
    for (vol, expected) in [
        (0.0080, 7_111.552_139),
        (0.0101, 8_444.750_310),
        (0.0120, 9_188.086_358),
    ] {
        let pnl = attribute(
            &AttributionMethod::Taylor(TaylorAttributionConfig::default()),
            &swaption,
            (&market(t0, vol), &market(t1, vol + 0.0005)),
            (t0, t1),
            true,
        )
        .unwrap();
        // The day between the vega date and the reference date, and the
        // annuity's payment dates, are worth about a tenth of a percent.
        assert!(
            (pnl.vol_pnl.amount() - expected).abs() < 0.002 * expected,
            "{vol}: {} vs {expected}",
            pnl.vol_pnl
        );
    }
    let too_large = AttributionMethod::Taylor(TaylorAttributionConfig {
        vol_bump: Some(0.01),
        ..TaylorAttributionConfig::default()
    });
    let error = attribute(
        &too_large,
        &swaption,
        (&market(t0, 0.0080), &market(t1, 0.0085)),
        (t0, t1),
        true,
    )
    .expect_err("a 100 bp bump would take an 80 bp quote below zero");
    assert!(
        error.to_string().contains("volatility bump 0.01"),
        "{error}"
    );
}

/// Volatility held as SABR parameters or delta quotes has no vega to pair, so
/// the metrics-based method must flag the result instead of returning a clean
/// one with the whole move in residual.
#[test]
fn metrics_based_flags_a_volatility_move_it_cannot_measure() {
    let (t0, t1) = (date!(2025 - 03 - 13), date!(2025 - 03 - 14));
    let cube = |as_of: Date, alpha: f64| {
        let node = SabrParameterData::new(alpha, 1.0, 1e-6, 0.0, None).unwrap();
        usd(as_of).insert_vol_cube(
            VolCube::from_grid(
                "USD-SWPNVOL",
                &[0.05, 1.0, 3.0],
                &[1.0, 5.0, 10.0],
                &[node; 9],
                &[0.0405; 9],
            )
            .unwrap()
            .with_expiry_clock(clock(as_of)),
        )
    };
    let delta = |as_of: Date, vol: f64| {
        eurusd(as_of, 1.10).insert_fx_delta_vol_surface(
            FxDeltaVolSurface::from_params(FxDeltaVolSurfaceParams {
                id: "EURUSD-VOL".into(),
                pair: CurrencyPair::new(Currency::EUR, Currency::USD).unwrap(),
                expiries: vec![0.01, 0.5, 1.0, 2.0],
                atm_vols: vec![vol; 4],
                rr_25d: vec![0.0; 4],
                bf_25d: vec![0.0; 4],
                rr_10d: None,
                bf_10d: None,
                expiry_clock: Some(clock(as_of)),
            })
            .unwrap(),
        )
    };
    let mut fx_option = FxOption::example().unwrap();
    fx_option.expiry = date!(2025 - 12 - 19);
    let cases: [(&str, Arc<dyn Instrument>, MarketContext, MarketContext); 2] = [
        (
            "USD-SWPNVOL",
            payer_swaption(VolatilityModel::Black),
            cube(t0, 0.20),
            cube(t1, 0.21),
        ),
        (
            "EURUSD-VOL",
            Arc::new(fx_option),
            delta(t0, 0.10),
            delta(t1, 0.11),
        ),
    ];
    for (source, instrument, opening, closing) in &cases {
        let run = |closing: &MarketContext, strict| {
            attribute(
                &AttributionMethod::MetricsBased,
                instrument,
                (opening, closing),
                (t0, t1),
                strict,
            )
        };
        let pnl = run(closing, false).unwrap();
        assert!(pnl.result_invalid, "{source}");
        assert_eq!(pnl.vol_pnl.amount(), 0.0, "{source}");
        assert!(
            pnl.meta
                .notes
                .iter()
                .any(|note| note.starts_with(&format!("Volatility source '{source}' moved"))),
            "{source}: {:?}",
            pnl.meta.notes
        );
        assert!(run(closing, true).is_err(), "{source}");
    }
    // The same contracts with an unmoved source are valid.
    for (instrument, opening, closing) in [
        (&cases[0].1, cube(t0, 0.20), cube(t1, 0.20)),
        (&cases[1].1, delta(t0, 0.10), delta(t1, 0.10)),
    ] {
        attribute(
            &AttributionMethod::MetricsBased,
            instrument,
            (&opening, &closing),
            (t0, t1),
            true,
        )
        .unwrap();
    }
}

/// Delta measures the spot and nothing else. A dividend yield that moves, or a
/// forward price curve that twists, is named and makes the result invalid.
#[test]
fn metrics_based_flags_a_scalar_or_price_curve_it_cannot_measure() {
    let (t0, t1) = (date!(2025 - 03 - 13), date!(2025 - 03 - 14));
    let equity = |as_of: Date, spot: f64, dividend_yield: f64| {
        usd(as_of)
            .insert_surface(flat_vol(
                "EQUITY-VOL",
                as_of,
                0.2,
                &[3_000.0, 4_500.0, 6_000.0],
                VolQuoteType::BlackLognormal,
            ))
            .insert_price("EQUITY-SPOT", price(spot))
            .insert_price(
                "EQUITY-DIVYIELD",
                MarketScalar::unitless(dividend_yield).unwrap(),
            )
    };
    let commodity = |as_of: Date, near: f64, far: f64| {
        usd(as_of)
            .insert_surface(flat_vol(
                "WTI-VOL",
                as_of,
                0.3,
                &[40.0, 75.0, 110.0],
                VolQuoteType::BlackLognormal,
            ))
            .insert(
                PriceCurve::builder("WTI-FORWARD")
                    .kind(PriceCurveKind::Price)
                    .day_count(DayCount::Act365F)
                    .interp(InterpStyle::Linear)
                    .extrapolation(ExtrapolationPolicy::Flat)
                    .base_date(as_of)
                    .knots([(0.0, near), (1.0, far)])
                    .build()
                    .unwrap(),
            )
            .unwrap()
    };
    let mut option = EquityOption::example().unwrap();
    option.expiry = date!(2025 - 12 - 19);
    let equity_option: Arc<dyn Instrument> = Arc::new(option);
    let commodity_option: Arc<dyn Instrument> = Arc::new(CommoditySpotOption::example().unwrap());
    for (source, instrument, opening, closing) in [
        (
            "Market scalar 'EQUITY-DIVYIELD'",
            &equity_option,
            equity(t0, 4_500.0, 0.01),
            equity(t1, 4_510.0, 0.02),
        ),
        (
            "Price curve 'WTI-FORWARD'",
            &commodity_option,
            commodity(t0, 75.0, 75.0),
            commodity(t1, 75.0, 80.0),
        ),
    ] {
        let run = |strict| {
            attribute(
                &AttributionMethod::MetricsBased,
                instrument,
                (&opening, &closing),
                (t0, t1),
                strict,
            )
        };
        let pnl = run(false).unwrap();
        assert!(pnl.result_invalid, "{source}");
        let named: Vec<_> = pnl
            .meta
            .notes
            .iter()
            .filter(|note| note.contains(" moved but no supplied metric measures"))
            .collect();
        assert_eq!(named.len(), 1, "{source}: {named:?}");
        assert!(named[0].starts_with(source), "{source}: {named:?}");
        assert!(run(true).is_err(), "{source}");
    }
    // A spot move alone is measured.
    let spot_only = attribute(
        &AttributionMethod::MetricsBased,
        &equity_option,
        (&equity(t0, 4_500.0, 0.01), &equity(t1, 4_510.0, 0.01)),
        (t0, t1),
        true,
    )
    .unwrap();
    assert!(spot_only.market_scalars_pnl.amount() > 0.0);
}

/// A barrier option that names its own spot scalar never reads the FX matrix,
/// so a matrix that moves with the scalar is not an unmeasured source.
#[test]
fn a_named_fx_spot_scalar_replaces_the_fx_matrix() {
    let (t0, t1) = (date!(2025 - 03 - 13), date!(2025 - 03 - 14));
    let market = |as_of: Date, spot: f64| {
        eurusd(as_of, spot)
            .insert_surface(flat_vol(
                "EURUSD-VOL",
                as_of,
                0.1,
                &[0.8, 1.1, 1.4],
                VolQuoteType::BlackLognormal,
            ))
            .insert_price("EURUSD-SPOT", price(spot))
    };
    let mut barrier = FxBarrierOption::example().unwrap();
    barrier.expiry = date!(2025 - 12 - 19);
    barrier.payment_date = date!(2025 - 12 - 19);
    barrier.barrier_observation = Some(
        finstack_quant_valuations::instruments::fx::fx_barrier_option::FxBarrierObservation::not_breached(
            t1,
            "WM/Refinitiv",
            "4pm London",
        ),
    );
    let barrier: Arc<dyn Instrument> = Arc::new(barrier);
    for method in every_method() {
        let pnl = attribute(
            &method,
            &barrier,
            (&market(t0, 1.10), &market(t1, 1.11)),
            (t0, t1),
            true,
        )
        .unwrap();
        assert!(pnl.market_scalars_pnl.amount().abs() > 1.0, "{method:?}");
        assert_eq!(pnl.fx_pnl.amount(), 0.0, "{method:?}");
    }
}

/// 10m CNY sold at 7.25 fix at 7.00 on 13 March and pay
/// 10m (1/7.00 - 1/7.25) = 49,261.083743842 on 15 March. The metrics-based
/// method needs the opening FX01, which a later fixing must not switch off.
#[test]
fn a_recorded_fixing_leaves_the_opening_fx_risk_in_place() {
    let (t0, t1) = (date!(2025 - 03 - 12), date!(2025 - 03 - 17));
    let market = |as_of: Date, rate: f64| {
        let provider = Arc::new(SimpleFxProvider::new());
        provider
            .set_quotes(&[(Currency::USD, Currency::CNY, rate)])
            .unwrap();
        usd(as_of)
            .insert(DiscountCurve::flat("CNY-OIS", as_of, 0.02, DayCount::Act365F).unwrap())
            .unwrap()
            .insert_fx(FxMatrix::new(provider, None))
    };
    let mut forward = Ndf::example().unwrap();
    forward.quoted_forward = None;
    forward.foreign_discount_curve_id = Some("CNY-OIS".into());
    forward.observed_fixing = Some(7.0);
    let forward: Arc<dyn Instrument> = Arc::new(forward);
    for method in every_method() {
        let pnl = attribute(
            &method,
            &forward,
            (&market(t0, 7.2), &market(t1, 6.9)),
            (t0, t1),
            true,
        )
        .unwrap();
        let cash = pnl.total_pnl.amount() + pnl.pv_t0.unwrap().amount();
        assert!(
            (cash - 49_261.083_743_842).abs() < 1e-6,
            "{method:?}: cash {cash}"
        );
        assert!(
            pnl.fx_pnl.amount() > 0.5 * pnl.total_pnl.amount(),
            "{method:?}: the fixing move is FX, got {}",
            pnl.fx_pnl
        );
    }
}

/// A portfolio engine hands over valuations it has already priced. The result
/// is the one the request prices itself, without a repricing.
#[test]
fn prepared_measures_replace_the_two_valuations() {
    let (t0, t1) = (date!(2025 - 03 - 13), date!(2025 - 03 - 14));
    let market = |as_of: Date, spot: f64| {
        eurusd(as_of, spot).insert_surface(flat_vol(
            "EURUSD-VOL",
            as_of,
            0.1,
            &[0.8, 1.1, 1.4],
            VolQuoteType::BlackLognormal,
        ))
    };
    let (opening, closing) = (market(t0, 1.10), market(t1, 1.11));
    let mut option = FxOption::example().unwrap();
    option.expiry = date!(2025 - 12 - 19);
    let option: Arc<dyn Instrument> = Arc::new(option);
    let metrics = [MetricId::Theta, MetricId::Delta, MetricId::Gamma];
    let config = FinstackConfig::default();
    let request = AttributionRequest {
        metrics: Some(&metrics),
        ..AttributionRequest::new(&option, &opening, &closing, t0, t1, &config)
    };
    let priced = attribute_pnl(&AttributionMethod::MetricsBased, &request).unwrap();
    let valuations = [(&opening, t0, metrics.as_slice()), (&closing, t1, &[])].map(
        |(market, as_of, metrics)| {
            option
                .price_with_metrics(market, as_of, metrics, Default::default())
                .unwrap()
        },
    );
    let prepared = attribute_pnl(
        &AttributionMethod::MetricsBased,
        &AttributionRequest {
            prepared_measures: Some((&valuations[0], &valuations[1])),
            ..request
        },
    )
    .unwrap();
    assert!(priced.fx_pnl.amount().abs() > 1.0);
    for (label, left, right) in [
        ("total", prepared.total_pnl, priced.total_pnl),
        ("carry", prepared.carry, priced.carry),
        ("fx", prepared.fx_pnl, priced.fx_pnl),
        ("residual", prepared.residual, priced.residual),
    ] {
        assert_eq!(left, right, "{label}");
    }
    assert_eq!(priced.meta.num_repricings, 2);
    assert_eq!(prepared.meta.num_repricings, 0);
}

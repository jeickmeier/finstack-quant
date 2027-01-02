//! Factor-model sensitivity integration tests.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::dates::{DayCount, VolatilityClock};
use finstack_quant_core::market_data::bumps::BumpUnits;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{InputError, Result};
use finstack_quant_factor::{
    FactorCovarianceMatrix, FactorDefinition, FactorId, FactorModelConfig, FactorType,
    MarketMapping, RiskMeasure, UnmatchedPolicy,
};
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::factor_model::FactorModel;
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::sensitivity::{compute_factor_sensitivities, compute_pnl_profiles};
use finstack_quant_portfolio::types::DUMMY_ENTITY_ID;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::metrics::MetricId;
use std::sync::Arc;
use time::Month;

fn make_date(year: i32, month: Month, day: u8) -> Result<Date> {
    Date::from_calendar_date(year, month, day).map_err(|_| {
        InputError::InvalidDate {
            year,
            month: month as u8,
            day,
        }
        .into()
    })
}

fn create_test_bond() -> Result<Bond> {
    let issue = make_date(2025, Month::January, 15)?;
    let maturity = make_date(2030, Month::January, 15)?;

    {
        let __issue = issue;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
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
            .id("BOND-FACTOR-MODEL".into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
    }
}

fn create_test_market(base_date: Date) -> Result<MarketContext> {
    let curve = DiscountCurve::flat("USD-OIS", base_date, 0.04, DayCount::Act365F)?;

    Ok(MarketContext::new()
        .insert(curve)
        .expect("insert market curve"))
}

fn rates_factor() -> FactorDefinition {
    FactorDefinition {
        id: FactorId::new("usd-rates"),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: Some("USD discount curve parallel shift".to_string()),
    }
}

// Independent QuantLib USNY adjusted semiannual cashflows discounted
// continuously ACT/365F at 4% USD and 3% EUR. USD per 1bp and USD per
// 1% relative EUR/USD move at spot 1.10. Allow cancellation at 1e-8.
fn check_grid(
    profile: &finstack_quant_portfolio::sensitivity::FactorPnlProfile,
    expected: [f64; 5],
) {
    assert_eq!(profile.shifts, [-2., -1., 0., 1., 2.]);
    assert_eq!(profile.position_pnls.len(), 5);
    for (row, target) in profile.position_pnls.iter().zip(expected) {
        assert_eq!(row.len(), 1);
        assert!((row[0] - target).abs() < 1e-8, "{row:?} vs {target}");
    }
}

fn single_pos_portfolio(
    as_of: Date,
    pos_id: &str,
    instrument: Arc<dyn Instrument>,
    qty: f64,
) -> Result<Portfolio> {
    let inst_id = instrument.id().to_owned();
    let pos = Position::new(
        pos_id,
        DUMMY_ENTITY_ID,
        inst_id,
        instrument,
        qty,
        PositionUnit::Units,
    )?;
    Ok(Portfolio::builder("factor-model-test")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .position(pos)
        .build()?)
}

#[test]
fn delta_based_engine_matches_bond_dv01_metric() -> Result<()> {
    let bond = create_test_bond()?;
    let as_of = make_date(2025, Month::January, 15)?;
    let market = create_test_market(as_of)?;

    let metric_result = bond.price_with_metrics(
        &market,
        as_of,
        &[MetricId::Dv01],
        finstack_quant_valuations::instruments::PricingOptions::default(),
    )?;
    assert!(
        (metric_result.get_measures()[MetricId::Dv01.as_str()] + 469.39863573917).abs() < 1e-8,
        "{:?}",
        metric_result.get_measures()
    );

    let portfolio = single_pos_portfolio(as_of, "bond-pos", Arc::new(bond), 1.0)?;
    let factors = vec![rates_factor()];
    let matrix = compute_factor_sensitivities(
        &portfolio,
        &factors,
        &market,
        as_of,
        Some(crate::common::one_unit_bumps()),
    )?;

    let actual_dv01 = matrix.delta(0, 0).expect("in range");
    assert!(
        (actual_dv01 + 469.39863573917).abs() < 1e-8,
        "{actual_dv01}"
    );
    Ok(())
}

#[test]
fn full_repricing_engine_matches_bond_dv01_metric() -> Result<()> {
    let bond = create_test_bond()?;
    let as_of = make_date(2025, Month::January, 15)?;
    let market = create_test_market(as_of)?;

    let metric_result = bond.price_with_metrics(
        &market,
        as_of,
        &[MetricId::Dv01],
        finstack_quant_valuations::instruments::PricingOptions::default(),
    )?;
    assert!((metric_result.get_measures()[MetricId::Dv01.as_str()] + 469.39863573917).abs() < 1e-8);

    let portfolio = single_pos_portfolio(as_of, "bond-pos", Arc::new(bond), 1.0)?;
    let factors = vec![rates_factor()];
    let profiles = compute_pnl_profiles(
        &portfolio,
        &factors,
        &market,
        as_of,
        Some(crate::common::one_unit_bumps()),
        Some(5),
    )?;

    check_grid(
        &profiles[0],
        [
            939.24835960381,
            469.511380134965,
            0.0,
            -469.285891343374,
            -938.34640438261,
        ],
    );
    Ok(())
}

fn create_eur_bond() -> Result<Bond> {
    let issue = make_date(2025, Month::January, 15)?;
    let maturity = make_date(2030, Month::January, 15)?;

    {
        let __issue = issue;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.04).expect("valid rate fixture");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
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
            .id("BOND-FACTOR-MODEL-EUR".into())
            .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("EUR-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
    }
}
fn create_two_currency_market(base_date: Date) -> Result<MarketContext> {
    let eur_curve = DiscountCurve::flat("EUR-OIS", base_date, 0.03, DayCount::Act365F)?;
    create_test_market(base_date)?.insert(eur_curve)
}

fn create_two_currency_market_with_fx(base_date: Date) -> Result<MarketContext> {
    let provider = Arc::new(SimpleFxProvider::new());
    provider.set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])?;
    Ok(create_two_currency_market(base_date)?.insert_fx(FxMatrix::new(provider, None)))
}

fn fx_factor() -> FactorDefinition {
    FactorDefinition {
        id: FactorId::new("eur-usd"),
        factor_type: FactorType::Fx,
        market_mapping: MarketMapping::FxRate {
            pair: (Currency::EUR, Currency::USD),
        },
        description: Some("EURUSD spot".to_string()),
    }
}

#[test]
fn delta_based_engine_eur_in_usd_book_has_nonzero_fx_factor() -> Result<()> {
    let eur_bond = create_eur_bond()?;
    let as_of = make_date(2025, Month::January, 15)?;
    let market = create_two_currency_market_with_fx(as_of)?;
    let bond_arc: Arc<dyn Instrument> = Arc::new(eur_bond);
    let two_lot_book = single_pos_portfolio(as_of, "eur-pos", Arc::clone(&bond_arc), 2.0)?;
    let one_lot_book = single_pos_portfolio(as_of, "eur-pos", bond_arc, 1.0)?;
    let factors = vec![fx_factor()];

    let matrix = compute_factor_sensitivities(
        &two_lot_book,
        &factors,
        &market,
        as_of,
        Some(crate::common::one_unit_bumps()),
    )?;
    let one_lot = compute_factor_sensitivities(
        &one_lot_book,
        &factors,
        &market,
        as_of,
        Some(crate::common::one_unit_bumps()),
    )?;

    assert!(
        (matrix.delta(0, 0).unwrap() - 22989.2475067966).abs() < 1e-8,
        "{matrix:?}"
    );
    assert!((one_lot.delta(0, 0).unwrap() - 11494.6237533983).abs() < 1e-8);
    Ok(())
}

#[test]
fn full_repricing_engine_eur_in_usd_book_has_nonzero_fx_factor() -> Result<()> {
    let eur_bond = create_eur_bond()?;
    let as_of = make_date(2025, Month::January, 15)?;
    let market = create_two_currency_market_with_fx(as_of)?;
    let portfolio = single_pos_portfolio(as_of, "eur-pos", Arc::new(eur_bond), 1.0)?;
    let factors = vec![fx_factor()];

    let profiles = compute_pnl_profiles(
        &portfolio,
        &factors,
        &market,
        as_of,
        Some(crate::common::one_unit_bumps()),
        Some(5),
    )?;

    check_grid(
        &profiles[0],
        [
            -22989.2475067966,
            -11494.6237533983,
            0.,
            11494.6237533983,
            22989.2475067966,
        ],
    );
    Ok(())
}

#[test]
fn delta_based_engine_fails_closed_when_cross_currency_fx_is_missing() -> Result<()> {
    let eur_bond = create_eur_bond()?;
    let as_of = make_date(2025, Month::January, 15)?;
    let market = create_two_currency_market(as_of)?;
    let portfolio = single_pos_portfolio(as_of, "eur-pos", Arc::new(eur_bond), 1.0)?;
    let factors = vec![fx_factor()];

    let error = compute_factor_sensitivities(
        &portfolio,
        &factors,
        &market,
        as_of,
        Some(crate::common::one_unit_bumps()),
    )
    .expect_err("missing FX must fail closed");
    let message = error.to_string();
    assert!(
        message.contains("fx_matrix") || message.contains("FX conversion"),
        "unexpected error: {message}"
    );
    Ok(())
}

#[test]
fn portfolio_wrap_uses_scale_factor_weight_for_eur_fx_factor() -> Result<()> {
    let eur_bond = create_eur_bond()?;
    let as_of = make_date(2025, Month::January, 15)?;
    let market = create_two_currency_market_with_fx(as_of)?;
    let factor = fx_factor();
    let covariance = FactorCovarianceMatrix::new(vec![factor.id.clone()], vec![0.01])?;
    let model = FactorModel::from_config(FactorModelConfig {
        factors: vec![factor],
        covariance,
        matching: finstack_quant_factor::MatchingConfig::MappingTable(vec![]),

        horizon_years: 1.0,
        risk_measure: RiskMeasure::Variance,
        bump_config: Some(crate::common::one_unit_bumps()),
        unmatched_policy: Some(UnmatchedPolicy::Warn),
    })?;

    let two_lot = Position::new(
        "eur-pos",
        DUMMY_ENTITY_ID,
        "BOND-FACTOR-MODEL-EUR",
        Arc::new(eur_bond.clone()),
        2.0,
        PositionUnit::Units,
    )?;
    let one_lot = Position::new(
        "eur-pos",
        DUMMY_ENTITY_ID,
        "BOND-FACTOR-MODEL-EUR",
        Arc::new(eur_bond),
        1.0,
        PositionUnit::Units,
    )?;
    let two_lot_book = Portfolio::builder("usd-book-two")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .position(two_lot)
        .build()?;
    let one_lot_book = Portfolio::builder("usd-book-one")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .position(one_lot)
        .build()?;

    let two = model.compute_sensitivities(&two_lot_book, &market, as_of)?;
    let one = model.compute_sensitivities(&one_lot_book, &market, as_of)?;
    assert!((two.delta(0, 0).unwrap() - 22989.2475067966).abs() < 1e-8);
    assert!((one.delta(0, 0).unwrap() - 11494.6237533983).abs() < 1e-8);

    let stressed = model.factor_stress(
        &two_lot_book,
        &market,
        as_of,
        &[(FactorId::new("eur-usd"), 1.0)],
    )?;
    assert!((stressed.pnl.total_pnl - 22989.2475067966).abs() < 1e-8);
    Ok(())
}

// ------------------------------------------------------------------
// Volatility factors
// ------------------------------------------------------------------

const VOL_SPOT: f64 = 100.0;
const VOL_LEVEL: f64 = 0.20;
const VOL_RATE: f64 = 0.03;
const VOL_DIV: f64 = 0.01;

pub(super) fn equity_vol_market(as_of: Date) -> Result<MarketContext> {
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };

    let discount = DiscountCurve::flat("USD-OIS", as_of, VOL_RATE, DayCount::Act365F)?;
    let strikes = [80.0, 90.0, 100.0, 110.0, 120.0];
    let expiries = [0.25, 0.5, 1.0, 2.0];
    let mut surface = VolSurface::builder("EQUITY-VOL")
        .expiry_clock(VolatilityClock::new(
            as_of,
            DayCount::Act365F,
            Default::default(),
        )?)
        .expiries(&expiries)
        .secondary_values(&strikes)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol);
    for _ in expiries {
        surface = surface.row(&[VOL_LEVEL; 5]);
    }
    Ok(MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert_surface(surface.build()?)
        .insert_price(
            "EQUITY-SPOT",
            // aggregation_metrics::spx_call binds this spot to its USD contract.
            MarketScalar::equity_quote(VOL_SPOT, Currency::USD).expect("valid scalar"),
        )
        .insert_price(
            "EQUITY-DIVYIELD",
            MarketScalar::unitless(VOL_DIV).expect("valid scalar"),
        ))
}

fn equity_vol_factor() -> FactorDefinition {
    FactorDefinition {
        id: FactorId::new("spx-vol"),
        factor_type: FactorType::Volatility,
        market_mapping: MarketMapping::VolShift {
            vol_surface_ids: vec!["EQUITY-VOL".to_string()],
        },
        description: Some("SPX implied vol parallel shift".to_string()),
    }
}

/// Black-Scholes on the 181/365-year expiry, ATM strike and 100 shares.
/// The Vega metric has an analytic reference. The independent profile
/// references use prices at 18%, 19%, 20%, 21% and 22% sigma. The one-point
/// central secant differs slightly from analytic Vega because of curvature.
#[test]
fn vol_factor_delta_matches_equity_option_vega() -> Result<()> {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_models::types::{ExerciseStyle, OptionType};
    use finstack_quant_valuations::instruments::SettlementType;
    use finstack_quant_valuations::instruments::equity::equity_option::EquityOption;

    let as_of = make_date(2025, Month::January, 2)?;
    let expiry = make_date(2025, Month::July, 2)?;
    let option = EquityOption::builder()
        .id("EQ-VOL-FACTOR".into())
        .underlying_ticker("SPX".to_string())
        .strike(100.0)
        .option_type(OptionType::Call)
        .exercise_style(ExerciseStyle::European)
        .expiry(expiry)
        .quantity(100.0)
        .currency(Currency::USD)
        .day_count(DayCount::Act365F)
        .settlement(SettlementType::Cash)
        .discount_curve_id("USD-OIS".into())
        .spot_id("EQUITY-SPOT".into())
        .vol_surface_id("EQUITY-VOL".into())
        .div_yield_id_opt(Some("EQUITY-DIVYIELD".into()))
        .attributes(Default::default())
        .build()?;
    let market = equity_vol_market(as_of)?;

    let metric = option.price_with_metrics(
        &market,
        as_of,
        &[MetricId::Vega],
        finstack_quant_valuations::instruments::PricingOptions::default(),
    )?;
    let vega = metric.get_measures()[MetricId::Vega.as_str()];

    // Black-Scholes, 181/365 years, S=K=100, r=3%, q=1%, sigma=20%.
    // Independent normal CDF worksheet for 100 options, USD per vol point.
    assert!((vega - 27.67846791755).abs() < 1e-6, "{vega}");

    let portfolio = single_pos_portfolio(as_of, "opt-pos", Arc::new(option), 1.0)?;
    let factors = vec![equity_vol_factor()];
    let delta_matrix = compute_factor_sensitivities(
        &portfolio,
        &factors,
        &market,
        as_of,
        Some(crate::common::one_unit_bumps()),
    )?;
    let repricing_profiles = compute_pnl_profiles(
        &portfolio,
        &factors,
        &market,
        as_of,
        Some(crate::common::one_unit_bumps()),
        Some(5),
    )?;

    assert_eq!(
        repricing_profiles[0].coordinate,
        finstack_quant_factor::FactorCoordinate::VolPoints
    );
    assert!((delta_matrix.delta(0, 0).unwrap() - 27.67823872778).abs() < 1e-8);
    check_grid(
        &repricing_profiles[0],
        [
            -55.35495332314,
            -27.67823012799,
            0.,
            27.67824732757,
            55.35523058717,
        ],
    );
    Ok(())
}

/// S2 follow-up: `bucketed_vega::<surface>::<expiry>::<strike>` is a money
/// amount per vol point and keeps its FX-converted portfolio total. The
/// equity option declares it `native_money`; an undeclared factor-qualified
/// Greek would be left out of totals.
///
/// An independent Black-Scholes worksheet applies ±1 vol point to each
/// source node. Strike 100 lies on a grid point. Linear volatility at 181/365
/// uses both the 0.25y and 0.5y rows. Net two options, USD/EUR 0.92.
#[test]
fn bucketed_vega_totals_are_fx_converted_money() -> Result<()> {
    use finstack_quant_models::types::{ExerciseStyle, OptionType};
    use finstack_quant_portfolio::valuation::{PortfolioValuationOptions, RequestedMetrics};
    use finstack_quant_valuations::instruments::SettlementType;
    use finstack_quant_valuations::instruments::equity::equity_option::EquityOption;

    let as_of = make_date(2025, Month::January, 2)?;
    let option = EquityOption::builder()
        .id("EQ-BVEGA".into())
        .underlying_ticker("SPX".to_string())
        .strike(100.0)
        .option_type(OptionType::Call)
        .exercise_style(ExerciseStyle::European)
        .expiry(make_date(2025, Month::July, 2)?)
        .quantity(1.0)
        .currency(Currency::USD)
        .day_count(DayCount::Act365F)
        .settlement(SettlementType::Cash)
        .discount_curve_id("USD-OIS".into())
        .spot_id("EQUITY-SPOT".into())
        .vol_surface_id("EQUITY-VOL".into())
        .div_yield_id_opt(Some("EQUITY-DIVYIELD".into()))
        .attributes(Default::default())
        .build()?;
    let provider = Arc::new(SimpleFxProvider::new());
    provider.set_quotes(&[(Currency::USD, Currency::EUR, 0.92)])?;
    let market = equity_vol_market(as_of)?.insert_fx(FxMatrix::new(provider, None));
    let per_unit = option.price_with_metrics(
        &market,
        as_of,
        &[MetricId::BucketedVega],
        finstack_quant_valuations::instruments::PricingOptions::default(),
    )?;
    let buckets: Vec<(MetricId, f64)> = per_unit
        .get_measures()
        .iter()
        .filter(|(key, _)| key.decode_components(&MetricId::BucketedVega).is_some())
        .map(|(key, value)| (key.clone(), *value))
        .collect();
    assert_eq!(buckets.len(), 20);

    let option: Arc<dyn Instrument> = Arc::new(option);
    let portfolio = Portfolio::builder("VEGA-BOOK")
        .base_currency(Currency::EUR)
        .as_of(as_of)
        .position(Position::new(
            "LONG",
            DUMMY_ENTITY_ID,
            "EQ-BVEGA",
            Arc::clone(&option),
            3.0,
            PositionUnit::Units,
        )?)
        .position(Position::new(
            "SHORT",
            DUMMY_ENTITY_ID,
            "EQ-BVEGA",
            option,
            -1.0,
            PositionUnit::Units,
        )?)
        .build()?;
    let valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market,
        &finstack_quant_core::config::FinstackConfig::default(),
        &PortfolioValuationOptions {
            metrics: RequestedMetrics::Only(vec![MetricId::BucketedVega]),
            ..Default::default()
        },
    )?;
    let metrics = finstack_quant_portfolio::metrics::aggregate_metrics(&valuation)?;
    // Every other node has zero interpolation weight.
    for (expiry, usd, eur) in [
        ("0.25y", 0.0045498851264156315, 0.008371788632604762),
        ("0.5y", 0.2722326134501145, 0.5009080087482107),
        ("1y", 0., 0.),
        ("2y", 0., 0.),
    ] {
        for (strike, unit, total) in [
            ("80", 0., 0.),
            ("90", 0., 0.),
            ("100", usd, eur),
            ("110", 0., 0.),
            ("120", 0., 0.),
        ] {
            let key = MetricId::composite(&MetricId::BucketedVega, &["EQUITY-VOL", expiry, strike]);
            assert!(
                (per_unit.get_measures()[&key] - unit).abs() < 1e-9,
                "{key} {}",
                per_unit.get_measures()[&key]
            );
            assert!((metrics.require_total(key.as_str()).unwrap() - total).abs() < 1e-9);
        }
    }
    Ok(())
}

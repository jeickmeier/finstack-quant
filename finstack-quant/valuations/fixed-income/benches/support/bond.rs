//! Fixed-rate and stochastic-hazard callable bonds and their markets.

use finstack_quant_cashflows::builder::CouponType;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve, HazardCurve};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_fixed_income::bond::{Bond, CallPut, CallPutSchedule, CashflowSpec};
use time::Month;
use time::macros::date;

pub(crate) const AS_OF: Date = date!(2025 - 01 - 01);

pub(crate) fn january_first(year: i32) -> Date {
    Date::from_calendar_date(year, Month::January, 1).expect("valid date")
}

pub(crate) fn create_test_bond(maturity_years: i32) -> Bond {
    let maturity = january_first(2025 + maturity_years);

    Bond::builder()
        .id(format!("BOND-{}Y", maturity_years).into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(AS_OF)
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::Thirty360)
                .expect("valid fixed spec"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ..Default::default()
            },
        )
        .build()
        .expect("Bond::builder should succeed with valid parameters")
        .with_stub(finstack_quant_core::dates::StubKind::ShortFront)
        .expect("valid stub")
}

pub(crate) fn create_market() -> MarketContext {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(AS_OF)
        .knots([
            (0.0, 1.0),
            (1.0, 0.98),
            (2.0, 0.96),
            (5.0, 0.88),
            (10.0, 0.70),
            (30.0, 0.40),
        ])
        .interp(InterpStyle::MonotoneConvex)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");

    let forward_curve = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(AS_OF)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.125, 0.994375253456361),
            (0.25, 0.98875124572718),
            (0.375, 0.983128323134849),
            (0.5, 0.977506829936218),
            (0.625, 0.97188710829143),
            (0.75, 0.966269498233266),
            (0.875, 0.96065433763699),
            (1.0, 0.955041962190715),
            (1.125, 0.949436414095015),
            (1.25, 0.943841645801078),
            (1.375, 0.93825785526549),
            (1.5, 0.932685238506454),
            (1.625, 0.927123989596932),
            (1.75, 0.921574300658061),
            (1.875, 0.916036361852831),
            (2.0, 0.910510361380034),
            (2.125, 0.904996485468475),
            (2.25, 0.899494918371453),
            (2.375, 0.894005842361499),
            (2.5, 0.888529437725386),
            (2.625, 0.883065882759394),
            (2.75, 0.877615353764839),
            (2.875, 0.872178025043864),
            (3.0, 0.866754068895489),
            (3.125, 0.861347020242143),
            (3.25, 0.855960327750733),
            (3.375, 0.850594031924348),
            (3.5, 0.845248172059375),
            (3.625, 0.839922786250618),
            (3.75, 0.834617911396478),
            (3.875, 0.829333583204187),
            (4.0, 0.824069836195111),
            (4.125, 0.818826703710106),
            (4.25, 0.813604217914933),
            (4.375, 0.808402409805731),
            (4.5, 0.803221309214547),
            (4.625, 0.798060944814917),
            (4.75, 0.792921344127507),
            (4.875, 0.787802533525806),
            (5.0, 0.782704538241868),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("forward curve");
    let fixings = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        vec![(date!(2024 - 12 - 30), 0.045)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("SOFR fixing");

    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert(forward_curve)
        .expect("insert market curve")
        .insert_series(fixings)
}

pub(crate) fn create_hazard_market() -> MarketContext {
    let hazard = HazardCurve::builder("USD-HAZARD")
        .base_date(AS_OF)
        .recovery_rate(0.40)
        // Hazard rises from 1.6% to 2.5%.
        .knots((1..=10).map(|year| (f64::from(year), 0.015 + 0.001 * f64::from(year))))
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("hazard curve");
    create_market().insert(hazard).expect("insert market curve")
}

pub(crate) fn create_stochastic_hazard_callable(
    maturity_years: i32,
    floating_pik: bool,
    paths: usize,
) -> Bond {
    let maturity = january_first(2025 + maturity_years);
    let mut bond = if floating_pik {
        let mut bond = Bond::floating_with_convention(
            finstack_quant_valuations_fixed_income::bond::FloatingBondParams {
                id: format!("FRN-PIK-CALL-{}Y", maturity_years).into(),
                notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
                forward_curve_id: "USD-SOFR-3M".into(),
                spread_bp: 200.into(),
                issue_date: AS_OF,
                maturity,
                frequency: Tenor::quarterly(),
                quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
                day_count: DayCount::Act360,
                discount_curve_id: "USD-OIS".into(),
            },
            finstack_quant_valuations_fixed_income::BondConvention::UsCorporate,
        )
        .expect("floating PIK benchmark bond");
        if let CashflowSpec::Floating(spec) = &mut bond.cashflow_spec {
            spec.coupon_type = CouponType::Pik;
            spec.rate_spec.index_floor_bp = Some(rust_decimal::Decimal::ZERO);
        }
        bond
    } else {
        create_test_bond(maturity_years)
    };
    bond.credit_curve_id = Some(CurveId::new("USD-HAZARD"));
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: january_first(2027),
            end: january_first(2024 + maturity_years),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    let model = &mut bond.instrument_pricing_overrides.model_config;
    model.hw1f_sigma = Some(0.01);
    model.hazard_sigma = Some(0.02);
    model.rate_credit_correlation = Some(0.25);
    model.mc_paths = Some(paths);
    model.mc_antithetic = Some(true);
    bond
}

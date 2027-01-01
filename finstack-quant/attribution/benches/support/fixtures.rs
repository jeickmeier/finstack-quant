//! Bonds, flat curves and return contribution inputs, shared by the attribution benches.

use finstack_quant_attribution::{
    ReturnContributionFactor, ReturnContributionPosition, ReturnContributionSpec,
    ReturnContributionWeighting,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use std::collections::BTreeMap;
use time::Month;

pub const USD_OIS: &str = "USD-OIS";
pub const BASE_RATE: f64 = 0.04;

pub fn calendar_date(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, Month::try_from(month).expect("valid month"), day)
        .expect("valid date")
}

/// Flat continuously-compounded discount curve.
pub fn build_flat_curve(curve_id: &str, as_of: Date, rate: f64) -> DiscountCurve {
    let tenors = [0.0_f64, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 20.0, 30.0];
    let knots: Vec<(f64, f64)> = tenors
        .iter()
        .map(|&t| {
            (
                t,
                finstack_quant_core::cashflow::flat_discount_factor(rate, t)
                    .expect("valid continuous zero quote"),
            )
        })
        .collect();
    DiscountCurve::builder(curve_id)
        .base_date(as_of)
        .knots(knots)
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap()
}

pub fn sample_bond(id: &str, maturity_year_offset: i32) -> Bond {
    let issue = calendar_date(2025, 1, 1);
    let maturity =
        Date::from_calendar_date(2025 + maturity_year_offset, Month::January, 1).unwrap();
    Bond::builder()
        .id(id.into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(
            finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::fixed(
                0.05,
                finstack_quant_core::dates::Tenor::semi_annual(),
                finstack_quant_core::dates::DayCount::Thirty360,
            )
            .expect("valid fixed spec"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id(USD_OIS.into())
        .settlement_convention(
            finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ..Default::default()
            },
        )
        .build()
        .unwrap()
        .with_stub(finstack_quant_core::dates::StubKind::ShortFront)
        .unwrap()
}

pub fn return_contribution_spec(n: usize, brinson: bool) -> ReturnContributionSpec {
    let sectors = ["rates", "credit", "equity", "fx"];
    let regions = ["us", "eu", "em"];
    let positions = (0..n)
        .map(|i| {
            let mut groups = BTreeMap::new();
            groups.insert("sector".to_owned(), sectors[i % sectors.len()].to_owned());
            groups.insert("region".to_owned(), regions[i % regions.len()].to_owned());
            let mv = 1_000.0 + (i as f64) * 10.0;
            ReturnContributionPosition {
                id: format!("POS-{i:04}"),
                market_value: Some(mv),
                weight: None,
                period_return: 0.01 + (i as f64) * 1e-6,
                groups,
                benchmark_weight: brinson.then_some(1.0 / n as f64),
                benchmark_return: brinson.then_some(0.008),
            }
        })
        .collect();
    ReturnContributionSpec {
        positions,
        factors: vec![
            ReturnContributionFactor {
                factor: "rates".to_owned(),
                exposure: 0.4,
                factor_return: 0.005,
            },
            ReturnContributionFactor {
                factor: "credit".to_owned(),
                exposure: 0.3,
                factor_return: 0.004,
            },
            ReturnContributionFactor {
                factor: "equity".to_owned(),
                exposure: 0.3,
                factor_return: 0.012,
            },
        ],
        weighting: Some(ReturnContributionWeighting::Gross),
    }
}

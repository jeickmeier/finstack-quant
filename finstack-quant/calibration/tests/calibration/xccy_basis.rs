//! Public-engine coverage for foreign-curve conventions and basis extraction.

use crate::cal_utils;
use finstack_quant_calibration::api::schema::{StepParams, XccyBasisParams};
use finstack_quant_calibration::quotes::MarketQuote;
use finstack_quant_calibration::quotes::RateQuote;
use finstack_quant_calibration::quotes::{Pillar, QuoteId};
use finstack_quant_calibration::{CalibrationConfig, RatesStepConventions};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::diff::{
    RateDiffScale, ZeroRateDiffParams, zero_rate_difference,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::fx::{FxConfig, FxMatrix, SimpleFxProvider};
use std::sync::Arc;
use time::macros::date;

fn discounting_zero_rate_diff(
    domestic: &dyn Discounting,
    foreign: &dyn Discounting,
    anchor: Date,
    maturity: Date,
    day_count: DayCount,
) -> f64 {
    let alpha = day_count
        .year_fraction(anchor, maturity, DayCountContext::default())
        .expect("valid reporting year fraction");
    zero_rate_difference(ZeroRateDiffParams {
        d0_anchor: domestic.df_on_date(anchor).expect("domestic anchor df"),
        d0_maturity: domestic.df_on_date(maturity).expect("domestic maturity df"),
        d1_anchor: foreign.df_on_date(anchor).expect("foreign anchor df"),
        d1_maturity: foreign.df_on_date(maturity).expect("foreign maturity df"),
        alpha,
        scale: RateDiffScale::Decimal,
    })
    .expect("checked zero-rate difference")
}

fn params(day_count: DayCount) -> StepParams {
    StepParams::XccyBasis(XccyBasisParams {
        curve_id: "EUR-OIS".into(),
        currency: Currency::EUR,
        base_date: date!(2025 - 01 - 02),
        fx_spot: 1.1,
        domestic_discount_id: "USD-OIS".into(),
        rate_anchor_collateral: [("EUR-DEP-1Y".to_string(), Currency::USD)].into(),
        interpolation: InterpStyle::LogLinear,
        extrapolation: ExtrapolationPolicy::Flat,
        conventions: RatesStepConventions {
            curve_day_count: Some(day_count),
            ois_compounding: None,
        },
    })
}

fn config() -> CalibrationConfig {
    CalibrationConfig {
        fx: Some(FxConfig::new(None)),
        ..Default::default()
    }
}

fn market(day_count: DayCount, base: Date) -> MarketContext {
    // Equivalent continuous 2% ACT/365F discounting on either clock.
    let last = match day_count {
        DayCount::Act360 => 0.8209769265766185,
        DayCount::Act365F => 0.8187307530779818,
        _ => unreachable!("fixture clocks"),
    };
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(day_count)
        .knots([(0.0, 1.0), (10.0, last)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .build()
        .expect("domestic discount curve");
    MarketContext::new()
        .insert(discount)
        .unwrap()
        .insert(ForwardCurve::flat("USD-SOFR-OIS", base, 0.02, DayCount::Act365F).unwrap())
        .unwrap()
        .insert(ForwardCurve::flat("EUR-ESTR-OIS", base, 0.01, DayCount::Act365F).unwrap())
        .unwrap()
        .insert_fx({
            let fx = FxMatrix::new(Arc::new(SimpleFxProvider::new()), None);
            fx.set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
                .unwrap();
            fx
        })
}

fn xccy_basis() -> MarketQuote {
    MarketQuote::Xccy(finstack_quant_calibration::quotes::XccyQuote {
        id: "EURUSD-5Y".into(),
        convention: "EUR/USD-XCCY".into(),
        far_pillar: Pillar::Tenor("5Y".parse().unwrap()),
        basis_spread_bp: -10.0,
        spot_fx: Some(1.10),
    })
}

fn deposit(rate: f64) -> MarketQuote {
    MarketQuote::Rates(RateQuote::Deposit {
        id: QuoteId::new("EUR-DEP-1Y"),
        index: "EUR-ESTR-OIS".into(),
        pillar: Pillar::Tenor("1Y".parse().expect("tenor")),
        rate,
    })
}

#[test]
fn xccy_basis_builds_signed_spread_output_with_default_discount_interpolation() {
    let base = date!(2025 - 01 - 02);
    let maturity = date!(2026 - 01 - 06);
    // T+2, ACT/360 par deposit and log-linear interpolation back to
    // Jan 2. D(369)=(1+365r/360)^(-369/365).
    for (rate, df, expected) in [
        (0.01, 0.9898534404435766, -0.009912164849605953),
        (0.03, 0.9701625777686721, 0.009963251185379258),
    ] {
        let (context, report) = cal_utils::execute_step(
            &params(DayCount::Act365F),
            &[deposit(rate), xccy_basis()],
            &market(DayCount::Act365F, base),
            &config(),
        )
        .expect("zero and negative basis spreads must build");
        assert!(report.success);
        let domestic = context.get_discount("USD-OIS").expect("domestic curve");
        let foreign = context.get_discount("EUR-OIS").expect("foreign curve");
        let spread = discounting_zero_rate_diff(
            domestic.as_ref(),
            foreign.as_ref(),
            base,
            maturity,
            DayCount::Act365F,
        );
        assert!(
            (domestic.df_between_dates(base, maturity).unwrap() - 0.9799838587835505).abs() < 1e-12
        );
        assert!((foreign.df_between_dates(base, maturity).unwrap() - df).abs() < 1e-12);
        assert!((spread - expected).abs() < 1e-12);
    }
}

#[test]
fn xccy_basis_preserves_foreign_curve_day_count_and_zero_rate_difference() {
    let base = date!(2025 - 01 - 02);
    let (context, report) = cal_utils::execute_step(
        &params(DayCount::Act360),
        &[deposit(0.03), xccy_basis()],
        &market(DayCount::Act365F, base),
        &config(),
    )
    .expect("Act360 foreign curve");
    assert!(report.success);
    let domestic = context.get_discount("USD-OIS").expect("domestic curve");
    let foreign = context.get_discount("EUR-OIS").expect("foreign curve");
    assert_eq!(foreign.day_count(), DayCount::Act360);
    // ESTR deposits start two TARGET business days after 2 January and mature
    // one year later, so the pillar date is 6 January 2026.
    let maturity = date!(2026 - 01 - 06);
    assert!((foreign.knots()[1] - 1.025).abs() < 1e-12);
    assert!((foreign.df_between_dates(base, maturity).unwrap() - 0.9701625777686721).abs() < 1e-12);
    assert!(
        (domestic.df_between_dates(base, maturity).unwrap() - 0.9799838587835505).abs() < 1e-12
    );
    let expected = 0.009826768292428859;
    let spread = discounting_zero_rate_diff(
        domestic.as_ref(),
        foreign.as_ref(),
        base,
        maturity,
        DayCount::Act360,
    );
    assert!((spread - expected).abs() < 1e-12);
}

#[test]
fn xccy_basis_is_invariant_to_domestic_curve_clock_and_base() {
    let base = date!(2025 - 01 - 02);
    let maturity = date!(2026 - 01 - 06);
    let mut spreads = Vec::new();
    for domestic_day_count in [DayCount::Act365F, DayCount::Act360] {
        for domestic_base in [base, date!(2024 - 10 - 01)] {
            let (context, report) = cal_utils::execute_step(
                &params(DayCount::Act365F),
                &[deposit(0.03), xccy_basis()],
                &market(domestic_day_count, domestic_base),
                &config(),
            )
            .expect("economically equivalent domestic curve");
            assert!(report.success);
            let domestic = context.get_discount("USD-OIS").expect("domestic curve");
            let foreign = context.get_discount("EUR-OIS").expect("foreign curve");
            spreads.push(discounting_zero_rate_diff(
                domestic.as_ref(),
                foreign.as_ref(),
                base,
                maturity,
                DayCount::Act365F,
            ));
        }
    }
    assert!(
        spreads
            .iter()
            .all(|spread| (spread - 0.009963251185379258).abs() < 1e-12)
    );
}

#[test]
fn xccy_basis_rejects_rates_only_and_wrong_collateral() {
    let base = date!(2025 - 01 - 02);
    let market = market(DayCount::Act365F, base);
    let mut step = params(DayCount::Act365F);
    let rates_only =
        cal_utils::execute_step(&step, &[deposit(0.03)], &market, &config()).unwrap_err();
    assert!(
        rates_only
            .to_string()
            .contains("requires a cross-currency basis quote")
    );
    if let StepParams::XccyBasis(p) = &mut step {
        p.rate_anchor_collateral
            .insert("EUR-DEP-1Y".into(), Currency::EUR);
    }
    let wrong_collateral =
        cal_utils::execute_step(&step, &[deposit(0.03), xccy_basis()], &market, &config())
            .unwrap_err();
    assert!(
        wrong_collateral
            .to_string()
            .contains("collateralized in USD")
    );
}

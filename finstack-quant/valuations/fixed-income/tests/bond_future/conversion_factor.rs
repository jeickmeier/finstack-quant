//! CME conversion factors against published values.

use super::fixtures::treasury;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_fixed_income::bond::{CallPut, CallPutSchedule, CashflowSpec};
use finstack_quant_valuations_fixed_income::bond_future::{UstContract, ust_conversion_factor};
use time::macros::date;

fn factor(contract: UstContract, coupon: f64, maturity: Date, month: Date) -> f64 {
    // Only coupon and maturity enter the factor; any earlier issue date serves.
    let bond = treasury("UST", coupon, date!(2000 - 01 - 15), maturity);
    ust_conversion_factor(contract, &bond, month).expect("conversion factor")
}

/// Worked examples of CME Group, "Calculating U.S. Treasury Futures
/// Conversion Factors": 912828JP6, 912828KB5, 912828JQ4, 912828JR2 and
/// 912810PX0.
#[test]
fn factors_match_the_cme_worked_examples() {
    for (contract, coupon, maturity, month, published) in [
        (
            UstContract::Zt,
            0.015,
            date!(2010 - 10 - 31),
            date!(2008 - 12 - 01),
            0.9229,
        ),
        (
            UstContract::Z3n,
            0.01125,
            date!(2012 - 01 - 15),
            date!(2009 - 03 - 01),
            0.8747,
        ),
        (
            UstContract::Zf,
            0.0275,
            date!(2013 - 10 - 31),
            date!(2008 - 12 - 01),
            0.8653,
        ),
        (
            UstContract::Zn,
            0.0375,
            date!(2018 - 11 - 15),
            date!(2008 - 12 - 01),
            0.8357,
        ),
        // Any day of the delivery month gives the same factor.
        (
            UstContract::Zn,
            0.0375,
            date!(2018 - 11 - 15),
            date!(2008 - 12 - 19),
            0.8357,
        ),
        (
            UstContract::Zb,
            0.045,
            date!(2038 - 05 - 15),
            date!(2008 - 12 - 01),
            0.7943,
        ),
    ] {
        assert_eq!(
            factor(contract, coupon, maturity, month),
            published,
            "{contract:?} {maturity}"
        );
    }
}

/// Worked examples of the current edition of the same CME paper: 91282CHE4,
/// 91282CHW4, 91282CJJ1 and 912810TU2.
#[test]
fn factors_match_the_current_cme_worked_examples() {
    for (contract, coupon, maturity, month, published) in [
        (
            UstContract::Zf,
            0.03625,
            date!(2028 - 05 - 31),
            date!(2024 - 03 - 01),
            0.9135,
        ),
        (
            UstContract::Zn,
            0.04125,
            date!(2030 - 08 - 31),
            date!(2023 - 12 - 01),
            0.9003,
        ),
        (
            UstContract::Tn,
            0.045,
            date!(2033 - 11 - 15),
            date!(2023 - 12 - 01),
            0.8904,
        ),
        (
            UstContract::Twe,
            0.04375,
            date!(2043 - 08 - 15),
            date!(2024 - 06 - 01),
            0.8172,
        ),
    ] {
        assert_eq!(
            factor(contract, coupon, maturity, month),
            published,
            "{contract:?} {maturity}"
        );
    }
}

/// Ten-year note factors published with MathWorks `convfactor`
/// (Financial Instruments Toolbox), eight notes and delivery months.
#[test]
fn factors_match_the_published_ten_year_table() {
    for (coupon, maturity, month, published) in [
        (0.04, date!(2012 - 11 - 15), date!(2002 - 12 - 01), 0.8539),
        (
            0.04375,
            date!(2012 - 08 - 15),
            date!(2003 - 03 - 01),
            0.8858,
        ),
        (
            0.04875,
            date!(2012 - 02 - 15),
            date!(2003 - 06 - 01),
            0.9259,
        ),
        (0.05, date!(2011 - 02 - 15), date!(2003 - 09 - 01), 0.9418),
        (0.05, date!(2011 - 08 - 15), date!(2003 - 12 - 01), 0.9403),
        (0.0575, date!(2010 - 08 - 15), date!(2003 - 09 - 01), 0.9862),
        (0.06, date!(2009 - 08 - 15), date!(2002 - 12 - 01), 1.0),
        (0.065, date!(2010 - 02 - 15), date!(2003 - 06 - 01), 1.0266),
    ] {
        assert_eq!(
            factor(UstContract::Zn, coupon, maturity, month),
            published,
            "{maturity}"
        );
    }
}

/// A 4.0625% coupon lies between two eighths and rounds up to 4.125% before
/// the formula: six years and eight months gives 0.9003. Without the rounding
/// it would be 0.8970 (worked in the bond-futures decision record).
#[test]
fn coupon_rounds_to_the_nearest_eighth_with_ties_upward() {
    assert_eq!(
        factor(
            UstContract::Zn,
            0.040_625,
            date!(2030 - 08 - 31),
            date!(2023 - 12 - 01)
        ),
        0.9003
    );
}

#[test]
fn factor_is_defined_only_for_level_semiannual_noncallable_bonds() {
    let month = date!(2025 - 06 - 01);
    let plain = treasury("UST", 0.05, date!(2020 - 06 - 15), date!(2032 - 06 - 15));
    let mut floating = plain.clone();
    floating.cashflow_spec = CashflowSpec::floating(
        CurveId::new("USD-SOFR-3M"),
        50.0,
        Tenor::quarterly(),
        DayCount::Act360,
        None,
    )
    .expect("finite test rate");
    let mut annual = plain.clone();
    annual.cashflow_spec =
        CashflowSpec::fixed(0.05, Tenor::annual(), DayCount::ActActIsma).expect("annual coupon");
    let mut callable = plain.clone();
    callable.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2028 - 06 - 15),
            end: date!(2028 - 06 - 15),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    for (bond, message) in [
        (&floating, "no level fixed coupon"),
        (&annual, "does not pay semiannually"),
        (&callable, "exercise rights"),
    ] {
        let error = ust_conversion_factor(UstContract::Zn, bond, month).expect_err(message);
        assert!(error.to_string().contains(message), "{error}");
    }
    let error = ust_conversion_factor(UstContract::Zn, &plain, date!(2032 - 07 - 01))
        .expect_err("matured before delivery");
    assert!(error.to_string().contains("not after the delivery month"));
}

#[test]
fn contract_parses_its_product_code() {
    for (code, contract) in [
        ("ZT", UstContract::Zt),
        ("Z3N", UstContract::Z3n),
        ("ZF", UstContract::Zf),
        ("ZN", UstContract::Zn),
        ("TN", UstContract::Tn),
        ("TWE", UstContract::Twe),
        ("ZB", UstContract::Zb),
        ("UB", UstContract::Ub),
    ] {
        assert_eq!(code.parse::<UstContract>().expect("known code"), contract);
    }
    assert!("TY".parse::<UstContract>().is_err());
}

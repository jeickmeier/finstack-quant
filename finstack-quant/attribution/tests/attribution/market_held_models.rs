//! Market-held calibrated models restore with their factor family
//! (audit 2026-12-06, Q4).
//!
//! A cap/floor priced off the market's Hull–White calibration moves when that
//! calibration's volatility moves; a tranche priced off a Student-t fit moves
//! when its degrees of freedom move. Before the fix no restore family carried
//! these stores, so restoring VOL / CORRELATION to T0 left the T1 models in
//! place and the model move landed in residual (Parallel) or never left the
//! running market (Waterfall).

use finstack_quant_attribution::{MarketRestoreFlags, MarketSnapshot};
use finstack_quant_core::market_data::context::{
    CapFloorHullWhiteKey, CapFloorHullWhiteModel, CapFloorHullWhiteVolatility, MarketContext,
    StudentTFit,
};
use finstack_quant_core::types::{CurveId, IndexId};
use time::macros::date;

fn key() -> CapFloorHullWhiteKey {
    CapFloorHullWhiteKey {
        discount_curve_id: CurveId::new("USD-OIS"),
        forward_curve_id: CurveId::new("USD-SOFR-3M"),
        index_id: IndexId::new("USD-SOFR-3M"),
    }
}

fn with_models(sigma: f64, degrees_of_freedom: f64) -> MarketContext {
    let mut market = MarketContext::new();
    market
        .insert_cap_floor_hw1f_mut(CapFloorHullWhiteModel {
            key: key(),
            base_date: date!(2025 - 01 - 02),
            kappa: 0.03,
            volatility: CapFloorHullWhiteVolatility::Scalar(sigma),
        })
        .unwrap();
    market
        .insert_student_t_fit_mut(StudentTFit {
            id: "CDX-3-7-T".into(),
            quote_id: "CDX-3-7".into(),
            index_id: "CDX.NA.IG".into(),
            series: 42,
            index_version: 1,
            maturity: date!(2029 - 12 - 20),
            attachment: 0.03,
            detachment: 0.07,
            discount_curve_id: CurveId::new("USD-OIS"),
            base_date: date!(2025 - 01 - 02),
            degrees_of_freedom,
            correlation: 0.3,
        })
        .unwrap();
    market
}

#[test]
fn vol_restore_carries_hull_white_and_correlation_restore_carries_student_t() {
    let opening = with_models(0.010, 5.0);
    let closing = with_models(0.015, 8.0);

    let vol = MarketSnapshot::extract(&opening, MarketRestoreFlags::VOL);
    let restored = MarketSnapshot::restore_market(&closing, &vol, MarketRestoreFlags::VOL).unwrap();
    assert_eq!(
        restored.get_cap_floor_hw1f(&key()).unwrap().volatility,
        CapFloorHullWhiteVolatility::Scalar(0.010),
        "VOL restores the opening Hull–White volatility"
    );
    assert_eq!(
        restored
            .get_student_t_fit("CDX-3-7-T")
            .unwrap()
            .degrees_of_freedom,
        8.0,
        "VOL leaves the Student-t fit at T1"
    );

    let correlation = MarketSnapshot::extract(&opening, MarketRestoreFlags::CORRELATION);
    let restored =
        MarketSnapshot::restore_market(&closing, &correlation, MarketRestoreFlags::CORRELATION)
            .unwrap();
    assert_eq!(
        restored
            .get_student_t_fit("CDX-3-7-T")
            .unwrap()
            .degrees_of_freedom,
        5.0,
        "CORRELATION restores the opening Student-t fit"
    );
    assert_eq!(
        restored.get_cap_floor_hw1f(&key()).unwrap().volatility,
        CapFloorHullWhiteVolatility::Scalar(0.015),
        "CORRELATION leaves the Hull–White model at T1"
    );
}

//! Contract dates, market dependencies, and settlement marks for IR futures.

use super::utils::listed_terms;
use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::types::{Attributes, CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::Position;
use finstack_quant_valuations_rates::ir_future::{FutureContractSpecs, InterestRateFuture};
use time::macros::date;

#[test]
fn market_dependencies_include_optional_convexity_volatility() {
    let mut future = InterestRateFuture::example().expect("example future");
    let vol_surface_id = CurveId::new("USD-SR3-NORMAL-VOL");
    future.vol_surface_id = Some(vol_surface_id.clone());

    let deps =
        finstack_quant_valuations_core::instruments::Instrument::market_dependencies(&future)
            .expect("dependencies");
    assert_eq!(deps.volatility_dependencies.len(), 1);
    let dependency = &deps.volatility_dependencies[0];
    assert_eq!(dependency.vol_surface_id, vol_surface_id);
    assert_eq!(dependency.spot_id, None);
    assert_eq!(dependency.reference_strike, None);
}

#[test]
fn ir_future_rejects_missing_explicit_dates() {
    let err = InterestRateFuture::builder()
        .id(InstrumentId::new("IRF-MISSING-DATES"))
        .terms(listed_terms(
            1.0,
            date!(2025 - 03 - 17),
            95.50,
            Position::Long,
        ))
        .day_count(DayCount::Act360)
        .contract_specs(FutureContractSpecs {
            face_value: 1_000_000.0,
            tick_size: 0.0025,
            delivery_months: 3,
            convexity_adjustment: None,
        })
        .discount_curve_id(CurveId::new("USD-OIS"))
        .forward_curve_id(CurveId::new("USD-SOFR-3M"))
        .index_id_opt(Some("USD-SOFR-3M".into()))
        .compounding(FloatingLegCompounding::Simple)
        .attributes(Attributes::new())
        .build()
        .expect_err("missing explicit dates must be rejected");

    assert!(err.to_string().contains("fixing_date"), "{err}");
}

#[test]
fn ir_future_respects_explicit_date_overrides() {
    let irf = InterestRateFuture::builder()
        .id(InstrumentId::new("IRF-EXPLICIT-DATES"))
        .terms(listed_terms(
            1.0,
            date!(2025 - 03 - 17),
            95.50,
            Position::Long,
        ))
        .fixing_date_opt(Some(date!(2025 - 03 - 18)))
        .period_start_opt(Some(date!(2025 - 03 - 20)))
        .period_end_opt(Some(date!(2025 - 06 - 20)))
        .day_count(DayCount::Act360)
        .contract_specs(FutureContractSpecs {
            face_value: 1_000_000.0,
            tick_size: 0.0025,
            delivery_months: 3,
            convexity_adjustment: None,
        })
        .discount_curve_id(CurveId::new("USD-OIS"))
        .forward_curve_id(CurveId::new("USD-SOFR-3M"))
        .index_id_opt(Some("USD-SOFR-3M".into()))
        .compounding(FloatingLegCompounding::Simple)
        .attributes(Attributes::new())
        .build()
        .expect("build");

    let (_fixing, period_start, period_end) = irf.resolve_dates().expect("resolve dates");
    assert_eq!(period_start, date!(2025 - 03 - 20));
    assert_eq!(period_end, date!(2025 - 06 - 20));
}

#[test]
fn term_future_requires_official_settlement_after_settlement_date() {
    let mut future = InterestRateFuture::example().expect("example future");
    let err = future
        .npv_raw(&MarketContext::new(), date!(2025 - 03 - 18))
        .expect_err("post-settlement without official settlement_price must error (Rec 01 §5)");
    assert!(
        err.to_string().contains("requires settlement_price"),
        "{err}"
    );

    future.terms.settlement_price = Some(96.0);
    let value = future
        .npv_raw(&MarketContext::new(), date!(2025 - 03 - 18))
        .expect("post-settlement fixed final mark uses settlement_price without model curves");
    // Entry 95.50 -> settlement 96.00: +0.50 points * 1 contract * 2500 = +1250.
    assert!((value - 1_250.0).abs() < 1.0e-12, "got {value}");
}

#[test]
fn in_arrears_future_uses_official_settlement_after_last_trading_date() {
    let mut future = InterestRateFuture::example().expect("example future");
    future.compounding = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
    future.fixing_date = future.period_end;
    future.terms.settlement_date = future.period_end.expect("period end");
    future.terms.settlement_price = Some(96.0);

    let mark = future
        .mark_price(&MarketContext::new(), date!(2025 - 03 - 18))
        .expect("official settlement mark");
    assert_eq!(mark, 96.0);
    // Official settlement gains half a point at USD 2,500 per point.
    let expected = 1_250.0;
    let value = future
        .npv_raw(&MarketContext::new(), date!(2025 - 03 - 18))
        .expect("post-expiry in-arrears value");
    assert!((value - expected).abs() < 1.0e-12);
}

#[test]
fn ir_future_rejects_missing_explicit_index_id() {
    let irf = InterestRateFuture::builder()
        .id(InstrumentId::new("IRF-MISSING-INDEX"))
        .terms(listed_terms(
            1.0,
            date!(2025 - 03 - 17),
            95.50,
            Position::Long,
        ))
        .fixing_date_opt(Some(date!(2025 - 03 - 17)))
        .period_start_opt(Some(date!(2025 - 03 - 19)))
        .period_end_opt(Some(date!(2025 - 06 - 18)))
        .day_count(DayCount::Act360)
        .contract_specs(FutureContractSpecs {
            face_value: 1_000_000.0,
            tick_size: 0.0025,
            delivery_months: 3,
            convexity_adjustment: Some(0.0),
        })
        .discount_curve_id(CurveId::new("USD-OIS"))
        .forward_curve_id(CurveId::new("USD-SOFR-3M"))
        .compounding(FloatingLegCompounding::Simple)
        .attributes(Attributes::new())
        .build()
        .expect("build");
    let err = irf
        .model_settlement_rate(&MarketContext::new(), date!(2025 - 03 - 01))
        .expect_err("curve-ID fixing fallback is retired");
    assert!(err.to_string().contains("index_id"), "{err}");
}

#[test]
fn ir_future_rejects_pre_curve_or_straddling_projection_period() {
    let future = InterestRateFuture::builder()
        .id(InstrumentId::new("IRF-PRE-BASE"))
        .terms(listed_terms(
            1.0,
            date!(2025 - 01 - 15),
            95.0,
            Position::Long,
        ))
        .fixing_date_opt(Some(date!(2025 - 01 - 15)))
        .period_start_opt(Some(date!(2025 - 01 - 17)))
        .period_end_opt(Some(date!(2025 - 04 - 17)))
        .day_count(DayCount::Act360)
        .contract_specs(FutureContractSpecs {
            face_value: 1_000_000.0,
            tick_size: 0.0025,
            delivery_months: 3,
            convexity_adjustment: Some(0.0),
        })
        .discount_curve_id(CurveId::new("USD-OIS"))
        .forward_curve_id(CurveId::new("USD-SOFR-3M"))
        .index_id_opt(Some("USD-SOFR-3M".into()))
        .compounding(FloatingLegCompounding::Simple)
        .attributes(Attributes::new())
        .build()
        .expect("future");
    let market = MarketContext::new()
        .insert(
            ForwardCurve::flat(
                "USD-SOFR-3M",
                date!(2025 - 02 - 01),
                0.04,
                finstack_quant_core::dates::DayCount::Act365F,
            )
            .expect("forward curve"),
        )
        .expect("insert market curve");

    let error = future
        .model_settlement_rate(&market, date!(2025 - 02 - 01))
        .expect_err("pre-base futures period must not be clamped");
    let message = error.to_string();
    assert!(
        message.contains("FIXING:USD-SOFR-3M") && message.contains("2025-01-15"),
        "{message}"
    );
}

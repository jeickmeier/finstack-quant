//! Credit default swaps on a calibrated hazard curve, and their discount risk.
use super::cds::{RECOVERY, hazard_step, par_spreads};
use super::plan::{calibrate, plan};
use super::prior::discount_curve;
use finstack_quant_calibration::CalibrationMethod;
use finstack_quant_calibration::api::prior_market::PriorMarketObject;
use finstack_quant_calibration::quotes::Pillar;
use finstack_quant_calibration::recalibration::CachedRecalibrationProvider;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::credit_derivatives::cds::{
    CdsTradeParams, CreditDefaultSwap,
};
use finstack_quant_valuations::instruments::{Instrument, PayReceive, PricingOptions};
use finstack_quant_valuations::market::conventions::CdsConvention;
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations::results::ValuationResult;
use rust_decimal::Decimal;
use serde_json::json;
use std::sync::Arc;
use time::macros::date;

pub(super) const AS_OF: Date = date!(2025 - 01 - 01);

pub(super) fn pricing_options() -> PricingOptions {
    PricingOptions::default()
        .with_recalibration_provider(Arc::new(CachedRecalibrationProvider::default()))
}

pub(super) fn anniversary(years: i32) -> Date {
    AS_OF.replace_year(2025 + years).expect("anniversary")
}

/// Add a hazard curve calibrated from `(days, par spread in bp)` pillars. The curve
/// keeps its quotes, which spread and rate risk replay.
pub(super) fn with_calibrated_hazard<const N: usize>(
    discount: DiscountCurve,
    curve_id: &str,
    pillars: [(i64, f64); N],
) -> MarketContext {
    let quotes = pillars.map(|(days, bp)| (Pillar::Date(AS_OF + time::Duration::days(days)), bp));
    let step = hazard_step(
        curve_id,
        curve_id,
        AS_OF,
        "USD-OIS",
        CalibrationMethod::Bootstrap,
    );
    let mut envelope = plan("hazard", [("hazard", par_spreads(curve_id, quotes), step)]);
    envelope.prior_market = vec![PriorMarketObject::DiscountCurve(discount)];
    MarketContext::try_from(calibrate(&envelope).result.final_market).expect("calibrated market")
}

pub(super) fn create_cds(tenor_years: i32) -> CreditDefaultSwap {
    CreditDefaultSwap::from_convention(
        CdsConvention::IsdaNa,
        Decimal::ONE_HUNDRED,
        CdsTradeParams {
            id: format!("CDS-{tenor_years}Y").into(),
            notional: Money::from((10_000_000_i64, Currency::USD)),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start: AS_OF,
            end: anniversary(tenor_years),
            recovery_rate: RECOVERY,
            discount_curve_id: "USD-OIS".into(),
            credit_curve_id: "ACME-HAZARD".into(),
        },
    )
    .expect("valid CDS")
}

pub(super) fn create_cds_market(calibrated: bool) -> MarketContext {
    let discount = discount_curve(AS_OF);
    if calibrated {
        return with_calibrated_hazard(
            discount,
            "ACME-HAZARD",
            [(365, 100.0), (1095, 110.0), (1825, 120.0), (3650, 150.0)],
        );
    }
    // Annual ACT/365F intensities near the calibrated ones, on the same dates.
    let hazard = HazardCurve::from_dates(
        "ACME-HAZARD",
        AS_OF,
        &[
            (date!(2026 - 01 - 01), 0.0169),
            (date!(2028 - 01 - 01), 0.0194),
            (date!(2029 - 12 - 31), 0.0230),
            (date!(2034 - 12 - 30), 0.0321),
        ],
        DayCount::Act365F,
        RECOVERY,
        None,
    )
    .expect("direct intensities");
    MarketContext::new()
        .insert(discount)
        .expect("insert discount curve")
        .insert(hazard)
        .expect("insert hazard curve")
}

/// Two maturities on one hazard curve, repriced under shocks of the discount curve.
pub(super) struct DiscountReplay {
    market: MarketContext,
    config: FinstackConfig,
    trades: [CreditDefaultSwap; 2],
}

impl DiscountReplay {
    pub(super) fn new(calibrated: bool) -> Self {
        let market = create_cds_market(calibrated);
        let hazard = market.get_hazard("ACME-HAZARD").expect("hazard");
        assert_eq!(hazard.hazard_calibration().is_some(), calibrated);
        let mut config = FinstackConfig::default();
        config
            .extensions
            .insert(
                "valuations.sensitivities.v1",
                json!({"dv01_buckets_years": [0.25, 0.5, 1., 2., 3., 4., 5., 6., 7., 8., 10.]}),
            )
            .expect("discount grid");
        Self {
            market,
            config,
            trades: [create_cds(5), create_cds(10)],
        }
    }

    /// Price both trades with one recalibration provider, or with one each.
    pub(super) fn price(&self, shared: bool) -> [ValuationResult; 2] {
        let first = pricing_options().with_config(&self.config);
        let second = if shared {
            first.clone()
        } else {
            pricing_options().with_config(&self.config)
        };
        let reprice = |trade: &CreditDefaultSwap, options| {
            trade
                .price_with_metrics(
                    &self.market,
                    AS_OF,
                    &[MetricId::Dv01, MetricId::BucketedDv01],
                    options,
                )
                .expect("CDS parallel and bucketed discount risk")
        };
        [
            reprice(&self.trades[0], first),
            reprice(&self.trades[1], second),
        ]
    }
}

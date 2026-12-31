//! Shared linked overnight IRS and independent deposit for regression and timing checks.

use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::bumps::{BumpSpec, MarketDataTarget};
use finstack_quant_core::market_data::context::{MarketContext, MarketContextState};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, OvernightProjection};
use finstack_quant_core::money::Money;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::dependencies::MarketFactorKey;
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_portfolio::valuation::{
    PortfolioValuation, PortfolioValuationOptions, RequestedMetrics,
};
use finstack_quant_valuations::instruments::rates::deposit::Deposit;
use finstack_quant_valuations::instruments::rates::irs::InterestRateSwap;
use finstack_quant_valuations::instruments::{Instrument, RatesCurveKind};
use finstack_quant_valuations::metrics::MetricId;
use std::sync::Arc;
use time::macros::date;

pub(crate) struct LinkedBook {
    pub(crate) portfolio: Portfolio,
    pub(crate) opening: MarketContext,
    pub(crate) bumped: MarketContext,
    pub(crate) source: MarketFactorKey,
    pub(crate) options: PortfolioValuationOptions,
    pub(crate) custom: FinstackConfig,
}

pub(crate) fn fixture() -> LinkedBook {
    let as_of = date!(2023 - 12 - 20);
    let base_date = date!(2023 - 12 - 15);
    let mut swap = InterestRateSwap::example().expect("swap");
    swap.float_leg.compounding = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
    swap.float_leg.index_id = "USD-SOFR-OIS".into();
    swap.float_leg.forward_curve_id = "SOFR-PROJECTION".into();
    swap.float_leg.reset_lag_days = 0;
    swap.float_leg.fixing_calendar_id = Some("sofr".into());
    let source = swap.fixed_leg.discount_curve_id.clone();
    let curve =
        DiscountCurve::flat(source.as_str(), base_date, 0.035, DayCount::Act365F).expect("source");
    let market = MarketContext::new().insert(curve).expect("source market");
    let mut state = MarketContextState::try_from(&market).expect("snapshot");
    state.overnight_projections.insert(
        source.clone(),
        OvernightProjection {
            index_id: swap.float_leg.index_id.clone(),
            projection_curve_id: swap.float_leg.forward_curve_id.clone(),
        },
    );
    let collateral =
        DiscountCurve::flat("USD-COLLATERAL", as_of, 0.04, DayCount::Act365F).expect("collateral");
    swap.fixed_leg.discount_curve_id = collateral.id().clone();
    swap.float_leg.discount_curve_id = collateral.id().clone();
    let market = MarketContext::try_from(state)
        .expect("restore")
        .condition(as_of)
        .expect("condition")
        .insert(collateral)
        .expect("collateral market");
    let deposit = Deposit::builder()
        .id("CASH".into())
        .notional(Money::from((100_000_i64, Currency::USD)))
        .start_date(as_of)
        .maturity(date!(2024 - 03 - 20))
        .day_count(DayCount::Act360)
        .discount_curve_id("USD-COLLATERAL".into())
        .fixed_rate_opt(Some(rust_decimal_macros::dec!(0.04)))
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .expect("deposit");
    let portfolio = Portfolio::builder("LINKED")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E"))
        .position(
            Position::new(
                "P",
                "E",
                swap.id().to_owned(),
                Arc::new(swap),
                1.0,
                PositionUnit::Units,
            )
            .expect("swap"),
        )
        .position(
            Position::new(
                "CASH",
                "E",
                "CASH",
                Arc::new(deposit),
                1.0,
                PositionUnit::Units,
            )
            .expect("deposit"),
        )
        .build()
        .expect("book");
    let opts = PortfolioValuationOptions {
        metrics: RequestedMetrics::Only(vec![MetricId::Dv01, MetricId::BucketedDv01]),
        strict_risk: true,
    };
    let bumped = market
        .bump([
            MarketDataTarget::DiscountCurve(source.clone()).into_bump(BumpSpec::parallel_bp(10.0))
        ])
        .expect("source shock");
    let changed = MarketFactorKey::curve(source, RatesCurveKind::Discount);
    let mut custom = FinstackConfig::default();
    custom
        .extensions
        .insert(
            "valuations.sensitivities.v1",
            serde_json::json!({"dv01_buckets_years": [4.0, 6.0]}),
        )
        .expect("config");
    LinkedBook {
        portfolio,
        opening: market,
        bumped,
        source: changed,
        options: opts,
        custom,
    }
}

pub(crate) fn buckets(value: &PortfolioValuation) -> Vec<&str> {
    let mut keys: Vec<_> = value.position_values["P"]
        .valuation_result
        .as_ref()
        .expect("priced row")
        .get_measures()
        .keys()
        .map(MetricId::as_str)
        .filter_map(|key| key.strip_prefix("bucketed_dv01::USD-OIS::"))
        .collect();
    keys.sort_unstable();
    keys
}

pub(crate) fn repriced(base: &PortfolioValuation, next: &PortfolioValuation) -> Vec<String> {
    next.position_values
        .iter()
        .filter_map(|(id, row)| {
            let previous = base.position_values[id]
                .valuation_result
                .as_ref()
                .expect("base result");
            let current = row.valuation_result.as_ref().expect("new result");
            (!Arc::ptr_eq(previous, current)).then(|| id.to_string())
        })
        .collect()
}

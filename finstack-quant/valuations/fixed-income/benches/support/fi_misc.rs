//! Revolver and agency MBS cases and their markets.

use crate::discount::discount_curve;
use finstack_quant_cashflows::builder::{PrepaymentModelSpec, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DateExt, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_fixed_income::mbs_passthrough::{
    AgencyMbsPassthrough, AgencyProgram, PoolType,
};
use finstack_quant_valuations_fixed_income::revolving_credit::{
    DrawRepaySpec, RevolvingCredit, RevolvingCreditFees, StochasticUtilizationSpec,
    UtilizationProcess,
};
use rust_decimal::Decimal;
use time::macros::date;

pub(crate) const AS_OF: Date = date!(2025 - 01 - 01);

pub(crate) fn discount_market() -> MarketContext {
    MarketContext::new()
        .insert(discount_curve("USD-OIS", AS_OF, InterpStyle::LogLinear))
        .expect("insert market curve")
}

pub(crate) fn revolving_credit_floating(maturity: Date) -> RevolvingCredit {
    RevolvingCredit::builder()
        .id("RC-BENCH".into())
        .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(AS_OF)
        .maturity(maturity)
        .rate(RateSpec::Floating(
            finstack_quant_cashflows::builder::FloatingRateSpec {
                index_id: "USD-SOFR-3M".into(),
                forward_curve_id: Some("USD-SOFR-3M".into()),
                spread_bp: Decimal::ONE_HUNDRED,
                gearing: Decimal::ONE,
                gearing_includes_spread: true,
                index_floor_bp: None,
                all_in_floor_bp: None,
                all_in_cap_bp: None,
                index_cap_bp: None,
                overnight_index_constraints: None,
                reset_lag_days: 2,
                fixing_calendar_id: None,
                compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
                overnight_basis: None,
                index_day_count: None,
            },
        ))
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(25.0, 10.0, 0.0).expect("fees"))
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.40)
        .build()
        .expect("revolver")
}

pub(crate) fn revolving_credit_market() -> MarketContext {
    let fwd =
        finstack_quant_core::market_data::term_structures::ForwardCurve::builder("USD-SOFR-3M")
            .base_date(AS_OF)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([
                (0.0, 1.0),
                (0.125, 0.994973612276838),
                (0.25, 0.989895150547585),
                (0.375, 0.984765672057704),
                (0.5, 0.979586240541114),
                (0.625, 0.974357925855023),
                (0.75, 0.969081803614301),
                (0.875, 0.963758954825533),
                (1.0, 0.958390465520947),
                (1.125, 0.953003484725143),
                (1.25, 0.947624573195168),
                (1.375, 0.942253936808714),
                (1.5, 0.93689177969888),
                (1.625, 0.931538304244979),
                (1.75, 0.926193711063598),
                (1.875, 0.920858198999918),
                (2.0, 0.915531965119288),
                (2.125, 0.910215204699056),
                (2.25, 0.90490811122066),
                (2.375, 0.899610876361968),
                (2.5, 0.894323689989879),
                (2.625, 0.889046740153173),
                (2.75, 0.883780213075625),
                (2.875, 0.878524293149362),
                (3.0, 0.873279162928479),
                (3.125, 0.868048393930323),
                (3.25, 0.862835474291493),
                (3.375, 0.857640459233966),
                (3.5, 0.852463402810924),
                (3.625, 0.847304357910418),
                (3.75, 0.842163376259109),
                (3.875, 0.837040508426073),
                (4.0, 0.831935803826672),
                (4.125, 0.826849310726495),
                (4.25, 0.821781076245362),
                (4.375, 0.816731146361392),
                (4.5, 0.811699565915137),
                (4.625, 0.806686378613781),
                (4.75, 0.801691627035395),
                (4.875, 0.79671535263326),
                (5.0, 0.791757595740247),
                (5.125, 0.786818395573262),
                (5.25, 0.781897790237742),
                (5.375, 0.77699581673222),
                (5.5, 0.772112510952935),
                (5.625, 0.767247907698516),
                (5.75, 0.762402040674702),
                (5.875, 0.757574942499135),
                (6.0, 0.752766644706196),
                (6.125, 0.747977177751902),
                (6.25, 0.743206571018849),
                (6.375, 0.738454852821215),
                (6.5, 0.733722050409809),
                (6.625, 0.729008189977171),
                (6.75, 0.724313296662723),
                (6.875, 0.719637394557969),
                (7.0, 0.714980506711743),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("forward curve");
    let fixings = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        vec![(date!(2024 - 12 - 30), 0.04)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("revolver reset fixing");
    discount_market()
        .insert(fwd)
        .expect("insert market curve")
        .insert_series(fixings)
}

/// A 3-year floating revolver with mean-reverting utilization and 512 paths.
pub(crate) fn stochastic_revolver() -> RevolvingCredit {
    let mut facility = revolving_credit_floating(date!(2028 - 01 - 01));
    if let RateSpec::Floating(spec) = &mut facility.rate {
        // Reset on the valuation date: no historical fixing is needed.
        spec.reset_lag_days = 0;
    }
    facility.draw_repay_spec = DrawRepaySpec::Stochastic(Box::new(StochasticUtilizationSpec {
        utilization_process: UtilizationProcess::MeanReverting {
            theta: 0.6,
            kappa: 1.0,
            sigma: 0.2,
            spread_sensitivity: 0.0,
        },
        mc_config: None,
    }));
    // 256 antithetic estimators simulate 512 paths.
    facility.instrument_pricing_overrides = facility
        .instrument_pricing_overrides
        .clone()
        .with_mc_paths(256)
        .with_mc_antithetic(true);
    facility
}

/// A quoted agency pool, its market and its valuation date.
///
/// `act360` selects an Act/360 pool at a mid-month date.
pub(crate) fn mbs_oas(
    paths: usize,
    months: u32,
    agency: AgencyProgram,
    stated_delay_days: Option<u32>,
    act360: bool,
    seasoned: bool,
) -> (AgencyMbsPassthrough, MarketContext, Date) {
    let as_of = if act360 {
        date!(2026 - 01 - 15)
    } else {
        date!(2025 - 01 - 01)
    };
    let accrual_start = as_of.replace_day(1).expect("accrual month");
    let issue_date = if seasoned {
        date!(2021 - 01 - 01)
    } else {
        accrual_start
    };
    let maturity = accrual_start
        .add_months(i32::try_from(months).expect("bounded WAM"))
        .expect("contractual maturity");
    let payment_rule = if stated_delay_days == Some(15) {
        finstack_quant_valuations_fixed_income::mbs_passthrough::MbsPaymentRule::new(
            1,
            finstack_quant_valuations_fixed_income::mbs_passthrough::PaymentDayRule::ExactDay(15),
            finstack_quant_core::dates::BusinessDayConvention::Following,
            "usny",
        )
        .expect("15th payment rule")
    } else {
        finstack_quant_valuations_fixed_income::mbs_passthrough::MbsPaymentRule::for_agency(
            agency, "usny",
        )
        .expect("agency payment rule")
    };
    let mut mbs = AgencyMbsPassthrough::builder()
        .id(InstrumentId::new("MBS-OAS"))
        .pool_id("MBS-OAS-POOL".into())
        .agency(agency)
        .pool_type(PoolType::Generic)
        .original_face(Money::from((1_000_000_i64, Currency::USD)))
        .current_face(Money::from((
            if act360 { 850_000_i64 } else { 1_000_000_i64 },
            Currency::USD,
        )))
        .wac(0.045)
        .coupon(0.04)
        .servicing_fee_bp(25.0)
        .guarantee_fee_bp(25.0)
        .wam_months(months)
        .issue_date(issue_date)
        .issue_loan_age_months(0)
        .maturity(maturity)
        .payment_rule(payment_rule)
        .last_paid_accrual_end_opt(None)
        .prepayment_spec(PrepaymentModelSpec::psa(1.0).expect("valid model"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .day_count(if act360 {
            DayCount::Act360
        } else {
            DayCount::Thirty360
        })
        .build()
        .expect("MBS fixture");
    mbs.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(95.0);
    let model = &mut mbs.instrument_pricing_overrides.model_config;
    model.mc_paths = Some(paths);
    model.hw1f_mean_reversion = Some(0.05);
    model.hw1f_sigma = Some(0.01);
    model.mc_seed_scenario = Some("base".into());
    let market = MarketContext::new()
        .insert(discount_curve("USD-OIS", as_of, InterpStyle::LogLinear))
        .expect("insert market curve");
    (mbs, market, as_of)
}

//! Shared, test-only fixture descriptors and exact numerical capture helpers.
//!
//! Included by the integration panel and both owner-local unit-test panels.

#![allow(dead_code)]

use super::fi::bond::{Bond, CallPut, CallPutSchedule};
use super::fi::term_loan::{LoanCall, LoanCallSchedule, LoanCallType, TermLoan};
use finstack_quant_cashflows::accrual::{AccrualIndex, accrued_interest};
use finstack_quant_cashflows::builder::{AmortizationSpec, CashFlowSchedule, CouponType, RateSpec};
use finstack_quant_core::canonical::{CANONICAL_VERSION, content_hash};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId, Rate};
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;
use serde_json::{Value, json};
use time::macros::date;

pub(super) const AI_BOUND_USD: f64 = 1e-7;
pub(super) const IMMEDIATE_CALL_BOUND_USD: f64 = 1.0;
pub(super) const WINDOWED_BOND_ID: &str = "ccm_i3_consumer/windowed_bond_hw_100";
pub(super) const CALLABLE_LOAN_ID: &str = "ccm_i3_consumer/callable_loan_100";
pub(super) const IMMEDIATE_LOAN_ID: &str = "ccm_i3_consumer/immediate_par_loan";
pub(super) const PIK_LOAN_ID: &str = "ccm_i3_consumer/pik_loan_claims";

pub(super) fn close(actual: f64, expected: f64, bound: f64) {
    assert!(actual.is_finite() && expected.is_finite());
    assert!(
        (actual - expected).abs() <= bound,
        "actual {actual}, expected {expected}, absolute bound {bound} USD"
    );
}

pub(super) fn scalar(value: f64) -> Value {
    assert!(value.is_finite());
    json!({"value": value, "f64_bits_hex": format!("{:016x}", value.to_bits())})
}

pub(super) fn money(value: Money) -> Value {
    let decimal = value.amount_decimal();
    json!({
        "wire": value,
        "currency": value.currency().to_string(),
        "decimal": decimal.to_string(),
        "decimal_mantissa": decimal.mantissa().to_string(),
        "decimal_scale": decimal.scale(),
        "decimal_bytes": decimal.serialize(),
        "float": scalar(value.amount()),
    })
}

pub(super) fn schedule(schedule: &CashFlowSchedule) -> Value {
    schedule.validate().expect("consumer schedule validates");
    let rows: Vec<_> = schedule
        .get_flows()
        .iter()
        .enumerate()
        .map(|(ordinal, flow)| {
            json!({
                "ordinal": ordinal, "date": flow.get_date().to_string(), "kind": flow.get_kind(),
                "amount": money(flow.get_amount()), "reset_date": flow.get_reset_date(),
                "principal_date": flow.get_balance_date(),
                "principal_delta": flow.get_principal_delta().map(money),
                "accrual_factor": scalar(flow.get_accrual_factor()), "rate": flow.get_rate().map(scalar),
                "accrual": flow.get_accrual(),
                "projected_index_rate": flow.get_accrual().as_ref().and_then(|a| a.get_projected_index_rate()).map(scalar),
            })
        })
        .collect();
    let fixings: Vec<_> = schedule.get_meta().projected_fixings.iter().map(|fixing| {
        json!({"index_id": fixing.index_id(), "date": fixing.date().to_string(), "value": scalar(fixing.value())})
    }).collect();
    json!({
        "wire": schedule, "rows": rows, "notional": schedule.get_opening(),
        "meta": schedule.get_meta(), "normalized_fixings_with_bits": fixings,
        "flow_count": schedule.get_flows().len(), "coupon_count": schedule.coupons().count(),
    })
}

pub(super) fn bond_market() -> MarketContext {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(date!(2025 - 01 - 01))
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
        .expect("windowed bond market");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

pub(super) fn windowed_bond() -> Bond {
    let mut bond = {
        let __issue = date!(2025 - 01 - 01);
        let __maturity = date!(2035 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.05).expect("coupon");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention: BusinessDayConvention::Following,
                    calendar_id: Some("usny".into()),
                    stub: StubKind::ShortFront,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            super::fi::bond::Bond::builder()
                .id("CCM-I3-WINDOWED-BOND".into())
                .notional(Money::from((100_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(super::fi::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(super::fi::bond::BondSettlementConvention {
                    settlement_days: 1,
                    settlement_calendar_id: Some("usny".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: Some("usny".into()),
                })
                .build()
        })
    }
    .expect("windowed bond");
    bond.instrument_pricing_overrides = InstrumentPricingOverrides::default()
        .with_hw1f_sigma(0.01)
        .with_hw1f_mean_reversion(0.03)
        .with_tree_steps(100);
    bond.instrument_pricing_overrides.model_config.tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    bond.tree_grid_policy = Some(super::fi::bond::TreeGridPolicy::SnappedSteps);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2030 - 01 - 01),
            end: date!(2035 - 01 - 01),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    bond
}

pub(super) fn loan_market(as_of: Date) -> MarketContext {
    MarketContext::new()
        .insert(flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360))
        .expect("insert market curve")
}

pub(super) fn callable_loan() -> TermLoan {
    TermLoan::builder()
        .id(InstrumentId::new("CCM-I3-CALLABLE-LOAN"))
        .currency(Currency::USD)
        .notional_limit(Money::from((10_000_000_i64, Currency::USD)))
        .issue_date(date!(2025 - 01 - 01))
        .maturity(date!(2030 - 01 - 01))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        })
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .calendar_id_opt(None)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .credit_curve_id_opt(None)
        .amortization(AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .oid_eir_opt(None)
        .call_schedule_opt(Some(LoanCallSchedule {
            calls: vec![LoanCall {
                date: date!(2027 - 01 - 01),
                price_pct_of_par: 101.0,
                call_type: LoanCallType::Hard,
            }],
        }))
        .settlement_days(1)
        .instrument_pricing_overrides({
            let mut overrides = InstrumentPricingOverrides::default().with_hw1f_sigma(0.01);
            overrides.model_config.substeps_per_day = Some(1);
            overrides
        })
        .attributes(Default::default())
        .build()
        .expect("callable loan")
}

pub(super) fn immediate_loan() -> TermLoan {
    let mut loan = callable_loan();
    loan.id = InstrumentId::new("CCM-I3-IMMEDIATE-LOAN");
    loan.settlement_days = 0;
    loan.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.0);
    loan.call_schedule = Some(LoanCallSchedule {
        calls: vec![LoanCall {
            date: date!(2025 - 02 - 15),
            price_pct_of_par: 100.0,
            call_type: LoanCallType::Hard,
        }],
    });
    loan
}

pub(super) fn pik_loan(amortizing: bool) -> TermLoan {
    let mut loan = callable_loan();
    loan.id = InstrumentId::new(if amortizing {
        "CCM-I3-PIK-AMORT"
    } else {
        "CCM-I3-PIK"
    });
    loan.maturity = date!(2027 - 01 - 01);
    loan.notional_limit = Money::from((100_i64, Currency::USD));
    loan.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(10, 2),
    };
    loan.frequency = Tenor::annual();
    loan.day_count = DayCount::Thirty360;
    loan.business_day_convention = BusinessDayConvention::Unadjusted;
    loan.coupon_type = CouponType::Pik;
    loan.amortization = if amortizing {
        AmortizationSpec::PercentOfRemainingPerPeriod {
            fraction: rust_decimal::Decimal::new(5, 1),
        }
    } else {
        AmortizationSpec::None
    };
    loan.call_schedule = None;
    loan.settlement_days = 0;
    loan
}

// Offline USD schedule worksheet. Fixed cash accrual uses US 30/360
// on the bond and ACT/360 on the loan, with contractual start dates and
// entitlement up to the adjusted payment. The loan tree has 100 equal
// ACT/365F steps from Jan 2, 2025 (term_loan/HO_LEE_REFERENCES.md).
// Its 101% calls use 5% continuous ACT/360 carry
// from the nearest calendar day to the actual step time. A bond call
// dated on a weekend or holiday settles on the next Federal Reserve
// business day at 100 plus interest accrued to the call date on coupons
// paid after settlement; the settlement node holds the lowest such price
// of the calls settling there. The final coupon is paid separately on
// Jan 2, 2035, the actual terminal settlement node, leaving par due.
#[derive(serde::Deserialize)]
pub(super) struct Query {
    pub date: String,
    pub cash_usd: f64,
    pub active_rows: Vec<usize>,
    pub dirty_usd: Option<f64>,
    pub settlement: Option<String>,
    pub node_date: Option<String>,
    pub node_call_usd: Option<f64>,
    pub step: Option<usize>,
    pub timed_usd: Option<f64>,
}

#[derive(serde::Deserialize)]
pub(super) struct References {
    pub bond_diagnostics: Vec<Query>,
    pub loan_diagnostics: Vec<Query>,
    pub pik_diagnostics: Vec<Query>,
    pub bond_calls: Vec<Query>,
    pub loan_calls: Vec<Query>,
    pub loan_coupons: Vec<f64>,
}

/// Date of an ISO `YYYY-MM-DD` reference string.
pub(super) fn iso_date(text: &str) -> Date {
    let parts: Vec<i32> = text
        .split('-')
        .map(|part| part.parse().expect("numeric date part"))
        .collect();
    let month = time::Month::try_from(u8::try_from(parts[1]).expect("month")).expect("month");
    Date::from_calendar_date(parts[0], month, u8::try_from(parts[2]).expect("day"))
        .expect("reference date")
}

pub(super) fn references() -> References {
    serde_json::from_str(include_str!("cashflow_accrual_references.json"))
        .expect("cashflow accrual references")
}

pub(super) fn queries(
    schedule: &CashFlowSchedule,
    cfg: &[Option<Date>],
    dates: &[Date],
    references: &[Query],
) -> Value {
    assert_eq!(dates.len(), references.len(), "query count");
    let index = AccrualIndex::build(schedule, finstack_quant_core::currency::Currency::USD, cfg)
        .expect("consumer accrual index");
    let records: Vec<_> = dates
        .iter()
        .enumerate()
        .map(|(ordinal, &date)| {
            let reference = &references[ordinal];
            assert_eq!(date.to_string(), reference.date, "query {ordinal}");
            let value = index
                .get_accrued(date)
                .expect("consumer accrued query")
                .amount();
            let direct = accrued_interest(
                schedule,
                date,
                finstack_quant_core::currency::Currency::USD,
                cfg,
            )
            .expect("direct accrued query")
            .amount();
            let expected = reference.cash_usd;
            close(value, expected, AI_BOUND_USD);
            assert_eq!(
                value.to_bits(),
                direct.to_bits(),
                "direct and prepared query differ"
            );
            let active_rows = &reference.active_rows;
            json!({"ordinal": ordinal, "date": date.to_string(), "value": scalar(value),
            "direct_value": scalar(direct), "expected": scalar(expected),
            "absolute_error_usd": (value - expected).abs(), "bound_usd": AI_BOUND_USD,
            "expected_active_schedule_rows": active_rows})
        })
        .collect();
    json!({"config": cfg, "queries": records, "query_count": dates.len(),
        "date_provenance": "caller-supplied diagnostic dates"})
}

pub(super) fn export_destination() -> std::path::PathBuf {
    std::env::var_os("CCM_CASHFLOW_CONSUMER_EXPORT")
        .map(std::path::PathBuf::from)
        .expect("set CCM_CASHFLOW_CONSUMER_EXPORT to an explicit output directory")
}

pub(super) fn emit(record: Value) {
    let directory = export_destination();
    let fixture = record["fixture_id"].as_str().expect("fixture identifier");
    let panel = record["panel"].as_str().unwrap_or("public_controls");
    let filename = format!("{}__{panel}.json", fixture.replace('/', "_"));
    let document = json!({
        "schema": "ccm-cashflow-consumer-v1", "package": env!("CARGO_PKG_NAME"),
        "package_version": env!("CARGO_PKG_VERSION"),
        "canonical_version": CANONICAL_VERSION,
        "record_hash": content_hash(&record).expect("consumer record hash"),
        "source_label": std::env::var("CCM_CASHFLOW_CONSUMER_SOURCE").ok(),
        "capture_scope": "untimed numerical diagnostics; no latency or memory measurement",
        "candidate_requirement": "exact same-host C0 values, Decimal encodings, ordered dates, claims and float bits",
        "record": record,
    });
    std::fs::create_dir_all(&directory).expect("consumer export directory");
    std::fs::write(
        directory.join(filename),
        serde_json::to_vec_pretty(&document).expect("consumer capture JSON"),
    )
    .expect("consumer capture write");
}

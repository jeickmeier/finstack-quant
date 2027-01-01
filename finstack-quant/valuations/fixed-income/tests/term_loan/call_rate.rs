//! Term loans whose borrower follows the call-rate rule.
//!
//! Expected prices come from standard-library Python programs written from the
//! formulas in the term-loan pricing record. They share no code with the engine.

use finstack_quant_cashflows::builder::{AmortizationSpec, CouponType, FloatingRateSpec, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::pricing_overrides::{CallRateModel, ModelConfig};
use finstack_quant_valuations_fixed_income::term_loan::{
    LoanCall, LoanCallSchedule, LoanCallType, TermLoan, TermLoanTreePricer,
};
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;
use finstack_quant_valuations_test_support::test_helpers::flat_forward_curve;
use rust_decimal::Decimal;
use time::macros::date;

const ISSUE: Date = date!(2025 - 01 - 01);
/// Market-wide inputs of the approved rule.
const MARKET: CallRateModel = CallRateModel {
    base_rate: 0.22,
    premium_scale_points: 0.5,
    discount_halving_points: 1.25,
    maturity_refinanced_share: 0.9,
};
const NO_MATURITY_TERM: CallRateModel = CallRateModel {
    maturity_refinanced_share: 0.0,
    ..MARKET
};

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("valid money fixture")
}

/// USD 10 million quarterly ACT/360 loan, callable at par from issue.
fn loan(maturity: Date, rate: RateSpec, call_rate: Option<CallRateModel>) -> TermLoan {
    let mut loan = TermLoan::builder()
        .id(InstrumentId::new("TL-CALL-RATE"))
        .currency(Currency::USD)
        .notional_limit(usd(10_000_000.0))
        .issue_date(ISSUE)
        .maturity(maturity)
        .rate(rate)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::Unadjusted)
        .calendar_id_opt(None)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .credit_curve_id_opt(None)
        .amortization(AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .oid_eir_opt(None)
        .call_schedule_opt(Some(LoanCallSchedule {
            calls: vec![LoanCall {
                date: ISSUE,
                price_pct_of_par: 100.0,
                call_type: LoanCallType::Hard,
            }],
        }))
        .settlement_days(1)
        .attributes(Default::default())
        .build()
        .expect("loan fixture");
    let has_credit = loan.credit_curve_id.is_some();
    let model = &mut loan.instrument_pricing_overrides.model_config;
    model.call_rate = call_rate;
    model.hw1f_sigma = Some(0.0);
    model.hw1f_mean_reversion = Some(0.0);
    if has_credit {
        model.hazard_sigma = Some(0.0);
        model.hazard_mean_reversion = Some(0.0);
    }
    loan
}

fn hazard_curve(rate: f64, recovery: f64) -> HazardCurve {
    HazardCurve::builder("USD-HAZ")
        .base_date(ISSUE)
        .recovery_rate(recovery)
        .knots([(5.0, rate)])
        .day_count(DayCount::Act365F)
        .build()
        .expect("hazard curve")
}

fn market(hazard: Option<f64>) -> MarketContext {
    let market = MarketContext::new()
        .insert(flat_discount("USD-OIS", ISSUE, 0.05, DayCount::Act360))
        .expect("discount curve");
    match hazard {
        Some(rate) => market
            .insert(hazard_curve(rate, 0.4))
            .expect("hazard curve"),
        None => market,
    }
}

fn price(loan: &TermLoan, market: &MarketContext) -> f64 {
    let mut prepared = loan.clone();
    if prepared.credit_curve_id.is_some() {
        let model = &mut prepared.instrument_pricing_overrides.model_config;
        model.hazard_sigma.get_or_insert(0.0);
        model.hazard_mean_reversion.get_or_insert(0.0);
    }
    TermLoanTreePricer
        .price_callable(&prepared, market, ISSUE)
        .expect("tree price")
        .amount()
}

/// Daily steps put every coupon and call date on the grid, so the tree and the
/// day-by-day program solve the same problem from valuation origin `as_of`.
/// The no-call and optimal-call columns confirm the shared conventions before
/// the rule itself is compared.
#[test]
fn daily_fixed_loans_match_an_independent_calculation() {
    // Coupon, hazard, then PV with no call, an optimal call, the approved rule,
    // and the rule without refinancing ahead of maturity.
    let one_year = [
        (
            0.06,
            None,
            [
                10_095_111.119_734,
                10_000_000.000_000,
                10_031_411.485_053,
                10_056_051.082_711,
            ],
        ),
        (
            0.045,
            None,
            [
                9_947_756.034_363,
                9_947_756.034_363,
                9_978_808.543_683,
                9_952_381.468_397,
            ],
        ),
        (
            0.09,
            Some(0.08),
            [
                9_916_320.134_251,
                9_916_320.134_251,
                9_963_052.911_266,
                9_922_542.944_396,
            ],
        ),
        (
            0.09,
            Some(0.30),
            [
                8_790_602.702_103,
                8_790_602.702_103,
                8_791_858.061_214,
                8_790_724.548_188,
            ],
        ),
    ];
    let three_years = [
        (
            0.06,
            None,
            [
                10_271_461.464_167,
                10_000_000.000_000,
                10_058_007.562_602,
                10_058_521.001_998,
            ],
        ),
        (
            0.045,
            None,
            [
                9_850_887.851_543,
                9_850_887.851_543,
                9_936_577.104_903,
                9_886_586.399_030,
            ],
        ),
    ];
    for (maturity, cases) in [
        (date!(2026 - 01 - 01), &one_year[..]),
        (date!(2028 - 01 - 01), &three_years[..]),
    ] {
        for (coupon, hazard, expected) in cases {
            let market = market(*hazard);
            let rules = [None, None, Some(MARKET), Some(NO_MATURITY_TERM)];
            for (column, (rule, expected)) in rules.into_iter().zip(expected).enumerate() {
                let mut loan = loan(
                    maturity,
                    RateSpec::Fixed {
                        rate: finstack_quant_core::decimal::f64_to_decimal(*coupon)
                            .expect("exact fixture rate"),
                    },
                    rule,
                );
                loan.instrument_pricing_overrides
                    .model_config
                    .substeps_per_day = Some(1);
                loan.credit_curve_id = hazard.map(|_| CurveId::from("USD-HAZ"));
                if column == 0 {
                    loan.call_schedule = None;
                }
                let actual = price(&loan, &market);
                assert!(
                    (actual - expected).abs() < 1e-3,
                    "{maturity} {coupon} {hazard:?} column {column}: {actual} vs {expected}"
                );
            }
        }
    }
}

/// The last live index deposit ends after the loan horizon. The
/// accepted fold cannot shorten it to the cash settlement date, or
/// silently discard standing calls while a fixed coupon is pending.
#[test]
fn floating_loan_declines_uncovered_index_maturity_and_intervening_calls() {
    let market = MarketContext::new()
        .insert(flat_discount("USD-OIS", ISSUE, 0.05, DayCount::Act365F))
        .and_then(|m| m.insert(flat_forward_curve(0.0, ISSUE, "USD-SOFR-3M")))
        .and_then(|m| m.insert(hazard_curve(0.02, 0.0)))
        .expect("market");
    // Scales far beyond any value remove the dependence on the loan's value,
    // which leaves the chance of a call the same in every rate state.
    let value_blind = |base_rate, maturity_refinanced_share| CallRateModel {
        base_rate,
        premium_scale_points: 1e12,
        discount_halving_points: 1e12,
        maturity_refinanced_share,
    };
    for rule in [
        value_blind(0.22, 0.9),
        value_blind(0.22, 0.0),
        value_blind(0.0, 0.0),
    ] {
        let rate = RateSpec::Floating(FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: Some(CurveId::new("USD-SOFR-3M")),
            spread_bp: Decimal::new(900, 0),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: None,
        });
        let mut loan = loan(date!(2026 - 01 - 01), rate, Some(rule));
        loan.settlement_days = 0;
        // No payment date moves. The convention lets the index fixings due on
        // 1 January roll to the next publication.
        loan.business_day_convention = BusinessDayConvention::ModifiedFollowing;
        loan.credit_curve_id = Some(CurveId::from("USD-HAZ"));
        let model = &mut loan.instrument_pricing_overrides.model_config;
        model.tree_steps = Some(365);
        model.hw1f_sigma = Some(0.01);
        model.hw1f_mean_reversion = Some(0.0);
        model.hazard_sigma = Some(0.0);
        model.hazard_mean_reversion = Some(0.0);
        let error = TermLoanTreePricer
            .price_callable(&loan, &market, ISSUE)
            .expect_err("index maturity outside lattice");
        assert!(
            error
                .to_string()
                .contains("term coupon event 2026-01-05 requires an exact tree node"),
            "{error}"
        );

        // Semiannual cash with the same three-month index places both
        // deposits inside the lattice. The standing call still spans
        // each fixing and its cash payment.
        loan.frequency = Tenor::semi_annual();
        let error = TermLoanTreePricer
            .price_callable(&loan, &market, ISSUE)
            .expect_err("pending coupon with live calls");
        assert!(
            error.to_string().contains("intervening exercise right"),
            "{error}"
        );
    }
}

/// A loan that crosses its call price as OAS moves: the price never rises with
/// OAS and no basis point moves it by more than a non-callable loan could move.
#[test]
fn price_moves_smoothly_with_oas_through_the_call_price() {
    let mut loan = loan(
        date!(2027 - 01 - 01),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(9, 2),
        },
        Some(MARKET),
    );
    loan.frequency = Tenor::annual();
    loan.settlement_days = 0;
    loan.credit_curve_id = Some(CurveId::from("USD-HAZ"));
    let model = &mut loan.instrument_pricing_overrides.model_config;
    model.tree_steps = Some(28);
    model.hw1f_sigma = Some(0.01);
    model.hw1f_mean_reversion = Some(0.0);
    model.hazard_sigma = Some(0.0);
    model.hazard_mean_reversion = Some(0.0);
    let market = market(Some(0.03));
    let mut at = |oas_bp: i32| {
        loan.instrument_pricing_overrides.market_quotes.quoted_oas =
            Some(f64::from(oas_bp) / 10_000.0);
        price(&loan, &market)
    };
    let scan: Vec<f64> = (200..=600).map(&mut at).collect();
    assert!(scan[0] > 10_000_000.0 && scan[400] < 10_000_000.0);
    for pair in scan.windows(2) {
        let fall = pair[0] - pair[1];
        assert!(fall > 0.0 && fall < 5_000.0, "one basis point moved {fall}");
    }
    let wide: Vec<f64> = (-10..=60).map(|i| at(100 * i)).collect();
    assert!(wide.windows(2).all(|pair| pair[1] < pair[0]));
}

/// Every price has an OAS that reproduces it, near par and in distress.
#[test]
fn oas_reprices_the_quote_at_every_level() {
    let mut loan = loan(
        date!(2026 - 01 - 01),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(9, 2),
        },
        Some(MARKET),
    );
    loan.credit_curve_id = Some(CurveId::from("USD-HAZ"));
    let model = &mut loan.instrument_pricing_overrides.model_config;
    model.substeps_per_day = Some(1);
    model.hw1f_sigma = Some(0.01);
    model.hw1f_mean_reversion = Some(0.0);
    model.hazard_sigma = Some(0.0);
    model.hazard_mean_reversion = Some(0.0);
    loan.settlement_days = 0;
    let market = market(Some(0.03));
    for clean_pct in [60.0, 75.0, 95.0, 99.9, 100.0, 100.1, 100.5] {
        loan.instrument_pricing_overrides.market_quotes.quoted_oas = None;
        let oas_bp = TermLoanTreePricer
            .calculate_oas(&loan, &market, ISSUE, clean_pct)
            .expect("OAS");
        loan.instrument_pricing_overrides.market_quotes.quoted_oas = Some(oas_bp / 10_000.0);
        // Valued on the issue date, so no interest has accrued.
        let repriced = price(&loan, &market) / 100_000.0;
        assert!(
            (repriced - clean_pct).abs() < 1e-6,
            "{clean_pct}: {oas_bp} bp gives {repriced}"
        );
    }
}

/// Each grid has a whole number of steps per annual period on the 730-day
/// non-leap horizon, so coupons stay on exact integer nodes and the loan
/// without calls does not move. What remains is the timing of calls within a
/// step, which must shrink as the steps do.
#[test]
fn price_settles_as_the_grid_is_refined() {
    let market = market(Some(0.03));
    let [with_calls, without_calls] = [true, false].map(|callable| {
        [20, 40, 80, 160].map(|steps| {
            let mut loan = loan(
                date!(2027 - 01 - 01),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(9, 2),
                },
                Some(MARKET),
            );
            loan.frequency = Tenor::annual();
            loan.settlement_days = 0;
            loan.credit_curve_id = Some(CurveId::from("USD-HAZ"));
            if !callable {
                loan.call_schedule = None;
            }
            let model = &mut loan.instrument_pricing_overrides.model_config;
            model.tree_steps = Some(steps);
            model.hw1f_sigma = Some(0.01);
            price(&loan, &market)
        })
    });
    assert!(
        without_calls
            .iter()
            .all(|pv| (pv - without_calls[0]).abs() < 5.0)
    );
    let changes: Vec<f64> = with_calls
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .collect();
    assert!(
        changes.windows(2).all(|pair| pair[1] < 0.7 * pair[0]) && changes[2] < 5_000.0,
        "{with_calls:?}"
    );
}

#[test]
fn the_rule_has_no_effect_without_principal_to_call() {
    let market = market(None);
    let maturity = date!(2026 - 01 - 01);
    let mut repaid = loan(
        maturity,
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        },
        Some(MARKET),
    );
    repaid
        .instrument_pricing_overrides
        .model_config
        .substeps_per_day = Some(1);
    repaid.amortization = AmortizationSpec::StepRemaining {
        schedule: vec![(date!(2025 - 07 - 01), usd(0.0))],
    };
    if let Some(calls) = &mut repaid.call_schedule {
        calls.calls[0].date = date!(2025 - 08 - 01);
    }
    let mut no_calls = repaid.clone();
    no_calls.call_schedule = None;
    assert_eq!(price(&repaid, &market), price(&no_calls, &market));

    let mut without_rule = no_calls.clone();
    without_rule
        .instrument_pricing_overrides
        .model_config
        .call_rate = None;
    assert_eq!(price(&no_calls, &market), price(&without_rule, &market));
}

#[test]
fn a_loan_selects_one_call_rule_with_valid_inputs() {
    let maturity = date!(2026 - 01 - 01);
    let valid = loan(
        maturity,
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        },
        Some(MARKET),
    );
    valid.validate().expect("call rate alone");

    let rejection = |edit: &dyn Fn(&mut ModelConfig)| {
        let mut loan = valid.clone();
        edit(&mut loan.instrument_pricing_overrides.model_config);
        let error = loan.validate().expect_err("invalid call rule").to_string();
        assert!(
            TermLoanTreePricer
                .price_callable(&loan, &market(None), ISSUE)
                .is_err()
        );
        error
    };
    let both = rejection(&|model| model.call_friction_cents = Some(0.0));
    assert!(both.contains("call_rate") && both.contains("call_friction_cents"));
    let range = rejection(&|model| {
        model.call_rate = Some(CallRateModel {
            base_rate: 1.0,
            ..MARKET
        });
    });
    assert!(range.contains("base_rate"), "{range}");
}

#[test]
fn capture_reports_the_chance_of_a_call_instead_of_friction() {
    use finstack_quant_models::capture::{CaptureRequest, TreeWindow, with_capture};
    let mut loan = loan(
        date!(2028 - 01 - 01),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(9, 2),
        },
        Some(MARKET),
    );
    loan.frequency = Tenor::annual();
    loan.settlement_days = 0;
    loan.credit_curve_id = Some(CurveId::from("USD-HAZ"));
    let model = &mut loan.instrument_pricing_overrides.model_config;
    model.tree_steps = Some(30);
    model.hw1f_sigma = Some(0.03);
    model.hw1f_mean_reversion = Some(0.0);
    model.hazard_sigma = Some(0.0);
    model.hazard_mean_reversion = Some(0.0);
    let market = market(Some(0.03));
    // Step 10 of 30 on the 1,095-day (3 x 365) non-leap horizon lands exactly on 2026-01-01.
    let request = CaptureRequest {
        paths: None,
        tree: Some(TreeWindow {
            start_step: 10,
            levels: 1,
            ..TreeWindow::default()
        }),
    };
    let priced = || TermLoanTreePricer.price_callable(&loan, &market, ISSUE);
    let (pv, capture) = with_capture(Some(&request), priced).expect("capture");
    assert_eq!(pv, priced().expect("uncaptured"));
    let tree = capture.expect("requested").tree.expect("two levels");
    tree.validate().expect("consistent nodes");
    assert!(!tree.nodes.is_empty());
    assert!(tree.nodes.iter().all(|node| {
        node.call_value.is_some()
            && node.call_friction.is_none()
            && node.decision.as_deref() == Some("hold")
    }));
    let chances: Vec<f64> = tree
        .nodes
        .iter()
        .filter_map(|node| node.call_probability)
        .collect();
    assert_eq!(chances.len(), tree.nodes.len());
    assert!(chances.iter().any(|p| *p < 0.05) && chances.iter().any(|p| *p > 0.5));
}

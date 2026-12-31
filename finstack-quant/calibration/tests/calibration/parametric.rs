//! Independent parametric calibration controls.
//!
//! Quotes, held-out discounts and schedules were prepared outside Finstack
//! with 65-digit Decimal discounting (ACT/365F) and QuantLib US Settlement.
//! Deposits use two business days to spot, modified following and ACT/360.
//! OIS coupons use annual ACT/360 periods and a two-business-day payment lag.
//! For exact panels the absolute PV bounds allow 1e-12 per unit of notional
//! (one microdollar per million). Held-out factors allow 1e-10 for parameter
//! sensitivity between pillars. Both bounds are below the default fit gate.

use finstack_quant_calibration::api::engine;
use finstack_quant_calibration::api::errors::EnvelopeError;
use finstack_quant_calibration::api::market_datum::MarketDatum;
use finstack_quant_calibration::api::schema::{
    CalibrationEnvelope, CalibrationPlan, CalibrationSchema, CalibrationStep,
    ParametricCurveParams, ParametricTauBounds, ParametricTauRange, StepParams,
};
use finstack_quant_calibration::quotes::{Pillar, QuoteId, RateQuote};
use finstack_quant_calibration::{CalibrationConfig, ResidualUnits};
use finstack_quant_cashflows::builder::{
    BuildPeriodsParams, FloatingLegCompounding, build_periods,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::{MarketContext, MarketContextState};
use finstack_quant_core::market_data::term_structures::{
    NelsonSiegelModel, NsVariant, ParametricCurve,
};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, IndexId};
use finstack_quant_valuations_core::instruments::{Instrument, PayReceive};
use finstack_quant_valuations_core::market::conventions::ConventionRegistry;
use finstack_quant_valuations_rates::deposit::Deposit;
use finstack_quant_valuations_rates::irs::{ConventionSwapParams, InterestRateSwap};
use time::macros::date;

const BASE: Date = date!(2025 - 01 - 02);
const SPOT: Date = date!(2025 - 01 - 06);

fn deposit_quote(tenor: &str, rate: f64) -> RateQuote {
    RateQuote::Deposit {
        id: QuoteId::new(tenor),
        index: IndexId::new("USD-Deposit"),
        pillar: Pillar::Tenor(Tenor::parse(tenor).expect("tenor")),
        rate,
    }
}

fn ois_quote(id: &str, tenor: &str, rate: f64) -> RateQuote {
    RateQuote::Swap {
        id: QuoteId::new(id),
        index: IndexId::new("USD-SOFR-OIS"),
        pillar: Pillar::Tenor(Tenor::parse(tenor).expect("tenor")),
        rate,
        spread_decimal: None,
    }
}

fn default_seed(model: NsVariant) -> NelsonSiegelModel {
    match model {
        NsVariant::Ns => NelsonSiegelModel::ns(0.03, -0.02, 0.01, 1.5).expect("NS seed"),
        NsVariant::Nss => {
            NelsonSiegelModel::nss(0.03, -0.02, 0.01, 0.01, 1.5, 5.0).expect("NSS seed")
        }
    }
}

fn default_tau_bounds(model: NsVariant) -> ParametricTauBounds {
    match model {
        NsVariant::Ns => ParametricTauBounds::Ns {
            tau: ParametricTauRange {
                lower: 0.01,
                upper: 30.0,
            },
        },
        NsVariant::Nss => ParametricTauBounds::Nss {
            tau1: ParametricTauRange {
                lower: 0.01,
                upper: 3.0,
            },
            tau2: ParametricTauRange {
                lower: 3.01,
                upper: 30.0,
            },
        },
    }
}

fn envelope(model: NsVariant, quotes: Vec<RateQuote>) -> CalibrationEnvelope {
    CalibrationEnvelope {
        schema_url: None,
        schema: CalibrationSchema::CURRENT,
        plan: CalibrationPlan {
            id: "parametric".to_string(),
            description: None,
            quote_sets: [(
                "rates".to_string(),
                quotes.iter().map(|q| q.id().clone()).collect(),
            )]
            .into_iter()
            .collect(),
            settings: CalibrationConfig::default(),
            steps: vec![CalibrationStep {
                id: "ns".to_string(),
                quote_set: "rates".to_string(),
                params: StepParams::Parametric(ParametricCurveParams {
                    currency: Currency::USD,
                    forward_curve_id: None,
                    curve_id: "USD-NS".into(),
                    base_date: BASE,
                    model,
                    initial_params: default_seed(model),
                    tau_bounds: default_tau_bounds(model),
                }),
            }],
        },
        market_data: quotes.into_iter().map(MarketDatum::RateQuote).collect(),
        prior_market: Vec::new(),
    }
}

fn assert_discounts(context: &MarketContext, id: &str, holds: &[(f64, f64)]) {
    let delivered = context
        .curve(id)
        .and_then(|c| c.parametric())
        .expect("delivered model");
    for &(t, expected) in holds {
        let df = delivered.df(t).expect("discount");
        assert!(
            (df - expected).abs() < 1e-10,
            "{id} at {t}y: {df} vs {expected}"
        );
    }
}

fn assert_par_deposit(context: &MarketContext, tenor: &str, maturity: Date, rate: f64) {
    let registry = ConventionRegistry::try_global().expect("conventions");
    let convention = registry
        .require_rate_index(&IndexId::new("USD-Deposit"))
        .expect("index conventions");
    let deposit = Deposit::builder()
        .id(tenor.into())
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .start_date(SPOT)
        .maturity(maturity)
        .day_count(convention.day_count)
        .fixed_rate(rust_decimal::Decimal::try_from(rate).expect("deposit rate"))
        .discount_curve_id(CurveId::new("USD-NS"))
        .attributes(Default::default())
        .business_day_convention(convention.market_business_day_convention)
        .calendar_id(convention.market_calendar_id.clone().into())
        .build()
        .expect("deposit");
    let pv = deposit
        .npv_raw(context, BASE)
        .expect("ordinary deposit pricing");
    assert!(pv.abs() < 1e-6, "{tenor} deposit PV {pv} USD");
}

// Decimal NS par deposits (0.04, -0.02, 0.01, 2) quoted to nine decimal
// places. Signed residuals from a separate NumPy least-squares fit with
// complex-step derivatives. The 1e-12 bound allows for finite differences.
const ROUNDED: [(&str, f64, f64); 8] = [
    ("3M", 0.021679937, 8.413103547155742e-11),
    ("6M", 0.023309390, -1.1917444808773325e-10),
    ("1Y", 0.026166731, -2.634714668658944e-10),
    ("2Y", 0.030588049, -4.305278356042663e-11),
    ("3Y", 0.033841660, 8.776485094230679e-10),
    ("5Y", 0.038384913, -1.3413909982773475e-9),
    ("7Y", 0.041606486, 9.222024255350902e-10),
    ("10Y", 0.045562859, -1.9863810596376652e-10),
];

fn rounded_strip() -> CalibrationEnvelope {
    envelope(
        NsVariant::Ns,
        ROUNDED
            .into_iter()
            .map(|(tenor, rate, _)| deposit_quote(tenor, rate))
            .collect(),
    )
}

#[test]
fn parametric_ns_honors_explicit_acceptance_tolerance() {
    // A stricter acceptance criterion must reject the same nine-place quotes.
    let mut strict = rounded_strip();
    strict.plan.settings.discount_curve.validation_tolerance = 1e-9;
    assert!(matches!(
        engine::calibrate(&strict),
        Err(engine::ExecuteError::Envelope { error: EnvelopeError::SolverNotConverged {
            max_residual, tolerance, worst_quote_id: Some(id), worst_quote_residual: Some(residual), ..
        }, .. }) if tolerance == 1e-9 && id == "5Y"
            && (max_residual - 1.3413909982773475e-9).abs() < 1e-12
            && (residual - (-1.3413909982773475e-9)).abs() < 1e-12
    ));
}

#[test]
fn an_earlier_bad_fit_is_reported_before_a_later_hard_error() {
    // The steps are independent, so a parallel run solves them in one batch. The
    // first misses its tolerance; the second has fewer quotes than parameters.
    let mut request = rounded_strip();
    request.plan.settings.discount_curve.validation_tolerance = 1e-9;
    let mut underdetermined = request.plan.steps[0].clone();
    underdetermined.id = "underdetermined".to_string();
    underdetermined.quote_set = "short".to_string();
    let StepParams::Parametric(params) = &mut underdetermined.params else {
        unreachable!("the strip has one parametric step");
    };
    params.curve_id = "USD-NS-SHORT".into();
    request
        .plan
        .quote_sets
        .insert("short".into(), vec![QuoteId::new("3M"), QuoteId::new("1Y")]);
    request.plan.steps.push(underdetermined);

    for use_parallel in [false, true] {
        request.plan.settings.use_parallel = use_parallel;
        let error = engine::calibrate(&request).expect_err("neither step can be accepted");
        let details = error.details();
        assert_eq!(
            (details.stage, details.step_id.as_deref()),
            (engine::ExecutionStage::Solver, Some("ns")),
            "use_parallel={use_parallel}: {error}"
        );
    }

    request.plan.steps.remove(0);
    let details = engine::calibrate(&request)
        .expect_err("two quotes cannot fix four parameters")
        .details();
    assert_eq!(details.stage, engine::ExecutionStage::Target);
}

#[test]
fn parametric_ns_per_quote_residuals_are_in_per_notional_units() {
    let result = engine::calibrate(&rounded_strip()).expect("default acceptance");
    let report = &result.result.step_reports["ns"];
    assert!(report.success);
    assert_eq!(
        report.residual_units,
        Some(ResidualUnits::PvPerUnitNotional)
    );
    assert_eq!(report.residuals.len(), 8);
    assert!((report.max_residual - 1.3413909982773475e-9).abs() < 1e-12);
    for (id, _, expected) in ROUNDED {
        assert!((report.residuals[id] - expected).abs() < 1e-12, "{id}");
    }
}

#[test]
fn parametric_ns_calibration_fails_for_inconsistent_quotes() {
    let alternating = envelope(
        NsVariant::Ns,
        vec![
            deposit_quote("3M", 0.),
            deposit_quote("6M", 0.2),
            deposit_quote("1Y", 0.),
            deposit_quote("2Y", 0.2),
            deposit_quote("3Y", 0.),
            deposit_quote("5Y", 0.2),
            deposit_quote("7Y", 0.),
            deposit_quote("10Y", 0.2),
        ],
    );
    assert!(matches!(
        engine::calibrate(&alternating),
        Err(engine::ExecuteError::Envelope { error: EnvelopeError::SolverNotConverged { max_residual, .. }, .. })
        if max_residual > 1e-3
    ));
    // The same NS zero yields at nominal tenors are inconsistent as simple
    // deposit quotes. NumPy least squares puts the largest error at five years.
    let zero_yields = envelope(
        NsVariant::Ns,
        vec![
            deposit_quote("3M", 0.02177478318092168),
            deposit_quote("6M", 0.023364023492142148),
            deposit_quote("1Y", 0.026065306597126334),
            deposit_quote("2Y", 0.03),
            deposit_quote("3Y", 0.03258956613283857),
            deposit_quote("5Y", 0.035507490008256606),
            deposit_quote("7Y", 0.03692716154698344),
            deposit_quote("10Y", 0.037946096424007314),
        ],
    );
    assert!(matches!(
        engine::calibrate(&zero_yields),
        Err(engine::ExecuteError::Envelope { error: EnvelopeError::SolverNotConverged {
            max_residual, tolerance, worst_quote_id: Some(id), ..
        }, .. }) if tolerance == 1e-8 && id == "5Y" && (max_residual - 0.00011045124889430546).abs() < 1e-10
    ));
}

#[test]
fn parametric_ns_prices_its_swaps_and_discounts_a_dependent_forward_fit() {
    // Keep the example's FRA strip and dependent step. Supply independent
    // NS (0.045, -0.016, 0.012, 1.9) par quotes to the discount step.
    let mut request: CalibrationEnvelope = serde_json::from_str(include_str!(
        "../../examples/market_bootstrap/02_usd_3m_forward_curve.json"
    ))
    .expect("forward envelope");
    request.plan.steps[0].params = StepParams::Parametric(ParametricCurveParams {
        currency: Currency::USD,
        forward_curve_id: None,
        curve_id: "USD-OIS".into(),
        base_date: date!(2026 - 05 - 08),
        model: NsVariant::Ns,
        initial_params: NelsonSiegelModel::ns(0.045, -0.016, 0.012, 1.9).expect("NS seed"),
        tau_bounds: ParametricTauBounds::Ns {
            tau: ParametricTauRange {
                lower: 0.01,
                upper: 30.0,
            },
        },
    });
    request
        .market_data
        .retain(|row| matches!(row, MarketDatum::RateQuote(RateQuote::Fra { .. })));
    request.market_data.extend(
        [
            RateQuote::Deposit {
                id: QuoteId::new("USD-SOFR-DEP-1M"),
                index: IndexId::new("USD-SOFR-OIS"),
                pillar: Pillar::Tenor(Tenor::parse("1M").expect("1M")),
                rate: 0.02939783827689109,
            },
            RateQuote::Deposit {
                id: QuoteId::new("USD-SOFR-DEP-3M"),
                index: IndexId::new("USD-SOFR-OIS"),
                pillar: Pillar::Tenor(Tenor::parse("3M").expect("3M")),
                rate: 0.030587007196434313,
            },
            ois_quote("USD-OIS-SWAP-1Y", "1Y", 0.03504264564178558),
            ois_quote("USD-OIS-SWAP-2Y", "2Y", 0.038569009558850134),
            ois_quote("USD-OIS-SWAP-5Y", "5Y", 0.042859015740496546),
            ois_quote("USD-OIS-SWAP-10Y", "10Y", 0.04428307197561268),
        ]
        .into_iter()
        .map(MarketDatum::RateQuote),
    );
    let result = engine::calibrate(&request).expect("swaps must have a projection curve role");
    let report = &result.result.step_reports["USD-OIS"];
    assert!(report.success);
    let forward = &result.result.step_reports["USD-SOFR-3M"];
    assert!(forward.success);
    assert_eq!(forward.residuals.len(), 5);
    assert!(forward.max_residual < 1e-8);
    assert_eq!(report.residuals.len(), 6);
    for id in [
        "USD-SOFR-DEP-1M",
        "USD-SOFR-DEP-3M",
        "USD-OIS-SWAP-1Y",
        "USD-OIS-SWAP-2Y",
        "USD-OIS-SWAP-5Y",
        "USD-OIS-SWAP-10Y",
    ] {
        assert!(report.residuals[id].abs() < 1e-12, "{id}");
    }
    let context = MarketContext::try_from(result.result.final_market).expect("market");
    assert_discounts(
        &context,
        "USD-OIS",
        &[
            (0.375, 0.9882498256287086),
            (0.75, 0.9751084340923349),
            (1.5, 0.9463171340482286),
            (4., 0.8457946071479691),
            (8.5, 0.6880984555330232),
        ],
    );
}

fn check_delivered_deposits(
    variant: NsVariant,
    deposits: &[(&str, Date, f64)],
    holds: &[(f64, f64)],
) {
    let quotes = deposits
        .iter()
        .map(|&(tenor, _, rate)| deposit_quote(tenor, rate))
        .collect();
    let result = engine::calibrate(&envelope(variant, quotes)).expect("deposit fit");
    let report = &result.result.step_reports["ns"];
    assert!(report.success, "{}", report.convergence_reason);
    assert!(report.iterations > 0);
    assert_eq!(report.residuals.len(), deposits.len());
    assert_eq!(
        report.residual_units,
        Some(ResidualUnits::PvPerUnitNotional)
    );
    let wire = serde_json::to_vec(&result.result.final_market).expect("market JSON");
    let state: MarketContextState = serde_json::from_slice(&wire).expect("restore market state");
    let context = MarketContext::try_from(state).expect("market");
    assert_discounts(&context, "USD-NS", holds);
    for &(tenor, maturity, rate) in deposits {
        assert!(report.residuals[tenor].abs() < 1e-12, "{tenor}");
        assert_par_deposit(&context, tenor, maturity, rate);
    }
}

#[test]
fn parametric_delivered_models_reprice_short_end_deposits_analytically() {
    // NS (0.04, -0.02, 0.01, 2). All check dates are off the fitted grid.
    check_delivered_deposits(
        NsVariant::Ns,
        &[
            ("3M", date!(2025 - 04 - 07), 0.02167993664747636),
            ("6M", date!(2025 - 07 - 07), 0.023309390231851024),
            ("1Y", date!(2026 - 01 - 06), 0.026166731262105968),
            ("2Y", date!(2027 - 01 - 06), 0.030588048982275337),
            ("3Y", date!(2028 - 01 - 06), 0.033841659597823155),
            ("5Y", date!(2030 - 01 - 07), 0.03838491319716721),
            ("7Y", date!(2032 - 01 - 06), 0.041606485755797305),
            ("10Y", date!(2035 - 01 - 08), 0.04556285909698297),
        ],
        &[
            (0.025, 0.999495465760472),
            (0.125, 0.9973894185820416),
            (0.375, 0.9915640607545056),
            (0.750, 0.9815806328309598),
            (1.500, 0.9585228928312064),
            (4.000, 0.8717145197047191),
            (8.500, 0.726822616670232),
        ],
    );
    // Svensson (0.04, -0.025, 0.012, 0.015, 1.9, 6.5). Long tenors
    // identify the second decay scale alongside the six short deposits.
    check_delivered_deposits(
        NsVariant::Nss,
        &[
            ("1W", date!(2025 - 01 - 13), 0.015235033942052296),
            ("2W", date!(2025 - 01 - 21), 0.015468447188431067),
            ("1M", date!(2025 - 02 - 06), 0.015929184684437832),
            ("2M", date!(2025 - 03 - 06), 0.01671643221501691),
            ("6M", date!(2025 - 07 - 07), 0.01990970764528737),
            ("1Y", date!(2026 - 01 - 06), 0.023976758766258745),
            ("2Y", date!(2027 - 01 - 06), 0.03027309996090038),
            ("3Y", date!(2028 - 01 - 06), 0.034924764063420446),
            ("5Y", date!(2030 - 01 - 07), 0.041449809971372),
            ("7Y", date!(2032 - 01 - 06), 0.04603279439856377),
            ("10Y", date!(2035 - 01 - 08), 0.05142318048389295),
            ("20Y", date!(2045 - 01 - 06), 0.06663716589497246),
            ("30Y", date!(2055 - 01 - 06), 0.08395637359099632),
            ("40Y", date!(2065 - 01 - 06), 0.10660771243562232),
        ],
        &[
            (0.025, 0.9996183032341583),
            (0.125, 0.9979614724667746),
            (0.375, 0.9929866170128429),
            (0.750, 0.9836542967212119),
            (1.500, 0.9602403684955418),
            (4.000, 0.8651576400250124),
            (8.500, 0.7039354599578671),
            (25.000, 0.3455195520231742),
        ],
    );
}

// Par deposits of NS (0.03, 0.15, -0.1, 0.05); see the file header.
const STEEP_NS: [(&str, Date, f64); 6] = [
    ("1W", date!(2025 - 01 - 13), 0.10214823653003016),
    ("2W", date!(2025 - 01 - 21), 0.07971235382017341),
    ("1M", date!(2025 - 02 - 06), 0.05491072059467497),
    ("2M", date!(2025 - 03 - 06), 0.0394504476084641),
    ("6M", date!(2025 - 07 - 07), 0.03208072231123014),
    ("1Y", date!(2026 - 01 - 06), 0.031184172148331427),
];

// Par deposits of Svensson (0.03, 0.15, -0.1, 0.02, 0.05, 0.5).
const STEEP_NSS: [(&str, Date, f64); 6] = [
    ("1W", date!(2025 - 01 - 13), 0.10292552895563528),
    ("2W", date!(2025 - 01 - 21), 0.08087322472788316),
    ("1M", date!(2025 - 02 - 06), 0.056773377185017695),
    ("2M", date!(2025 - 03 - 06), 0.04235326226653556),
    ("6M", date!(2025 - 07 - 07), 0.03753668165530232),
    ("1Y", date!(2026 - 01 - 06), 0.03730393031671193),
];

/// Deposit rows: tenor, maturity date and quoted simple rate (decimal).
type Deposits = &'static [(&'static str, Date, f64)];

fn steep_panels() -> [(NsVariant, NelsonSiegelModel, Deposits); 2] {
    [
        (
            NsVariant::Ns,
            NelsonSiegelModel::ns(0.03, 0.15, -0.1, 0.05).expect("NS"),
            &STEEP_NS,
        ),
        (
            NsVariant::Nss,
            NelsonSiegelModel::nss(0.03, 0.15, -0.1, 0.02, 0.05, 0.5).expect("NSS"),
            &STEEP_NSS,
        ),
    ]
}

#[test]
fn parametric_steep_deposits_reprice_but_default_short_only_fit_fails_validation() {
    // Preserve the original steep six-deposit panels. These curves are
    // explicit pricing inputs only. The default calibration currently
    // reaches local minima on these sparse strips and must reject bad fits.
    for (variant, model, deposits) in steep_panels() {
        let curve = ParametricCurve::builder("USD-NS")
            .base_date(BASE)
            .day_count(DayCount::Act365F)
            .model(model)
            .build()
            .expect("steep curve");
        let context = MarketContext::new().insert(curve).expect("market");
        for &(tenor, maturity, rate) in deposits {
            assert_par_deposit(&context, tenor, maturity, rate);
        }
        let quotes = deposits
            .iter()
            .map(|&(tenor, _, rate)| deposit_quote(tenor, rate))
            .collect();
        assert!(matches!(
            engine::calibrate(&envelope(variant,quotes)),
            Err(engine::ExecuteError::Envelope { error: EnvelopeError::SolverNotConverged { max_residual,tolerance,.. }, .. })
            if tolerance == 1e-8 && max_residual > 1e-8
        ));
    }
}

#[test]
fn parametric_steep_deposits_fit_from_their_generating_model() {
    // The same steep panels, seeded with the model that generated the quotes.
    // The start is the exact solution, so every residual stays within the
    // file's 1e-12 exact-panel bound and the delivered curve prices each
    // deposit at par. Explicit bounds contain each generating seed.
    for (variant, model, deposits) in steep_panels() {
        let quotes = deposits
            .iter()
            .map(|&(tenor, _, rate)| deposit_quote(tenor, rate))
            .collect();
        let mut request = envelope(variant, quotes);
        let StepParams::Parametric(params) = &mut request.plan.steps[0].params else {
            unreachable!("parametric step")
        };
        params.initial_params = model;
        if variant == NsVariant::Nss {
            params.tau_bounds = ParametricTauBounds::Nss {
                tau1: ParametricTauRange {
                    lower: 0.01,
                    upper: 0.1,
                },
                tau2: ParametricTauRange {
                    lower: 0.11,
                    upper: 1.0,
                },
            };
        }
        let result = engine::calibrate(&request).expect("seeded steep fit");
        let report = &result.result.step_reports["ns"];
        assert!(report.success, "{}", report.convergence_reason);
        assert_eq!(report.residuals.len(), deposits.len());
        let context = MarketContext::try_from(result.result.final_market).expect("market");
        for &(tenor, maturity, rate) in deposits {
            let residual = report.residuals[tenor];
            assert!(residual.abs() < 1e-12, "{tenor}: {residual}");
            assert_par_deposit(&context, tenor, maturity, rate);
        }
    }
}

#[test]
fn parametric_delivered_curve_reprices_ois_with_payment_lag_analytically() {
    // NS (0.03, 0.15, -0.1, 0.05). Contractual maturities retain the
    // unadjusted anchor. The independent payment dates reflect the lag.
    let contracts: &[(&str, Date, f64, &[Date])] = &[
        (
            "1M",
            date!(2025 - 02 - 06),
            0.05491072059467497,
            &[date!(2025 - 02 - 10)],
        ),
        (
            "6M",
            date!(2025 - 07 - 06),
            0.03208072231123014,
            &[date!(2025 - 07 - 09)],
        ),
        (
            "2Y",
            date!(2027 - 01 - 06),
            0.030619360802774942,
            &[date!(2026 - 01 - 08), date!(2027 - 01 - 08)],
        ),
        (
            "5Y",
            date!(2030 - 01 - 06),
            0.030280936659829404,
            &[
                date!(2026 - 01 - 08),
                date!(2027 - 01 - 08),
                date!(2028 - 01 - 10),
                date!(2029 - 01 - 10),
                date!(2030 - 01 - 09),
            ],
        ),
    ];
    let quotes = contracts
        .iter()
        .map(|&(tenor, _, rate, _)| ois_quote(tenor, tenor, rate))
        .collect();
    let result = engine::calibrate(&envelope(NsVariant::Ns, quotes)).expect("OIS fit");
    let report = &result.result.step_reports["ns"];
    assert!(report.success, "{}", report.convergence_reason);
    assert_eq!(report.residuals.len(), 4);
    assert!(report.max_residual < 1e-12);
    let context = MarketContext::try_from(result.result.final_market).expect("market");
    assert_discounts(
        &context,
        "USD-NS",
        &[
            (0.025, 0.9967552755332915),
            (0.125, 0.992954089657412),
            (0.375, 0.9863250060491743),
            (0.750, 0.9753098903979894),
            (1.500, 0.9536104731326132),
            (4.000, 0.8847059049434836),
            (8.500, 0.7729816263134832),
        ],
    );
    for &(tenor, maturity, rate, payments) in contracts {
        assert!(report.residuals[tenor].abs() < 1e-12, "{tenor}");
        let swap = InterestRateSwap::from_conventions(ConventionSwapParams {
            id: tenor.into(),
            notional: Money::from((1_000_000_i64, Currency::USD)),
            side: PayReceive::Pay,
            fixed_rate: rate,
            start_date: SPOT,
            maturity,
            index_id: "USD-SOFR-OIS".into(),
            discount_curve_id: "USD-NS".into(),
            forward_curve_id: "USD-NS".into(),
        })
        .expect("OIS contract");
        let fixed = &swap.fixed_leg;
        let float = &swap.float_leg;
        assert_eq!(
            float.compounding,
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }
        );
        assert_eq!(
            (fixed.start, fixed.end, fixed.frequency),
            (float.start, float.end, float.frequency)
        );
        assert_eq!(fixed.payment_lag_days, 2);
        assert_eq!(float.payment_lag_days, 2);
        let calendar_id = fixed.calendar_id.as_deref().expect("OIS calendar");
        assert_eq!(float.calendar_id.as_deref(), Some(calendar_id));
        let periods = build_periods(BuildPeriodsParams {
            start: fixed.start,
            end: fixed.end,
            frequency: fixed.frequency,
            stub: fixed.stub,
            business_day_convention: fixed.business_day_convention,
            calendar_id: Some(calendar_id),
            grid: if fixed.end_of_month {
                finstack_quant_core::dates::GridMode::EndOfMonth
            } else {
                finstack_quant_core::dates::GridMode::Natural
            },
            day_count: fixed.day_count,
            payment_lag_days: fixed.payment_lag_days,
            end_is_termination_date: Some(true),
            fixing_calendar_id: None,
            reset_lag_days: None,
            adjust_accrual_dates: swap.adjust_fixed_accrual_dates,
        })
        .expect("actual contractual schedule");
        assert_eq!(
            periods
                .iter()
                .map(|p| p.get_payment_date())
                .collect::<Vec<_>>(),
            payments
        );
        let pv = swap
            .value_raw(&context, BASE)
            .expect("production OIS pricing");
        assert!(pv.abs() < 1e-6, "{tenor} OIS PV {pv} USD");
    }
}

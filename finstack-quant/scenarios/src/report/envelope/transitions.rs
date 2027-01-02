//! Adversarial archives carrying valid content hashes but contradictory states.

use super::snapshot::{ApplicationEnvelopeError, ApplicationResult, Snapshot};
use crate::{ApplicationReport, Error, ScenarioOptions, ScenarioSpec};
use crate::{CurveKind, OperationSpec, RateBindingSpec, RateSource, StatementConfig};
use finstack_quant_core::{
    currency::Currency,
    dates::{Date, DayCount},
    market_data::{
        context::{CurveState, MarketContext, MarketContextState},
        scalars::MarketScalar,
        surfaces::{VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis},
        term_structures::DiscountCurve,
    },
    math::{
        Compounding,
        interp::{ExtrapolationPolicy, InterpStyle},
    },
    money::Money,
};
use time::macros::date;

const OPEN: Date = date!(2025 - 01 - 01);

fn capture(
    market: MarketContext,
    operations: Vec<OperationSpec>,
    statements: Option<StatementConfig>,
) -> ApplicationResult {
    let scenario = ScenarioSpec {
        id: "archive".into(),
        operations,
        ..Default::default()
    };
    crate::apply_scenario(
        &scenario,
        market,
        OPEN,
        None,
        None,
        None,
        Some(ScenarioOptions {
            replay_build_id: Some("frozen-deployment".into()),
            statements,
            ..Default::default()
        }),
    )
    .expect("capture")
}

fn reject(mut archive: Snapshot, reason: &str) {
    archive.application_id = archive
        .application_identity(&archive.report)
        .expect("application digest");
    archive.replay_id = archive.replay_identity().expect("replay digest");
    let json = serde_json::to_string(&archive).expect("archive");
    assert!(matches!(
        ApplicationResult::from_json(&json),
        Err(ApplicationEnvelopeError::Evidence(Error::Replay(message))) if message.contains(reason)
    ));
}

#[test]
fn application_envelope_rejects_balanced_but_unpriced_carry() {
    use finstack_quant_valuations::pricer::parse_boxed_instruments_from_json;
    let case: serde_json::Value =
        serde_json::from_str(include_str!("../../../tests/data/roll_inventory.json"))
            .expect("shared carry inputs");
    let scenario: ScenarioSpec = serde_json::from_value(case["scenario"].clone()).expect("roll");
    let state: MarketContextState = serde_json::from_value(case["market"].clone()).expect("market");
    let holdings = parse_boxed_instruments_from_json(
        &serde_json::json!([case["deposit"], case["unpriced"]]).to_string(),
    )
    .expect("embedded deposits");
    let applied = crate::apply_scenario(
        &scenario,
        MarketContext::try_from(state).expect("qualified market"),
        date!(2024 - 01 - 02),
        None,
        Some(holdings),
        None,
        Some(ScenarioOptions {
            replay_build_id: Some("release-a".into()),
            ..Default::default()
        }),
    )
    .expect("capture measured carry");
    let envelope = applied.to_envelope();
    let restored = ApplicationResult::from_json(&serde_json::to_string(envelope).expect("archive"))
        .expect("restore partial carry");
    let roll = restored.report.time_roll.as_ref().expect("measured roll");
    // SCENARIOS-014 deposit control in time_roll_carry_test. Discount the
    // USD 101,137.50 repayment on days 93 and 86 and the initial USD
    // 100,000 advance on day 2, with df(d) = 0.96^(d/365). The USD 1e-8
    // bound covers cancellation of the six-figure cash and closing mark.
    let row = &roll.coverage.rows[0];
    assert_eq!(row.instrument_id, "DEP-A");
    assert!((row.opening.unwrap().amount() - 113.36415558389296).abs() < 1e-8);
    assert!((row.closing.unwrap().amount() - 100169.38912060982).abs() < 1e-8);
    assert_eq!(
        row.cash[&Currency::USD],
        Money::from((-100000_i64, Currency::USD))
    );
    assert!((roll.total_carry[&Currency::USD].amount() - 56.02496502591942).abs() < 1e-8);
    assert_eq!(roll.coverage.rows[1].instrument_id, "DEP-B");
    assert_eq!(
        roll.coverage.rows[1].failure,
        Some(crate::CarryStage::OpeningPrice)
    );

    // A consistent ledger and fresh digests do not establish either mark.
    let mut forged = envelope.0.clone();
    let measured = forged.report.time_roll.as_mut().unwrap();
    let first = &mut measured.coverage.rows[0];
    first.opening = Some(Money::from((113_i64, Currency::USD)));
    first.closing = Some(Money::from((100269_i64, Currency::USD)));
    let false_carry = Money::from((156_i64, Currency::USD));
    first.carry[&Currency::USD] = false_carry;
    measured.instrument_carry[0].1 = false_carry;
    measured.total_carry[&Currency::USD] = false_carry;
    forged.report.validate_evidence().expect("balanced ledger");
    reject(forged, "carry measurement disagrees");

    // Keep both admitted marks and the USD ledger intact. A EUR payment
    // has no source in the USD deposit, even when all aggregates include it.
    let mut extra = envelope.0.clone();
    let measured = extra.report.time_roll.as_mut().unwrap();
    let first = &mut measured.coverage.rows[0];
    let fictitious = Money::from((100_i64, Currency::EUR));
    first.cash.insert(Currency::EUR, fictitious);
    first.carry.insert(Currency::EUR, fictitious);
    measured.instrument_carry.push(("DEP-A".into(), fictitious));
    measured.total_carry.insert(Currency::EUR, fictitious);
    extra.report.validate_evidence().expect("balanced ledger");
    reject(extra, "carry measurement disagrees");
}

#[test]
fn application_envelope_keeps_unselected_marks_unchanged() {
    let market = MarketContext::new().insert_price(
        "A",
        MarketScalar::price(Money::from((100_i64, Currency::USD))),
    );
    let result = capture(market, vec![], None);
    assert_eq!(
        result.market.get_price("A").expect("mark").get_price(),
        Some(Money::from((100_i64, Currency::USD)))
    );
    let mut archive = result.to_envelope().0.clone();
    archive.market.prices.insert(
        "A".into(),
        MarketScalar::price(Money::from((200_i64, Currency::USD))),
    );
    reject(archive, "market differs outside authorized transitions");
}

fn strip(df: f64) -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(OPEN)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, df)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("discount strip")
}

#[test]
fn application_envelope_anchors_first_curve_delivery() {
    let market = MarketContext::new().insert(strip(0.95)).expect("market");
    let result = capture(
        market,
        vec![OperationSpec::CurveParallelBp {
            curve_id: "USD-OIS".into(),
            discount_curve_id: None,
            curve_kind: CurveKind::Discount,
            bp: 25.0,
        }],
        None,
    );
    let delivered = result
        .market
        .get_discount("USD-OIS")
        .expect("curve")
        .df(1.0)
        .expect("pillar");
    // 45-digit decimal calculation outside the test: 0.95 × exp(−0.0025 × 1).
    assert!((delivered - 0.947_627_966_277_587).abs() < 1e-12);
    let mut archive = result.to_envelope().0.clone();
    archive.replay.as_mut().expect("opening").market.curves[0] = CurveState::Discount(strip(0.93));
    reject(archive, "curve delivery differs from frozen opening");
}

fn capture_issuer(operations: Vec<OperationSpec>) -> ApplicationResult {
    use finstack_quant_calibration::api::{engine, schema::CalibrationEnvelope};
    let envelope: CalibrationEnvelope = serde_json::from_str(include_str!(
        "../../../../calibration/examples/market_bootstrap/03_single_name_hazard.json"
    ))
    .expect("issuer calibration");
    let calibration = engine::calibrate(&envelope).expect("calibrate issuer");
    let market = MarketContext::try_from(calibration.result.final_market).expect("market");
    let scenario = ScenarioSpec {
        id: "staged-credit".into(),
        operations,
        ..Default::default()
    };
    crate::apply_scenario(
        &scenario,
        market,
        date!(2026 - 05 - 08),
        None,
        None,
        None,
        Some(ScenarioOptions {
            replay_build_id: Some("frozen-deployment".into()),
            ..Default::default()
        }),
    )
    .expect("capture issuer")
}

#[test]
fn application_envelope_reprices_each_recorded_hazard_residual() {
    // SCENARIOS-007 daily quadrature through 2027-06-20 on the original
    // OIS bootstrap at 80 and 105 bp respectively, 40% recovery.
    for (bp, expected) in [(0.0, 0.9851016446628), (25.0, 0.9804914705426)] {
        let result = capture_issuer(vec![OperationSpec::CurveParallelBp {
            curve_id: "ISSUER-A-CDS".into(),
            curve_kind: CurveKind::ParCDS,
            discount_curve_id: Some("USD-OIS".into()),
            bp,
        }]);
        let wire = serde_json::to_string(result.to_envelope()).expect("issuer archive");
        let restored = ApplicationResult::from_json(&wire).expect("verified issuer fit");
        let hazard = restored.market.get_hazard("ISSUER-A-CDS").expect("hazard");
        let survival = hazard.sp_on_date(date!(2027 - 06 - 20)).expect("survival");
        assert!((survival - expected).abs() < 1e-8, "{survival}");

        for opening in [true, false] {
            for change_rate in [true, false] {
                let mut archive = restored.to_envelope().0.clone();
                let change = archive.report.actions[0]
                    .curve
                    .as_mut()
                    .expect("credit action");
                let (state, market) = if opening {
                    (
                        &mut change.before,
                        &mut archive.replay.as_mut().expect("source").market,
                    )
                } else {
                    (&mut change.after, &mut archive.market)
                };
                let CurveState::Hazard(curve) = state else {
                    panic!("expected fitted hazard");
                };
                let mut edited = serde_json::to_value(&*curve).expect("curve state");
                if change_rate {
                    // The copied evaluator agrees with the forged first
                    // segment. The 105 bp CDS misses by 0.36744322 per unit.
                    edited["knot_points"][0][1] = serde_json::json!(0.9);
                    edited["hazard_calibration"]["execution"]["fit"]["output"]["knot_points"][0]
                        [1] = serde_json::json!(0.9);
                } else {
                    // Inside the 1e-8 acceptance tolerance, yet not the
                    // actual signed residual for this observation.
                    edited["hazard_calibration"]["execution"]["fit"]["residuals_per_unit"]["ISSUER-A-CDS-1Y"] =
                        serde_json::json!(5e-9);
                }
                *curve = serde_json::from_value(edited).expect("well-formed hazard");
                *market
                    .curves
                    .iter_mut()
                    .find(|other| other.id() == curve.id())
                    .expect("corresponding market") = CurveState::Hazard(curve.clone());

                let report = serde_json::to_string(&archive.report).expect("report");
                let error = serde_json::from_str::<ApplicationReport>(&report)
                    .expect_err("inconsistent quote residual");
                assert!(
                    error.to_string().contains("signed PV-per-unit residual"),
                    "{error}"
                );
                archive.application_id = archive
                    .application_identity(&archive.report)
                    .expect("application digest");
                archive.replay_id = archive.replay_identity().expect("replay digest");
                let json = serde_json::to_string(&archive).expect("archive");
                let Err(error) = ApplicationResult::from_json(&json) else {
                    panic!("accepted forged issuer fit");
                };
                assert!(
                    error.to_string().contains("signed PV-per-unit residual"),
                    "{error}"
                );
            }
        }
    }
}

#[test]
fn application_envelope_checks_horizon_quotes_on_the_conditioned_source() {
    let result = capture_issuer(vec![OperationSpec::time_roll_forward(
        "1M",
        true,
        crate::TimeRollMode::CalendarDays,
        crate::TimeRollPolicy {
            carry: false,
            fixings: crate::RollFixings::Project,
            volatility: crate::RollVolatility::Preserve,
            hazard_rolls: vec![crate::HazardRoll {
                hazard_id: "ISSUER-A-CDS".into(),
                discount_curve_id: "USD-OIS".into(),
                end_date: date!(2036 - 06 - 30),
                max_abs_error: 1e-8,
                max_days: 4500,
            }],
        },
    )]);
    let wire = serde_json::to_string(result.to_envelope()).expect("archive");
    let restored = ApplicationResult::from_json(&wire).expect("valid horizon fit");

    // Leave the genuine first-pillar residual and policy in last position.
    // Reading either a typed residual map or a nested JSON policy directly
    // would otherwise discard the conflicting value.
    let report_json = serde_json::to_string(&restored.report).expect("report JSON");
    let roll_json = serde_json::to_string(restored.report.time_roll.as_ref().expect("roll"))
        .expect("roll JSON");
    for (needle, forged, suffix) in [
        (
            r#""residuals_per_unit":{"#,
            r#""residuals_per_unit":{"ISSUER-A-CDS-1Y":1.0,"#,
            "/execution/fit/residuals_per_unit/ISSUER-A-CDS-1Y",
        ),
        (
            r#""hazard_hard_max":"#,
            r#""hazard_hard_max":9.5,"hazard_hard_max":"#,
            "/calibration_config/hazard_curve/hazard_hard_max",
        ),
    ] {
        let bad_report = report_json.replacen(needle, forged, 1);
        let bad_roll = roll_json.replacen(needle, forged, 1);
        let error = serde_json::from_str::<ApplicationReport>(&bad_report)
            .expect_err("ambiguous hazard evidence in application report");
        let path = format!("/hazard_replays/0/source/hazard_calibration{suffix}");
        assert!(
            error.to_string().contains("duplicate key")
                && error.to_string().contains(&format!("/time_roll{path}")),
            "{error}"
        );
        let error = serde_json::from_str::<crate::RollForwardReport>(&bad_roll)
            .expect_err("ambiguous hazard evidence in standalone roll");
        assert!(
            error.to_string().contains("duplicate key") && error.to_string().contains(&path),
            "{error}"
        );
    }
    // JavaScript writes an integral floating-point policy bound as 10.
    // The equal numeric value must survive while an actual policy edit
    // (even to another admissible bound) must fail.
    let mut report = serde_json::to_value(&restored.report).expect("report");
    let config = "/time_roll/hazard_replays/0/source/hazard_calibration/calibration_config/hazard_curve/hazard_hard_max";
    assert_eq!(
        report.pointer(config).and_then(serde_json::Value::as_f64),
        Some(10.0)
    );
    *report.pointer_mut(config).expect("bound") = serde_json::json!(10);
    serde_json::from_value::<ApplicationReport>(report.clone()).expect("integral bound");
    *report.pointer_mut(config).expect("bound") = serde_json::json!(9.5);
    let error = serde_json::from_value::<ApplicationReport>(report).expect_err("different bound");
    assert!(error.to_string().contains("hazard replay"), "{error}");
    let mut archive = restored.to_envelope().0.clone();
    let delivery = &mut archive
        .report
        .time_roll
        .as_mut()
        .expect("roll")
        .hazard_replays[0];
    // SCENARIOS-007 independent USD-OIS bootstrap, daily CDS quadrature
    // and conditional survival control for the first surviving pillar.
    let recipe = delivery
        .replayed
        .hazard_calibration()
        .expect("horizon recipe");
    let first = &recipe.spread_risk_inputs()[0];
    assert_eq!(first.pillar_date, date!(2027 - 06 - 20));
    let spread = first.quote["spread_bp"]
        .as_f64()
        .expect("horizon par spread");
    assert!((spread - 79.98072429).abs() < 1e-4);
    let survival = delivery
        .replayed
        .sp_on_date(first.pillar_date)
        .expect("survival");
    assert!((survival - 0.986225794).abs() < 1e-8);

    // Alter both quote vectors and the closing market together. The fit
    // output, residuals, survival gate and authenticated source stay intact.
    let mut edited = serde_json::to_value(&delivery.replayed).expect("horizon hazard");
    for observations in ["calibration_inputs", "spread_risk_inputs"] {
        edited["hazard_calibration"][observations][0]["quote"]["spread_bp"] =
            serde_json::json!(90.0);
    }
    delivery.replayed = serde_json::from_value(edited).expect("well-formed hazard");
    *archive
        .market
        .curves
        .iter_mut()
        .find(|curve| curve.id() == delivery.replayed.id())
        .expect("horizon market") = CurveState::Hazard(delivery.replayed.clone());
    let error = archive
        .report
        .validate_evidence()
        .expect_err("incorrect horizon par quote");
    assert!(error.to_string().contains("hazard replay quote"), "{error}");
    archive.application_id = archive
        .application_identity(&archive.report)
        .expect("application digest");
    archive.replay_id = archive.replay_identity().expect("replay digest");
    let json = serde_json::to_string(&archive).expect("archive");
    let Err(error) = ApplicationResult::from_json(&json) else {
        panic!("accepted fabricated horizon quote");
    };
    assert!(error.to_string().contains("hazard replay quote"), "{error}");
}

#[test]
fn application_envelope_binds_hazard_fit_to_its_own_discount_market() {
    let rates = |bp| OperationSpec::CurveParallelBp {
        curve_id: "USD-OIS".into(),
        curve_kind: CurveKind::Discount,
        discount_curve_id: None,
        bp,
    };
    let credit = |bp| OperationSpec::CurveParallelBp {
        curve_id: "ISSUER-A-CDS".into(),
        curve_kind: CurveKind::ParCDS,
        discount_curve_id: Some("USD-OIS".into()),
        bp,
    };
    let result = capture_issuer(vec![rates(25.), credit(25.), rates(-25.), credit(-25.)]);
    let wire = serde_json::to_string(result.to_envelope()).expect("archive");
    let restored = ApplicationResult::from_json(&wire).expect("restore staged fits");
    // Independent SCENARIOS-007 daily quadrature with 40% recovery,
    // USD-OIS +25 bp and CDS 105/135/155/170/180 bp, then unshifted
    // discounting and CDS 80/110/130/145/155 bp. Last contractual pillar.
    for (index, survival) in [(1, 0.7269690877282), (3, 0.7595127078780)] {
        let change = restored.report.actions[index]
            .curve
            .as_ref()
            .expect("refit");
        let CurveState::Hazard(hazard) = &change.after else {
            panic!("expected hazard delivery");
        };
        let actual = hazard.sp_on_date(date!(2036 - 06 - 20)).expect("survival");
        assert!((actual - survival).abs() < 1e-8, "{actual}");
    }

    let snapshot = &restored.to_envelope().0;
    let change = snapshot.report.actions[1].curve.as_ref().expect("refit");
    let (CurveState::Hazard(original), CurveState::Hazard(delivered)) =
        (&change.before, &change.after)
    else {
        panic!("expected hazard snapshots");
    };
    let target = serde_json::to_value(delivered).expect("delivered hazard");
    // Rebind both opening copies and recompute both digests. Substituting
    // the genuine target discount is invalid for the pre-shock source.
    for (path, replacement) in [
        ("/producer", serde_json::json!("stale-calibrator")),
        (
            "/residuals_per_unit/ISSUER-A-CDS-1Y",
            serde_json::json!(1.0),
        ),
        (
            "/dependencies",
            target["hazard_calibration"]["execution"]["fit"]["dependencies"].clone(),
        ),
    ] {
        let mut archive = snapshot.clone();
        let mut edited = serde_json::to_value(original).expect("opening hazard");
        let fit = &mut edited["hazard_calibration"]["execution"]["fit"];
        *fit.pointer_mut(path).expect("fit field") = replacement;
        let stale = CurveState::Hazard(serde_json::from_value(edited).expect("well-formed record"));
        let opening = &mut archive.replay.as_mut().expect("replay").market.curves;
        *opening
            .iter_mut()
            .find(|curve| curve.id() == original.id())
            .expect("opening hazard") = stale.clone();
        archive.report.actions[1]
            .curve
            .as_mut()
            .expect("refit")
            .before = stale;
        archive.application_id = archive
            .application_identity(&archive.report)
            .expect("application digest");
        archive.replay_id = archive.replay_identity().expect("replay digest");
        let json = serde_json::to_string(&archive).expect("archive");
        let Err(error) = ApplicationResult::from_json(&json) else {
            panic!("accepted stale opening fit at {path}");
        };
        assert!(
            error
                .to_string()
                .contains("zero-shock hazard replay differs"),
            "{path}: {error}"
        );
    }
}

fn surface(first: f64, second: f64) -> VolSurface {
    VolSurface::builder("VOL")
        .expiries(&[1.0, 2.0])
        .secondary_values(&[100.0, 110.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[first, 0.5])
        .row(&[second, 0.25])
        .build()
        .expect("quoted grid")
}

#[test]
fn application_envelope_anchors_selected_and_unselected_surface_cells() {
    let market = MarketContext::new().insert_surface(surface(0.25, 0.125));
    let result = capture(
        market,
        vec![OperationSpec::VolSurfaceBucketPct {
            vol_surface_id: "VOL".into(),
            expiries: Some(vec!["time:1".into()]),
            secondary: None,
            pct: -100.0,
        }],
        None,
    );
    // A full write-down clears only the selected row.
    assert_eq!(
        result.market.get_surface("VOL").expect("grid").vols(),
        &[0.0, 0.0, 0.125, 0.25]
    );
    let mut archive = result.to_envelope().0.clone();
    archive.replay.as_mut().expect("opening").market.surfaces[0] = surface(0.375, 0.125);
    reject(archive, "delivered shock disagrees");
    let mut archive = result.to_envelope().0.clone();
    archive.replay.as_mut().expect("opening").market.surfaces[0] = surface(0.25, 0.375);
    reject(archive, "market differs outside authorized transitions");
}

#[test]
fn application_envelope_requires_active_statement_delivery_except_roll_only() {
    let mut config = StatementConfig::full_snapshot();
    config.bindings.push(RateBindingSpec {
        node_id: "InterestRate".into(),
        source: RateSource::Discount {
            curve_id: "USD-OIS".into(),
        },
        start: OPEN,
        end: date!(2026 - 01 - 01),
        compounding: Compounding::Continuous,
        day_count: DayCount::Act365F,
        context: Default::default(),
    });
    let market = MarketContext::new().insert(strip(0.95)).expect("market");
    let mut archive = capture(market.clone(), vec![], None)
        .to_envelope()
        .0
        .clone();
    archive.replay.as_mut().expect("opening").options.statements = Some(config.clone());
    reject(archive, "missing or unexpected statement delivery");

    let roll = OperationSpec::time_roll_forward(
        "1D",
        false,
        crate::TimeRollMode::CalendarDays,
        crate::TimeRollPolicy {
            carry: false,
            fixings: crate::RollFixings::Preserve,
            volatility: crate::RollVolatility::Preserve,
            hazard_rolls: vec![],
        },
    );
    let result = capture(market, vec![roll], Some(config));
    let restored = ApplicationResult::from_json(
        &serde_json::to_string(result.to_envelope()).expect("archive"),
    )
    .expect("roll-only ignores bindings");
    assert!(restored.report.statements.is_none());
    assert_eq!(restored.report.effective_as_of(OPEN), date!(2025 - 01 - 02));
}

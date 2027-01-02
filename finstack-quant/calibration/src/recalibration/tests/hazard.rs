use super::*;
use crate::CalibrationReport;
use crate::recalibration::CachedRecalibrationProvider;
use finstack_quant_core::market_data::bumps::{BumpSpec, Bumpable, MarketDataTarget};
use finstack_quant_core::market_data::term_structures::HazardCalibrationRecipe;
use finstack_quant_valuations_core::recalibration::RecalibrationProvider;
use std::collections::BTreeMap;

/// Replay of `hazard` on the market it was fitted to.
fn replay_request(
    hazard: &Arc<HazardCurve>,
    market: &Arc<MarketContext>,
    discount_id: &CurveId,
    action: HazardRecalibrationAction,
) -> HazardRecalibrationRequest {
    HazardRecalibrationRequest {
        hazard: Arc::clone(hazard),
        source_market: Arc::clone(market),
        target_market: Arc::clone(market),
        discount_curve_id: discount_id.clone(),
        doc_clause: None,
        cds_valuation_convention: None,
        deal_quote_override: None,
        action,
    }
}

fn parallel(bp: f64) -> HazardRecalibrationAction {
    HazardRecalibrationAction::SpreadBump(QuoteBump::ParallelBp(bp))
}

fn quote_bump(quote_index: usize) -> HazardRecalibrationAction {
    HazardRecalibrationAction::ExactQuoteIndexBump {
        quote_index,
        bump_bp: 1.0,
    }
}

fn failed_report() -> CalibrationReport {
    CalibrationReport::new(
        BTreeMap::from([("CDS-1Y".to_string(), 2e-7), ("CDS-5Y".to_string(), -3e-5)]),
        12,
        false,
        "residual tolerance exceeded",
    )
    .with_success_tolerance(1e-8)
}

#[test]
fn hazard_replay_strict_bad_fit_is_rejected_with_worst_quote() {
    let error = ensure_replay_fit_accepted("ACME-HZD", &failed_report())
        .expect_err("strict replay must reject a failed fit");
    let message = error.to_string();
    assert!(message.contains("1.000e-8"), "{message}");
    assert!(message.contains("CDS-5Y"), "{message}");
    assert!(message.contains("-3.000e-5"), "{message}");
}

#[test]
fn recovery_replay_preserves_accepted_values_and_rejects_invalid_inputs() {
    let original: serde_json::Value = serde_json::from_str(include_str!(
        "../../../examples/market_bootstrap/03_single_name_hazard.json"
    ))
    .expect("source document");
    for small_spreads in [false, true] {
        let mut document = original.clone();
        if small_spreads {
            for datum in document["market_data"].as_array_mut().expect("market data") {
                if datum["kind"] == "cds_quote" {
                    datum["spread_bp"] = serde_json::json!(0.001);
                }
            }
        }
        let envelope =
            crate::api::validate::parse_envelope(&document.to_string()).expect("source envelope");
        let result = crate::api::engine::calibrate(&envelope).expect("source calibration");
        let market =
            Arc::new(MarketContext::try_from(result.result.final_market).expect("source market"));
        let source = market.get_hazard("ISSUER-A-CDS").expect("source hazard");
        let discount_id = CurveId::new("USD-OIS");
        let provider = CachedRecalibrationProvider::default();
        let replay = |recovery_rate| {
            provider.rebuild_hazard_curve(&replay_request(
                &source,
                &market,
                &discount_id,
                HazardRecalibrationAction::RecoveryRateReplay { recovery_rate },
            ))
        };
        if !small_spreads {
            for invalid in [-0.01, 1.0, 1.01, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
                let error = replay(invalid).expect_err("invalid recovery");
                assert!(error.to_string().contains("finite recovery rate in [0, 1)"));
            }
            // These recoveries are valid inputs, but the observed spreads cannot
            // be fitted inside the existing hazard bounds. Do not clamp or fall back.
            for recovery in [0.999_999_5, f64::from_bits(1.0_f64.to_bits() - 1)] {
                let error = replay(recovery).expect_err("unattainable hazard fit");
                assert!(!error.to_string().contains("finite recovery rate in [0, 1)"));
            }
        }
        let recoveries = if small_spreads {
            vec![0.999_999_5]
        } else {
            vec![0.0, 0.25]
        };
        for recovery in recoveries {
            let rebuilt = replay(recovery).expect("accepted recovery replay");
            assert!(Arc::ptr_eq(
                &rebuilt,
                &replay(recovery).expect("shared recovery replay")
            ));
            assert_eq!(rebuilt.recovery_rate().to_bits(), recovery.to_bits());
            let recipe = rebuilt.hazard_calibration().expect("rebuilt recipe");
            assert_eq!(
                recipe.hazard_params()["recovery_rate"]
                    .as_f64()
                    .expect("recipe recovery")
                    .to_bits(),
                recovery.to_bits()
            );
            for quote in recipe
                .calibration_inputs()
                .iter()
                .chain(recipe.spread_risk_inputs())
            {
                assert_eq!(
                    quote.quote["recovery_rate"]
                        .as_f64()
                        .expect("quote recovery")
                        .to_bits(),
                    recovery.to_bits()
                );
            }
        }
    }
}

#[test]
fn hazard_cache_preserves_distinct_source_fx_policies() {
    let envelope = crate::api::validate::parse_envelope(include_str!(
        "../../../examples/market_bootstrap/03_single_name_hazard.json"
    ))
    .expect("source envelope");
    let params = envelope
        .plan
        .steps
        .iter()
        .find_map(|step| {
            if let StepParams::Hazard(params) = &step.params {
                Some(params)
            } else {
                None
            }
        })
        .expect("hazard step");
    let result = crate::api::engine::calibrate(&envelope).expect("source calibration");
    let market =
        Arc::new(MarketContext::try_from(result.result.final_market).expect("source market"));
    let source = market.get_hazard(&params.curve_id).expect("source hazard");
    let recipe = source.hazard_calibration().expect("source recipe");
    let first = source
        .to_builder_with_id(source.id().clone())
        .hazard_calibration(recipe.clone())
        .fx_policy("policy-a")
        .build()
        .expect("first policy");
    let second = source
        .to_builder_with_id(source.id().clone())
        .hazard_calibration(recipe.clone())
        .fx_policy("policy-b")
        .build()
        .expect("second policy");
    let cache = HazardRecalibrationCache::default();
    let replay = |hazard: &Arc<HazardCurve>| {
        let request = replay_request(hazard, &market, &params.discount_curve_id, parallel(0.0));
        rebuild_hazard_curve(&cache, &request).expect("cached replay")
    };
    let (first, second) = (Arc::new(first), Arc::new(second));
    let a = replay(&first);
    let b = replay(&second);
    assert_eq!(a.fx_policy(), Some("policy-a"));
    assert_eq!(b.fx_policy(), Some("policy-b"));
    assert!(!Arc::ptr_eq(&a, &b));
    assert!(Arc::ptr_eq(&a, &replay(&first)));
}

#[test]
fn hazard_cache_identity_distinguishes_deal_quote_replay_inputs() {
    let (market, hazard, discount_id) = source_cache_fixture();
    let cache = HazardRecalibrationCache::default();
    let request = replay_request(
        &hazard,
        &market,
        &discount_id,
        HazardRecalibrationAction::SpreadRiskCenterReplay,
    );
    let first = &hazard
        .hazard_calibration()
        .expect("recipe")
        .spread_risk_inputs()[0];
    let maturity = time::macros::date!(2027 - 06 - 20);
    assert_eq!(first.pillar_date, maturity);
    assert_eq!(first.quote["spread_bp"], 80.0);
    let center = |spread_bp| {
        deal_spread_center(
            &cache,
            &request,
            DealCdsQuoteOverride {
                contract_end: maturity,
                spread_bp,
            },
        )
        .expect("accepted independent center")
    };
    let higher = center(85.0);
    let lower = center(75.0);
    assert!(Arc::ptr_eq(&higher, &center(85.0)));
    // SCENARIOS-007, daily four-point quadrature under the existing
    // single-name accrued-on-default convention. Same 1e-6 absolute
    // survival budget as the independent issuer replay controls.
    for (curve, expected) in [
        (&lower, 0.9860262708833739),
        (&hazard, 0.9851016446627827),
        (&higher, 0.9841778833160564),
    ] {
        let survival = curve.sp_on_date(maturity).expect("survival at maturity");
        assert!((survival - expected).abs() < 1e-6, "{survival}");
    }
    assert!(
        higher.sp(first.pillar_time).expect("survival")
            < lower.sp(first.pillar_time).expect("survival")
    );
    let (_, original, par, _) = recipe_inputs(&higher).expect("updated provenance");
    assert_eq!(original[0].quote.coupon_bp(), 85.0);
    assert_eq!(par[0].quote.coupon_bp(), 85.0);
}

fn source_cache_fixture() -> (Arc<MarketContext>, Arc<HazardCurve>, CurveId) {
    dependency_fixture(false)
}

fn dependency_fixture(upfront: bool) -> (Arc<MarketContext>, Arc<HazardCurve>, CurveId) {
    let mut document: serde_json::Value = serde_json::from_str(include_str!(
        "../../../examples/market_bootstrap/03_single_name_hazard.json"
    ))
    .expect("fixture");
    if upfront {
        let quote = document["market_data"]
            .as_array_mut()
            .expect("quotes")
            .iter_mut()
            .find(|quote| quote["id"] == "ISSUER-A-CDS-3Y")
            .expect("3Y quote")
            .as_object_mut()
            .expect("CDS quote");
        quote.remove("spread_bp");
        quote.insert("type".into(), "cds_upfront".into());
        quote.insert("coupon_bp".into(), 100.0.into());
        quote.insert("upfront_basis".into(), "clean".into());
        quote.insert("upfront_fraction".into(), 0.003.into());
    }
    let envelope = crate::api::validate::parse_envelope(&document.to_string()).expect("envelope");
    let output = crate::api::engine::calibrate(&envelope).expect("fit");
    assert!(output.result.report.success);
    let market = Arc::new(MarketContext::try_from(output.result.final_market).expect("market"));
    let hazard = market.get_hazard("ISSUER-A-CDS").expect("hazard");
    (market, hazard, CurveId::new("USD-OIS"))
}

fn dependency_request(upfront: bool) -> HazardRecalibrationRequest {
    let (market, hazard, discount_id) = dependency_fixture(upfront);
    replay_request(
        &hazard,
        &market,
        &discount_id,
        HazardRecalibrationAction::DependencyMarketReplay,
    )
}

#[test]
fn zero_spread_and_original_observation_replay_keep_distinct_credit_bases() {
    // The fixture has a 3Y clean upfront of 0.3% and 100bp running coupon.
    // Both original-form actions retain them exactly. The zero spread action
    // publishes the fitted par center even on the unmodified source market.
    let request = dependency_request(true);
    let provider = CachedRecalibrationProvider::default();
    let replay = |action| {
        provider
            .rebuild_hazard_curve(&HazardRecalibrationRequest {
                action,
                ..request.clone()
            })
            .unwrap()
    };
    for (action, recovery) in [
        (HazardRecalibrationAction::DependencyMarketReplay, 0.4),
        (
            HazardRecalibrationAction::RecoveryRateReplay { recovery_rate: 0.3 },
            0.3,
        ),
    ] {
        let rebuilt = replay(action);
        assert_eq!(rebuilt.recovery_rate(), recovery);
        let recipe = rebuilt.hazard_calibration().unwrap();
        let quote = &recipe.calibration_inputs()[1].quote;
        assert_eq!(quote["id"], "ISSUER-A-CDS-3Y");
        assert_eq!(quote["type"], "cds_upfront");
        assert_eq!(quote["upfront_basis"], "clean");
        assert_eq!(quote["coupon_bp"], 100.0);
        assert_eq!(quote["upfront_fraction"], 0.003);
        assert_eq!(quote["recovery_rate"], recovery);
    }
    let center = replay(parallel(0.0));
    let quote = &center.hazard_calibration().unwrap().calibration_inputs()[1].quote;
    assert_eq!(quote["type"], "cds_par_spread");
    assert_eq!(quote["id"], "ISSUER-A-CDS-3Y");
    assert!(quote.get("upfront_fraction").is_none());
}

#[test]
fn repeated_zero_spread_reprices_the_ig46_par_center() {
    // One conventional quote determines a flat intensity. Its equivalent
    // running spread is protection / annuity, hence the zero-upfront
    // residual is exactly zero in real arithmetic. Both legs are below
    // 0.03 per unit. 1e-16 covers the bp conversion and binary64 products.
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../valuations/tests/fixtures/cdx_ig_46_inputs.json"
    ))
    .expect("original IG46 ticket");
    let envelope = crate::api::validate::parse_envelope(&fixture["envelope"].to_string())
        .expect("IG46 calibration inputs");
    let fit = crate::api::engine::calibrate(&envelope).expect("original market");
    assert!(fit.result.report.success);
    let mut market = MarketContext::try_from(fit.result.final_market).expect("admitted market");
    let discount = CurveId::from("USD-S531-SWAP-20260507");
    for pass in 1..=2 {
        let hazard = market.get_hazard("CDX-NA-IG-46-CBBT").expect("index curve");
        let request = replay_request(&hazard, &Arc::new(market.clone()), &discount, parallel(0.0));
        let center = CachedRecalibrationProvider::default()
            .rebuild_hazard_curve(&request)
            .expect("par center");
        verify_hazard_refit(&hazard, &center, &discount, &market, &request.action)
            .expect("the delivered evaluator must reproduce the signed residual");
        let recipe = center.hazard_calibration().expect("fresh evidence");
        let input = &recipe.calibration_inputs()[0].quote;
        assert_eq!(input["type"], "cds_par_spread");
        assert_eq!(input["id"], "CDX-IG-46-CBBT-5Y");
        // With just one maturity the flat conventional and running
        // spreads agree up to the original calibration's solve error.
        assert!((input["spread_bp"].as_f64().unwrap() - 53.6264).abs() < 1e-8);
        let HazardCalibrationOrigin::Fit(fit) = recipe.execution() else {
            panic!("missing par fit");
        };
        let residual = fit.residuals_per_unit["CDX-IG-46-CBBT-5Y"];
        assert!(residual.abs() <= 1e-16, "par replay {pass}: {residual}");
        market = market.insert(center).expect("install the admitted center");
    }
}

#[test]
fn upfront_hazard_refit_checks_both_derived_par_observations() {
    let mut request = dependency_request(true);
    request.action = HazardRecalibrationAction::RecoveryRateReplay { recovery_rate: 0.3 };
    let rebuilt = CachedRecalibrationProvider::default()
        .rebuild_hazard_curve(&request)
        .expect("accepted recovery replay");
    let verify = |opening: &HazardCurve, closing: &HazardCurve| {
        verify_hazard_refit(
            opening,
            closing,
            &request.discount_curve_id,
            &request.target_market,
            &request.action,
        )
    };
    verify(&request.hazard, &rebuilt).expect("admit both fixed-coupon fits");
    // SCENARIOS-007 independent daily quadrature. The 3Y clean contract
    // pays 0.003 upfront at T+3 and a 100 bp running coupon. Recovery
    // changes from 40% to 30%. The absolute budget is 0.0001 bp.
    for (curve, expected) in [
        (request.hazard.as_ref(), 110.5303593159),
        (rebuilt.as_ref(), 110.4922760210),
    ] {
        let recipe = curve.hazard_calibration().expect("fit");
        let risk = &recipe.spread_risk_inputs()[1].quote;
        assert_eq!(risk["id"], "ISSUER-A-CDS-3Y");
        let spread = risk["spread_bp"].as_f64().expect("derived par spread");
        assert!((spread - expected).abs() < 1e-4, "{spread}");
    }

    let stale = |curve: &HazardCurve| {
        let mut wire = serde_json::to_value(curve).unwrap();
        wire["hazard_calibration"]["spread_risk_inputs"][1]["quote"]["spread_bp"] =
            serde_json::json!(125.0);
        serde_json::from_value::<HazardCurve>(wire).expect("structurally valid stale quote")
    };
    for result in [
        verify(&stale(&request.hazard), &rebuilt),
        verify(&request.hazard, &stale(&rebuilt)),
    ] {
        let error = result.expect_err("stale equivalent par input");
        assert!(
            error.to_string().contains("hazard spread-risk quote"),
            "{error}"
        );
    }
}

#[test]
fn hazard_bumps_reject_empty_and_unrepresentable_quote_moves() {
    let request = dependency_request(false);
    let provider = CachedRecalibrationProvider::default();
    for (action, diagnostic) in [
        (
            HazardRecalibrationAction::SpreadBump(QuoteBump::TenorsBp(vec![])),
            "at least one exact pillar",
        ),
        // 1e-18 bp is below half an ulp at the first observed spread of 80 bp.
        (parallel(1e-18), "cannot represent"),
        (
            HazardRecalibrationAction::ExactQuoteIndexBump {
                quote_index: 0,
                bump_bp: -1e-18,
            },
            "cannot represent",
        ),
    ] {
        let error = provider
            .rebuild_hazard_curve(&HazardRecalibrationRequest {
                action,
                ..request.clone()
            })
            .expect_err("invalid spread action");
        assert!(error.to_string().contains(diagnostic), "{error}");
    }
}

#[test]
fn replay_evidence_binds_the_requested_quotes_and_target_discount_state() {
    let mut request = dependency_request(false);
    request.action = quote_bump(0);
    let curve = CachedRecalibrationProvider::default()
        .rebuild_hazard_curve(&request)
        .expect("admitted exact quote bump");
    let inputs = curve.hazard_calibration().unwrap().calibration_inputs();
    assert_eq!(inputs[0].quote["spread_bp"], 81.0);
    assert_eq!(inputs[1].quote["spread_bp"], 110.0);
    let verify = |market: &MarketContext, action| {
        verify_hazard_refit(
            &request.hazard,
            &curve,
            &request.discount_curve_id,
            market,
            &action,
        )
    };
    verify(&request.target_market, quote_bump(0)).unwrap();
    assert!(verify(&request.target_market, quote_bump(1)).is_err());
    assert!(verify(&request.target_market, parallel(1.0)).is_err());
    let changed = shocked_request(&request, BumpSpec::parallel_bp(25.0));
    let error = verify(&changed.target_market, quote_bump(0)).unwrap_err();
    assert!(error.to_string().contains("dependencies"), "{error}");
}

#[test]
fn recovery_replay_rejects_a_simultaneous_discount_change() {
    let mut request = shocked_request(&dependency_request(true), BumpSpec::parallel_bp(20.0));
    request.action = HazardRecalibrationAction::RecoveryRateReplay { recovery_rate: 0.3 };
    let error = CachedRecalibrationProvider::default()
        .rebuild_hazard_curve(&request)
        .expect_err("recovery holds discounting fixed");
    assert!(
        error.to_string().contains("unchanged discount dependency"),
        "{error}"
    );
}

#[test]
fn horizon_replay_checks_the_conditioned_lineage_and_inclusive_date_budget() {
    use time::macros::date;
    let mut request = dependency_request(false);
    let horizon = date!(2026 - 06 - 08);
    let end = date!(2036 - 06 - 20);
    let conditioned = request
        .source_market
        .condition_from(date!(2026 - 05 - 08), horizon)
        .unwrap();
    request.target_market = Arc::new(conditioned.clone());
    request.action = HazardRecalibrationAction::TimeRollReplay;
    let provider = CachedRecalibrationProvider::default();
    let replayed = provider.rebuild_hazard_curve(&request).unwrap();
    let verify = |market| {
        verify_hazard_refit(
            &request.hazard,
            &replayed,
            &request.discount_curve_id,
            market,
            &HazardRecalibrationAction::TimeRollReplay,
        )
    };
    verify(&conditioned).unwrap();
    let error = verify(&request.source_market).unwrap_err();
    assert!(error.to_string().contains("dependencies"), "{error}");
    // June 8 2026 through June 20 2036 inclusive: 3650 ordinary days,
    // three leap days, twelve additional days and the initial day.
    qualify_horizon_replay(&request.hazard, &replayed, horizon, end, 1e-8, 3666).unwrap();
    let error =
        qualify_horizon_replay(&request.hazard, &replayed, horizon, end, 1e-8, 3665).unwrap_err();
    assert!(
        error.to_string().contains("exceeding work limit"),
        "{error}"
    );
    let error = qualify_horizon_replay(
        &request.hazard,
        &replayed,
        horizon,
        date!(2036 - 06 - 19),
        1e-8,
        3666,
    )
    .unwrap_err();
    assert!(
        error.to_string().contains("last contractual maturity"),
        "{error}"
    );
    // A real two-pillar intensity twist has zero net area by June 2029.
    // On ACT/360 the first 377 days at +7.31 bp add 0.0007655194444444444
    // of integrated hazard, cancelled by the next 731 days at -3.77 bp.
    // A terminal-only survival check could not detect this interior error.
    let twisted = replayed
        .with_tenor_hazard_rate_bumps_bp(&[(1.0472222222222223, 7.31), (3.077777777777778, -3.77)])
        .unwrap();
    let error =
        qualify_horizon_replay(&request.hazard, &twisted, horizon, end, 1e-8, 3666).unwrap_err();
    assert!(
        error.to_string().contains("on 2027-06-20 exceeds"),
        "{error}"
    );
    // A legitimate stress between conditioning and requoting must not be
    // mistaken for a pure horizon change, even if it could itself refit.
    let moved = conditioned
        .get_hazard(request.hazard.id())
        .unwrap()
        .with_parallel_hazard_rate_bump_bp(25.0)
        .unwrap();
    request.target_market = Arc::new(conditioned.insert(moved).unwrap());
    let error = provider.rebuild_hazard_curve(&request).unwrap_err();
    assert!(
        error.to_string().contains("conditioned replay source"),
        "{error}"
    );
}

fn shocked_request(
    base: &HazardRecalibrationRequest,
    spec: BumpSpec,
) -> HazardRecalibrationRequest {
    let target = base
        .source_market
        .bump([MarketDataTarget::DiscountCurve(base.discount_curve_id.clone()).into_bump(spec)])
        .expect("bumped discount market");
    HazardRecalibrationRequest {
        target_market: Arc::new(target),
        ..base.clone()
    }
}

#[test]
fn dependency_replay_shares_one_source_and_twenty_four_targets_across_positions() {
    let grid = [0.25, 0.5, 1., 2., 3., 4., 5., 6., 7., 8., 10.];
    for upfront in [false, true] {
        let base = dependency_request(upfront);
        let mut requests = Vec::new();
        for bp in [-1.0, 1.0] {
            let buckets = grid.iter().enumerate().map(|(i, &tenor)| {
                BumpSpec::triangular_key_rate_bucket_bp(
                    grid[..i].last().copied(),
                    tenor,
                    grid.get(i + 1).copied(),
                    bp,
                )
            });
            for spec in std::iter::once(BumpSpec::parallel_bp(bp)).chain(buckets) {
                requests.push(shocked_request(&base, spec));
            }
        }
        // Independent cold fits qualify each target, including the original upfront
        // inputs, without consulting the provider's source or target caches.
        HAZARD_REPLAY_CALLS.set(0);
        let reference: Vec<_> = requests
            .iter()
            .map(|request| {
                rebuild_hazard_curve(&HazardRecalibrationCache::default(), request)
                    .expect("independent fit")
                    .iter_knots()
                    .collect::<Vec<_>>()
            })
            .collect();
        assert_eq!(HAZARD_REPLAY_CALLS.get(), if upfront { 72 } else { 48 });
        assert_ne!(
            reference[0], reference[12],
            "parallel shock must move hazard"
        );
        let provider = CachedRecalibrationProvider::default();
        HAZARD_REPLAY_CALLS.set(0);
        for position in 1..=2 {
            for (request, expected) in requests.iter().zip(&reference) {
                let curve = provider
                    .rebuild_hazard_curve(request)
                    .expect("dependency replay");
                assert_eq!(&curve.iter_knots().collect::<Vec<_>>(), expected);
            }
            assert_eq!(
                HAZARD_REPLAY_CALLS.get(),
                if upfront { 26 } else { 25 },
                "after position {position}, upfront = {upfront}"
            );
        }
    }
}

#[test]
fn dependency_replay_separates_override_conventions_and_batch_lifetime() {
    let mut request = dependency_request(false);
    let provider = CachedRecalibrationProvider::default();
    HAZARD_REPLAY_CALLS.set(0);
    let first = provider
        .rebuild_hazard_curve(&request)
        .expect("first batch");
    assert_eq!(
        HAZARD_REPLAY_CALLS.get(),
        2,
        "equal dependency states still require a target fit"
    );
    let duplicate = provider
        .rebuild_hazard_curve(&request)
        .expect("same request");
    assert!(Arc::ptr_eq(&first, &duplicate));
    let other = CachedRecalibrationProvider::default()
        .rebuild_hazard_curve(&request)
        .expect("second batch");
    assert!(!Arc::ptr_eq(&first, &other));
    assert_eq!(HAZARD_REPLAY_CALLS.get(), 4);

    request.cds_valuation_convention = Some(CdsValuationConvention::IsdaDirty);
    assert!(provider.rebuild_hazard_curve(&request).is_err());
    request.cds_valuation_convention = None;
    request.doc_clause = Some(CdsDocClause::Cr14);
    assert!(provider.rebuild_hazard_curve(&request).is_err());
    request.doc_clause = None;
    let bucket = &provider
        .hazard_spread_risk_buckets(&request.hazard)
        .expect("pillars")[0];
    request.deal_quote_override = Some(DealCdsQuoteOverride {
        contract_end: bucket.pillar_date,
        spread_bp: 85.,
    });
    let higher = provider
        .rebuild_hazard_curve(&request)
        .expect("replacement quote");
    assert!(
        higher.sp(bucket.pillar_time).expect("changed survival")
            < first.sp(bucket.pillar_time).expect("original survival")
    );
    assert!(Arc::ptr_eq(
        &higher,
        &provider
            .rebuild_hazard_curve(&request)
            .expect("repeat override")
    ));
}

#[test]
fn dependency_replay_concurrent_targets_share_source_and_retry_failed_identity() {
    let base = dependency_request(false);
    let requests = [-100.0, 100.0].map(|bp| shocked_request(&base, BumpSpec::parallel_bp(bp)));
    let provider = CachedRecalibrationProvider::default();
    let results = std::thread::scope(|scope| {
        let handles = [&requests[0], &requests[1], &requests[0], &requests[1]].map(|request| {
            let provider = &provider;
            scope.spawn(move || {
                HAZARD_REPLAY_CALLS.set(0);
                let curve = provider
                    .rebuild_hazard_curve(request)
                    .expect("concurrent replay");
                (curve, HAZARD_REPLAY_CALLS.get())
            })
        });
        handles.map(|worker| worker.join().expect("worker"))
    });
    assert_eq!(results.iter().map(|(_, count)| count).sum::<usize>(), 3);
    assert!(Arc::ptr_eq(&results[0].0, &results[2].0));
    assert!(Arc::ptr_eq(&results[1].0, &results[3].0));
    assert!(!Arc::ptr_eq(&results[0].0, &results[1].0));

    let stale = HazardRecalibrationRequest {
        source_market: Arc::clone(&requests[1].target_market),
        ..requests[0].clone()
    };
    HAZARD_REPLAY_CALLS.set(0);
    for _ in 0..2 {
        let error = provider
            .rebuild_hazard_curve(&stale)
            .expect_err("unqualified source");
        assert!(error.to_string().contains("zero-shock hazard replay"));
    }
    assert_eq!(
        HAZARD_REPLAY_CALLS.get(),
        2,
        "failed identity checks must retry"
    );
}

#[test]
fn source_replay_rejects_relabelled_clock_clause_and_corrupted_spread_center() {
    use finstack_quant_core::dates::DayCount;
    let (market, hazard, discount_id) = source_cache_fixture();
    let zero_bump = |curve: HazardCurve, doc_clause| {
        rebuild_hazard_curve(
            &HazardRecalibrationCache::default(),
            &HazardRecalibrationRequest {
                doc_clause,
                ..replay_request(&Arc::new(curve), &market, &discount_id, parallel(0.0))
            },
        )
    };
    let recipe = hazard.hazard_calibration().expect("recipe");
    let stored_clock = hazard.day_count();
    let other_clock = if stored_clock == DayCount::Act365F {
        DayCount::Act360
    } else {
        DayCount::Act365F
    };
    let relabelled = hazard
        .to_builder_with_id(hazard.id().clone())
        .day_count(other_clock)
        .hazard_calibration(recipe.clone())
        .build()
        .expect("relabelled curve");
    let error =
        zero_bump(relabelled, None).expect_err("zero bump must reproduce date-based survival");
    assert!(error.to_string().contains("zero-shock hazard replay"));
    let error = zero_bump(hazard.as_ref().clone(), Some(CdsDocClause::Cr14))
        .expect_err("economic clause must match exactly");
    assert!(error.to_string().contains("documentation clause"));

    let mut par = recipe.spread_risk_inputs().to_vec();
    par[0].quote["spread_bp"] = serde_json::json!(732.0);
    let stale = HazardCalibrationRecipe::new(
        recipe.execution().clone(),
        recipe.hazard_params().clone(),
        recipe.calibration_inputs().to_vec(),
        par,
        recipe.calibration_config().clone(),
    )
    .expect("structural recipe");
    let wrong_center = hazard
        .to_builder_with_id(hazard.id().clone())
        .hazard_calibration(stale)
        .build()
        .expect("stale spread center");
    assert!(zero_bump(wrong_center, None).is_err());
}

#[test]
fn hazard_replay_distinguishes_a_benchmark_from_a_failed_original_fit() {
    let (market, source, discount_id) = source_cache_fixture();
    let wire = serde_json::to_value(source.as_ref()).unwrap();
    let mut benchmark = wire.clone();
    benchmark["hazard_calibration"]["execution"] = serde_json::json!("benchmark");
    let mut failed = wire;
    failed["hazard_calibration"]["execution"]["fit"]["accepted"] = serde_json::json!(false);
    for (state, diagnostic) in [
        (benchmark, "requires original execution evidence"),
        (failed, "failed original fit acceptance"),
    ] {
        let curve = Arc::new(serde_json::from_value::<HazardCurve>(state).unwrap());
        let request = replay_request(&curve, &market, &discount_id, parallel(0.0));
        let error = rebuild_hazard_curve(&HazardRecalibrationCache::default(), &request)
            .expect_err("a zero shock still requires an accepted original solve");
        assert!(error.to_string().contains(diagnostic), "{error}");
    }
}

#[test]
fn restored_hazard_history_cannot_authorize_a_transformed_source() {
    let (market, source, discount_id) = source_cache_fixture();
    let wire = serde_json::to_value(source.as_ref()).unwrap();
    let mut unordered = wire.clone();
    for name in ["calibration_inputs", "spread_risk_inputs"] {
        unordered["hazard_calibration"][name]
            .as_array_mut()
            .unwrap()
            .reverse();
    }
    assert!(serde_json::from_value::<HazardCurve>(unordered).is_err());
    let restored: HazardCurve = serde_json::from_value(wire).unwrap();
    let shifted = restored.with_parallel_hazard_rate_bump_bp(1.0).unwrap();
    let recovery = restored.with_recovery_rate(0.3).unwrap();
    let overlay = restored
        .apply_bump(BumpSpec::triangular_key_rate_bucket_bp(
            None,
            1.0,
            Some(2.0),
            1.0,
        ))
        .unwrap();
    let cache = HazardRecalibrationCache::default();
    for candidate in [shifted, recovery, overlay] {
        assert_eq!(candidate.hazard_calibration(), source.hazard_calibration());
        let candidate = Arc::new(candidate);
        let zero = replay_request(&candidate, &market, &discount_id, parallel(0.0));
        assert!(rebuild_hazard_curve(&cache, &zero).is_err());
    }
    let zero = replay_request(&Arc::new(restored), &market, &discount_id, parallel(0.0));
    assert!(rebuild_hazard_curve(&cache, &zero).is_ok());
}

#[test]
fn source_cache_shares_identity_across_bucket_order_and_zero_bumps() {
    let (market, hazard, discount_id) = source_cache_fixture();
    let bumped = |cache: &HazardRecalibrationCache, index| {
        rebuild_hazard_curve(
            cache,
            &replay_request(&hazard, &market, &discount_id, quote_bump(index)),
        )
    };
    let expected: Vec<_> = (0..5)
        .map(|index| bumped(&HazardRecalibrationCache::default(), index).expect("uncached"))
        .collect();
    HAZARD_REPLAY_CALLS.set(0);
    let cache = HazardRecalibrationCache::default();
    let actual: Vec<_> = (0..5)
        .map(|index| bumped(&cache, index).expect("cached"))
        .collect();
    assert_eq!(
        HAZARD_REPLAY_CALLS.get(),
        6,
        "B+1 actual full replay solves"
    );
    for index in (0..5).rev() {
        let again = bumped(&cache, index).expect("repeat");
        assert!(Arc::ptr_eq(&again, &actual[index]));
        assert_eq!(
            finstack_quant_core::canonical::content_hash(actual[index].as_ref()).expect("hash"),
            finstack_quant_core::canonical::content_hash(expected[index].as_ref()).expect("hash")
        );
    }
    let zero = rebuild_hazard_curve(
        &cache,
        &replay_request(&hazard, &market, &discount_id, parallel(0.0)),
    )
    .expect("zero");
    require_zero_shock_identity(&hazard, &zero).expect("identity");
    assert_eq!(HAZARD_REPLAY_CALLS.get(), 6, "zero and hits do not replay");
    assert_eq!(cache.sources.len(), 1);
    let first = bumped(&cache, 100).expect_err("bad index").to_string();
    let second = bumped(&cache, 100)
        .expect_err("retry bad index")
        .to_string();
    assert_eq!(first, second);
    assert_eq!(HAZARD_REPLAY_CALLS.get(), 6);
}

#[test]
fn source_cache_concurrent_distinct_and_duplicate_bumps_solve_b_plus_one() {
    let (market, hazard, discount_id) = source_cache_fixture();
    let cache = HazardRecalibrationCache::default();
    let results = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..10)
            .map(|i| {
                let cache = &cache;
                let request = replay_request(&hazard, &market, &discount_id, quote_bump(i % 5));
                scope.spawn(move || {
                    HAZARD_REPLAY_CALLS.set(0);
                    let curve = rebuild_hazard_curve(cache, &request).expect("concurrent fit");
                    (curve, HAZARD_REPLAY_CALLS.get())
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|w| w.join().expect("worker"))
            .collect::<Vec<_>>()
    });
    assert_eq!(results.iter().map(|(_, calls)| calls).sum::<usize>(), 6);
    assert_eq!(cache.sources.len(), 1);
    for i in 0..5 {
        assert!(Arc::ptr_eq(&results[i].0, &results[i + 5].0));
    }
}

#[test]
fn source_cache_separates_identity_and_target_dependencies_and_retries_failures() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    let (market, hazard, discount_id) = source_cache_fixture();
    let cache = HazardRecalibrationCache::default();
    let request = replay_request(&hazard, &market, &discount_id, quote_bump(0));
    let replay = |source: &Arc<MarketContext>, target: &Arc<MarketContext>, action| {
        rebuild_hazard_curve(
            &cache,
            &HazardRecalibrationRequest {
                source_market: Arc::clone(source),
                target_market: Arc::clone(target),
                action,
                ..request.clone()
            },
        )
    };
    let base = replay(&market, &market, quote_bump(0)).expect("warm");
    let replacement = DiscountCurve::builder(discount_id)
        .base_date(hazard.base_date())
        .knots([(0.0, 1.0), (20.0, 0.7)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount");
    let changed = Arc::new(
        MarketContext::clone(&market)
            .insert(replacement)
            .expect("insert market curve"),
    );
    HAZARD_REPLAY_CALLS.set(0);
    let shocked = replay(&market, &changed, quote_bump(0)).expect("target discount");
    assert_eq!(
        HAZARD_REPLAY_CALLS.get(),
        1,
        "identity uses original market and is reused"
    );
    assert_eq!(cache.sources.len(), 1);
    assert_ne!(
        base.iter_knots().collect::<Vec<_>>(),
        shocked.iter_knots().collect::<Vec<_>>()
    );
    HAZARD_REPLAY_CALLS.set(0);
    let first = replay(&changed, &market, quote_bump(0))
        .expect_err("identity changed")
        .to_string();
    let second = replay(&changed, &market, quote_bump(0))
        .expect_err("failed identity retries")
        .to_string();
    assert_eq!(first, second);
    assert!(first.contains("zero-shock hazard replay"));
    assert_eq!(
        HAZARD_REPLAY_CALLS.get(),
        2,
        "failed computations are not cached"
    );
    assert!(Arc::ptr_eq(
        &base,
        &replay(&market, &market, quote_bump(0)).expect("healthy key")
    ));

    let different_seed = Arc::new(
        MarketContext::clone(&market)
            .insert(hazard.with_parallel_hazard_rate_bump_bp(1.0).expect("seed"))
            .expect("insert market curve"),
    );
    HAZARD_REPLAY_CALLS.set(0);
    replay(&market, &different_seed, quote_bump(0)).expect("target seed");
    assert_eq!(
        HAZARD_REPLAY_CALLS.get(),
        1,
        "target seed invalidates only target result"
    );
    HAZARD_REPLAY_CALLS.set(0);
    replay(&different_seed, &different_seed, quote_bump(0)).expect("identity seed");
    assert_eq!(
        HAZARD_REPLAY_CALLS.get(),
        2,
        "identity seed invalidates source proof"
    );
    HAZARD_REPLAY_CALLS.set(0);
    let recovery = replay(
        &market,
        &market,
        HazardRecalibrationAction::RecoveryRateReplay { recovery_rate: 0.3 },
    )
    .expect("recovery target");
    assert_eq!(
        HAZARD_REPLAY_CALLS.get(),
        1,
        "target recovery shares source proof"
    );
    assert_eq!(recovery.recovery_rate(), 0.3);

    HAZARD_REPLAY_CALLS.set(0);
    replay(&market, &market, parallel(0.0)).expect("zero");
    assert_eq!(HAZARD_REPLAY_CALLS.get(), 0);
    replay(
        &market,
        &market,
        HazardRecalibrationAction::SpreadRiskCenterReplay,
    )
    .expect("risk center");
    assert_eq!(
        HAZARD_REPLAY_CALLS.get(),
        1,
        "risk-center mode has a distinct result key"
    );
}

#[test]
fn tenor_quoted_cds_buckets_are_labelled_by_their_quote_tenor() {
    // The 1Y to 10Y ISSUER-A quotes of 8 May 2026 mature on CDS roll dates
    // (the 1Y on 20 Jun 2027), so their curve times are not whole years; the
    // labels name the quoted tenors.
    let (_, hazard, _) = source_cache_fixture();
    let buckets = CachedRecalibrationProvider::default()
        .hazard_spread_risk_buckets(&hazard)
        .expect("replay buckets");
    assert_eq!(
        buckets[0].pillar_date,
        finstack_quant_core::dates::Date::from_calendar_date(2027, time::Month::June, 20)
            .expect("date")
    );
    let labels: Vec<_> = buckets
        .iter()
        .map(|bucket| bucket.get_metric_label(&buckets))
        .collect();
    assert_eq!(labels, ["1y", "3y", "5y", "7y", "10y"]);
}

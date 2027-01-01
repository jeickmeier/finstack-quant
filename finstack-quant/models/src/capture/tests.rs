//! Cross-recorder tests at the synchronous pricing boundary.

use super::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::{Error, Result};
use std::{cell::Cell, rc::Rc};

fn outcomes_only() -> CaptureRequest {
    CaptureRequest {
        paths: Some(PathRequest {
            states: false,
            events: false,
            cashflows: false,
            ..PathRequest::all()
        }),
        tree: None,
    }
}

// Recorder protocol inputs use path IDs as distinct field markers.
// The callback token is supplied independently of the recorded fields.
// EuropeanPricer exercises financial capture and settlement below.
fn publish_paths(count: usize, token: f64) -> Result<f64> {
    let mut recorder = path_request()
        .map(|request| PathRecorder::new(request, count, Currency::USD, "paired", &["spot"]))
        .transpose()?;
    for path_id in 0..count {
        let pv = path_id as f64;
        if let Some(r) = recorder.as_mut().filter(|r| r.includes(path_id)) {
            let mut path = CapturedPath::new(path_id);
            path.pair(path_id / 2, path_id % 2 == 1);
            path.pv = pv;
            path.draw_spread_attribution = Some(-pv);
            if r.request().states {
                path.point(0., &[1.], None);
                path.point(1., &[1. + pv], None);
            }
            r.push(path);
        }
    }
    if let Some(r) = recorder {
        publish(r.finish());
    }
    Ok(token)
}

#[test]
fn capture_selection_is_independent_of_price_and_partner() -> Result<()> {
    let base = publish_paths(10, 4.5)?;
    let request = CaptureRequest {
        paths: Some(PathRequest::sample(3, 17)),
        tree: None,
    };
    let (observed, capture) = with_capture(Some(&request), || publish_paths(10, 4.5))?;
    assert_eq!(base.to_bits(), observed.to_bits());
    let paths = capture.unwrap().paths.unwrap();
    assert_eq!(
        paths.paths.iter().map(|p| p.path_id).collect::<Vec<_>>(),
        [2, 3, 5]
    );
    assert!(!paths.is_complete());
    assert_eq!(paths.path(5).unwrap().partner, Some(4));
    assert!(paths.path(4).is_none());
    let request = CaptureRequest {
        paths: Some(PathRequest::sample(10, u64::MAX)),
        tree: None,
    };
    let (observed, capture) = with_capture(Some(&request), || publish_paths(10, 4.5))?;
    assert_eq!(base.to_bits(), observed.to_bits());
    assert!(capture.unwrap().paths.unwrap().is_complete());
    let wire = serde_json::to_value(&request).unwrap();
    assert_eq!(wire["paths"]["seed"], u64::MAX.to_string());
    assert_eq!(
        serde_json::from_value::<CaptureRequest>(wire).unwrap(),
        request
    );
    Ok(())
}

#[test]
fn simultaneous_tree_and_path_capture_masks_nested_trials() -> Result<()> {
    let request = CaptureRequest {
        tree: Some(TreeWindow::default()),
        ..outcomes_only()
    };
    let (price, capture) = with_capture(Some(&request), || -> Result<_> {
        let mut tree = TreeRecorder::new("spot", 0, |_| 1).unwrap();
        tree.node(TreeNode {
            spot: Some(100.),
            value: Some(4.5),
            ..TreeNode::default()
        });
        tree.publish();
        // A repricing trial must neither publish nor replace the outer tree.
        without_capture(|| {
            assert!(tree_window().is_none());
            assert!(path_request().is_none());
            publish(PricingCapture::failed("suppressed trial"));
        });
        let (_, nested) = with_capture(None, || publish_paths(4, 1.5))?;
        assert!(nested.is_none());
        let (_, nested) = with_capture(Some(&outcomes_only()), || publish_paths(2, 0.5))?;
        assert_eq!(nested.unwrap().paths.unwrap().num_paths_total, 2);
        let failed = with_capture(Some(&outcomes_only()), || -> Result<()> {
            publish(PricingCapture::failed("abandoned trial"));
            Err(Error::Validation("bad valuation".into()))
        });
        assert!(failed.is_err());
        assert_eq!(tree_window(), request.tree);
        assert_eq!(path_request(), request.paths);
        publish_paths(10, 4.5)
    })?;
    assert_eq!(price, 4.5);
    let capture = capture.unwrap();
    capture.validate()?;
    assert_eq!(capture.tree.unwrap().root_value, Some(price));
    assert_eq!(capture.paths.unwrap().paths.len(), 10);
    assert!(path_request().is_none());
    assert!(tree_window().is_none());
    Ok(())
}

#[test]
fn capture_reports_missing_or_duplicate_publication_without_partial_data() -> Result<()> {
    let request = outcomes_only();
    let (price, capture) = with_capture(Some(&request), || Ok::<_, Error>(42.))?;
    assert_eq!(price, 42.);
    let capture = capture.unwrap();
    assert!(capture.error.is_some());
    assert!(capture.paths.is_none());
    let (price, capture) = with_capture(Some(&request), || {
        publish_paths(4, 1.5)?;
        publish_paths(10, 4.5)
    })?;
    assert_eq!(price, 4.5);
    let capture = capture.unwrap();
    assert!(capture.error.is_some());
    assert!(capture.paths.is_none());
    Ok(())
}

#[test]
fn capture_streams_120000_legs_in_order_with_outcomes_only() -> Result<()> {
    const N: usize = 120_000;
    let request = outcomes_only();
    assert!(request.paths.unwrap().retained_count(N).is_err());
    let next = Rc::new(Cell::new(0));
    let received = Rc::clone(&next);
    let (price, capture) = with_path_chunks(
        move |chunk| {
            assert!(path_request().is_none());
            assert!(!streaming());
            assert_eq!(chunk.num_paths_total, N);
            assert_eq!(chunk.chunk_start, Some(received.get()));
            assert!(!chunk.paths.is_empty());
            assert!(chunk.paths.len() <= CaptureBudget::MAX_PATHS);
            let outcomes = chunk.outcomes_table()?;
            assert_eq!(outcomes.get_row_count(), chunk.paths.len());
            assert_eq!(outcomes.get_metadata()["chunk_start"], received.get());
            assert!(chunk.points_table()?.is_empty());
            for path in chunk.paths {
                let id = received.get();
                assert_eq!(path.path_id, id);
                assert_eq!(path.group, id / 2);
                assert_eq!(path.partner, Some(id ^ 1));
                assert_eq!(path.pv, id as f64);
                assert_eq!(path.draw_spread_attribution, Some(-(id as f64)));
                assert!(path.states.is_empty() && path.times.is_empty());
                received.set(id + 1);
            }
            Ok(())
        },
        || with_capture(Some(&request), || publish_paths(N, 59_999.5)),
    )?;
    assert_eq!(price, 59_999.5);
    assert_eq!(next.get(), N);
    let capture = capture.unwrap();
    capture.validate()?;
    assert_eq!(capture.streamed_paths, N);
    assert!(capture.paths.is_none() && capture.error.is_none());
    assert!(!streaming());
    assert!(request.paths.unwrap().retained_count(N).is_err());
    Ok(())
}

#[test]
fn capture_sink_error_preserves_the_full_valuation_and_next_call() -> Result<()> {
    let attempts = Rc::new(Cell::new(0));
    let calls = Rc::clone(&attempts);
    let request = outcomes_only();
    let (price, capture) = with_path_chunks(
        move |_| {
            calls.set(calls.get() + 1);
            Err(Error::Validation("consumer closed".into()))
        },
        || with_capture(Some(&request), || publish_paths(120_000, 59_999.5)),
    )?;
    assert_eq!(attempts.get(), 1);
    assert_eq!(price, 59_999.5);
    let capture = capture.unwrap();
    capture.validate()?;
    assert!(capture.error.unwrap().contains("consumer closed"));
    assert!(capture.paths.is_none());
    assert_eq!(capture.streamed_paths, 0);
    assert!(!streaming());
    let (price, capture) = with_capture(Some(&request), || publish_paths(2, 0.5))?;
    assert_eq!(price, 0.5);
    assert!(capture.unwrap().paths.unwrap().is_complete());
    Ok(())
}

#[test]
fn nested_prices_stream_only_to_their_own_consumer() -> Result<()> {
    let outer_count = Rc::new(Cell::new(0));
    let inner_count = Rc::new(Cell::new(0));
    let outer = Rc::clone(&outer_count);
    let inner = Rc::clone(&inner_count);
    let request = outcomes_only();
    let (_, capture) = with_path_chunks(
        move |data| {
            outer.set(outer.get() + data.paths.len());
            Ok(())
        },
        || {
            with_capture(Some(&request), || {
                let (_, local) = with_capture(Some(&request), || publish_paths(6, 2.5))?;
                let local = local.unwrap();
                assert_eq!(local.streamed_paths, 0);
                assert_eq!(local.paths.unwrap().paths.len(), 6);
                let (_, nested) = with_path_chunks(
                    move |data| {
                        inner.set(inner.get() + data.paths.len());
                        Ok(())
                    },
                    || with_capture(Some(&request), || publish_paths(4, 1.5)),
                )?;
                assert_eq!(nested.unwrap().streamed_paths, 4);
                publish_paths(10, 4.5)
            })
        },
    )?;
    assert_eq!(capture.unwrap().streamed_paths, 10);
    assert_eq!(outer_count.get(), 10);
    assert_eq!(inner_count.get(), 4);
    Ok(())
}

#[test]
fn sibling_prices_cannot_reuse_a_failed_or_completed_consumer() -> Result<()> {
    for fail in [false, true] {
        let calls = Rc::new(Cell::new(0));
        let attempts = Rc::clone(&calls);
        let (value, capture) = with_path_chunks(
            move |chunk| {
                attempts.set(attempts.get() + 1);
                assert_eq!(chunk.num_paths_total, 4);
                if fail {
                    return Err(Error::Validation("consumer closed".into()));
                }
                Ok(())
            },
            || {
                with_capture(Some(&outcomes_only()), || {
                    let first = with_capture_leg("A", || publish_paths(4, 1.5))?;
                    let second = with_capture_leg("B", || publish_paths(6, 2.5))?;
                    Ok::<_, Error>((first, second))
                })
            },
        )?;
        assert_eq!(value, (1.5, 2.5));
        assert_eq!(calls.get(), 1);
        let capture = capture.unwrap();
        capture.validate()?;
        assert_eq!(capture.streamed_paths, 0);
        assert!(capture.error.is_some());
        if fail {
            assert!(capture.error.unwrap().contains("consumer closed"));
        }
    }
    Ok(())
}

#[test]
fn nested_hybrid_leg_keeps_its_identity_but_distinct_sources_are_ambiguous() -> Result<()> {
    let request = CaptureRequest {
        tree: Some(TreeWindow::default()),
        ..outcomes_only()
    };
    let topology = || -> Result<()> {
        let mut tree = TreeRecorder::new("short_rate", 0, |_| 1).unwrap();
        tree.node(TreeNode {
            short_rate: Some(0.03),
            ..TreeNode::default()
        });
        tree.publish();
        Ok(())
    };
    let (_, one) = with_capture(Some(&request), || {
        with_capture_leg("PARENT", || {
            with_capture_leg("HYBRID", || {
                topology()?;
                publish_paths(4, 1.5)
            })
        })
    })?;
    let one = one.unwrap();
    assert_eq!(one.source.as_deref(), Some("HYBRID"));
    assert!(one.paths.is_some() && one.tree.is_some());
    let (_, two) = with_capture(Some(&request), || {
        with_capture_leg("TREE", topology)?;
        with_capture_leg("MC", || publish_paths(4, 1.5))
    })?;
    let two = two.unwrap();
    assert!(two.error.is_some() && two.source.is_none());
    assert!(two.tree.is_none() && two.paths.is_none());
    Ok(())
}

#[test]
fn capture_rejects_invalid_or_oversized_requests_before_pricing() -> Result<()> {
    for request in [
        CaptureRequest::default(),
        CaptureRequest {
            paths: Some(PathRequest::sample(0, 7)),
            tree: None,
        },
        CaptureRequest {
            paths: Some(PathRequest::sample(100_001, 7)),
            tree: None,
        },
        CaptureRequest {
            paths: Some(PathRequest {
                count: Some(2),
                ..PathRequest::all()
            }),
            tree: None,
        },
        CaptureRequest {
            paths: None,
            tree: Some(TreeWindow {
                levels: 0,
                ..TreeWindow::default()
            }),
        },
    ] {
        let called = Cell::new(false);
        let result = with_capture(Some(&request), || {
            called.set(true);
            publish_paths(10, 4.5)
        });
        assert!(result.is_err());
        assert!(!called.get());
    }
    assert!(PathRequest::sample(11, 7).retained_count(10).is_err());
    let all = PathRequest::all();
    assert!(all.storage_bytes(100_000, 1000, 3, true).is_err());
    assert!(all.storage_bytes(1, usize::MAX, 1, false).is_err());
    assert!(all.storage_bytes(1, 1, usize::MAX, false).is_err());
    assert!(
        outcomes_only()
            .paths
            .unwrap()
            .storage_bytes(100_000, 1000, 3, false)
            .is_ok()
    );
    // Even scalar-only observations own an execution header. Attaching
    // a 4097-knot grid needs 32776 bytes, more than the remaining 20000.
    let mut recorder = PathRecorder::new(
        outcomes_only().paths.unwrap(),
        2,
        Currency::USD,
        "GBM",
        &["spot"],
    )?;
    assert!(recorder.storage_with_header(511_980_000).is_ok());
    recorder.dataset_mut().run = Some(crate::monte_carlo::results::RunMetadata {
        seed: Some(0),
        use_parallel: false,
        antithetic: false,
        chunk_size: 100,
        num_steps: 4096,
        times: (0..=4096).map(f64::from).collect(),
    });
    assert!(recorder.storage_with_header(511_980_000).is_err());
    assert!(recorder.storage_with_header(usize::MAX).is_err());
    let mut budget = CaptureBudget::default();
    budget.charge(CaptureBudget::MAX_BYTES)?;
    assert!(budget.charge(1).is_err());
    assert!(budget.charge(usize::MAX).is_err());
    Ok(())
}

#[test]
fn restoring_a_capture_rechecks_membership_coordinates_statistics_and_status() -> Result<()> {
    let request = CaptureRequest {
        paths: Some(PathRequest::sample(3, 17)),
        tree: None,
    };
    let (_, capture) = with_capture(Some(&request), || publish_paths(10, 4.5))?;
    let encoded = serde_json::to_value(capture.unwrap()).unwrap();
    let restored = serde_json::from_value::<PricingCapture>(encoded.clone()).unwrap();
    assert_eq!(
        restored.paths.unwrap().path(5).unwrap().state(1, 1),
        Some(&[6.][..])
    );
    let reject = |target: &str, invalid: serde_json::Value| {
        let mut wire = encoded.clone();
        *wire.pointer_mut(target).expect("wire path") = invalid;
        assert!(
            serde_json::from_value::<PricingCapture>(wire).is_err(),
            "{target}"
        );
    };
    reject("/paths/paths/0/path_id", 6.into());
    reject("/paths/paths/1/partner", 9.into());
    reject("/paths/paths/2/states", serde_json::json!([1.]));
    reject("/paths/paths/2/times", serde_json::json!([0., 0.]));
    reject("/paths/paths/2/pv", 75.into());
    reject("/paths/distribution/count", 4.into());
    reject("/paths/chunk_start", 0.into());
    reject("/streamed_paths", 3.into());
    reject("/error", "partial".into());
    Ok(())
}

#[test]
fn capture_rejects_unprojectable_observations_before_serializing_or_restoring() -> Result<()> {
    let request = CaptureRequest {
        paths: Some(PathRequest::all().with_payoffs()),
        tree: None,
    };
    let (_, data) = with_capture(Some(&request), || publish_paths(4, 1.5))?;
    let mut capture = data.unwrap();
    let paths = capture.paths.as_mut().unwrap();
    let encoded = serde_json::to_value(&paths).unwrap();
    let reject = |field: &str, value: serde_json::Value| {
        let mut wire = encoded.clone();
        wire["paths"][0][field] = value;
        assert!(
            serde_json::from_value::<PathDataset>(wire).is_err(),
            "{field}"
        );
    };
    reject("group", 999.into());
    reject("outcomes", serde_json::json!({"path_id": 88}));
    reject(
        "events",
        serde_json::json!([{"step": 2, "time": 1., "kind":"hold"}]),
    );
    reject("termination_step", 4.into());
    reject("simulation_times", serde_json::json!([0., 0.2]));
    reject(
        "cashflows",
        serde_json::json!([{
            "step": 1, "time": 1., "discount_factor": -0.1,
            "amount": {"amount":"1","currency":"USD"}, "component":"payment"
        }]),
    );
    let mut invalid = encoded.clone();
    invalid["factors"][0]["name"] = "time".into();
    assert!(serde_json::from_value::<PathDataset>(invalid).is_err());
    let mut invalid = encoded;
    invalid["correlation"] = serde_json::json!([-42.]);
    assert!(serde_json::from_value::<PathDataset>(invalid).is_err());

    // serde_json would otherwise silently turn the non-finite value into null.
    paths.paths[0].payoffs[1] = Some(f64::NAN);
    assert!(serde_json::to_value(&paths).is_err());
    assert!(serde_json::to_value(&capture).is_err());
    Ok(())
}

#[test]
fn capture_streaming_gbm_preserves_settlements_and_full_run_statistics() -> Result<()> {
    use crate::monte_carlo::{pricer::european::EuropeanPricer, simulate::TimeGridSpec};
    use crate::types::{OptionMarketParams, OptionType};

    let market = OptionMarketParams {
        spot: 100.,
        strike: 98.,
        rate: 0.,
        dividend_yield: 0.,
        volatility: 0.3,
        time_to_expiry: 1.,
        option_type: OptionType::Call,
    };
    let grid = TimeGridSpec::Times {
        times: vec![0., 0.4, 1.],
    };
    let n = super::paths::CHUNK_PATHS * 2 + 7;
    let pricer = EuropeanPricer::new(n, 57, true, false)?;
    let base = pricer.price_gbm(&market, &grid, Currency::USD)?;
    assert!(base.capture.is_none());
    // Closed-form lognormal call with unit discount. The fixed limit is five
    // standard errors at 2,055 paths using the analytical payoff SD 21.614284.
    assert_eq!(n, 2055);
    assert!((base.estimate.mean.amount() - 12.830_857_996_923_74).abs() < 2.384);
    let deterministic = pricer
        .clone()
        .with_capture(PathRequest::all().with_payoffs())
        .price_gbm(
            &OptionMarketParams {
                volatility: 0.0,
                ..market
            },
            &grid,
            Currency::USD,
        )?;
    // Zero rates and zero volatility leave spot at 100 and the call pays 2.
    assert!((deterministic.estimate.mean.amount() - 2.0).abs() < 1e-10);
    let fixed_paths = deterministic.capture.unwrap().paths.unwrap();
    assert_eq!(fixed_paths.paths.len(), n);
    for path in fixed_paths.paths {
        assert!((path.states[2] - 100.).abs() < 1e-10);
        assert!((path.pv - 2.).abs() < 1e-10);
        assert!((path.settlement.expect("maturity payment").amount() - 2.).abs() < 1e-10);
    }
    let captured = pricer.with_capture(PathRequest::all().with_payoffs());
    let retained = captured
        .price_gbm(&market, &grid, Currency::USD)?
        .capture
        .unwrap()
        .paths
        .unwrap();
    assert!(retained.is_complete());
    let observed = Rc::new(Cell::new(0));
    let count = Rc::clone(&observed);
    let result = with_path_chunks(
        move |chunk| {
            chunk.validate()?;
            for path in chunk.paths {
                assert_eq!(path.path_id, count.get());
                assert_eq!(
                    serde_json::to_value(&path).unwrap(),
                    serde_json::to_value(&retained.paths[path.path_id]).unwrap()
                );
                assert_eq!(path.times, [0., 0.4, 1.]);
                assert_eq!(path.states[0], 100.);
                assert_eq!(path.payoffs, vec![None, None, Some(path.pv)]);
                assert_eq!(path.settlement.map(|v| v.amount()), Some(path.pv));
                count.set(count.get() + 1);
            }
            Ok(())
        },
        || captured.price_gbm(&market, &grid, Currency::USD),
    )?;
    assert_eq!(observed.get(), n);
    assert_eq!(result.capture.unwrap().streamed_paths, n);
    assert_eq!(result.estimate.mean, base.estimate.mean);
    assert_eq!(result.estimate.stderr, base.estimate.stderr);
    assert_eq!(result.estimate.std_dev, base.estimate.std_dev);
    assert_eq!(result.estimate.ci_95, base.estimate.ci_95);

    // Explicit engine capture is independent of the enclosing registry run.
    let (_, registered) = with_path_chunks(
        |data| {
            assert_eq!(data.model, "paired");
            Ok(())
        },
        || {
            with_capture(Some(&outcomes_only()), || {
                let local = captured.price_gbm(&market, &grid, Currency::USD)?;
                let trace = local.capture.expect("direct result");
                assert_eq!(trace.streamed_paths, 0);
                assert_eq!(trace.paths.unwrap().paths.len(), n);
                publish_paths(4, 1.5)
            })
        },
    )?;
    assert_eq!(registered.unwrap().streamed_paths, 4);
    Ok(())
}

#[test]
fn wire_rejects_payloads_that_disagree_with_the_selected_capture_options() -> Result<()> {
    let (_, capture) = with_capture(Some(&outcomes_only()), || publish_paths(4, 1.5))?;
    let encoded = serde_json::to_value(capture.unwrap()).unwrap();
    let reject = |field: &str, invalid: serde_json::Value| {
        let mut wire = encoded.clone();
        wire["paths"]["paths"][0][field] = invalid;
        assert!(
            serde_json::from_value::<PricingCapture>(wire).is_err(),
            "{field}"
        );
    };
    reject(
        "events",
        serde_json::json!([{"time":0.0,"step":0,"kind":"hold","value":null,"continuation":null,"exercise":null}]),
    );
    reject("states", serde_json::json!([1.0]));
    reject("payoffs", serde_json::json!([0.0]));
    reject("partner", 3.into());
    reject(
        "bank_discounts",
        serde_json::json!([["2027-01-01", 0.95], ["2026-01-01", 0.98]]),
    );
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn capture_scope_and_stream_are_isolated_between_simultaneous_prices() -> Result<()> {
    let stream = outcomes_only();
    let sample = CaptureRequest {
        paths: Some(PathRequest::sample(2, 11)),
        tree: None,
    };
    let barrier = std::sync::Barrier::new(2);
    std::thread::scope(|threads| -> Result<()> {
        let independent = threads.spawn(|| {
            with_capture(Some(&sample), || {
                barrier.wait();
                assert!(!streaming());
                assert_eq!(path_request(), sample.paths);
                publish_paths(6, 2.5)
            })
        });
        let (full_price, full_capture) = with_path_chunks(
            |_| Ok(()),
            || {
                with_capture(Some(&stream), || {
                    barrier.wait();
                    assert!(streaming());
                    assert_eq!(path_request(), stream.paths);
                    publish_paths(10, 4.5)
                })
            },
        )?;
        let (sample_price, sample_capture) = independent.join().unwrap()?;
        assert_eq!(full_price, 4.5);
        assert_eq!(sample_price, 2.5);
        assert_eq!(full_capture.unwrap().streamed_paths, 10);
        assert_eq!(sample_capture.unwrap().paths.unwrap().paths.len(), 2);
        Ok(())
    })
}

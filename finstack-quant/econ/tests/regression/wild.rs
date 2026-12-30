//! Wild cluster inference tests compare restricted refits and cluster covariance estimates
//! under explicit offsets.
//! The econ goldens hold the comparison with offline R offset regressions.

use finstack_quant_core::Result;
use finstack_quant_econ::{WildClusterSpec, WildWeights, wild_cluster};

/// Eight observations in four clusters with labels out of order.
fn study() -> ([f64; 8], [f64; 8], WildClusterSpec) {
    let spec = WildClusterSpec {
        names: vec!["x".into()],
        intercept: true,
        term: "x".into(),
        clusters: vec![4, -1, 4, 3, 0, -1, 3, 0],
        weights: WildWeights::Exact,
        restricted: true,
        seed: None,
        replications: None,
        draws: vec![],
        nulls: vec![0.0, 1.0, 1.5, 1.7, 2.0],
        level: 0.75,
    };
    (
        [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0],
        [1.0, 4.0, 3.0, 8.0, 9.0, 8.0, 10.0, 13.0],
        spec,
    )
}

#[test]
fn wild_cluster_rejects_invalid_inputs_and_unbounded_enumeration() {
    let (x, y, mut spec) = study();
    assert!(wild_cluster(&x, &x, &spec).is_err());
    assert!(
        wild_cluster(
            &x,
            &y,
            &WildClusterSpec {
                nulls: vec![1., 1.],
                ..spec.clone()
            }
        )
        .is_err()
    );
    assert!(
        wild_cluster(
            &x,
            &y,
            &WildClusterSpec {
                term: "other".into(),
                ..spec.clone()
            }
        )
        .is_err()
    );
    assert!(
        wild_cluster(
            &x,
            &y,
            &WildClusterSpec {
                clusters: vec![0; 8],
                ..spec.clone()
            }
        )
        .is_err()
    );
    spec.clusters = (0..64).collect();
    assert!(wild_cluster(&x.repeat(8), &y.repeat(8), &spec).is_err());
    let mut fixed = study().2;
    fixed.weights = WildWeights::Rademacher;
    fixed.draws = vec![
        vec![-1, -1, -1, -1],
        vec![1, -1, -1, -1],
        vec![1, 1, -1, -1],
        vec![-1, -1, 1, -1],
        vec![-1, -1, -1, 1],
        vec![-1, 1, -1, 1],
    ];
    fixed.draws[0][1] = 2;
    assert!(wild_cluster(&x, &y, &fixed).is_err());
    fixed.weights = WildWeights::Webb;
    fixed.draws[0][1] = 0;
    assert!(wild_cluster(&x, &y, &fixed).is_err());
    fixed.draws[0].remove(1);
    assert!(wild_cluster(&x, &y, &fixed).is_err());
    fixed.weights = WildWeights::Exact;
    assert!(wild_cluster(&x, &y, &fixed).is_err());
}

#[test]
fn wild_cluster_single_term_and_degenerate_draw() -> Result<()> {
    let spec = WildClusterSpec {
        names: vec![],
        intercept: true,
        term: "intercept".into(),
        clusters: vec![1, 2, 3],
        weights: WildWeights::Exact,
        restricted: true,
        seed: None,
        replications: None,
        draws: vec![],
        nulls: vec![0.],
        level: 0.75,
    };
    // Only the two constant sign vectors attain the observed absolute t.
    let fit = wild_cluster(&[], &[1., 2., 3.], &spec)?;
    assert_eq!(fit.exceedances, [2]);
    assert_eq!(fit.p_values, [0.25]);
    assert_eq!(fit.accepted, [false]);
    // One sign vector produces a constant response. No draw may be dropped.
    assert!(wild_cluster(&[], &[-1., 1., 1.], &spec).is_err());
    Ok(())
}

#[test]
fn wild_cluster_restricts_only_the_named_column() -> Result<()> {
    // R 4.6.1 lm with offset equal to the tested column times each grid value.
    let (x, y, mut spec) = study();
    let zx = [
        2., 1., 0., 2., 4., 3., 1., 4., 0., 5., 1., 6., 3., 7., 1., 8.,
    ];
    spec.nulls = vec![-1., 0., 0.5, 1., 1.5, 2., 2.5];
    spec.names = vec!["z".into(), "x".into()];
    spec.term = "intercept".into();
    let constant = wild_cluster(&zx, &y, &spec)?;
    assert_eq!(constant.exceedances, [2, 2, 2, 14, 6, 6, 4]);
    spec.term = "x".into();
    let slope = wild_cluster(&zx, &y, &spec)?;
    assert_eq!(slope.exceedances, [2, 2, 2, 2, 12, 2, 2]);
    spec.intercept = false;
    let origin = wild_cluster(&zx, &y, &spec)?;
    assert_eq!(origin.exceedances, [2, 2, 2, 2, 6, 4, 2]);
    spec.names = vec!["x".into()];
    let single = wild_cluster(&x, &y, &spec)?;
    assert_eq!(single.exceedances, [2, 2, 2, 4, 10, 2, 2]);
    Ok(())
}

#[test]
fn seeded_schedules_match_numpy_pcg64_and_r_offset_refits() -> Result<()> {
    let (x, y, mut spec) = study();
    spec.seed = Some(42);
    spec.replications = Some(31);
    for (restricted, weights, expected) in [
        (true, WildWeights::Rademacher, [2, 2, 27, 14, 2]),
        (false, WildWeights::Rademacher, [0, 0, 25, 23, 0]),
        (true, WildWeights::Webb, [3, 1, 24, 15, 3]),
        (false, WildWeights::Webb, [1, 4, 25, 15, 5]),
    ] {
        spec.weights = weights;
        spec.restricted = restricted;
        let fit = wild_cluster(&x, &y, &spec)?;
        assert_eq!(fit.exceedances, expected);
        assert_eq!(fit.replications, 31);
        assert_eq!(fit.seed, Some(42));
    }
    Ok(())
}

#[test]
fn simulated_draws_require_a_complete_exclusive_schedule() {
    let (x, y, mut spec) = study();
    spec.seed = Some(42);
    spec.replications = Some(31);
    assert!(wild_cluster(&x, &y, &spec).is_err());
    spec.weights = WildWeights::Webb;
    spec.draws = vec![vec![1; 4], vec![-1; 4]];
    assert!(wild_cluster(&x, &y, &spec).is_err());
    spec.draws.clear();
    spec.replications = Some(1);
    assert!(wild_cluster(&x, &y, &spec).is_err());
    spec.replications = None;
    assert!(wild_cluster(&x, &y, &spec).is_err());
    spec.seed = None;
    spec.replications = Some(31);
    assert!(wild_cluster(&x, &y, &spec).is_err());
}

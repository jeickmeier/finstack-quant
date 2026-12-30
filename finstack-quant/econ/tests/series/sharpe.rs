//! Paired Sharpe tests against a four-moment delta method reference. Reversed strategies
//! and changes of units exercise the symmetry of inference.

use finstack_quant_econ::{SharpeSpec, sharpe_test};

const A: [f64; 12] = [
    0.04, 0.03, 0.02, 0.08, -0.02, 0.01, 0.06, 0.05, 0.01, 0.07, -0.03, 0.04,
];
const B: [f64; 12] = [
    0.02, 0.01, 0.04, 0.0, -0.02, -0.03, 0.02, 0.03, -0.04, 0.06, 0.02, 0.0,
];

fn spec() -> SharpeSpec {
    SharpeSpec {
        periods_per_year: 12.0,
        bandwidth: 2,
        level: 0.95,
    }
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-13, "{actual} vs {expected}");
}

#[test]
fn matches_dense_four_moment_delta_method() {
    // Independent NumPy calculation. Centre X = [a,a²,b,b²] columnwise,
    // K[i,j] = max(0, 1 - |i-j|/(bandwidth+1)). For each series with
    // raw moments m,q use g = [q, -m/2]/(q-m²)^(3/2). With gradient
    // G = sqrt(12*(N-1)/N) * [g_a,-g_b], SE² = G'X'KXG/N².
    let result = sharpe_test(&A, &B, &spec()).unwrap();
    assert_eq!(result.n_obs, 12);
    assert_eq!(result.bandwidth, 2);
    close(result.sharpe_a, 3.0705978943149543);
    close(result.sharpe_b, 1.0925758431771089);
    close(result.difference, 1.9780220511378455);
    close(result.std_error, 0.9521611403017466);
    close(result.statistic, 2.0774026237943257);
    close(result.p_value, 0.037764414240539335);
    close(result.lower, 0.11182050866783344);
    close(result.upper, 3.8442235936078575);

    let contemporaneous = sharpe_test(
        &A,
        &B,
        &SharpeSpec {
            bandwidth: 0,
            ..spec()
        },
    )
    .unwrap();
    close(contemporaneous.std_error, 1.2881568399866996);
    close(contemporaneous.p_value, 0.12465015401753379);
}

#[test]
fn reversing_strategies_and_changing_units_preserve_inference() {
    let reversed = sharpe_test(
        &B.map(|x| x * 1e240),
        &A.map(|x| x * 1e-240),
        &SharpeSpec {
            periods_per_year: 1.0,
            ..spec()
        },
    )
    .unwrap();
    // Monthly counterparts of the HAC controls above.
    close(reversed.sharpe_a, 0.3153994785841931);
    close(reversed.sharpe_b, 0.8864052604279186);
    close(reversed.std_error, 0.27486524533255724);
    close(reversed.lower, -1.1097317632973036);
    close(reversed.upper, -0.03227980039014726);
    close(reversed.statistic, -2.0774026237943257);
    close(reversed.p_value, 0.037764414240539335);
}

#[test]
fn equal_ratios_with_distinct_paths_have_unit_p_value() {
    let mut other = A;
    other.reverse();
    let result = sharpe_test(&A, &other, &spec()).unwrap();
    close(result.p_value, 1.0);
    assert!(result.lower < 0.0 && result.upper > 0.0);
}

#[test]
fn rejects_unidentified_tests_and_invalid_settings() {
    assert!(sharpe_test(&A, &B[1..], &spec()).is_err());
    assert!(sharpe_test(&A[..2], &B[..2], &spec()).is_err());
    assert!(sharpe_test(&A, &[0.03; 12], &spec()).is_err());
    assert!(sharpe_test(&A, &A, &spec()).is_err());
    assert!(sharpe_test(&A, &A.map(|x| x * 3.7), &spec()).is_err());
    let mut invalid = B;
    invalid[1] = f64::NAN;
    assert!(sharpe_test(&A, &invalid, &spec()).is_err());
    for invalid in [
        SharpeSpec {
            bandwidth: A.len(),
            ..spec()
        },
        SharpeSpec {
            bandwidth: usize::MAX,
            ..spec()
        },
        SharpeSpec {
            periods_per_year: 0.0,
            ..spec()
        },
        SharpeSpec {
            periods_per_year: f64::INFINITY,
            ..spec()
        },
        SharpeSpec {
            level: 1.0,
            ..spec()
        },
    ] {
        assert!(sharpe_test(&A, &B, &invalid).is_err());
    }
    let long = vec![0.0; 32_000];
    let expensive = SharpeSpec {
        bandwidth: long.len() - 1,
        ..spec()
    };
    assert!(sharpe_test(&long, &long, &expensive).is_err());
}

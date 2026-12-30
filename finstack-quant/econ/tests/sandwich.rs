//! Covariance checks cover Euclidean and geographic distances, temporal lags and explicit
//! projection of indefinite estimates.
//! Fixed base R references from reference/sandwich.R.
use finstack_quant_core::{Error, Result};
use finstack_quant_econ::{Conley, CustomCovarianceSpec, DistanceMetric, SandwichSpec, sandwich};

fn spatial(cutoff: f64) -> SandwichSpec {
    SandwichSpec {
        regression: CustomCovarianceSpec {
            x: vec![
                vec![1.],
                vec![2.],
                vec![3.],
                vec![4.],
                vec![5.],
                vec![6.],
                vec![7.],
                vec![8.],
            ],
            y: vec![1., 4., 3., 8., 9., 8., 10., 13.],
            names: vec!["x".into()],
            intercept: true,
            weights: None,
            groups: vec![],
        },
        conley: Some(Conley {
            coordinates: vec![
                [1., 0.],
                [2., 0.],
                [3., 0.],
                [4., 0.],
                [5., 0.],
                [6., 0.],
                [7., 0.],
                [8., 0.],
            ],
            metric: DistanceMetric::Euclidean,
            cutoff,
            bartlett: true,
            periods: None,
            max_lag: None,
        }),
        adjust: false,
        project: false,
    }
}

fn reference(spec: &SandwichSpec, expected: [f64; 3]) -> Result<()> {
    let fit = sandwich(spec)?;
    assert_eq!(fit.names, ["intercept", "x"]);
    let v = fit.covariance;
    assert_eq!(v[0][1], v[1][0]);
    for (actual, target) in [v[0][0], v[0][1], v[1][1]].into_iter().zip(expected) {
        assert!((actual - target).abs() < 2e-12, "{actual} vs {target}");
    }
    Ok(())
}

#[test]
fn spatial_time_and_geographic_kernels() -> Result<()> {
    reference(
        &spatial(0.5),
        [
            0.5785501700680283,
            -0.08173894557823147,
            0.01655801209372641,
        ],
    )?;
    reference(
        &spatial(2.),
        [
            0.1829521987366378,
            -0.02639660775024301,
            0.008605897716229364,
        ],
    )?;
    let mut spec = spatial(3.);
    if let Some(c) = &mut spec.conley {
        c.periods = Some(vec![1, 1, 2, 2, 3, 3, 4, 4]);
        c.max_lag = Some(1);
    }
    reference(
        &spec,
        [
            0.21282997680364696,
            -0.03380427426072476,
            0.00754355502594085,
        ],
    )?;
    let mut geo = spatial(200.);
    if let Some(c) = &mut geo.conley {
        c.metric = DistanceMetric::Haversine;
    }
    reference(
        &geo,
        [
            0.22723970902941545,
            -0.03259222687319915,
            0.009496143301052463,
        ],
    )?;
    if let Some(c) = &mut geo.conley {
        c.coordinates[0][0] = 91.;
    }
    assert!(matches!(sandwich(&geo), Err(Error::Validation(_))));
    Ok(())
}
#[test]
fn indefinite_uniform_window_requires_explicit_projection() -> Result<()> {
    let mut spec = spatial(1.);
    if let Some(c) = &mut spec.conley {
        c.bartlett = false;
    }
    assert!(matches!(sandwich(&spec), Err(Error::Validation(_))));
    spec.project = true;
    assert_eq!(sandwich(&spec)?.clipped, 1);
    reference(
        &spec,
        [
            7.876704877772546e-05,
            0.0005909293581723115,
            0.004433294274301789,
        ],
    )
}
#[test]
fn repeated_dimensions_collapse_and_three_way_intersections_are_signed() -> Result<()> {
    let mut spec = spatial(1.);
    spec.conley = None;
    spec.regression.groups = vec![
        ["a", "a", "b", "b", "c", "c", "d", "d"]
            .map(String::from)
            .to_vec();
        3
    ];
    reference(
        &spec,
        [
            0.04762700148086434,
            -0.01080423666065064,
            0.00258990595482335,
        ],
    )?;
    spec.adjust = true;
    reference(
        &spec,
        [
            0.07408644674801121,
            -0.016806590361012105,
            0.004028742596391877,
        ],
    )?;
    spec.adjust = false;
    spec.regression.groups[1] = ["a", "b", "a", "b", "a", "b", "a", "b"]
        .map(String::from)
        .to_vec();
    spec.regression.groups[2] = ["a", "b", "b", "c", "c", "d", "d", "a"]
        .map(String::from)
        .to_vec();
    assert!(matches!(sandwich(&spec), Err(Error::Validation(_))));
    spec.project = true;
    let fit = sandwich(&spec)?;
    assert_eq!(fit.clusters, [4, 2, 8, 4, 8, 8, 8]);
    assert_eq!(fit.clipped, 1);
    reference(
        &spec,
        [
            2.052863024289186e-06,
            1.734456509909014e-05,
            1.465436002875745e-04,
        ],
    )
}

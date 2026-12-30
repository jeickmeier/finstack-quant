//! Basket search tests check exhaustive support selection and early rejection of excessive
//! search budgets.
//! Fixed R 4.6.1 controls from the independent calculations in PAIRS_AND_BASKETS.md.

use finstack_quant_econ::{
    SparseSearch, SparseSpec, VineFamily, VineSelection, VineSpec, mixed_vine, sparse_basket,
};

const PANEL: [f64; 64] = [
    3., 3., 11., 13., 18., 16., 1., 6., 2., 2., 12., 9., 5., 15., 2., 16., 12., 3., 17., 8., 13.,
    9., 12., 7., 10., 7., 3., 10., 6., 9., 18., 17., 10., 4., 15., 18., 10., 2., 3., 8., 6., 12.,
    18., 10., 16., 9., 17., 11., 16., 11., 6., 17., 3., 7., 10., 12., 4., 13., 8., 2., 3., 5., 10.,
    13.,
];
const AB: [f64; 32] = [
    3., 3., 18., 16., 2., 2., 5., 15., 12., 3., 13., 9., 10., 7., 6., 9., 10., 4., 10., 2., 6.,
    12., 16., 9., 16., 11., 3., 7., 4., 13., 3., 5.,
];
const AD: [f64; 32] = [
    3., 13., 18., 6., 2., 9., 5., 16., 12., 8., 13., 7., 10., 10., 6., 17., 10., 18., 10., 8., 6.,
    10., 16., 11., 16., 17., 3., 12., 4., 2., 3., 13.,
];

fn names() -> Vec<String> {
    vec!["a".into(), "b".into(), "c".into(), "d".into()]
}
fn close(value: f64, reference: f64, tolerance: f64) {
    assert!(
        (value - reference).abs() <= tolerance,
        "{value} vs {reference}"
    );
}

// Independent likelihood maximizers have parameter uncertainty of order
// sqrt(machine epsilon) near a smooth maximum. Allow propagation over three trees.
const FIT_TOL: f64 = 5e-7;

#[test]
fn exhaustive_triples_can_drop_a_leg_of_the_best_pair() {
    let mut spec = SparseSpec {
        names: names(),
        max_legs: 3,
        search: SparseSearch::Exhaustive,
    };
    let fit = sparse_basket(&PANEL, &spec).unwrap();
    assert_eq!(fit.evaluated, [6, 4]);
    assert_eq!(fit.supports[0], ["a", "d"]);
    assert_eq!(fit.selected, ["b", "c", "d"]);
    close(fit.path[0], 0.044352403972117, 1e-10);
    close(fit.path[1], 0.0118652883755105, 1e-10);
    close(fit.weights[0], 0., 1e-10);
    close(fit.weights[1], 0.4472509018502437, 1e-10);
    close(fit.weights[2], 0.5059802962218073, 1e-10);
    close(fit.weights[3], 1., 1e-10);
    spec.max_legs = 4;
    let full = sparse_basket(&PANEL, &spec).unwrap();
    assert_eq!(full.evaluated, [6, 4, 1]);
    close(full.path[2], 0.00597204720864465, 1e-10);
    close(full.lower_bound, 0.00597204720864465, 1e-10);
    spec.search = SparseSearch::Forward;
    spec.max_legs = 3;
    let greedy = sparse_basket(&PANEL, &spec).unwrap();
    assert_eq!(greedy.evaluated, [6, 2]);
    assert_eq!(greedy.selected, ["a", "d", "b"]);
    close(greedy.path[1], 0.0294045490077516, 1e-10);
}

#[test]
fn large_exhaustive_requests_fail_before_subset_search() {
    let spec = SparseSpec {
        names: (0..25).map(|i| format!("leg{i}")).collect(),
        max_legs: 12,
        search: SparseSearch::Exhaustive,
    };
    assert!(
        sparse_basket(&[1.; 1600], &spec)
            .unwrap_err()
            .to_string()
            .contains("work limit")
    );
}

fn manual() -> VineSpec {
    use VineFamily::*;
    VineSpec {
        names: names(),
        training: 12,
        student_df: Some(5.),
        selection: VineSelection::PerEdge {
            families: vec![
                vec![StudentT, Gaussian, Frank],
                vec![StudentT, Clayton],
                vec![Gumbel],
            ],
        },
    }
}

#[test]
fn prescribed_vine_conditions_on_every_previous_root() {
    let spec = manual();
    let fit = mixed_vine(&PANEL, &spec).unwrap();
    assert_eq!(fit.edges.len(), 3);
    assert_eq!(fit.edges[0].len(), 3);
    assert_eq!(fit.edges[1].len(), 2);
    assert_eq!(fit.edges[2].len(), 1);
    close(
        fit.edges[0][0].parameter.unwrap(),
        0.532290021448579,
        FIT_TOL,
    );
    close(
        fit.edges[0][2].parameter.unwrap(),
        -4.11427932422278,
        FIT_TOL,
    );
    close(fit.edges[2][0].parameter.unwrap(), 1.3825527465288, FIT_TOL);
    close(fit.edges[2][0].log_likelihood, 0.881242774391557, FIT_TOL);
    assert_eq!(fit.probabilities.len(), 4);
    close(fit.probabilities[0], 0.9909265943529148, FIT_TOL);
    close(fit.probabilities[1], 0.3530410737594892, FIT_TOL);
    close(fit.probabilities[2], 0.00056771015505181, 1e-8);
    close(fit.probabilities[3], 0.4339093556042225, FIT_TOL);
}

#[test]
fn automatic_selection_is_training_only_and_can_choose_independence() {
    use VineFamily::*;
    let spec = VineSpec {
        selection: VineSelection::Automatic {
            families: vec![
                Independence,
                Gaussian,
                StudentT,
                Clayton,
                Gumbel,
                Frank,
                Clayton90,
                Clayton180,
                Clayton270,
                Gumbel90,
                Gumbel180,
                Gumbel270,
            ],
        },
        ..manual()
    };
    let fit = mixed_vine(&PANEL, &spec).unwrap();
    assert_eq!(fit.edges[0][0].family, Gumbel);
    assert_eq!(fit.edges[0][1].family, Independence);
    assert_eq!(fit.edges[0][1].parameter, None);
    assert_eq!(fit.edges[0][2].family, Clayton90);
    assert_eq!(fit.edges[1][0].family, Independence);
    assert_eq!(fit.edges[1][1].family, Clayton);
    assert_eq!(fit.edges[2][0].family, Independence);
    close(fit.edges[0][2].aic, -4.8910391127696, 1e-9);
    close(fit.probabilities[0], 0.985098799373657, FIT_TOL);
    close(fit.probabilities[1], 0.224218110376211, FIT_TOL);
    close(fit.probabilities[2], 6.45302837126899e-8, 1e-11);
    close(fit.probabilities[3], 0.296156392387604, FIT_TOL);
    let prefix = mixed_vine(&PANEL[..52], &spec).unwrap();
    assert_eq!(prefix.edges, fit.edges);
    assert_eq!(prefix.probabilities, fit.probabilities[..1]);
}

#[test]
fn single_edge_families_match_direct_bivariate_controls() {
    use VineFamily::*;
    for (panel, family, df, expected) in [
        (&AB, Independence, None, 0.730769230769231),
        (&AB, Gaussian, None, 0.510070025554005),
        (&AB, StudentT, Some(5.), 0.524537307185557),
        (&AB, Clayton, None, 0.576746348642947),
        (&AB, Gumbel, None, 0.492616888270419),
        (&AD, Frank, None, 0.972728964544536),
        (&AD, Clayton90, None, 0.985347904253182),
        (&AB, Clayton180, None, 0.479792518462821),
        (&AD, Clayton270, None, 0.952894715610312),
        (&AD, Gumbel90, None, 0.9676977257598),
        (&AB, Gumbel180, None, 0.543449161259827),
        (&AD, Gumbel270, None, 0.981152164916593),
    ] {
        let spec = VineSpec {
            names: vec!["root".into(), "target".into()],
            training: 12,
            student_df: df,
            selection: VineSelection::PerEdge {
                families: vec![vec![family]],
            },
        };
        let fit = mixed_vine(panel, &spec).unwrap();
        close(fit.probabilities[0], expected, FIT_TOL);
        assert!(!fit.edges[0][0].at_bound);
    }
}

#[test]
fn malformed_edge_requests_and_constant_training_legs_are_rejected() {
    use VineFamily::*;
    let mut spec = manual();
    spec.student_df = None;
    assert!(mixed_vine(&PANEL, &spec).is_err());
    spec.student_df = Some(2.);
    assert!(mixed_vine(&PANEL, &spec).is_err());
    spec.student_df = None;
    spec.selection = VineSelection::PerEdge {
        families: vec![vec![Gaussian], vec![Frank]],
    };
    assert!(mixed_vine(&PANEL, &spec).is_err());
    for families in [vec![], vec![Gaussian, Gaussian]] {
        spec.selection = VineSelection::Automatic { families };
        assert!(mixed_vine(&PANEL, &spec).is_err());
    }
    spec.selection = VineSelection::Automatic {
        families: vec![Independence],
    };
    assert!(mixed_vine(&[2.; 64], &spec).is_err());
    spec.student_df = Some(5.);
    assert!(mixed_vine(&PANEL, &spec).is_err());
    assert!(mixed_vine(&PANEL[..48], &manual()).is_err());
}

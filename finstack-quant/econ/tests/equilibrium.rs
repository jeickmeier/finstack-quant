//! Vector error correction checks cover deterministic terms, cointegration spaces and the
//! effect of changing normalization.
//! Fixed dense R and archived urca results. See reference/equilibrium.md.

use finstack_quant_core::Result;
use finstack_quant_econ::{
    JohansenCase, SvecMethod, SvecSpec, SvecZero, VecmRank, VecmSystemSpec, svec, vecm_system,
};

fn sample() -> VecmSystemSpec {
    VecmSystemSpec {
        levels: vec![
            vec![1., 3.],
            vec![3., 2.],
            vec![2., 4.],
            vec![2., 2.],
            vec![5., 3.],
            vec![7., 6.],
            vec![6., 7.],
            vec![8., 7.],
            vec![6., 6.],
            vec![5., 4.],
            vec![7., 5.],
            vec![9., 8.],
        ],
        names: vec!["y".into(), "x".into()],
        lags: 2,
        case: JohansenCase::Constant,
        rank: VecmRank::Fixed { rank: 1 },
        normalization: vec!["y".into()],
        alpha_basis: None,
        beta_basis: None,
        horizon: 2,
    }
}

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 2e-10,
        "{actual} versus {expected}"
    );
}

#[test]
fn five_deterministic_cases_match_dense_canonical_pencils() -> Result<()> {
    use JohansenCase::{Constant, None, RestrictedConstant, RestrictedTrend, Trend};
    for (case, trace, largest, pi) in [
        (
            None,
            6.143661290051607,
            5.409028860172266,
            -0.05427545593582741,
        ),
        (
            RestrictedConstant,
            10.84377559638349,
            7.983870559046547,
            -1.274711354869958,
        ),
        (
            Constant,
            8.684592415465824,
            7.97568481088275,
            -1.334900218238287,
        ),
        (
            RestrictedTrend,
            12.890137079675125,
            7.977649790317559,
            -1.34290590746483,
        ),
        (
            Trend,
            12.483586474499813,
            7.577661900332818,
            -1.365302034205304,
        ),
    ] {
        let fit = vecm_system(&VecmSystemSpec { case, ..sample() })?;
        assert_eq!(fit.n_obs, 10);
        assert_eq!((fit.trace_rank, fit.max_eigen_rank), (0, 0));
        close(fit.tests[0].trace, trace);
        close(fit.tests[0].max_eigen, largest);
        close(fit.pi[0][1], pi);
        if case == RestrictedConstant {
            close(fit.tests[0].trace_critical, 19.96);
            close(fit.intercept[0], 1.374047444172123);
        }
        if case == RestrictedTrend {
            close(fit.tests[0].max_eigen_critical, 18.96);
            close(fit.trend[1], 0.0171077968624966);
        }
    }
    Ok(())
}

#[test]
fn projector_product_and_direct_change_forecasts_do_not_depend_on_pivot() -> Result<()> {
    for pivot in ["x", "y"] {
        let fit = vecm_system(&VecmSystemSpec {
            normalization: vec![pivot.into()],
            ..sample()
        })?;
        assert_eq!(fit.normalization, [pivot]);
        close(fit.projection[1][0], -0.4772731714196805);
        close(fit.projection[0][0], 0.3509687286405959);
        close(fit.pi[1][1], -1.60827413639312);
        close(fit.covariance[1][0], 0.9893992137841241);
        let levels = fit.forecasts.unwrap();
        close(levels[0][0], 8.532613133071044);
        close(levels[0][1], 8.492564988746038);
        close(levels[1][0], 8.238637577381018);
        close(levels[1][1], 7.075012887338533);
    }
    Ok(())
}

#[test]
fn archived_urca_sample_selects_one_relation_and_matches_external_forecasts() -> Result<()> {
    // Original explicit study levels from tests/reference/correction.R.
    let levels = vec![
        vec![274., 123.],
        vec![325., 149.],
        vec![270., 111.],
        vec![338., 144.],
        vec![395., 181.],
        vec![348., 155.],
        vec![426., 201.],
        vec![536., 252.],
        vec![503., 241.],
        vec![436., 202.],
        vec![362., 169.],
        vec![390., 176.],
        vec![345., 156.],
        vec![336., 143.],
        vec![390., 171.],
        vec![373., 173.],
        vec![394., 183.],
        vec![480., 235.],
        vec![538., 262.],
        vec![636., 298.],
        vec![599., 276.],
        vec![495., 230.],
        vec![433., 194.],
        vec![440., 202.],
        vec![423., 187.],
        vec![409., 183.],
        vec![466., 224.],
        vec![501., 243.],
        vec![582., 274.],
        vec![534., 250.],
        vec![425., 205.],
        vec![364., 173.],
        vec![419., 188.],
        vec![415., 183.],
        vec![420., 192.],
        vec![341., 148.],
        vec![407., 186.],
        vec![525., 239.],
        vec![520., 240.],
        vec![460., 223.],
        vec![454., 222.],
        vec![570., 271.],
        vec![633., 303.],
        vec![752., 352.],
        vec![752., 351.],
        vec![701., 334.],
        vec![708., 335.],
        vec![800., 388.],
    ];
    let mut spec = VecmSystemSpec {
        levels,
        horizon: 3,
        normalization: vec!["x".into()],
        ..sample()
    };
    for rank in [VecmRank::Trace, VecmRank::MaxEigen] {
        spec.rank = rank;
        let fit = vecm_system(&spec)?;
        assert_eq!(fit.rank, 1);
        close(fit.pi[0][0], -1.950849351659961);
        close(fit.pi[0][1], 3.8189087306241483);
        close(fit.pi[1][0], -0.5743555171011532);
        close(fit.pi[1][1], 1.1243365854331018);
        close(fit.projection[0][0], 0.2069515296450538);
        close(fit.projection[1][0], -0.405120468530814);
        close(fit.projection[1][1], 0.7930484703549457);
        close(fit.short_run[0][0], 0.9104600621464256);
        close(fit.transitory_radius, 0.5320271701469208);
        let path = fit.forecasts.unwrap();
        close(path[0][0], 822.3475560300717);
        close(path[1][1], 407.0792520193799);
        close(path[2][0], 853.0998406969771);
    }
    Ok(())
}

#[test]
fn rank_boundaries_are_unrestricted_differences_or_levels() -> Result<()> {
    let mut spec = VecmSystemSpec {
        rank: VecmRank::Trace,
        normalization: vec![],
        ..sample()
    };
    let fit = vecm_system(&spec)?;
    assert_eq!(fit.rank, 0);
    assert!(fit.alpha[0].is_empty() && fit.weak_exogeneity.is_empty());
    close(fit.pi[0][1], 0.);
    close(fit.short_run[1][0], 0.8066502463054185);
    spec.rank = VecmRank::Fixed { rank: 2 };
    let full = vecm_system(&spec)?;
    assert_eq!(full.rank, 2);
    close(full.pi[0][1], -1.269458620438585);
    close(full.pi[1][0], 1.114_623_668_725_219);
    close(full.projection[0][0], 1.);
    close(full.projection[1][0], 0.);
    spec.lags = 1;
    spec.case = JohansenCase::None;
    spec.rank = VecmRank::Fixed { rank: 0 };
    let walk = svec(&SvecSpec {
        system: spec,
        method: SvecMethod::Kpsw,
    })?;
    assert_eq!(walk.permanent, 2);
    assert!(walk.system.granger.is_empty());
    let forecasts = walk.system.forecasts.unwrap();
    close(forecasts[1][0], 9.);
    close(forecasts[1][1], 8.);
    Ok(())
}

#[test]
fn full_rank_has_only_transitory_shocks_and_requires_stability() -> Result<()> {
    let mut system = VecmSystemSpec {
        rank: VecmRank::Fixed { rank: 2 },
        normalization: vec![],
        horizon: 0,
        ..sample()
    };
    let stable = svec(&SvecSpec {
        system: system.clone(),
        method: SvecMethod::Kpsw,
    })?;
    assert_eq!(stable.permanent, 0);
    assert_eq!(stable.responses.len(), 1);
    assert!(stable.fevd.is_empty());
    close(stable.system.transitory_radius, 0.871744871917206);
    close(stable.long_run[0][0], 0.);
    close(stable.long_run[1][1], 0.);
    system.levels[11][0] = 19.;
    system.horizon = 2;
    let unstable = vecm_system(&system)?;
    close(unstable.transitory_radius, 1.5729159066307297);
    assert!(unstable.unavailable.is_some() && unstable.forecasts.is_none());
    assert!(
        svec(&SvecSpec {
            system,
            method: SvecMethod::GonzaloNg
        })
        .is_err()
    );
    Ok(())
}

#[test]
fn likelihood_restrictions_and_conditional_predictive_exclusions_match_r() -> Result<()> {
    let mut spec = sample();
    let fit = vecm_system(&spec)?;
    close(fit.weak_exogeneity[0].statistic, 1.792996171887412);
    close(fit.weak_exogeneity[1].p_value, 0.01304972664260826);
    assert_eq!(fit.granger[0].cause, 0);
    assert_eq!(fit.granger[0].response, 1);
    assert!(!fit.granger[0].long_run && fit.granger[1].long_run);
    close(fit.granger[0].statistic, 0.04036725960046625);
    close(fit.granger[1].statistic, 9.863462201309902);
    spec.beta_basis = Some(vec![vec![1.], vec![-1.]]);
    let restricted = vecm_system(&spec)?;
    close(
        restricted.restrictions.unwrap().statistic,
        4.510978541923621,
    );
    spec.alpha_basis = Some(vec![vec![0.], vec![1.]]);
    let joint = vecm_system(&spec)?;
    let lr = joint.restrictions.unwrap();
    assert_eq!(lr.df, 2);
    close(lr.statistic, 4.675034971139481);
    close(lr.p_value, 0.09656707005594817);
    close(joint.alpha[0][0], 0.);
    close(joint.alpha[1][0], 0.5482061822512803);
    Ok(())
}

#[test]
fn trend_and_spread_innovations_have_the_expected_signs_and_long_run_limit() -> Result<()> {
    let gn = svec(&SvecSpec {
        system: sample(),
        method: SvecMethod::GonzaloNg,
    })?;
    assert_eq!(gn.permanent, 1);
    assert_eq!(gn.responses.len(), 3);
    close(gn.impact[0][0], 1.352_474_134_627_459);
    close(gn.impact[0][1], -0.6195406089173056);
    assert_eq!(gn.history.periods, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
    close(gn.history.shocks[1], -1.137945806975714);
    close(gn.history.initial[0], 1.404675544714099);
    close(gn.history.deterministic[1], 1.956256093085607);
    close(gn.history.contributions[0], -2.268_980_640_840_274);
    close(gn.history.contributions[3], 0.8493811760897183);
    close(gn.history.reconstructed[0], 2.);
    close(gn.history.reconstructed[1], 4.);
    close(gn.history.reconstructed[18], 9.);
    close(gn.history.reconstructed[19], 8.);
    assert_eq!(gn.fevd.len(), 2);
    close(gn.fevd[0][0][0], 0.8265577752218);
    close(gn.fevd[0][1][1], 0.7858641239645077);
    close(gn.responses[1][1][0], 1.366551690932285);
    close(gn.long_run[0][0], 0.9300241688482257);
    close(gn.long_run[1][0], 0.6839047733916458);
    close(gn.long_run[0][1], 0.);
    close(gn.long_run[1][1], 0.);
    let recursive = svec(&SvecSpec {
        system: sample(),
        method: SvecMethod::Kpsw,
    })?;
    close(recursive.impact[1][0], 0.3896296854158831);
    close(recursive.impact[0][1], 0.6195406089173056);
    close(recursive.long_run[1][1], 0.);
    Ok(())
}

fn three_series() -> VecmSystemSpec {
    VecmSystemSpec {
        levels: vec![
            vec![1., 3., 0.],
            vec![3., 2., 1.],
            vec![2., 4., -1.],
            vec![2., 2., 2.],
            vec![5., 3., 1.],
            vec![7., 6., 0.],
            vec![6., 7., -2.],
            vec![8., 7., 3.],
            vec![6., 6., -1.],
            vec![5., 4., 1.],
            vec![7., 5., 0.],
            vec![9., 8., 3.],
        ],
        names: vec!["y".into(), "x".into(), "z".into()],
        lags: 1,
        case: JohansenCase::None,
        ..sample()
    }
}

#[test]
fn joint_subspaces_with_two_relations_match_conditioned_regressions() -> Result<()> {
    let mut spec = VecmSystemSpec {
        rank: VecmRank::Fixed { rank: 2 },
        normalization: vec!["x".into(), "z".into()],
        alpha_basis: Some(vec![vec![1., 1.], vec![0., 1.], vec![0., 0.]]),
        beta_basis: Some(vec![vec![1., 1.], vec![-1., 1.], vec![0., -2.]]),
        ..three_series()
    };
    let fit = vecm_system(&spec)?;
    close(fit.pi[0][2], -0.005128205128205221);
    close(fit.pi[1][0], 1.185_906_659_287_954);
    close(fit.pi[2][0], 0.);
    close(fit.projection[0][2], -0.3333333333333333);
    close(fit.transitory_radius, 1.0235711678722756);
    let lr = fit.restrictions.unwrap();
    assert_eq!(lr.df, 4);
    close(lr.statistic, 20.9421759793799);
    spec.beta_basis = Some(vec![vec![0., 1.], vec![1., 0.], vec![2., 0.]]);
    assert!(vecm_system(&spec).is_err());
    Ok(())
}

#[test]
fn short_and_long_structural_zeros_identify_distinct_trend_shocks() -> Result<()> {
    let system = three_series();
    let zero = |equation, long_run| SvecZero {
        equation,
        shock: 1,
        long_run,
    };
    let identify = |zeros| {
        svec(&SvecSpec {
            system: system.clone(),
            method: SvecMethod::Custom { zeros, seed: 42 },
        })
    };
    let long = identify(vec![zero(2, true)])?;
    assert_eq!(long.permanent, 2);
    close(long.long_run[2][1], 0.);
    close(long.long_run[1][0], -0.9280865263108997);
    close(long.impact[2][0], -0.5763186998857945);
    close(long.long_run[2][2], 0.);
    let short = identify(vec![zero(0, false)])?;
    close(short.impact[0][1], 0.);
    close(short.impact[1][1], 1.1598977089694067);
    assert!(identify(vec![zero(0, false), zero(2, true)]).is_err());
    Ok(())
}

#[test]
fn normalization_rank_and_restrictions_fail_closed() {
    let mut spec = sample();
    spec.beta_basis = Some(vec![vec![0.], vec![1.]]);
    assert!(vecm_system(&spec).is_err());
    spec.beta_basis = Some(vec![vec![1., 2.], vec![2., 4.]]);
    assert!(vecm_system(&spec).is_err());
    spec.beta_basis = None;
    spec.alpha_basis = Some(vec![vec![1.], vec![0.]]);
    spec.rank = VecmRank::Fixed { rank: 2 };
    spec.normalization.clear();
    assert!(vecm_system(&spec).is_err());
    spec.alpha_basis = None;
    spec.rank = VecmRank::Fixed { rank: 3 };
    assert!(vecm_system(&spec).is_err());
    spec.rank = VecmRank::Trace;
    spec.horizon = usize::MAX;
    assert!(vecm_system(&spec).is_err());
}

//! Spectrum tests cover power normalization, phase direction and the absence of a phase
//! estimate at zero power.
//! Fixed controls and source conventions are in ../reference/spectrum.md.
use finstack_quant_core::Error;
use finstack_quant_econ::{SpectrumSpec, spectrum};
use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2, PI};

fn pair() -> SpectrumSpec {
    SpectrumSpec {
        y: vec![0., 1., 0., -1.],
        other: Some(vec![1., 0., -1., 0.]),
        periods: Some(vec![-2, -1, 0, 1]),
        demean: true,
        taper: 0.,
        segment_length: None,
        overlap: 0,
        smooth: 0,
    }
}

fn close(actual: &[f64], target: &[f64]) {
    assert_eq!(actual.len(), target.len());
    for (&a, &b) in actual.iter().zip(target) {
        assert!((a - b).abs() < 2e-12, "{a} vs {b}");
    }
}

fn resolved(values: Option<Vec<Option<f64>>>) -> Vec<f64> {
    values
        .expect("paired input")
        .into_iter()
        .map(|v| v.expect("resolved bin"))
        .collect()
}

#[test]
fn four_cycles_contribute_half_a_unit_of_power() {
    const A: f64 = FRAC_1_SQRT_2;
    let fit = spectrum(&SpectrumSpec {
        y: vec![
            0., A, 1., A, 0., -A, -1., -A, 0., A, 1., A, 0., -A, -1., -A, 0., A, 1., A, 0., -A,
            -1., -A, 0., A, 1., A, 0., -A, -1., -A,
        ],
        periods: None,
        other: None,
        ..pair()
    })
    .expect("equally spaced");
    assert_eq!(fit.frequency[4], 0.125);
    close(
        &fit.power,
        &[
            0., 0., 0., 0., 0.5, 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0.,
        ],
    );
    assert!(fit.other_power.is_none());
    assert!(fit.phase.is_none());
}

#[test]
fn phase_reverses_and_zero_power_has_no_direction() {
    let mut input = pair();
    let fit = spectrum(&input).expect("sine against cosine");
    close(&fit.cross_imag.expect("paired"), &[0., -0.5, 0.]);
    assert_eq!(fit.phase, Some(vec![None, Some(-FRAC_PI_2), None]));
    assert_eq!(fit.coherence, Some(vec![None, Some(1.), None]));
    assert_eq!(fit.gain, Some(vec![None, Some(1.), None]));
    std::mem::swap(&mut input.y, input.other.as_mut().expect("paired"));
    let swapped = spectrum(&input).expect("cosine against sine");
    assert_eq!(swapped.phase, Some(vec![None, Some(FRAC_PI_2), None]));
    input.other = Some(vec![7.; 4]);
    let constant = spectrum(&input).expect("constant");
    assert_eq!(constant.other_power, Some(vec![0.; 3]));
    assert_eq!(constant.coherence, Some(vec![None; 3]));
    assert_eq!(constant.phase, Some(vec![None; 3]));
    assert_eq!(constant.gain, Some(vec![None; 3]));
    input.demean = false;
    let raw = spectrum(&input).expect("DC retained");
    assert_eq!(raw.other_power, Some(vec![49., 0., 0.]));
}

#[test]
fn tapered_periodogram_matches_r_stats_including_nyquist() {
    let fit = spectrum(&SpectrumSpec {
        y: vec![2., -1., 0., 5., 2., 3., -2., 3.],
        other: Some(vec![-1., 2., 1., 0., 0., 5., 2., 1.]),
        periods: None,
        taper: 0.25,
        ..pair()
    })
    .expect("tapered");
    close(
        &fit.power[1..],
        &[
            1.35407545361621,
            2.025623113590216,
            1.04231376222366,
            1.113636363636364,
        ],
    );
    close(
        &fit.other_power.expect("paired")[1..],
        &[
            0.7162170096208302,
            1.641154237218793,
            0.445882065671913,
            0.4188393679121484,
        ],
    );
    close(
        &resolved(fit.phase)[1..],
        &[
            1.693374063055729,
            2.615197447075163,
            -0.3927242220875236,
            0.,
        ],
    );
}

#[test]
fn overlapping_odd_segments_match_r_fft_and_circular_daniell() {
    let fit = spectrum(&SpectrumSpec {
        y: vec![2., -1., 0., 5., 2., 3., -2., 3., 0., 1., -1., 0., 3.],
        other: Some(vec![-1., 2., 1., 0., 0., 5., 2., 1., -2., 3., 4., 3., 2.]),
        periods: None,
        segment_length: Some(7),
        overlap: 2,
        smooth: 1,
        ..pair()
    })
    .expect("Welch");
    assert_eq!(
        (
            fit.n_obs,
            fit.segment_length,
            fit.segments,
            fit.dropped_tail
        ),
        (13, 7, 2, 1)
    );
    close(
        &fit.power,
        &[
            0.3492731859888245,
            0.5690951539070893,
            1.360544217687075,
            1.802720095478237,
        ],
    );
    close(
        &fit.other_power.expect("paired"),
        &[
            0.5919595196962286,
            1.096618810415017,
            1.306122448979592,
            0.9236665678479384,
        ],
    );
    close(
        &fit.cross_real.expect("paired"),
        &[
            -0.04421227557142015,
            -0.343461257914099,
            -0.01700680272108851,
            0.3536599280433424,
        ],
    );
    close(
        &fit.cross_imag.expect("paired"),
        &[
            0.,
            0.200362507831008,
            0.3377309368271448,
            0.1131227231365009,
        ],
    );
    close(
        &resolved(fit.coherence),
        &[
            0.009454280465106013,
            0.2533499808515342,
            0.06434947319214203,
            0.08280047932473368,
        ],
    );
    close(
        &resolved(fit.gain),
        &[
            0.074_688_005_007_687_4,
            0.3625976925427558,
            0.2589028799411366,
            0.4019971398272703,
        ],
    );
    close(
        &resolved(fit.phase),
        &[PI, 2.613496248795175, 1.621109898313189, 0.3095786590640375],
    );
}

#[test]
fn trailing_observations_do_not_set_the_scale_of_complete_segments() {
    let fit = spectrum(&SpectrumSpec {
        y: vec![0., 1., 0., -1., f64::MAX],
        other: None,
        periods: None,
        segment_length: Some(4),
        ..pair()
    })
    .expect("one complete segment");
    assert_eq!(fit.dropped_tail, 1);
    close(&fit.power, &[0., 0.5, 0.]);
}

#[test]
fn invalid_grids_windows_inputs_and_work_are_rejected() {
    for request in [
        SpectrumSpec {
            periods: Some(vec![1, 2, 4, 5]),
            ..pair()
        },
        SpectrumSpec {
            periods: Some(vec![1, 2, 2, 3]),
            ..pair()
        },
        SpectrumSpec {
            periods: Some(vec![i32::MAX, i32::MIN, 0, 1]),
            ..pair()
        },
        SpectrumSpec {
            taper: f64::NAN,
            ..pair()
        },
        SpectrumSpec {
            segment_length: Some(2),
            ..pair()
        },
        SpectrumSpec {
            overlap: 4,
            ..pair()
        },
        SpectrumSpec {
            smooth: usize::MAX,
            ..pair()
        },
        SpectrumSpec {
            other: Some(vec![f64::INFINITY; 4]),
            ..pair()
        },
        SpectrumSpec {
            y: vec![1.; 50_000],
            periods: None,
            other: None,
            ..pair()
        },
    ] {
        assert!(matches!(spectrum(&request), Err(Error::Validation(_))));
    }
}

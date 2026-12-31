use super::*;
use crate::monte_carlo::process::rough_bergomi::RoughBergomiParams;
use finstack_quant_core::{
    market_data::term_structures::ForwardVarianceCurve, math::fractional::HurstExponent,
};

fn model(eta: f64, xi: ForwardVarianceCurve) -> Result<RoughBergomiProcess> {
    Ok(RoughBergomiProcess::new(RoughBergomiParams::new(
        0.,
        0.,
        HurstExponent::new(0.25)?,
        eta,
        -1.,
        xi,
    )?))
}

#[test]
fn exact_breaks_and_deterministic_variance_area() -> Result<()> {
    let process = model(
        0.,
        ForwardVarianceCurve::from_intervals(&[(0.2, 0.01), (1., 0.09)])?,
    )?;
    assert!(RoughBergomiEuler::new(&process, &TimeGrid::uniform(1., 2)?).is_err());
    let grid = TimeGrid::from_times(vec![0., 0.2, 1.])?;
    let disc = RoughBergomiEuler::new(&process, &grid)?;
    let mut x = [100.];
    let mut work = [0.; 4];
    disc.step(&process, 0., 0.2, &mut x, &[0.; 3], &mut work)?;
    disc.step(&process, 0.2, 0.8, &mut x, &[0.; 3], &mut work)?;
    // Record 14 area .074. Independent zero-shock exponential, five ulps.
    assert!((x[0] - 96.36761353490535).abs() < 7.2e-14);
    Ok(())
}

#[test]
fn zero_variance_retains_history_and_step_failures_are_atomic() -> Result<()> {
    let process = model(
        1.,
        ForwardVarianceCurve::from_intervals(&[(1., 0.), (2., 0.04)])?,
    )?;
    let grid = TimeGrid::uniform(2., 2)?;
    let disc = RoughBergomiEuler::new(&process, &grid)?;
    assert!(
        disc.validate_grid(&process, &TimeGrid::uniform(1., 2)?)
            .is_err()
    );
    assert!(
        disc.validate_grid(&model(1., ForwardVarianceCurve::flat(0.04)?)?, &grid)
            .is_err()
    );
    let mut x = [100.];
    let mut w = [0.; 4];
    disc.step(&process, 0., 1., &mut x, &[0., 1., 5.], &mut w)?;
    assert_eq!(x, [100.]);
    let before = w;
    assert!(
        disc.step(&process, 1., 1., &mut x, &[f64::NAN, 0., 0.], &mut w)
            .is_err()
    );
    assert!(
        disc.step(&process, 1., 1., &mut x, &[1e8, 0., 0.], &mut w)
            .is_err()
    );
    assert_eq!(w, before);
    assert_eq!(x, [100.]);
    disc.step(&process, 1., 1., &mut x, &[0.; 3], &mut w)?;
    // H=.25 newest residual 1/3 and unit sampled variance (record 14).
    // Independent conditional zero-shock spot within five binary64 ulps.
    assert!((x[0] - 98.32128664679803).abs() < 7.2e-14);
    Ok(())
}

#[test]
fn rbergomi_forward_variance_is_martingale() -> Result<()> {
    use crate::monte_carlo::{rng::philox::PhiloxRng, traits::RandomStream};
    use finstack_quant_core::math::stats::OnlineStats;

    // The sampled Gaussian compensation gives mean variance 0.04.
    // At t=0.50 and t=1.00 the next 0.01-year cell therefore contributes
    // -0.0002 to log spot. Keep the original 2% sampling band.
    let process = RoughBergomiProcess::new(RoughBergomiParams::new(
        0.,
        0.,
        HurstExponent::new(0.1)?,
        1.9,
        0.,
        ForwardVarianceCurve::flat(0.04)?,
    )?);
    let mut times = TimeGrid::uniform(1., 100)?.get_times().to_vec();
    times.push(1.01);
    let grid = TimeGrid::from_times(times)?;
    let scheme = RoughBergomiEuler::new(&process, &grid)?;
    let root = PhiloxRng::with_stream(20240517, 0);
    let mut observations = vec![[0.; 2]; 200_000];
    let sample = |(stream, observed): (usize, &mut [f64; 2])| -> Result<()> {
        let mut rng = root.substream(stream as u64);
        let mut spot = [100.];
        let mut history = [0.; 103];
        for index in 0..grid.get_num_steps() {
            let mut z = [0.; 3];
            rng.fill_std_normals(&mut z)?;
            let cell = StepInterval {
                index,
                t: grid.get_time(index)?,
                dt: grid.get_dt(index)?,
            };
            let compensator = scheme.advance(cell, &process, &mut spot, &z, &mut history)?;
            if let Some(pos) = [50, 100].iter().position(|&i| i == index) {
                observed[pos] = compensator.to_f64()?;
            }
        }
        Ok(())
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        use rayon::prelude::*;
        observations
            .par_iter_mut()
            .enumerate()
            .try_for_each(sample)?;
    }
    #[cfg(target_arch = "wasm32")]
    observations.iter_mut().enumerate().try_for_each(sample)?;
    let mut samples = [OnlineStats::new(); 2];
    for row in observations {
        for (stats, value) in samples.iter_mut().zip(row) {
            stats.update(value)?;
        }
    }
    for stats in samples {
        let mean = stats.get_mean()?.unwrap();
        assert!((mean + 0.0002).abs() < 4e-6, "mean compensator {mean}");
    }
    Ok(())
}

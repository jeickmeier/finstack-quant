//! Local level examples for filtering and the Riccati equation. The observation mask marks
//! the second value as missing even though its numeric placeholder is zero.

use crate::{KalmanSpec, LinearStateSpec, RiccatiSpec, StateInitialization};

fn level(horizon: usize) -> KalmanSpec {
    KalmanSpec {
        initial_mean: vec![0.],
        initial_covariance: vec![1.],
        transition: vec![1.],
        state_offset: vec![0.],
        process_covariance: vec![0.25],
        observation: vec![1.],
        observation_offset: vec![0.],
        measurement_covariance: vec![3.],
        horizon,
    }
}
pub(super) fn linear_states() -> LinearStateSpec {
    LinearStateSpec {
        system: level(1),
        y: vec![4., 0.],
        observed: vec![true, false],
        initialization: StateInitialization::Explicit,
        cross: None,
        observation_path: None,
        regularization: 0.,
    }
}

pub(super) fn riccati() -> RiccatiSpec {
    RiccatiSpec {
        system: level(0),
        cross: None,
        regularization: 0.,
        tolerance: 1e-11,
        max_iterations: 100,
    }
}

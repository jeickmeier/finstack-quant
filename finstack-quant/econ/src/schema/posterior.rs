//! Conditional state simulation and stochastic volatility examples. Separate seeds make
//! each draw sequence reproducible independently of the other example.

pub(super) fn simulation_smoother() -> crate::SimulationSmootherSpec {
    crate::SimulationSmootherSpec {
        model: crate::LinearStateSpec {
            system: crate::KalmanSpec {
                initial_mean: vec![0.],
                initial_covariance: vec![1.],
                transition: vec![1.],
                state_offset: vec![0.],
                process_covariance: vec![0.1],
                observation: vec![1.],
                observation_offset: vec![0.],
                measurement_covariance: vec![1.],
                horizon: 0,
            },
            y: vec![2.],
            observed: vec![true],
            initialization: crate::StateInitialization::Explicit,
            regularization: 0.,
            observation_path: None,
            cross: None,
        },
        sampling: crate::SamplingSpec {
            chains: 2,
            draws: 8,
            burn_in: 0,
            thin: 1,
            seed: 13,
            retain: false,
        },
    }
}

pub(super) fn stochastic_volatility() -> crate::StochasticVolatilitySpec {
    crate::StochasticVolatilitySpec {
        y: vec![0.9, -1.1, 0., 0.5],
        horizon: 2,
        prior: crate::VolatilityPrior {
            mean: 0.,
            persistence: 0.8,
            sigma: 0.25,
            leverage: 0.,
            nu: None,
            widths: vec![0.5, 0.3, 0.2, 0.],
        },
        sampling: crate::SamplingSpec {
            chains: 2,
            draws: 8,
            burn_in: 4,
            thin: 1,
            seed: 17,
            retain: false,
        },
    }
}

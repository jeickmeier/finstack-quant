//! A single qualified control, with a coefficient frozen before pricing.

use crate::monte_carlo::results::MonteCarloResult;
use finstack_quant_core::money::Money;

/// Source of the signed slope applied to held-out control observations.
#[derive(Clone, Copy, Debug)]
pub enum Coefficient {
    /// A finite slope determined outside the pricing run.
    Fixed(f64),
    /// Fit on this many independent groups before the first pricing group.
    Pilot(usize),
}

/// Control terms supplied by the owner of a matched arithmetic and geometric Asian.
#[derive(Clone, Copy, Debug)]
pub struct AsianControl {
    /// Discount from the common payment date, applied to each leg once.
    pub discount_factor: f64,
    /// Fixed slope or size of the independent Philox training stage.
    pub coefficient: Coefficient,
}

/// Fixed-budget pricing conditional on one frozen control coefficient.
pub struct ControlledPrice {
    /// Adjusted estimate, execution metadata and any physical pricing paths.
    pub pricing: MonteCarloResult,
    /// Geometric PV under the target law, including all observations and quantity.
    pub expectation: Money,
    /// Payment discount and coefficient provenance.
    pub control: AsianControl,
    /// Frozen signed coefficient used for every pricing group.
    pub beta: f64,
    /// Independent pilot groups, also the first pricing group ID.
    pub pilot_groups: usize,
    /// Pilot trajectories including antithetic legs, excluded from inference.
    pub pilot_trajectories: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monte_carlo::{
        payoff::asian::{Asian, AveragingMethod},
        pricer::path_dependent::{PathDependentPricer, PathDependentPricerConfig},
        process::gbm::{GbmParams, GbmProcess},
    };
    use crate::types::OptionType;
    use finstack_quant_core::{Result, currency::Currency, math::time_grid::TimeGrid};

    fn run(
        paired: bool,
        parallel: bool,
        coefficient: Coefficient,
        vol: f64,
    ) -> Result<ControlledPrice> {
        let config = PathDependentPricerConfig {
            chunk_size: 7,
            ..PathDependentPricerConfig::new(64, 842, parallel, paired)
        };
        let payoff = Asian::new(
            OptionType::Call,
            100.,
            1.,
            AveragingMethod::Arithmetic,
            vec![1, 2],
        )?;
        let process = GbmProcess::new(GbmParams::new(0.05, 0.01, vol)?);
        PathDependentPricer::new(config).price_controlled_asian(
            &process,
            100.,
            TimeGrid::from_times(vec![0., 0.25, 1.])?,
            &payoff,
            Currency::USD,
            AsianControl {
                discount_factor: 0.951229424500714,
                coefficient,
            },
        )
    }

    #[test]
    fn independent_pilot_prices_only_disjoint_groups() {
        // Independent NumPy replay of Philox4x32-10 and a two-time
        // lognormal law. Least squares with intercept on groups 0..32,
        // sample SD and SE on 32..96. Tolerance covers libm and reductions.
        for (paired, work, pricing, beta, pv, se) in [
            (
                false,
                32,
                64,
                1.0539633785829101,
                6.393789288588475,
                0.05416052334638791,
            ),
            (
                true,
                64,
                128,
                1.0426632889743526,
                6.371096412061795,
                0.029782473009275473,
            ),
        ] {
            for parallel in [false, true] {
                if parallel && cfg!(target_arch = "wasm32") {
                    continue;
                }
                let result = run(paired, parallel, Coefficient::Pilot(32), 0.2).unwrap();
                assert!((result.expectation.amount() - 6.157009366734941).abs() < 1e-12);
                assert_eq!(result.pilot_trajectories, work);
                assert_eq!(result.pilot_groups, 32);
                assert!((result.beta - beta).abs() < 1e-12);
                let estimate = result.pricing.estimate;
                assert_eq!(estimate.num_paths, 64);
                assert_eq!(estimate.num_simulated_paths, pricing);
                assert!((estimate.mean.amount() - pv).abs() < 1e-12);
                assert!((estimate.stderr.unwrap() - se).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn repeated_pilots_match_independent_two_fixing_call_references() -> Result<()> {
        // Integrate over the first fixing by Gauss-Hermite quadrature and
        // use truncated conditional lognormal moments at the second fixing.
        // 48 and 96 nodes agree to 13 decimals for price and plain SE.
        // Each independent Philox/NumPy replay below fits on [0,128),
        // then measures the correction and its uncertainty on [128,640).
        let target = Asian::new(
            OptionType::Call,
            100.,
            1.,
            AveragingMethod::Arithmetic,
            vec![1, 2],
        )?;
        let process = GbmProcess::new(GbmParams::new(0.05, 0.01, 0.2)?);
        for (seed, beta, mean, stderr) in [
            (
                842,
                1.0480793295835416,
                6.410936331158033,
                0.021809124398678527,
            ),
            (
                112,
                1.0317798811100136,
                6.404953814660887,
                0.019265138310284473,
            ),
            (
                1731,
                1.0286288200690783,
                6.401232343936167,
                0.018108247345739063,
            ),
            (
                150000,
                1.0464044711109912,
                6.398666691368025,
                0.019031729829466753,
            ),
        ] {
            let pricer =
                PathDependentPricer::new(PathDependentPricerConfig::new(512, seed, false, false));
            let result = pricer.price_controlled_asian(
                &process,
                100.,
                TimeGrid::from_times(vec![0., 0.25, 1.])?,
                &target,
                Currency::USD,
                AsianControl {
                    discount_factor: 0.951229424500714,
                    coefficient: Coefficient::Pilot(128),
                },
            )?;
            let estimate = result.pricing.estimate;
            assert!((result.beta - beta).abs() < 1e-12);
            assert!((estimate.mean.amount() - mean).abs() < 1e-12);
            assert!((estimate.stderr.unwrap() - stderr).abs() < 1e-12);
            assert!(estimate.stderr.unwrap() < 0.4031471570571787);
            let (lo, hi) = estimate.ci_95.unwrap();
            assert!(lo.amount() < 6.399134313434002 && hi.amount() > 6.399134313434002);
        }
        Ok(())
    }

    #[test]
    fn seasoned_control_includes_origin_ties_and_payment_after_last_fixing() -> Result<()> {
        // Record 27. The two known levels are 90 and 110. The next two
        // rows observe the same spot. The last fixing precedes payment by .3Y.
        let target = Asian::with_history(
            OptionType::Call,
            100.,
            1.,
            AveragingMethod::Arithmetic,
            vec![0, 1, 1, 2],
            &[90.],
        )?
        .with_fixing_multipliers(&[1.1, 0.8, 1.2, 1.05])?;
        let process = GbmProcess::new(GbmParams::new(0.04, 0.015, 0.3)?);
        let pricer =
            PathDependentPricer::new(PathDependentPricerConfig::new(4096, 782, false, false));
        // Offline Philox/NumPy replay. Lognormal geometric benchmark from
        // log variance .0108 and payment discount exp(-.04 * 1.3).
        // Fitted slope uses only the first 2048 groups. Fixed zero and
        // negative slopes start at group zero with the same centering law.
        for (coefficient, pilot, beta, mean, se) in [
            (
                Coefficient::Pilot(2048),
                2048,
                1.2046035608213492,
                4.943144062567438,
                0.011704984898730505,
            ),
            (
                Coefficient::Fixed(-1.),
                0,
                -1.,
                4.784675021602521,
                0.2035733504154357,
            ),
            (
                Coefficient::Fixed(0.),
                0,
                0.,
                4.85886693314608,
                0.11149114808616739,
            ),
        ] {
            let result = pricer.price_controlled_asian(
                &process,
                100.,
                TimeGrid::from_times(vec![0., 0.25, 1., 1.3])?,
                &target,
                Currency::USD,
                AsianControl {
                    discount_factor: 0.9493288668428895,
                    coefficient,
                },
            )?;
            assert_eq!(result.pilot_groups, pilot);
            assert!((result.beta - beta).abs() < 1e-12);
            assert!((result.expectation.amount() - 3.8840480107674207).abs() < 1e-12);
            let estimate = result.pricing.estimate;
            assert!((estimate.mean.amount() - mean).abs() < 1e-12);
            assert!((estimate.stderr.unwrap() - se).abs() < 1e-12);
            assert!((estimate.mean.amount() - 4.92955032).abs() < 5. * estimate.stderr.unwrap());
        }
        Ok(())
    }

    #[test]
    fn tiny_varying_pilot_identifies_a_signed_single_fixing_claim() -> Result<()> {
        // Negative 1e-15 units of the one-year vanilla call in record 26.
        // The geometric and arithmetic observations coincide algebraically,
        // leaving an exact point interval even at this small notional.
        let pricer = PathDependentPricer::new(PathDependentPricerConfig::new(64, 842, false, true));
        let target = Asian::new(
            OptionType::Call,
            100.,
            -1e-15,
            AveragingMethod::Arithmetic,
            vec![1],
        )?;
        let process = GbmProcess::new(GbmParams::new(0.05, 0.02, 0.2)?);
        let result = pricer.price_controlled_asian(
            &process,
            100.,
            TimeGrid::uniform(1., 1)?,
            &target,
            Currency::USD,
            AsianControl {
                discount_factor: 0.951229424500714,
                coefficient: Coefficient::Pilot(32),
            },
        )?;
        assert_eq!(result.beta, 1.);
        assert_eq!(result.pricing.estimate.stderr, Some(0.));
        assert!((result.pricing.estimate.mean.amount() + 9.227005508154036e-15).abs() < 1e-27);
        Ok(())
    }

    #[test]
    fn unidentified_pilot_or_invalid_coefficient_fails_the_run() {
        assert!(run(true, false, Coefficient::Pilot(32), 0.).is_err());
        assert!(run(false, false, Coefficient::Pilot(1), 0.2).is_err());
        assert!(run(false, false, Coefficient::Fixed(f64::INFINITY), 0.2).is_err());
    }
}

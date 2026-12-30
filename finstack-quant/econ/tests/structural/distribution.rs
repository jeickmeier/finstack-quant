//! Bounded densities, mass projections and recursive forecasts in reference/distribution.md.
use finstack_quant_econ::{
    AggregateLawFit, AggregateLawSpec, HouseholdFirm, HouseholdMarket, HouseholdSpec, aggregate_law,
};

fn close(actual: f64, target: f64, tol: f64) {
    assert!((actual - target).abs() <= tol, "{actual} vs {target}");
}

#[test]
fn winberry_recovers_truncated_normal_density() {
    let spec = AggregateLawSpec::Density {
        bounds: [-2., 2.],
        moments: vec![0., 0.7737413035499233, 0.],
        segments: 16,
    };
    let AggregateLawFit::Density(fit) = aggregate_law(&spec).unwrap() else {
        unreachable!()
    };
    close(fit.coefficients[0], 0., 1e-10);
    close(fit.coefficients[1], -0.38687065177496166, 1e-10);
    close(fit.coefficients[2], 0., 1e-10);
    // R directly integrates the centered feature kernel. See distribution.md.
    close(fit.log_normalizer, 1.2592412726872442, 1e-10);
    close(fit.recovered[1], 0.7737413035499233, 1e-10);
    assert!(fit.residual <= 1e-10);
}

#[test]
fn forecast_does_not_reset_to_realized_level() {
    let spec = AggregateLawSpec::DenHaan {
        initial: 2.,
        reference: vec![4., 2.],
        productivity: vec![0., 0.],
        coefficients: [0., 1., 1.],
    };
    let AggregateLawFit::DenHaan(fit) = aggregate_law(&spec).unwrap() else {
        unreachable!()
    };
    close(fit.forecast[1], 2., 1e-14);
    close(fit.maximum, 69.31471805599453, 1e-12);
    close(fit.mean, 34.657359027997266, 1e-12);
}

fn household() -> HouseholdSpec {
    HouseholdSpec {
        grid: vec![0., 1.],
        income: vec![1., 1.],
        transition: vec![vec![0.82, 0.18], vec![0.02, 0.98]],
        beta: 0.1,
        risk_aversion: 1.,
        rate: 0.,
        market: None,
        search: None,
        initial: None,
        refinements: 0,
        horizon: 0,
        inputs: vec![],
        shocks: vec![],
        step: None,
        curvature_step: None,
    }
}

#[test]
fn reiter_keeps_unique_income_mode_when_all_households_are_constrained() {
    let spec = AggregateLawSpec::Reiter {
        household: Box::new(household()),
        rank: 1,
        horizon: 3,
        transfer: 0.01,
        moments: None,
    };
    let AggregateLawFit::Reiter {
        stationary,
        assets,
        singular_values,
        mass_error,
        ..
    } = aggregate_law(&spec).unwrap()
    else {
        unreachable!()
    };
    close(stationary[0], 0.1, 1e-10);
    close(stationary[2], 0.9, 1e-10);
    close(singular_values[0], 1.131370849898476, 1e-12);
    close(assets[0], 0., 1e-12);
    close(assets[2], 0., 1e-12);
    close(mass_error, 0., 1e-12);
}

#[test]
fn production_law_requires_policy_convergence_and_held_out_forecasts() {
    let s = HouseholdSpec {
        grid: vec![0.5, 0.8, 1.2, 2., 4.],
        income: vec![0.4, 1.0666666666666667],
        beta: 0.9,
        risk_aversion: 2.,
        rate: 0.02,
        market: Some(HouseholdMarket {
            bonds: 0.,
            lower_rate: -0.1,
            upper_rate: 0.1,
            firm: Some(HouseholdFirm {
                productivity: 1.,
                share: 0.25,
                depreciation: 0.28,
            }),
        }),
        ..household()
    };
    let spec = AggregateLawSpec::KrusellSmith {
        household: Box::new(s),
        capital_grid: vec![0.35, 0.55, 0.75, 0.95, 1.2],
        productivity: vec![-0.01, 0.01],
        transition: vec![vec![0.7, 0.3], vec![0.3, 0.7]],
        training: vec![
            0, 1, 1, 0, 0, 0, 1, 1, 1, 0, 1, 1, 1, 0, 0, 1, 0, 0, 1, 1, 1, 1, 0, 0, 0, 1, 1, 0, 1,
            0,
        ],
        audit: vec![1, 1, 0, 1, 0, 0],
        burn_in: 4,
        tolerance: 1e-5,
        max_iterations: 100,
    };
    let AggregateLawFit::KrusellSmith {
        coefficients,
        residual,
        audit,
        ..
    } = aggregate_law(&spec).unwrap()
    else {
        unreachable!()
    };
    assert!(residual <= 1e-5);
    assert_eq!(audit.forecast.len(), 6);
    close(coefficients[0], -0.10168147307193606, 2e-6);
    close(coefficients[1], 0.7002674929900685, 2e-6);
    close(coefficients[2], 0.717667687706657, 2e-6);
    close(audit.reference[5], 0.70624481, 2e-7);
    close(audit.forecast[5], 0.70625973, 2e-7);
    close(audit.maximum, 0.00242855, 2e-5);
}

#[test]
fn rejects_infeasible_moments_and_unidentified_modes() {
    assert!(
        aggregate_law(&AggregateLawSpec::Density {
            bounds: [0., 1.],
            moments: vec![0.5, 0.3],
            segments: 8
        })
        .is_err()
    );
    assert!(
        aggregate_law(&AggregateLawSpec::Reiter {
            household: Box::new(household()),
            rank: 2,
            horizon: 2,
            transfer: 0.01,
            moments: None
        })
        .is_err()
    );
    assert!(
        aggregate_law(&AggregateLawSpec::DenHaan {
            initial: 2.,
            reference: vec![0.],
            productivity: vec![0.],
            coefficients: [0., 1., 1.]
        })
        .is_err()
    );
}

#[test]
fn projected_transfer_lifts_the_histogram_and_conditional_density_multipliers() {
    let s = HouseholdSpec {
        grid: vec![0.5, 0.8, 1.2, 2., 4.],
        income: vec![0.4, 1.4],
        beta: 0.9,
        risk_aversion: 2.,
        rate: 0.02,
        ..household()
    };
    let spec = AggregateLawSpec::Reiter {
        household: Box::new(s),
        rank: 9,
        horizon: 3,
        transfer: 0.01,
        moments: Some(2),
    };
    let AggregateLawFit::Reiter {
        assets,
        densities,
        density_changes: Some(changes),
        ..
    } = aggregate_law(&spec).unwrap()
    else {
        unreachable!()
    };
    close(assets[0], 0.007391196623338472, 1e-8);
    close(assets[2], 0.004704051600736484, 1e-8);
    close(densities[0].recovered[0], 0.7009991058695206, 1e-8);
    close(densities[1].recovered[0], 1.0251203873177717, 1e-8);
    close(changes[0][0], 0.02900744695316, 1e-7);
    close(changes[0][3], -0.0095652235377, 1e-7);
}

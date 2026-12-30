//! Household and bank equilibrium tests compare monetary rules and the effect of a binding
//! policy floor.
//! Independent controls from the SciPy simultaneous solve in tests/reference/hank.md.
use finstack_quant_core::Result;
use finstack_quant_econ::{HankBank, HankRule, HankShock, HankSpec, HouseholdSpec, hank};
fn experiment() -> HankSpec {
    let rule = HankRule {
        inflation: 1.5,
        output: 0.25,
        smoothing: 0.2,
        floor: None,
    };
    HankSpec {
        household: HouseholdSpec {
            grid: vec![0., 0.25, 0.5, 1., 2., 4., 8.],
            income: vec![0.4, 1.4],
            transition: vec![vec![0.82, 0.18], vec![0.02, 0.98]],
            beta: 0.9,
            risk_aversion: 2.,
            rate: 0.02,
            initial: None,
            market: None,
            search: None,
            refinements: 0,
            horizon: 0,
            inputs: vec![],
            shocks: vec![],
            step: None,
            curvature_step: None,
        },
        slope: 0.1,
        bank: HankBank {
            leverage: 5.,
            spread: 0.01,
            sensitivity: 2.,
            duration: 2.,
            payout: 0.25,
        },
        rule,
        counterfactual: Some(HankRule {
            inflation: 2.,
            ..rule
        }),
        shocks: vec![
            HankShock {
                monetary: 0.005,
                ..Default::default()
            },
            HankShock {
                default: 0.001,
                ..Default::default()
            },
            HankShock::default(),
        ],
        tolerance: 1e-9,
        max_iterations: 40,
    }
}

fn close(x: f64, target: f64) {
    assert!((x - target).abs() <= 2e-8, "{x} vs {target}");
}

#[test]
fn simultaneous_market_and_policy_comparison() -> Result<()> {
    let fit = hank(&experiment())?;
    close(fit.steady_output, 1.30873861339823);
    close(fit.steady_deposits, 0.4369306699115098);
    close(fit.steady_net_worth, 0.10923266747787745);
    close(fit.steady_loans, 0.5461633373893873);
    let path = &fit.baseline;
    assert!(path.max_error <= 1e-9);
    assert_eq!(path.periods.len(), 3);
    let first = &path.periods[0];
    close(first.output, 1.297658349828714);
    close(first.inflation, -0.0005959416310302891);
    close(first.nominal_rate, 0.022584387656381037);
    close(first.real_rate, 0.022295532871482893);
    close(first.loan_rate, 0.032046760870051254);
    close(first.loans, 0.5393270453436662);
    close(first.consumption, 1.3044946418744352);
    close(first.deposits, 0.43009437786578825);
    close(first.lower_mass, 0.07680116338432438);
    close(first.consumption_by_state[0], 0.046862075226117);
    close(first.consumption_by_state[1], 1.257632566648318);
    close(path.periods[1].net_worth, 0.10874155522241544);
    close(path.periods[1].output, 1.3136883865545128);
    close(path.periods[2].output, 1.3073587533970696);
    close(path.periods[2].dividends, 0.007523508659585917);
    let alt = fit
        .counterfactual
        .ok_or_else(|| finstack_quant_core::Error::Validation("missing counterfactual".into()))?;
    assert!(alt.max_error <= 1e-9);
    close(alt.periods[0].output, 1.2981303077493058);
    close(alt.periods[1].output, 1.313294822212922);
    close(alt.periods[2].output, 1.3076255573889826);
    close(alt.periods[1].net_worth, 0.10873792408918925);
    Ok(())
}

#[test]
fn binding_policy_floor_keeps_steady_allocation() -> Result<()> {
    let spec = experiment();
    let fit = hank(&HankSpec {
        rule: HankRule {
            floor: Some(0.02),
            ..spec.rule
        },
        counterfactual: None,
        shocks: vec![
            HankShock {
                monetary: -0.01,
                ..Default::default()
            },
            HankShock::default(),
        ],
        ..spec
    })?;
    assert!(fit.counterfactual.is_none());
    assert_eq!(fit.baseline.active_dates, [0]);
    close(fit.baseline.periods[0].shadow_rate, 0.01);
    for p in &fit.baseline.periods {
        close(p.nominal_rate, 0.02);
        close(p.inflation, 0.);
        close(p.deposits, 0.4369306699115098);
        close(p.net_worth, 0.10923266747787745);
        close(p.loans, 0.5461633373893873);
        close(p.consumption, 1.30873861339823);
        close(p.investment, 0.);
        close(p.transfer, 0.);
    }
    Ok(())
}

#[test]
fn employment_and_fiscal_news_shift_the_histogram() -> Result<()> {
    let fit = hank(&HankSpec {
        counterfactual: None,
        shocks: vec![
            HankShock {
                finding: 0.03,
                purchases: 0.002,
                ..Default::default()
            },
            HankShock::default(),
        ],
        ..experiment()
    })?;
    close(fit.baseline.periods[0].state_mass[0], 0.1);
    close(fit.baseline.periods[1].state_mass[0], 0.097);
    close(fit.baseline.periods[1].state_mass[1], 0.903);
    assert!(fit.baseline.max_error <= 1e-9);
    Ok(())
}

#[test]
fn rejects_ill_defined_markets_insolvency_and_nonconvergence() {
    let spec = experiment();
    for invalid in [
        HankSpec {
            shocks: vec![],
            ..experiment()
        },
        HankSpec {
            tolerance: f64::NAN,
            ..experiment()
        },
        HankSpec {
            max_iterations: 1,
            tolerance: 1e-11,
            ..experiment()
        },
        HankSpec {
            bank: HankBank {
                leverage: 1.,
                ..spec.bank
            },
            ..experiment()
        },
        HankSpec {
            rule: HankRule {
                floor: Some(0.03),
                ..spec.rule
            },
            ..experiment()
        },
        HankSpec {
            shocks: vec![HankShock {
                default: 0.9,
                ..Default::default()
            }],
            ..experiment()
        },
        HankSpec {
            shocks: vec![HankShock {
                finding: 1.,
                ..Default::default()
            }],
            ..experiment()
        },
        HankSpec {
            shocks: vec![HankShock::default(); 8192],
            ..experiment()
        },
        HankSpec {
            household: HouseholdSpec {
                refinements: usize::MAX,
                ..spec.household
            },
            ..experiment()
        },
    ] {
        assert!(hank(&invalid).is_err());
    }
}

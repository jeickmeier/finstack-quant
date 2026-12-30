//! Three self-contained, synthetic policy-study examples.
//!
//! The numbers are teaching fixtures, not real program evidence. Causal
//! interpretation depends on the exclusion, parallel-trends and continuity
//! assumptions described beside each study.
//!
//! Run `cargo run -p finstack-quant-econ --example policy_studies`. Compare
//! the [Anderson–Rubin test](https://www.jstor.org/stable/2236803) of an
//! imposed coefficient with an IV point estimate. The second design separates
//! [cohort-time effects](https://doi.org/10.1016/j.jeconom.2020.12.001) from
//! their pooled effect. The final design contrasts sharp and fuzzy cutoffs.
use finstack_quant_econ::{
    Covariance, DidSpec, FeSpec, IvSpec, PanelIndex, RdSpec, anderson_rubin, did, fixed_effects,
    iv, rd,
};

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-9, "{actual} != {expected}");
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Stage 4: instrument relevance does not establish exclusion.
    let q = [-1.0, 0.0, 1.0];
    let unit_z = [1.0, 1.0, -1.0, -1.0];
    let unit_u = [1.0, -1.0, 1.0, -1.0];
    let unit_effect = [1.0, -2.0, 3.0, 0.0];
    let period_effect = [0.0, 0.5, 1.0];
    let mut entities = Vec::new();
    let mut periods = Vec::new();
    let mut z = Vec::new();
    let mut u = Vec::new();
    let mut d = Vec::new();
    let mut y = Vec::new();
    for unit in 0..4 {
        for period in 0..3 {
            let zi = unit_z[unit] * q[period];
            let ui = unit_u[unit] * q[period];
            let treatment = zi + ui;
            entities.push(unit as i32);
            periods.push(period as i32 + 1);
            z.push(zi);
            u.push(ui);
            d.push(treatment);
            y.push(3.0 * treatment + 2.0 * ui + unit_effect[unit] + period_effect[period]);
        }
    }
    let panel = PanelIndex {
        entities: entities.clone(),
        periods: periods.clone(),
        time_effects: true,
    };
    let ols = fixed_effects(
        &d,
        &y,
        &FeSpec {
            names: vec!["d".into()],
            panel: panel.clone(),
            covariance: Covariance::Cr1,
            level: 0.95,
        },
    )?;
    let iv_spec = IvSpec {
        controls: vec![],
        instruments: vec!["z".into()],
        treatment: "d".into(),
        intercept: false,
        covariance: Covariance::Cr1,
        level: 0.95,
        panel: Some(panel),
    };
    let iv_fit = iv(&[], &y, &d, &z, &iv_spec)?;
    let ar = anderson_rubin(&[], &y, &d, &z, &iv_spec, 3.0)?;
    close(ols.fit.coefficients[0], 4.0);
    close(iv_fit.fit.coefficients[0], 3.0);
    close(iv_fit.partial_r_squared, 0.5);
    println!(
        "Panel IV: OLS={:.3}, IV={:.3}, partial R²={:.3}, AR(null=3)={:?}",
        ols.fit.coefficients[0], iv_fit.fit.coefficients[0], iv_fit.partial_r_squared, ar.p_value
    );

    // Stage 5: staggered adoption with no anticipation and parallel untreated trends.
    let adoption = [Some(2), Some(3), None];
    let entity_level = [10.0, 20.0, 30.0];
    let period_level = [0.0, 1.0, 2.0, 3.0];
    let paths: [[f64; 3]; 2] = [[2.0, 4.0, 6.0], [10.0, 12.0, 0.0]];
    let mut did_entities = Vec::new();
    let mut did_periods = Vec::new();
    let mut treated = Vec::new();
    let mut did_y = Vec::new();
    for group in 0..3 {
        for period in 1..=4 {
            let first = adoption[group];
            let exposed = first.is_some_and(|g| period >= g);
            let effect = first.map_or(0.0, |g| {
                if exposed {
                    paths[g - 2][period - g]
                } else {
                    0.0
                }
            });
            did_entities.push(group as i32);
            did_periods.push(period as i32);
            treated.push(exposed);
            did_y.push(entity_level[group] + period_level[period - 1] + effect);
        }
    }
    let did_fit = did(
        &did_y,
        &treated,
        &DidSpec {
            entities: did_entities,
            periods: did_periods,
            level: 0.95,
        },
    )?;
    let event_effects: Vec<_> = did_fit
        .events
        .iter()
        .filter(|event| event.event_time >= 0)
        .map(|event| (event.event_time, event.effect.estimate))
        .collect();
    assert_eq!(event_effects.len(), 3);
    for ((time, actual), (index, expected)) in
        event_effects.iter().zip([(0, 6.0), (1, 8.0), (2, 6.0)])
    {
        assert_eq!(*time, index);
        close(*actual, expected);
    }
    close(did_fit.simple.estimate, 6.8);
    assert!(did_fit.simple.std_error.is_none());
    println!(
        "Staggered DiD: event effects={event_effects:?}, treated-cell average={:.3}",
        did_fit.simple.estimate
    );
    if let Some(reason) = did_fit.simple.unavailable {
        println!("DiD interval withheld. {reason}");
    }

    // Stage 6: sharp/fuzzy RD under continuity; ties are assigned to the right.
    let mut score = Vec::new();
    let mut takeup = Vec::new();
    let mut sharp_y = Vec::new();
    let mut fuzzy_y = Vec::new();
    for x in -4..=4 {
        for rep in 0..4 {
            let dx = f64::from(x);
            let receives = if x < 0 { rep == 0 } else { rep > 0 };
            let treatment = if receives { 1.0 } else { 0.0 };
            score.push(dx);
            takeup.push(treatment);
            let sharp_jump = if x >= 0 { 5.0 } else { 0.0 };
            sharp_y.push(1.0 + 2.0 * dx + sharp_jump);
            fuzzy_y.push(1.0 + 2.0 * dx + 4.0 * treatment);
        }
    }
    let rd_spec = RdSpec {
        cutoff: 0.0,
        bandwidth: 5.0,
        bias_bandwidth: 5.0,
        level: 0.95,
    };
    let sharp = rd(&score, &sharp_y, None, &rd_spec)?;
    let fuzzy = rd(&score, &fuzzy_y, Some(&takeup), &rd_spec)?;
    close(sharp.estimate, 5.0);
    close(fuzzy.outcome_jump, 2.0);
    match fuzzy.treatment_jump {
        Some(value) => close(value, 0.5),
        None => return Err(std::io::Error::other("missing fuzzy first stage").into()),
    }
    close(fuzzy.estimate, 4.0);
    println!(
        "RD: sharp={:.3}, fuzzy={:.3}",
        sharp.estimate, fuzzy.estimate
    );
    Ok(())
}

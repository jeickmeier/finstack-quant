//! Footprint tests keep producer, product and consumer accounts separate and check
//! recomputation after aggregation.
//! Physical accounts checked against the independent R controls in reference/footprint.md.
use finstack_quant_core::Result;
use finstack_quant_econ::{
    FinalUse, FootprintFactor, FootprintPeriod, FootprintSpec, IoMetadata, IoSector, RegionalTable,
    Satellite, footprint,
};
use std::collections::BTreeMap;

fn base() -> FootprintSpec {
    FootprintSpec {
        table: RegionalTable {
            sectors: vec![
                IoSector {
                    region: "A".into(),
                    industry: "goods".into(),
                },
                IoSector {
                    region: "B".into(),
                    industry: "services".into(),
                },
            ],
            uses: vec![
                FinalUse {
                    region: "A".into(),
                    category: "households".into(),
                },
                FinalUse {
                    region: "B".into(),
                    category: "households".into(),
                },
            ],
            transactions: vec![vec![20., 5.], vec![20., 0.]],
            demand: vec![vec![70., 5.], vec![10., 20.]],
            output: Some(vec![100., 50.]),
            value_added: Some(vec![60., 45.]),
            metadata: IoMetadata {
                region: "A and B".into(),
                year: 2020,
                unit: "million CAD".into(),
                valuation: "basic prices".into(),
                source: "Two-region synthetic example".into(),
                final_demand_label: "Final sales".into(),
                primary_input_label: "Value added".into(),
            },
        },
        satellites: vec![Satellite {
            name: "emissions".into(),
            unit: "t CO2".into(),
            production: vec![10., 10.],
            direct: vec![1., 1.],
        }],
        demand_shock: Some(vec![vec![7.8, 0.], vec![0., 0.]]),
        current: None,
        region_map: None,
        industry_map: None,
        factors: None,
    }
}

fn comparison() -> FootprintPeriod {
    let mut table = base().table;
    table.sectors.reverse();
    table.uses.reverse();
    table.metadata.year = 2021;
    table.transactions = vec![vec![5., 15.], vec![10., 10.]];
    table.demand = vec![vec![25., 15.], vec![10., 80.]];
    table.output = Some(vec![60., 110.]);
    table.value_added = Some(vec![45., 85.]);
    FootprintPeriod {
        table,
        satellites: vec![Satellite {
            name: "emissions".into(),
            unit: "t CO2".into(),
            production: vec![6., 22.],
            direct: vec![4., 2.],
        }],
    }
}

fn close(values: &[f64], expected: &[f64]) {
    assert_eq!(values.len(), expected.len());
    for (actual, target) in values.iter().zip(expected) {
        assert!((actual - target).abs() <= 1e-11, "{actual} vs {target}");
    }
}

#[test]
fn producer_product_and_consumer_accounts() -> Result<()> {
    let mut spec = base();
    spec.satellites.push(Satellite {
        name: "net water".into(),
        unit: "m3".into(),
        production: vec![5., -3.],
        direct: vec![0., 2.],
    });
    let fit = footprint(&spec)?;
    assert_eq!(fit.regions, ["A", "B"]);
    assert_eq!(fit.industries, ["goods", "services"]);
    let a = &fit.accounts[0];
    close(&a.intensities, &[0.1, 0.2]);
    assert_eq!(a.direct_intensities, [Some(0.0125), Some(0.04)]);
    close(&a.multipliers, &[0.1794871794871795, 0.21794871794871795]);
    close(&a.embodied[0], &[9.102564102564102, 0.8974358974358975]);
    close(&a.embodied[1], &[5.641025641025642, 4.35897435897436]);
    close(&a.by_product[0], &[12.56410256410256, 0.8974358974358975]);
    close(
        &a.consumption_by_industry,
        &[13.46153846153846, 6.53846153846154],
    );
    close(&a.production_by_industry, &[10., 10.]);
    close(&a.territorial, &[11., 11.]);
    close(&a.consumption, &[15.74358974358974, 6.256410256410257]);
    close(
        &[a.production_total, a.direct_total, a.consumption_total],
        &[20., 2., 22.],
    );
    close(a.impact.as_slice(), &[1.4]);
    close(
        a.impact_by_sector.as_deref().unwrap_or_default(),
        &[1., 0.4],
    );
    close(a.impact_by_use.as_deref().unwrap_or_default(), &[1.4, 0.]);
    let b = &fit.accounts[1];
    close(
        &b.consumption_by_use,
        &[2.858974358974358, 1.141025641025641],
    );
    close(&b.territorial, &[5., -1.]);
    close(b.impact.as_slice(), &[0.38]);
    Ok(())
}

#[test]
fn aggregation_recomputes_coefficients() -> Result<()> {
    let spec = FootprintSpec {
        region_map: Some(BTreeMap::from([
            ("A".into(), "world".into()),
            ("B".into(), "world".into()),
        ])),
        industry_map: Some(BTreeMap::from([
            ("goods".into(), "all".into()),
            ("services".into(), "all".into()),
        ])),
        ..base()
    };
    let fit = footprint(&spec)?;
    assert_eq!(fit.regions, ["world"]);
    assert_eq!(fit.industries, ["all"]);
    let a = &fit.accounts[0];
    close(&a.production, &[20.]);
    close(&a.direct, &[2.]);
    close(&a.consumption, &[22.]);
    close(&a.intensities, &[0.13333333333333333]);
    close(&a.multipliers, &[0.19047619047619047]);
    close(a.impact.as_slice(), &[1.485714285714286]);
    Ok(())
}

#[test]
fn reordered_periods_and_reverse_polar_switches() -> Result<()> {
    use FootprintFactor::*;
    let mut spec = FootprintSpec {
        current: Some(comparison()),
        ..base()
    };
    let fit = footprint(&spec)?;
    let Some(change) = &fit.accounts[0].change else {
        return Err(finstack_quant_core::Error::Validation(
            "missing attribution".into(),
        ));
    };
    assert_eq!(change.year, 2021);
    close(&change.change, &[7.994728013419603, 4.005271986580398]);
    close(
        &change.effects[0],
        &[6.304577042894799, -1.3045770428948003],
    );
    close(
        &change.effects[1],
        &[-2.350287562904384, 0.3256050802779776],
    );
    close(&change.effects[2], &[3.040438533429188, 1.9842439491972206]);
    close(&change.direct, &[1., 3.]);
    close(&change.residual, &[0., 0.]);
    spec.factors = Some(vec![Intensity, Technology, Mix, Destination, Level]);
    let fit = footprint(&spec)?;
    let Some(change) = &fit.accounts[0].change else {
        return Err(finstack_quant_core::Error::Validation(
            "missing split attribution".into(),
        ));
    };
    close(
        &change.totals,
        &[
            5.,
            -2.024682482626407,
            -0.01952012264666105,
            -0.0290574679870057,
            5.073260073260073,
        ],
    );
    close(&change.residual, &[0., 0.]);
    Ok(())
}

#[test]
fn rejects_inconsistent_flows_factors_and_units() {
    let mut duplicate = base();
    duplicate.satellites.push(duplicate.satellites[0].clone());
    assert!(footprint(&duplicate).is_err());
    let mut missing = base();
    missing.satellites[0].production.pop();
    assert!(footprint(&missing).is_err());
    for shock in [vec![vec![1.]], vec![vec![-71., 0.], vec![0., 0.]]] {
        assert!(
            footprint(&FootprintSpec {
                demand_shock: Some(shock),
                ..base()
            })
            .is_err()
        );
    }
    let mut period = comparison();
    period.satellites[0].unit = "kg".into();
    assert!(
        footprint(&FootprintSpec {
            current: Some(period),
            ..base()
        })
        .is_err()
    );
    assert!(
        footprint(&FootprintSpec {
            current: Some(comparison()),
            factors: Some(vec![FootprintFactor::Intensity; 3]),
            ..base()
        })
        .is_err()
    );
}

#[test]
fn combines_regions_with_industry_accounts_intact() -> Result<()> {
    let spec = FootprintSpec {
        region_map: Some(BTreeMap::from([("B".into(), "A".into())])),
        ..base()
    };
    let fit = footprint(&spec)?;
    assert_eq!(fit.regions, ["A"]);
    assert_eq!(fit.industries, ["goods", "services"]);
    let a = &fit.accounts[0];
    close(&a.consumption_by_use, &[22.]);
    close(&a.territorial, &[22.]);
    close(&a.embodied[0], &[10.]);
    close(&a.embodied[1], &[10.]);
    close(a.impact.as_slice(), &[1.4]);
    Ok(())
}

#[test]
fn preserves_direct_flows_when_expenditure_is_zero() -> Result<()> {
    let mut spec = base();
    spec.table.demand = vec![vec![75., 0.], vec![30., 0.]];
    let fit = footprint(&spec)?;
    let a = &fit.accounts[0];
    assert_eq!(a.direct_intensities[1], None);
    close(&a.consumption_by_use, &[21., 1.]);
    spec.current = Some(comparison());
    use FootprintFactor::*;
    spec.factors = Some(vec![Intensity, Technology, Mix, Destination, Level]);
    assert!(footprint(&spec).is_err());
    Ok(())
}

#[test]
fn inactive_production_must_not_carry_physical_flows() -> Result<()> {
    let mut spec = base();
    spec.table.transactions = vec![vec![20., 0.], vec![0., 0.]];
    spec.table.demand = vec![vec![70., 10.], vec![0., 0.]];
    spec.table.output = Some(vec![100., 0.]);
    spec.table.value_added = Some(vec![80., 0.]);
    assert!(footprint(&spec).is_err());
    let mut inactive = spec;
    inactive.satellites = vec![Satellite {
        name: "emissions".into(),
        unit: "t CO2".into(),
        production: vec![10., 0.],
        direct: vec![1., 1.],
    }];
    let fit = footprint(&inactive)?;
    close(&fit.accounts[0].intensities, &[0.1, 0.]);
    close(&fit.accounts[0].consumption, &[9.75, 2.25]);
    Ok(())
}

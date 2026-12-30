//! Regional aggregation tests preserve origin and destination order for interleaved
//! industry and use categories.
//! Independent two-region accounts from the regional reference note.
use finstack_quant_core::Result;
use finstack_quant_econ::{
    ExtractionMode, FinalUse, IoMetadata, IoSector, RegionExtraction, RegionalSpec, RegionalTable,
    regional,
};
use std::collections::BTreeMap;

fn case() -> RegionalSpec {
    RegionalSpec {
        table: RegionalTable {
            sectors: vec![
                IoSector {
                    region: "A".into(),
                    industry: "steel".into(),
                },
                IoSector {
                    region: "B".into(),
                    industry: "steel".into(),
                },
                IoSector {
                    region: "A".into(),
                    industry: "fuel".into(),
                },
            ],
            uses: vec![
                FinalUse {
                    region: "A".into(),
                    category: "home".into(),
                },
                FinalUse {
                    region: "B".into(),
                    category: "home".into(),
                },
                FinalUse {
                    region: "A".into(),
                    category: "state".into(),
                },
            ],
            transactions: vec![vec![12., 3., 0.], vec![12., 0., 8.], vec![0., 2., 8.]],
            demand: vec![vec![40., 3., 2.], vec![6., 20., 4.], vec![24., 2., 4.]],
            output: Some(vec![60., 50., 40.]),
            value_added: Some(vec![36., 45., 24.]),
            metadata: IoMetadata {
                region: "A and B".into(),
                year: 2025,
                unit: "million USD".into(),
                valuation: "basic prices".into(),
                source: "Illustrative accounts".into(),
                final_demand_label: "final use".into(),
                primary_input_label: "value added".into(),
            },
        },
        region_map: None,
        industry_map: None,
        extraction: None,
    }
}

fn close(x: f64, expected: f64) {
    assert!((x - expected).abs() <= 1e-11, "{x} vs {expected}");
}

#[test]
fn interleaved_industries_and_use_categories_retain_origin_destination_order() -> Result<()> {
    let fit = regional(&case())?;
    assert_eq!(fit.regions, ["A", "B"]);
    assert_eq!(fit.blocks.len(), 4);
    let domestic = &fit.blocks[0];
    assert_eq!(domestic.supplier_indices, [0, 2]);
    assert_eq!(domestic.purchaser_indices, [0, 2]);
    assert_eq!(domestic.use_indices, [0, 2]);
    assert_eq!(domestic.transactions, [vec![12., 0.], vec![0., 8.]]);
    assert_eq!(domestic.demand, [vec![40., 2.], vec![24., 4.]]);
    let ab = &fit.blocks[1];
    assert_eq!(ab.source, "A");
    assert_eq!(ab.destination, "B");
    assert_eq!(ab.transactions, [vec![3.], vec![2.]]);
    assert_eq!(ab.demand, [vec![3.], vec![2.]]);
    assert_eq!(fit.intermediate_trade, [vec![0., 5.], vec![20., 0.]]);
    assert_eq!(fit.final_trade, [vec![0., 5.], vec![10., 0.]]);
    assert_eq!(fit.trade, [vec![0., 10.], vec![30., 0.]]);
    assert_eq!(fit.exports, [10., 30.]);
    assert_eq!(fit.imports, [30., 10.]);
    Ok(())
}

#[test]
fn merge_both_axes_before_recomputing_the_global_coefficients() -> Result<()> {
    let mut spec = case();
    spec.table.output = None;
    spec.table.value_added = None;
    spec.industry_map = Some(BTreeMap::from([("fuel".into(), "steel".into())]));
    let industries = regional(&spec)?;
    assert_eq!(industries.accounts.sectors, ["A/steel", "B/steel"]);
    assert_eq!(
        industries.table.transactions,
        [vec![20., 5.], vec![20., 0.]]
    );
    assert_eq!(
        industries.table.demand,
        [vec![64., 5., 6.], vec![6., 20., 4.]]
    );
    assert_eq!(industries.accounts.output, [100., 50.]);
    assert_eq!(industries.accounts.value_added, [60., 45.]);
    close(industries.blocks[1].technical[0][0], 0.1);
    close(industries.blocks[1].allocation[0][0], 0.05);
    close(
        industries.blocks[1].leontief_inverse[0][0],
        0.1282051282051282,
    );
    close(
        industries.blocks[1].ghosh_inverse[0][0],
        0.06410256410256411,
    );
    spec.region_map = Some(BTreeMap::from([
        ("A".into(), "World".into()),
        ("B".into(), "World".into()),
    ]));
    let global = regional(&spec)?;
    assert_eq!(global.regions, ["World"]);
    assert_eq!(global.table.transactions, [vec![45.]]);
    assert_eq!(global.table.demand, [vec![95., 10.]]);
    assert_eq!(global.table.output, Some(vec![150.]));
    assert_eq!(global.table.value_added, Some(vec![105.]));
    assert_eq!(global.exports, [0.]);
    assert_eq!(global.imports, [0.]);
    close(global.accounts.technical[0][0], 0.3);
    close(global.accounts.leontief_inverse[0][0], 1.4285714285714286);
    spec.industry_map = None;
    let world = regional(&spec)?;
    assert_eq!(world.table.transactions, [vec![27., 8.], vec![2., 8.]]);
    assert_eq!(world.table.demand, [vec![69., 6.], vec![26., 4.]]);
    assert_eq!(world.accounts.value_added, [81., 24.]);
    Ok(())
}

#[test]
fn producer_extraction_attentuates_each_link_once() -> Result<()> {
    let mut spec = case();
    spec.extraction = Some(RegionExtraction {
        regions: vec!["A".into()],
        mode: ExtractionMode::Complete,
        share: 1.,
    });
    let complete = regional(&spec)?
        .accounts
        .extraction
        .expect("requested removal");
    close(complete.total_loss, 120.);
    close(complete.sector_loss[0], 60.);
    close(complete.sector_loss[1], 20.);
    close(complete.sector_loss[2], 40.);
    spec.industry_map = Some(BTreeMap::from([("fuel".into(), "steel".into())]));
    for (mode, a, b) in [
        (ExtractionMode::Partial, 56.4245810055866, 15.64245810055866),
        (
            ExtractionMode::Backward,
            12.35955056179775,
            11.23595505617978,
        ),
        (
            ExtractionMode::Forward,
            56.17977528089887,
            11.23595505617978,
        ),
    ] {
        spec.extraction = Some(RegionExtraction {
            regions: vec!["A".into()],
            mode,
            share: 0.5,
        });
        let result = regional(&spec)?
            .accounts
            .extraction
            .expect("requested removal");
        close(result.sector_loss[0], a);
        close(result.sector_loss[1], b);
    }
    Ok(())
}

#[test]
fn invalid_original_cells_cannot_be_hidden_by_merging() {
    let mut spec = case();
    spec.industry_map = Some(BTreeMap::from([("fuel".into(), "steel".into())]));
    spec.table.output = Some(vec![61., 50., 39.]);
    assert!(regional(&spec).is_err());
    let mut spec = case();
    spec.region_map = Some(BTreeMap::from([("unknown".into(), "B".into())]));
    assert!(regional(&spec).is_err());
    spec.region_map = Some(BTreeMap::from([("A".into(), " ".into())]));
    assert!(regional(&spec).is_err());
    spec.region_map = Some(BTreeMap::from([("A".into(), "B".into())]));
    spec.extraction = Some(RegionExtraction {
        regions: vec!["A".into()],
        mode: ExtractionMode::Complete,
        share: 1.,
    });
    assert!(regional(&spec).is_err());
    spec.extraction = Some(RegionExtraction {
        regions: vec!["B".into(), "B".into()],
        mode: ExtractionMode::Complete,
        share: 1.,
    });
    assert!(regional(&spec).is_err());
}

#[test]
fn a_producing_region_can_have_no_final_use_columns() -> Result<()> {
    let mut spec = case();
    spec.table.uses[1] = FinalUse {
        region: "A".into(),
        category: "investment".into(),
    };
    let fit = regional(&spec)?;
    assert!(fit.blocks[1].use_indices.is_empty());
    assert_eq!(fit.blocks[1].demand, [Vec::<f64>::new(), Vec::new()]);
    assert_eq!(fit.final_trade, [vec![0., 0.], vec![30., 0.]]);
    assert_eq!(fit.exports, [5., 50.]);
    Ok(())
}

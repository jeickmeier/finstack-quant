//! Value chain checks distinguish onward sales from imported content and follow goods that
//! return to their region of origin.
//! Frozen equation (36) and independently tagged production paths in reference/value_chain.md.

use finstack_quant_core::{Error, Result};
use finstack_quant_econ::{
    FinalUse, IoMetadata, IoSector, RegionalTable, ValueChainSpec, value_chain,
};

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() <= 1e-11, "{actual} vs {expected}");
}

fn terms(actual: &[f64; 9], expected: [f64; 9]) {
    for (&a, b) in actual.iter().zip(expected) {
        close(a, b);
    }
}

fn example(
    exporter: &str,
    sectors: &[(&str, &str)],
    uses: &[(&str, &str)],
    transactions: Vec<Vec<f64>>,
    demand: Vec<Vec<f64>>,
) -> ValueChainSpec {
    ValueChainSpec {
        exporter: exporter.into(),
        table: RegionalTable {
            sectors: sectors
                .iter()
                .map(|&(region, industry)| IoSector {
                    region: region.into(),
                    industry: industry.into(),
                })
                .collect(),
            uses: uses
                .iter()
                .map(|&(region, category)| FinalUse {
                    region: region.into(),
                    category: category.into(),
                })
                .collect(),
            transactions,
            demand,
            output: None,
            value_added: None,
            metadata: IoMetadata {
                region: "World".into(),
                year: 2025,
                unit: "million USD".into(),
                valuation: "basic prices".into(),
                source: "Independent KWW example".into(),
                final_demand_label: "Final sales".into(),
                primary_input_label: "Value added".into(),
            },
        },
    }
}

fn chain(exporter: &str) -> ValueChainSpec {
    example(
        exporter,
        &[("A", "Parts"), ("B", "Assembly"), ("C", "Services")],
        &[("A", "Final"), ("B", "Final"), ("C", "Final")],
        vec![vec![0., 4., 0.], vec![0.; 3], vec![0.; 3]],
        vec![vec![0.; 3], vec![0., 0., 10.], vec![0., 0., 2.]],
    )
}

#[test]
fn onward_component_sales_and_imported_content_have_distinct_exporters() -> Result<()> {
    let a = value_chain(&chain("A"))?;
    close(a.gross_exports, 4.);
    close(a.world_exports, 14.);
    close(a.vs, 0.);
    close(a.vs1, 4.);
    close(a.vs1_share.expect("positive exports"), 1.);
    close(a.participation.expect("positive exports"), 1.);
    terms(&a.terms, [0., 0., 4., 0., 0., 0., 0., 0., 0.]);
    let b = value_chain(&chain("B"))?;
    close(b.gross_exports, 10.);
    close(b.world_exports, 14.);
    close(b.vs, 4.);
    close(b.vs1, 0.);
    close(b.vs_share.expect("positive exports"), 0.4);
    close(b.dc_share.expect("positive exports"), 0.6);
    close(b.domestic_content, 6.);
    close(b.vax_ratio.expect("positive exports"), 0.6);
    terms(&b.terms, [6., 0., 0., 0., 0., 0., 4., 0., 0.]);
    let c = value_chain(&chain("C"))?;
    close(c.world_exports, 14.);
    close(c.gross_exports, 0.);
    assert_eq!(c.vax_ratio, None);
    Ok(())
}

#[test]
fn returned_in_final_imports_is_distinct_from_pure_double_counting() -> Result<()> {
    let mut spec = example(
        "A",
        &[("A", "Goods"), ("B", "Goods")],
        &[("A", "Use"), ("B", "Use")],
        vec![vec![50., 50.], vec![0., 0.]],
        vec![vec![30., 20.], vec![50., 0.]],
    );
    spec.table.output = Some(vec![150., 50.]);
    spec.table.value_added = Some(vec![100., 0.]);
    let a = value_chain(&spec)?;
    terms(&a.terms, [20., 0., 0., 50., 0., 0., 0., 0., 0.]);
    close(a.rdv, 50.);
    close(a.pdc, 0.);
    close(a.vs1, 50.);
    spec.exporter = "B".into();
    let b = value_chain(&spec)?;
    terms(&b.terms, [0., 0., 0., 0., 0., 0., 50., 0., 0.]);
    close(b.vs_share.expect("positive exports"), 1.);
    Ok(())
}

#[test]
fn interleaved_industries_and_multiple_uses_match_all_nine_terms() -> Result<()> {
    let spec = example(
        "A",
        &[
            ("A", "Parts"),
            ("B", "Assembly"),
            ("A", "Services"),
            ("C", "Ore"),
        ],
        &[
            ("C", "Final"),
            ("A", "Household"),
            ("B", "Final"),
            ("A", "Capital"),
        ],
        vec![
            vec![2., 3., 1., 2.],
            vec![4., 1., 2., 1.],
            vec![1., 2., 2., 1.],
            vec![2., 1., 1., 3.],
        ],
        vec![
            vec![1., 8., 2., 3.],
            vec![2., 2., 13., 1.],
            vec![2., 6., 4., 2.],
            vec![9., 3., 2., 1.],
        ],
    );
    let fit = value_chain(&spec)?;
    close(fit.gross_exports, 17.);
    close(fit.world_exports, 39.);
    close(fit.vs, 3.5047824229704885);
    close(fit.vs1, 3.2401488277646737);
    close(fit.domestic_content, 13.495217577029509);
    close(
        fit.participation.expect("positive exports"),
        0.3967606618079507,
    );
    close(fit.vax_ratio.expect("positive exports"), 0.6547278161306309);
    close(fit.dva, 11.130372874220726);
    close(fit.rdv, 1.741493421043896);
    close(fit.fva, 2.618467532797598);
    close(fit.pdc, 1.509666171937778);
    terms(
        &fit.terms,
        [
            7.27598759355905,
            3.27084919735775,
            0.5835360833039268,
            1.0058379609853338,
            0.7356554600585619,
            0.6233512817648877,
            1.7240124064409488,
            0.8944551263566491,
            0.8863148901728908,
        ],
    );
    assert_eq!(fit.by_sector.len(), 2);
    let p = &fit.by_sector[0];
    assert_eq!(p.industry, "Parts");
    close(p.gross_exports, 8.);
    close(p.vs, 2.100031573277864);
    close(p.vs1, 1.899983395101177);
    terms(
        &p.terms,
        [
            2.250132270978498,
            1.909477624092647,
            0.3437253029290376,
            0.5967721656300805,
            0.4263550319129118,
            0.3735060311789611,
            0.7875118399791989,
            0.6581941062562988,
            0.6543256270423661,
        ],
    );
    let s = &fit.by_sector[1];
    assert_eq!(s.industry, "Services");
    close(s.gross_exports, 9.);
    close(s.vs, 1.404750849692625);
    close(s.vs1, 1.340165432663497);
    terms(
        &s.terms,
        [
            5.025855322580552,
            1.361371573265103,
            0.2398107803748893,
            0.4090657953552534,
            0.3093004281456501,
            0.2498452505859267,
            0.9365005664617498,
            0.2362610201003502,
            0.2319892631305247,
        ],
    );
    Ok(())
}

#[test]
fn domestic_supplier_contributes_through_the_exporting_industry() -> Result<()> {
    let spec = example(
        "A",
        &[("A", "Local"), ("B", "Goods"), ("A", "Exporter")],
        &[("B", "Use")],
        vec![vec![0., 0., 4.], vec![0.; 3], vec![0.; 3]],
        vec![vec![0.], vec![3.], vec![10.]],
    );
    let fit = value_chain(&spec)?;
    terms(&fit.by_sector[0].terms, [0.; 9]);
    terms(
        &fit.by_sector[1].terms,
        [10., 0., 0., 0., 0., 0., 0., 0., 0.],
    );
    Ok(())
}

#[test]
fn closed_economy_retains_inactive_sector_and_undefined_ratios() -> Result<()> {
    let spec = example(
        "A",
        &[("A", "Closed"), ("A", "Idle")],
        &[("A", "Use")],
        vec![vec![2., 0.], vec![0., 0.]],
        vec![vec![8.], vec![0.]],
    );
    let fit = value_chain(&spec)?;
    assert_eq!(fit.by_sector.len(), 2);
    terms(&fit.terms, [0.; 9]);
    close(fit.world_exports, 0.);
    assert_eq!(fit.vs_share, None);
    assert_eq!(fit.vs1_share, None);
    assert_eq!(fit.dc_share, None);
    assert_eq!(fit.participation, None);
    assert_eq!(fit.vax_ratio, None);
    Ok(())
}

#[test]
fn reject_unknown_exporter_inconsistent_margins_and_missing_destination() {
    assert!(matches!(
        value_chain(&chain("Missing")),
        Err(Error::Validation(_))
    ));
    let mut wrong = chain("A");
    wrong.table.value_added = Some(vec![4., 7., 2.]);
    assert!(matches!(value_chain(&wrong), Err(Error::Validation(_))));
    let mut target = chain("A");
    target.table.uses[2].region = "Elsewhere".into();
    assert!(matches!(value_chain(&target), Err(Error::Validation(_))));
}

#[test]
fn two_way_intermediates_repeat_both_domestic_and_foreign_content() -> Result<()> {
    let spec = example(
        "A",
        &[("A", "Goods"), ("B", "Goods")],
        &[("A", "Final"), ("B", "Final")],
        vec![vec![0., 2.], vec![2., 0.]],
        vec![vec![8., 0.], vec![0., 8.]],
    );
    let fit = value_chain(&spec)?;
    terms(
        &fit.terms,
        [
            0.,
            1.3333333333333333,
            0.,
            0.,
            0.26666666666666666,
            0.06666666666666667,
            0.,
            0.26666666666666666,
            0.06666666666666667,
        ],
    );
    close(fit.gross_exports, 2.);
    close(fit.world_exports, 4.);
    close(fit.vs, 0.3333333333333333);
    close(fit.pdc, 0.13333333333333333);
    Ok(())
}

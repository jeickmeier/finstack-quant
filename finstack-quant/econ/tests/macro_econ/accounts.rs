//! From the two-region CSV to final sales, emissions and competitive real output.
//! Independent targets and units in tests/reference/2026-12-29-production.md.
use finstack_quant_core::Result;
use finstack_quant_econ::{
    FinalUse, FootprintSpec, IncidenceSpec, IoFormat, IoLayout, IoMetadata, IoReadSpec, IoSector,
    NetworkSpec, RegionalSpec, Satellite, footprint, incidence, network_equilibrium, read_io,
    regional,
};

fn request() -> IoReadSpec {
    IoReadSpec {
        bytes: b"20,5,70,5\n20,0,10,20\n".to_vec(),
        sha256: Some("ef76a79f7d8ff3cd7f053a92ec0438e38f78a5a02e837e0e9846fa042b1d7c25".into()),
        format: IoFormat::Csv,
        member: None,
        sheet: None,
        zero_non_numeric: false,
        layout: IoLayout::Generic,
        sectors: [("A", "goods"), ("B", "services")]
            .map(|(region, industry)| IoSector {
                region: region.into(),
                industry: industry.into(),
            })
            .into(),
        uses: ["A", "B"]
            .map(|region| FinalUse {
                region: region.into(),
                category: "households".into(),
            })
            .into(),
        metadata: IoMetadata {
            region: "A and B".into(),
            year: 2020,
            unit: "million CAD".into(),
            valuation: "basic prices".into(),
            source: "Two-region synthetic example".into(),
            final_demand_label: "Final sales".into(),
            primary_input_label: "Value added".into(),
        },
    }
}

#[test]
fn reported_flows_reach_demand_environment_and_productivity_without_reordering() -> Result<()> {
    let source = read_io(&request())?;
    assert_eq!(source.national.sectors, ["A/goods", "B/services"]);
    assert_eq!(source.national.output, Some(vec![100., 50.]));
    assert_eq!(source.national.value_added, Some(vec![60., 45.]));
    let trade = regional(&RegionalSpec {
        table: source.table,
        region_map: None,
        industry_map: None,
        extraction: None,
    })?;
    assert_eq!(trade.exports, [10., 30.]);
    let flows = footprint(&FootprintSpec {
        table: trade.table,
        satellites: vec![Satellite {
            name: "emissions".into(),
            unit: "t CO2".into(),
            production: vec![10., 10.],
            direct: vec![1., 1.],
        }],
        demand_shock: Some(vec![vec![7.8, 0.], vec![0., 0.]]),
        region_map: None,
        industry_map: None,
        current: None,
        factors: None,
    })?;
    let emissions = &flows.accounts[0];
    assert!((emissions.consumption_total - 22.).abs() < 1e-12);
    assert!(emissions.impact.is_some_and(|x| (x - 1.4).abs() < 1e-12));
    let network = NetworkSpec {
        table: source.national,
        productivity: Some(vec![0.09531017980432493, 0.]),
        ..Default::default()
    };
    let prices = network_equilibrium(&network)?;
    assert!((prices.real_gdp - 114.97698178886147).abs() < 1e-8);
    assert!((prices.prices[0] - 0.8849779600251736).abs() < 1e-10);
    assert!((prices.prices[1] - 0.9878550981110708).abs() < 1e-10);
    let effect = incidence(&IncidenceSpec {
        network,
        scales: vec![0., 1.],
        full: false,
        step: 0.001,
    })?;
    assert!((effect.exact - 0.09077159981364279).abs() < 1e-10);
    assert!((effect.linear - 0.09077159981364279).abs() < 1e-10);
    assert!(effect.output_gap.abs() < 1e-10);
    Ok(())
}

#[test]
fn regional_pairs_are_unique_even_when_names_contain_separators() -> Result<()> {
    let mut table = read_io(&request())?.table;
    table.sectors[0].industry = "power/oil~gas".into();
    assert_eq!(
        table.national()?.sectors,
        ["A/power~1oil~0gas", "B/services"]
    );
    table.sectors[1] = table.sectors[0].clone();
    assert!(table.national().is_err());
    Ok(())
}

#[test]
fn no_aggregation_can_hide_unbalanced_accounts_or_ambiguous_destinations() -> Result<()> {
    let table = read_io(&request())?.table;
    let mut spec = RegionalSpec {
        table: table.clone(),
        region_map: Some([("A".into(), "B".into())].into()),
        industry_map: Some([("goods".into(), "services".into())].into()),
        extraction: None,
    };
    spec.table.output = Some(vec![101., 49.]);
    assert!(regional(&spec).is_err());
    spec.table = table.clone();
    spec.table.value_added = Some(vec![61., 44.]);
    assert!(regional(&spec).is_err());
    spec.table = table.clone();
    spec.table.uses[0].region = "unknown".into();
    assert!(regional(&spec).is_err());
    spec.table.uses[0] = table.uses[1].clone();
    assert!(regional(&spec).is_err());
    Ok(())
}

#[test]
fn independent_margins_reveal_rounding_on_either_axis() -> Result<()> {
    // The source reports final sales one 2^-32 above three and value added
    // one 2^-32 below it. Both residuals are exactly representable.
    let result = read_io(&IoReadSpec {
        bytes: b",USA_A,USA_HFCE,OUT\nUSA_A,1,3.00000000023283064365386962890625,4\nVA,2.99999999976716935634613037109375,0,3\n".to_vec(),
        layout: IoLayout::OecdIcio { release: 2023, merge_subdivisions: false },
        sha256: None,
        sectors: vec![],
        uses: vec![],
        ..request()
    })?;
    assert_eq!(result.sales_rounding, [-2.3283064365386963e-10]);
    assert_eq!(result.purchase_rounding, [2.3283064365386963e-10]);
    Ok(())
}

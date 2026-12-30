//! OECD and WIOD import tests follow producer and purchaser labels through vintage
//! selection, regional aggregation and accounting checks.
//! Synthetic independently balanced tables, controls and provenance in reference/providers.md.

use finstack_quant_core::Error;
use finstack_quant_econ::{
    IoCatalogueSpec, IoFile, IoFormat, IoLayout, IoMetadata, IoProvider, IoReadSpec, io_catalogue,
    read_io,
};

fn request(text: &str, layout: IoLayout, year: i32) -> IoReadSpec {
    IoReadSpec {
        bytes: text.as_bytes().to_vec(),
        sha256: None,
        format: IoFormat::Csv,
        member: None,
        sheet: None,
        zero_non_numeric: false,
        layout,
        sectors: vec![],
        uses: vec![],
        metadata: IoMetadata {
            region: "World".into(),
            year,
            unit: "million USD".into(),
            valuation: "basic".into(),
            source: "Synthetic".into(),
            final_demand_label: "Final sales".into(),
            primary_input_label: "Primary inputs".into(),
        },
    }
}

const ICIO: &str = ",CN1_A,CN2_A,MX1_B,MX2_B,CN1_HFCE,CN2_HFCE,MX1_HFCE,MX2_HFCE,OUT\n\
MX1_B,5,5,0,0,2,3,5,5,25\n\
CN1_A,5,5,2,1,20,20,2,1,56\n\
MX2_B,5,5,0,0,2,3,5,5,25\n\
CN2_A,5,5,1,1,15,15,1,1,44\n\
VALU,36,24,22,23,0,0,0,0,105\n\
OUT,56,44,25,25,39,41,13,12,150\n";

#[test]
fn oecd_purchaser_order_and_subdivision_mapping_apply_to_all_axes() {
    for release in [2016, 2018, 2021, 2023] {
        let mut spec = request(
            ICIO,
            IoLayout::OecdIcio {
                release,
                merge_subdivisions: false,
            },
            2010,
        );
        let raw = read_io(&spec).unwrap();
        assert_eq!(raw.national.sectors, ["CN1/A", "CN2/A", "MX1/B", "MX2/B"]);
        assert_eq!(raw.table.transactions[0], [5., 5., 2., 1.]);
        assert_eq!(raw.national.final_demand, [43., 32., 15., 15.]);
        assert_eq!(raw.table.output.as_deref(), Some(&[56., 44., 25., 25.][..]));
        spec.layout = IoLayout::OecdIcio {
            release,
            merge_subdivisions: true,
        };
        let merged = read_io(&spec).unwrap();
        assert_eq!(merged.national.sectors, ["CHN/A", "MEX/B"]);
        assert_eq!(merged.table.transactions, [vec![20., 5.], vec![20., 0.]]);
        assert_eq!(merged.table.demand, [vec![70., 5.], vec![10., 20.]]);
        assert_eq!(merged.table.uses[0].region, "CHN");
        assert_eq!(merged.table.uses[1].region, "MEX");
        assert_eq!(merged.table.value_added.as_deref(), Some(&[60., 45.][..]));
        assert_eq!(merged.national.final_demand, [75., 30.]);
    }
}

#[test]
fn destination_may_already_use_the_combined_region() {
    let spec = request(
        ",CN1_A,CN2_A,CHN_HFCE,OUT\nCN1_A,1,0,4,5\nCN2_A,0,2,3,5\nVA,4,3,0,7\n",
        IoLayout::OecdIcio {
            release: 2023,
            merge_subdivisions: true,
        },
        2020,
    );
    let fit = read_io(&spec).unwrap();
    assert_eq!(fit.national.sectors, ["CHN/A"]);
    assert_eq!(fit.table.transactions, [vec![3.]]);
    assert_eq!(fit.table.demand, [vec![7.]]);
}

#[test]
fn wiod_ordinal_header_recovers_codes_and_normalizes_rom_on_both_axes() {
    let text = "WIOT for 2011,,,,ROU,USA,ROM,USA,TOT\n\
,,,,1,1,37,37,GO\n\
AtB,Farming,USA,1,20,0,10,20,50\n\
AtB,Farming,ROM,1,20,5,70,5,100\n\
VA,Value added,,,60,45,0,0,105\n\
GO,Gross output,,,100,50,80,25,150\n";
    let mut spec = request(text, IoLayout::Wiod2013, 2011);
    let fit = read_io(&spec).unwrap();
    assert_eq!(fit.national.sectors, ["ROU/AtB", "USA/AtB"]);
    assert_eq!(fit.table.transactions, [vec![20., 5.], vec![20., 0.]]);
    assert_eq!(fit.table.uses[0].region, "ROU");
    assert_eq!(fit.table.uses[0].category, "37");
    assert_eq!(fit.table.demand, [vec![70., 5.], vec![10., 20.]]);
    spec.metadata.year = 2010;
    assert!(matches!(read_io(&spec), Err(Error::Validation(_))));
}

#[test]
fn invalid_producer_axes_and_dates_do_not_silently_drop_cells() {
    let mut spec = request(
        ICIO,
        IoLayout::OecdIcio {
            release: 2021,
            merge_subdivisions: true,
        },
        2019,
    );
    assert!(matches!(read_io(&spec), Err(Error::Validation(_))));
    spec.metadata.year = 2018;
    spec.bytes = b",USA_A,USA_A,USA_HFCE\nUSA_A,1,2,3\n".to_vec();
    assert!(matches!(read_io(&spec), Err(Error::Validation(_))));
    spec.bytes = b",USA_A,USA_HFCE\nUSA_B,1,2\n".to_vec();
    assert!(matches!(read_io(&spec), Err(Error::Validation(_))));
    spec.bytes = b",USA_A,USA_HFCE\nUSA_A,1,missing\n".to_vec();
    assert!(matches!(read_io(&spec), Err(Error::Validation(_))));
}

fn catalogue() -> IoCatalogueSpec {
    IoCatalogueSpec {
        provider: Some(IoProvider::OecdIcio),
        release: Some("2023".into()),
        year: Some(2020),
        files: vec![],
        cache: vec![],
        replace: false,
    }
}

#[test]
fn release_filter_keeps_product_and_industry_systems_separate() {
    let mut spec = catalogue();
    let fit = io_catalogue(&spec).unwrap();
    assert_eq!(fit.releases.len(), 1);
    assert_eq!(fit.releases[0].first_year, 1995);
    assert_eq!(fit.releases[0].last_year, 2020);
    spec.year = Some(2022);
    assert!(matches!(io_catalogue(&spec), Err(Error::Validation(_))));
    spec.provider = None;
    spec.release = Some("3.8.2".into());
    let exio = io_catalogue(&spec).unwrap();
    assert_eq!(exio.releases.len(), 2);
    assert_eq!(exio.releases[0].provider, IoProvider::ExiobasePxp);
    assert_eq!(exio.releases[1].provider, IoProvider::ExiobaseIxi);
    spec.release = Some("057".into());
    let gloria = io_catalogue(&spec).unwrap();
    assert_eq!(gloria.releases[0].provider, IoProvider::Gloria);
}

#[test]
fn manifest_verifies_before_reuse_and_requires_explicit_replacement() {
    let mut spec = catalogue();
    spec.files.push(IoFile {
        name: "control.csv".into(),
        bytes: b"abc".to_vec(),
        sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
        source: "synthetic".into(),
        licence: "CC0".into(),
    });
    let first = io_catalogue(&spec).unwrap();
    assert!(first.reused.is_empty());
    assert_eq!(first.manifest[0].size, 3);
    spec.cache = first.manifest;
    let second = io_catalogue(&spec).unwrap();
    assert_eq!(second.reused, ["control.csv"]);
    spec.files[0].bytes = b"hello".to_vec();
    assert!(matches!(io_catalogue(&spec), Err(Error::Validation(_))));
    spec.files[0].sha256 =
        "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824".into();
    assert!(matches!(io_catalogue(&spec), Err(Error::Validation(_))));
    spec.replace = true;
    let replaced = io_catalogue(&spec).unwrap();
    assert_eq!(replaced.manifest.len(), 1);
    assert_eq!(replaced.manifest[0].size, 5);
    assert!(replaced.reused.is_empty());
    spec.files[0].name = "../control.csv".into();
    assert!(matches!(io_catalogue(&spec), Err(Error::Validation(_))));
}

#[test]
fn unbalanced_aliases_cannot_cancel_when_collapsed() {
    let spec = request(
        ",CN1_A,CN2_A,CHN_HFCE,OUT\nCN1_A,1,0,4,6\nCN2_A,0,2,3,4\nVA,4,3,0,7\n",
        IoLayout::OecdIcio {
            release: 2023,
            merge_subdivisions: true,
        },
        2020,
    );
    assert!(matches!(read_io(&spec), Err(Error::Validation(_))));
}

#[test]
fn product_taxes_enter_the_primary_input_margin_once() {
    let spec = request(
        ",USA_A,USA_HFCE,OUT\nUSA_A,1,3,4\nTAXSUB,0.5,0,0.5\nVALU,2.5,0,2.5\nOUT,4,3,4\n",
        IoLayout::OecdIcio {
            release: 2016,
            merge_subdivisions: false,
        },
        2010,
    );
    let fit = read_io(&spec).unwrap();
    assert_eq!(fit.table.value_added.as_deref(), Some(&[3.][..]));
}

#[test]
fn oecd_net_subsidy_and_totals_are_separate_from_sales() {
    let spec = request(
        ",USA_D01,USA_HFCE,TOTAL,OUT\nUSA_D01,2,3,5,5\nTLS,-0.25,0,0,0\nVA,3.25,0,0,0\nTOTAL,5,3,8,5\nOUT,5,3,8,5\n",
        IoLayout::OecdIcio {
            release: 2023,
            merge_subdivisions: false,
        },
        2020,
    );
    let fit = read_io(&spec).unwrap();
    assert_eq!(fit.table.value_added.as_deref(), Some(&[3.][..]));
    assert_eq!(fit.national.final_demand, [3.]);
}

#[test]
fn wiod_stacked_headers_and_multiple_factor_rows_exclude_summary_codes() {
    let text = "2010,,,,,,\n,,,,AtB,CONS,TOTAL\n,,,,Farming,Households,TOTAL\n,,,,ROM,ROU,TOTAL\n,,,,c1,c37,TOTAL\nAtB,Farming,ROU,c1,1,4,5\n,Intermediate,,,0,0,0\n,Subtotal,,r60,1,0,1\n,Taxes,,r61,0.25,0,0.25\n,Primary,,r64,3.75,0,3.75\n,Subtotal,,r69,5,0,5\n";
    let spec = request(text, IoLayout::Wiod2013, 2010);
    let fit = read_io(&spec).unwrap();
    assert_eq!(fit.national.sectors, ["ROU/AtB"]);
    assert_eq!(fit.table.uses[0].category, "c37");
    assert_eq!(fit.table.value_added.as_deref(), Some(&[4.][..]));
    assert_eq!(fit.table.output.as_deref(), Some(&[5.][..]));
}

fn oecd(text: &str) -> IoReadSpec {
    request(
        text,
        IoLayout::OecdIcio {
            release: 2023,
            merge_subdivisions: true,
        },
        2020,
    )
}

#[test]
fn oecd_unknown_purchasers_are_not_final_demand_and_unheaded_amounts_fail() {
    for text in [
        ",USA_A,USA_B,USA_HFCE,OUT\nUSA_A,10,30,60,100\nVA,90,0,0,90\n",
        ",USA_A,USA_HFCE\nUSA_A,1,2,900\n",
        ",USA_A,USA_HFCE\nUSA_A,1,2\nVA,2,0,900\n",
        ",USA_A,USA_HFCE,USA_INVESTMENT_UNKNOWN\nUSA_A,1,2,3\n",
    ] {
        assert!(matches!(read_io(&oecd(text)), Err(Error::Validation(_))));
    }
    let fit = read_io(&oecd(",USA_A,USA_HFCE\nUSA_A,1,2,,\n")).unwrap();
    assert_eq!(fit.table.output.as_deref(), Some(&[3.][..]));
}

#[test]
fn oecd_recognizes_vintage_use_codes_including_reversed_three_letter_labels() {
    let spec = request(
        ",USA_A,HFCE_USA,NPISH_USA,NPS_USA,GGFC_USA,GFCF_USA,INVNT_USA,INV_USA,DIRP_USA,DPABR_USA,FD_USA,P33_USA,DISC_USA\nUSA_A,5,1,1,1,1,1,1,1,1,1,1,1,1\n",
        IoLayout::OecdIcio {
            release: 2016,
            merge_subdivisions: false,
        },
        2010,
    );
    let fit = read_io(&spec).unwrap();
    assert_eq!(fit.table.uses.len(), 12);
    assert_eq!(fit.table.uses[6].region, "USA");
    assert_eq!(fit.table.uses[6].category, "INV");
    assert_eq!(fit.national.final_demand, [12.]);
    assert_eq!(fit.table.output.as_deref(), Some(&[17.][..]));
}

#[test]
fn oecd_checks_reported_bottom_margin_even_when_output_column_also_exists() {
    for text in [
        ",USA_A,USA_HFCE\nUSA_A,1,3\nOUT,99,3\n",
        ",USA_A,USA_HFCE,OUT\nUSA_A,1,3,4\nOUT,99,3,4\n",
        ",USA_A,USA_HFCE,OUT\nUSA_A,1,3,99\nOUT,4,3,4\n",
        ",USA_A,USA_HFCE,OUT\nUSA_A,1,3,4\nOUT,invalid,3,4\n",
    ] {
        assert!(matches!(read_io(&oecd(text)), Err(Error::Validation(_))));
    }
    let fit = read_io(&oecd(",USA_A,USA_HFCE\nUSA_A,1,3\nOUT,4,3\n")).unwrap();
    assert_eq!(fit.table.output.as_deref(), Some(&[4.][..]));
}

#[test]
fn oecd_tax_rows_need_unambiguous_primary_inputs() {
    for text in [
        ",USA_A,USA_HFCE\nUSA_A,1,3\nTAXSUB,invalid,0\n",
        ",USA_A,USA_HFCE\nUSA_A,1,3\nTAXSUB,0.5,0\n",
        ",USA_A,USA_HFCE\nUSA_A,1,3\nVA,3,0\nTAXSUB,invalid,0\n",
        ",USA_A,USA_HFCE\nUSA_A,1,3\nVA+TAXSUB,2.5,0\nTAXSUB,0.5,0\n",
    ] {
        assert!(matches!(read_io(&oecd(text)), Err(Error::Validation(_))));
    }
    let combined = read_io(&oecd(",USA_A,USA_HFCE\nUSA_A,1,3\nVA+TAXSUB,3,0\n")).unwrap();
    assert_eq!(combined.table.value_added.as_deref(), Some(&[3.][..]));
}

#[test]
fn parent_production_and_child_production_cannot_duplicate_an_industry() {
    for text in [
        ",CHN_A,CN1_A,CHN_HFCE\nCHN_A,1,0,4\nCN1_A,0,1,4\n",
        ",MEX_A,MX2_A,MEX_HFCE\nMEX_A,1,0,4\nMX2_A,0,1,4\n",
    ] {
        assert!(matches!(read_io(&oecd(text)), Err(Error::Validation(_))));
    }
}

#[test]
fn wiod_rejects_out_of_vintage_header_year_and_unheaded_cells() {
    for text in [
        "WIOT for 2012,,,,USA,USA\n,,,,c1,c37\nAtB,Farming,USA,c1,1,4\n",
        "WIOT for 2011,,,,USA,USA\n,,,,c1,c37\nAtB,Farming,USA,c1,1,4,900\n",
        "WIOT for 2011,,,,USA,USA,\n,,,,c1,c37,\nAtB,Farming,USA,c1,1,4,900\n",
    ] {
        assert!(matches!(
            read_io(&request(text, IoLayout::Wiod2013, 2011)),
            Err(Error::Validation(_))
        ));
    }
}

#[test]
fn inspect_preserves_both_output_reports_and_signed_flows_for_repair() {
    let spec = request(
        ",USA_A,USA_INVNT,OUT\nUSA_A,4,-1,5\nVA,1,0,0\nOUT,6,0,0\n",
        IoLayout::OecdIcio {
            release: 2023,
            merge_subdivisions: false,
        },
        2020,
    );
    let fit = finstack_quant_econ::inspect_io(&spec).unwrap();
    assert_eq!(fit.table.demand, [[-1.]]);
    assert_eq!(fit.table.output.unwrap(), [5.]);
    assert_eq!(fit.purchase_output.unwrap(), [6.]);
    assert_eq!(fit.sales_rounding, [2.]);
    assert_eq!(fit.purchase_rounding, [1.]);
    assert!(read_io(&spec).is_err());
}

#[test]
fn inactive_parent_keys_and_disaggregated_taxes_preserve_sales_and_uses() {
    let text = ",CHN_A,CN1_A,CHN_HFCE,TOTAL\nCHN_A,0,0,0,0\nCN1_A,0,2,3,5\nCHN_TAXSUB,0,0.5,0,0\nVALU,0,2.5,0,0\nOUTPUT,0,5,0,0\n";
    for release in [2018, 2021] {
        let spec = request(
            text,
            IoLayout::OecdIcio {
                release,
                merge_subdivisions: true,
            },
            2010,
        );
        let fit = read_io(&spec).unwrap();
        assert_eq!(fit.national.sectors, ["CHN/A"]);
        assert_eq!(fit.table.transactions, [[2.]]);
        assert_eq!(fit.table.value_added.unwrap(), [3.]);
    }
}

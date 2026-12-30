//! Input-output reader checks align labelled rectangular tables and select archive members
//! before validating margins.
//! Independent two-economy fixtures and negative format cases in golden/io_reader.md.
use finstack_quant_econ::{
    FinalUse, IoFormat, IoLayout, IoMetadata, IoReadSpec, IoSector, IoSheet, read_io,
};

const XLS: &[u8] = include_bytes!("../golden/io_reader.xls");
const XLSX: &[u8] = include_bytes!("../golden/io_reader.xlsx");
const ZIP: &[u8] = include_bytes!("../golden/io_reader.zip");
const CSV: &[u8] = b"20,5,70,5\n20,0,10,20\n";

fn spec(format: IoFormat, bytes: &[u8]) -> IoReadSpec {
    IoReadSpec {
        bytes: bytes.to_vec(),
        sha256: None,
        member: None,
        format,
        sheet: None,
        zero_non_numeric: false,
        layout: IoLayout::Generic,
        sectors: ["A", "B"]
            .map(|region| IoSector {
                region: region.into(),
                industry: "s".into(),
            })
            .to_vec(),
        uses: ["A", "B"]
            .map(|region| FinalUse {
                region: region.into(),
                category: "f".into(),
            })
            .to_vec(),
        metadata: IoMetadata {
            region: "A+B".into(),
            year: 2020,
            unit: "USD".into(),
            valuation: "basic".into(),
            source: "control".into(),
            final_demand_label: "f".into(),
            primary_input_label: "v".into(),
        },
    }
}

fn check(input: &IoReadSpec) {
    let result = read_io(input).unwrap();
    assert_eq!(result.table.transactions, [vec![20., 5.], vec![20., 0.]]);
    assert_eq!(result.table.demand, [vec![70., 5.], vec![10., 20.]]);
    assert_eq!(result.table.output.unwrap(), [100., 50.]);
    assert_eq!(result.table.value_added.unwrap(), [60., 45.]);
    assert_eq!(result.national.final_demand, [75., 30.]);
    assert_eq!(result.purchase_rounding, [0., 0.]);
    assert_eq!(result.sales_rounding, [0., 0.]);
    assert!(result.replacements.is_empty());
}

#[test]
fn labelled_rectangles_match_independent_margins() {
    let mut csv = spec(IoFormat::Csv, CSV);
    csv.sha256 = Some("ef76a79f7d8ff3cd7f053a92ec0438e38f78a5a02e837e0e9846fa042b1d7c25".into());
    check(&csv);
    check(&spec(
        IoFormat::Csv,
        b"\xef\xbb\xbf\"20\",5,70,5\r\n20,0,10,20\r\n",
    ));
    check(&spec(IoFormat::Tsv, b"20\t5\t70\t5\n20\t0\t10\t20\n"));
    check(&spec(IoFormat::Text, b"20 5 70 5\n20   0  10 20"));
    csv.sha256 = Some("0".repeat(64));
    assert!(read_io(&csv).is_err());
}

#[test]
fn zip_chooses_explicit_member_or_unique_reference_year() {
    let mut input = spec(IoFormat::Csv, ZIP);
    input.sha256 = Some("394d9294a648c0dbc7ad12b7633ba2f8788e7e62663a968e7fd38309c164591d".into());
    check(&input);
    assert_eq!(read_io(&input).unwrap().member.as_deref(), Some("2020.csv"));
    input.metadata.year = 2022;
    assert!(read_io(&input).is_err());
    input.metadata.year = 2020;
    input.member = Some("2020.csv".into());
    check(&input);
    input.member = Some("absent.csv".into());
    assert!(read_io(&input).is_err());
}

#[test]
fn unselected_entries_are_bounded_and_checked() {
    for bytes in [
        include_bytes!("../golden/io_reader_unsafe.zip").as_slice(),
        include_bytes!("../golden/io_reader_oversize.zip").as_slice(),
        include_bytes!("../golden/io_reader_understated.zip").as_slice(),
    ] {
        let mut input = spec(IoFormat::Csv, bytes);
        input.member = Some("2020.csv".into());
        assert!(read_io(&input).is_err());
    }
}

#[test]
fn worksheets_respect_used_range_and_selection() {
    for (format, bytes, digest) in [
        (
            IoFormat::Xls,
            XLS,
            "44538fa5d21b23eb62fa142f1783b7511649841d4514988ffde35b1c6c1aea46",
        ),
        (
            IoFormat::Xlsx,
            XLSX,
            "6fe840d72561e825384b7232d5d4d93cc605705eb34addea08870b07ec9844d9",
        ),
    ] {
        let mut input = spec(format, bytes);
        input.sha256 = Some(digest.to_owned());
        assert!(read_io(&input).is_err());
        input.sheet = Some(IoSheet::Name("Data".into()));
        check(&input);
        input.sheet = Some(IoSheet::Index(1));
        check(&input);
        assert_eq!(read_io(&input).unwrap().sheet.as_deref(), Some("Data"));
        input.sheet = Some(IoSheet::Index(2));
        assert!(read_io(&input).is_err());
    }
}

#[test]
fn substitution_preserves_absolute_coordinates_and_text() {
    let mut input = spec(IoFormat::Xlsx, XLSX);
    input.sheet = Some(IoSheet::Name("Notes".into()));
    input.sectors.truncate(1);
    input.uses.truncate(1);
    assert!(read_io(&input).is_err());
    input.zero_non_numeric = true;
    let result = read_io(&input).unwrap();
    assert_eq!(result.table.transactions, [vec![0.]]);
    assert_eq!(result.replacements.len(), 1);
    assert_eq!(result.replacements[0].row, 4);
    assert_eq!(result.replacements[0].column, 3);
    assert_eq!(result.replacements[0].original, "missing");
}

#[test]
fn malformed_files_and_inconsistent_accounts_are_rejected() {
    for bad in [
        spec(IoFormat::Csv, b"1,2,3\n1,2"),
        spec(IoFormat::Csv, b"20,5,NaN,5\n20,0,10,20"),
        spec(IoFormat::Csv, b"20,5,70,5\n200,0,10,20"),
        spec(IoFormat::Csv, b"\"20\",5,70,5\n20,0,10,\"20"),
        spec(IoFormat::Xls, b"Workbook"),
        spec(IoFormat::Xlsx, ZIP),
    ] {
        assert!(read_io(&bad).is_err());
    }
}

fn oecd_zip(bytes: &[u8]) -> IoReadSpec {
    IoReadSpec {
        layout: IoLayout::OecdIcio {
            release: 2023,
            merge_subdivisions: false,
        },
        sectors: vec![],
        uses: vec![],
        ..spec(IoFormat::Csv, bytes)
    }
}

#[test]
fn a_single_or_named_icio_member_must_match_the_observation_year() {
    let mut input = oecd_zip(include_bytes!("../golden/io_reader_year.zip"));
    for member in [None, Some("ICIO2023_2019.csv".to_owned())] {
        input.member = member;
        let err = read_io(&input).unwrap_err();
        assert!(err.to_string().contains("year differs"), "{err}");
    }
    input.metadata.year = 2019;
    let valid = read_io(&input).unwrap();
    assert_eq!(valid.table.metadata.year, 2019);
    assert_eq!(valid.table.output.unwrap(), [3.]);
}

#[test]
fn edition_is_distinct_from_reference_year_and_duplicate_matches_require_selection() {
    let mut input = oecd_zip(include_bytes!("../golden/io_reader_years.zip"));
    let err = read_io(&input).unwrap_err();
    assert!(err.to_string().contains("ambiguous ZIP members"), "{err}");
    input.member = Some("first/ICIO2023_2020.csv".into());
    let fit = read_io(&input).unwrap();
    assert_eq!(fit.member.as_deref(), Some("first/ICIO2023_2020.csv"));
    assert_eq!(fit.table.metadata.year, 2020);

    input.member = None;
    input.metadata.year = 2019;
    let fit = read_io(&input).unwrap();
    assert_eq!(fit.member.as_deref(), Some("2019/ICIO2023_2019.csv"));
    input.member = Some("ICIO2023.csv".into());
    assert_eq!(read_io(&input).unwrap().table.metadata.year, 2019);
}

#[test]
fn directory_and_file_reference_years_must_agree_even_on_explicit_selection() {
    let mut input = oecd_zip(include_bytes!("../golden/io_reader_conflict.zip"));
    for member in [None, Some("2020/ICIO2023_2019.csv".to_owned())] {
        input.member = member;
        let err = read_io(&input).unwrap_err();
        assert!(
            err.to_string().contains("ambiguous reference years"),
            "{err}"
        );
    }
}

//! Generic input-output CSV example in US dollars. A single producer row supplies one
//! intermediate transaction followed by one final-use amount.

pub(super) fn spec() -> crate::IoReadSpec {
    crate::IoReadSpec {
        bytes: b"1,2\n".to_vec(),
        sha256: None,
        format: crate::IoFormat::Csv,
        member: None,
        sheet: None,
        zero_non_numeric: false,
        layout: crate::IoLayout::Generic,
        sectors: vec![crate::IoSector {
            region: "A".into(),
            industry: "s".into(),
        }],
        uses: vec![crate::FinalUse {
            region: "A".into(),
            category: "f".into(),
        }],
        metadata: crate::IoMetadata {
            region: "A".into(),
            year: 2020,
            unit: "USD".into(),
            valuation: "basic".into(),
            source: "control".into(),
            final_demand_label: "f".into(),
            primary_input_label: "v".into(),
        },
    }
}

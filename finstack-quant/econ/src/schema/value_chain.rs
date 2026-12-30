//! Value chain example with a parts supplier, assembler and service producer. Region B
//! assembles the final product and is the designated exporter.

pub(super) fn spec() -> crate::ValueChainSpec {
    crate::ValueChainSpec {
        exporter: "B".into(),
        table: crate::RegionalTable {
            sectors: [("A", "Parts"), ("B", "Assembly"), ("C", "Services")]
                .into_iter()
                .map(|(region, industry)| crate::IoSector {
                    region: region.into(),
                    industry: industry.into(),
                })
                .collect(),
            uses: ["A", "B", "C"]
                .into_iter()
                .map(|region| crate::FinalUse {
                    region: region.into(),
                    category: "Consumption".into(),
                })
                .collect(),
            transactions: vec![vec![0., 4., 0.], vec![0.; 3], vec![0.; 3]],
            demand: vec![vec![0.; 3], vec![0., 0., 10.], vec![0., 0., 2.]],
            output: None,
            value_added: None,
            metadata: crate::IoMetadata {
                region: "World".into(),
                year: 2025,
                unit: "million USD".into(),
                valuation: "basic prices".into(),
                source: "Three-region illustration".into(),
                final_demand_label: "Consumption".into(),
                primary_input_label: "Value added".into(),
            },
        },
    }
}

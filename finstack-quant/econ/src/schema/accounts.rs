//! Regional accounts and production network schemas. The shared table records synthetic
//! 2020 flows between two regions in millions of Canadian dollars at basic prices.

use super::{
    footprint, incidence, io_reader, network, providers, regional, registry::econ_schema,
    sparse_io, value_chain,
};
use crate::{
    FinalUse, FootprintFit, FootprintSpec, IncidenceFit, IncidenceSpec, IoCatalogueFit,
    IoCatalogueSpec, IoInspection, IoMetadata, IoReadFit, IoReadSpec, IoSector, NetworkFit,
    NetworkSpec, RegionalFit, RegionalSpec, RegionalTable, SparseIoFit, SparseIoSpec,
    ValueChainFit, ValueChainSpec,
};
use finstack_quant_core::schema::SchemaArtifact;

pub(super) fn table() -> RegionalTable {
    RegionalTable {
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
    }
}

pub(super) const ARTIFACTS: &[SchemaArtifact] = &[
    econ_schema!(
        RegionalSpec,
        "regional_spec",
        Input,
        "Regional flow axes, optional aggregation maps and hypothetical extraction.",
        regional::spec()
    ),
    econ_schema!(
        RegionalFit,
        "regional_fit",
        Output,
        "Bilateral intermediate and final trade, regional blocks and sector accounts.",
        crate::regional(&regional::spec())?
    ),
    econ_schema!(
        FootprintSpec,
        "footprint_spec",
        Input,
        "Regional production and direct final-use extensions in account-specific units.",
        footprint::spec()
    ),
    econ_schema!(
        FootprintFit,
        "footprint_fit",
        Output,
        "Sector and regional footprints, shock responses and change attribution.",
        crate::footprint(&footprint::spec())?
    ),
    econ_schema!(
        SparseIoSpec,
        "sparse_io_spec",
        Input,
        "Sparse technical coefficients, requested inverse columns and optional aggregation groups.",
        sparse_io::spec()
    ),
    econ_schema!(
        SparseIoFit,
        "sparse_io_fit",
        Output,
        "Selected production requirements, residuals and workspace diagnostics.",
        crate::sparse_io(&sparse_io::spec())?
    ),
    econ_schema!(
        ValueChainSpec,
        "value_chain_spec",
        Input,
        "Multi-region supply and use flows and the exporter to decompose.",
        value_chain::spec()
    ),
    econ_schema!(
        ValueChainFit,
        "value_chain_fit",
        Output,
        "Nine value-chain components, sector contributions and participation shares.",
        crate::value_chain(&value_chain::spec())?
    ),
    econ_schema!(
        IoReadSpec,
        "io_read_spec",
        Input,
        "Table bytes, optional digest, format, member, sheet, layout and units.",
        io_reader::spec()
    ),
    econ_schema!(
        IoInspection,
        "io_inspection",
        Output,
        "Raw signed accounts with source identity, reported purchaser totals and margin discrepancies before repair.",
        crate::inspect_io(&io_reader::spec())?
    ),
    econ_schema!(
        IoReadFit,
        "io_read_fit",
        Output,
        "Decoded table, sector model, source fingerprint and cell adjustments.",
        crate::read_io(&io_reader::spec())?
    ),
    econ_schema!(
        IoCatalogueSpec,
        "io_catalogue_spec",
        Input,
        "Database filters, incoming files, digest pins and prior cache entries.",
        providers::spec()
    ),
    econ_schema!(
        IoCatalogueFit,
        "io_catalogue_fit",
        Output,
        "Matching input-output releases, verified file identities and cache reuse.",
        crate::io_catalogue(&providers::spec())?
    ),
    econ_schema!(
        NetworkSpec,
        "network_spec",
        Input,
        "Sector benchmark, production and consumption elasticities, factors, log shocks and solver controls.",
        network::spec()
    ),
    econ_schema!(
        NetworkFit,
        "network_fit",
        Output,
        "Equilibrium prices, factor payments, quantities, expenditure shares and clearing history.",
        crate::network_equilibrium(&network::spec())?
    ),
    econ_schema!(
        IncidenceSpec,
        "incidence_spec",
        Input,
        "Calibrated network, log shock direction, scales and derivative options.",
        incidence::spec()
    ),
    econ_schema!(
        IncidenceFit,
        "incidence_fit",
        Output,
        "Domar weights, local responses, exact shock paths and welfare gaps.",
        crate::incidence(&incidence::spec())?
    ),
];

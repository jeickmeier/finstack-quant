//! WIOD workbook checks cover signed inventory changes, output totals and the treatment of
//! tax and transport margins in current prices.
//! Independent synthetic accounts and provider workbook checks in reference/wiod.md.

use finstack_quant_core::Error;
use finstack_quant_econ::{IoFormat, IoLayout, IoMetadata, IoReadSpec, inspect_io, read_io};

fn request(text: &str) -> IoReadSpec {
    IoReadSpec {
        bytes: text.as_bytes().to_vec(),
        sha256: None,
        format: IoFormat::Csv,
        member: None,
        sheet: None,
        zero_non_numeric: false,
        layout: IoLayout::Wiod2013,
        sectors: vec![],
        uses: vec![],
        metadata: IoMetadata {
            region: "World".into(),
            year: 2000,
            unit: "million USD".into(),
            valuation: "current basic prices".into(),
            source: "Synthetic WIOD".into(),
            final_demand_label: "Final sales".into(),
            primary_input_label: "Primary inputs".into(),
        },
    }
}

#[test]
fn current_price_sheet_includes_inventories_tax_and_transport_margins() {
    let spec = request(
        "Intercountry Input-Output Table for 2000\n\
         40 countries in current prices\n\
         (industry-by-industry),,,,AtB,C,,,,,,\n\
         (millions of US$),,,,Farming,Mining,Households,NPISH,Government,Investment,Inventories,Total output\n\
         ,,,,ROM,RoW,ROM,ROM,RoW,RoW,RoW,\n\
         ,,,,c1,c2,c37,c38,c39,c41,c42,\n\
         AtB,Farming,ROM,c1,20,5,70,1,1,2,1,100\n\
         C,Mining,RoW,c2,20,0,10,1,1,14,4,50\n\
         ,Total intermediate consumption,TOT,r60,40,5\n\
         ,Taxes less subsidies on products,,r99,2,1\n\
         ,Cif/ fob adjustments on exports,,r61,0,0\n\
         ,Direct purchases abroad by residents,,r62,0,0\n\
         ,Purchases by non-residents,,r63,0,0\n\
         ,Value added at basic prices,,r64,55,42\n\
         ,International Transport Margins,,,3,2\n\
         ,Output at basic prices,,r69,100,50\n",
    );
    let fit = read_io(&spec).unwrap();
    assert_eq!(fit.national.sectors, ["ROU/AtB", "ROW/C"]);
    assert_eq!(fit.table.uses.len(), 5);
    assert_eq!(fit.table.uses[0].region, "ROU");
    assert_eq!(fit.table.uses[4].region, "ROW");
    assert_eq!(fit.table.uses[4].category, "c42");
    assert_eq!(fit.table.demand[1], [10., 1., 1., 14., 4.]);
    assert_eq!(fit.national.final_demand, [75., 30.]);
    assert_eq!(fit.table.value_added.as_deref(), Some(&[60., 45.][..]));
    assert_eq!(fit.table.output.as_deref(), Some(&[100., 50.][..]));
}

#[test]
fn inspection_preserves_signed_inventory_and_both_reported_outputs() {
    let spec = request(
        "WIOT 2000,,,,Farming,Households,Inventories,Total output\n\
         ,,,,RoW,RoW,RoW,\n\
         ,,,,c1,c37,c42,\n\
         AtB,Farming,RoW,c1,2,9,-1,10\n\
         ,Value added at basic prices,,r64,9\n\
         ,Output at basic prices,,r69,11\n",
    );
    let inspected = inspect_io(&spec).unwrap();
    assert_eq!(inspected.table.sectors[0].region, "ROW");
    assert_eq!(inspected.table.demand[0], [9., -1.]);
    assert_eq!(inspected.table.output.as_deref(), Some(&[10.][..]));
    assert_eq!(inspected.purchase_output.as_deref(), Some(&[11.][..]));
    assert!(matches!(read_io(&spec), Err(Error::Validation(_))));
}

#[test]
fn repeated_transport_margin_cannot_be_summed_twice() {
    let spec = request(
        "WIOT 2000,,,,USA,USA\n\
         ,,,,c1,c37\n\
         AtB,Farming,USA,c1,1,5\n\
         ,Value added at basic prices,,r64,3\n\
         ,International Transport Margins,,,1\n\
         ,International Transport Margins,,,1\n",
    );
    assert!(matches!(inspect_io(&spec), Err(Error::Validation(_))));
}

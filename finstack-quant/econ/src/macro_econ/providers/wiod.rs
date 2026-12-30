//! WIOD world accounts header and supplier axes.
//! Keep the production and destination axes distinct. The source reports
//! output separately from the final-use columns.

use super::reader::{Axes, cell, check_width, invalid, is_output, is_primary, one, region, total};
use crate::{FinalUse, IoSector};
use finstack_quant_core::Result;
use std::collections::{BTreeMap, BTreeSet};

fn wiod_ordinal(code: &str) -> Option<u16> {
    code.strip_prefix(['c', 'C']).unwrap_or(code).parse().ok()
}

fn wiod_country(s: &str) -> &str {
    match s {
        "ROM" => "ROU",
        "RoW" => "ROW",
        _ => s,
    }
}

// World tables carry four descriptor cells before the numeric block.
// The country and within-country numbering rows precede the observations.
// Use both keys to retain the correct order if buyer blocks are permuted.
pub(super) fn wiod_axes(rows: &[Vec<String>], year: i32) -> Result<Axes> {
    let mut axes = Axes::default();
    let start = rows
        .iter()
        .position(|r| {
            let code = wiod_country(cell(r, 2));
            region(code)
                && !total(code)
                && !is_output(code)
                && wiod_ordinal(cell(r, 3)).is_some()
                && !cell(r, 0).is_empty()
        })
        .ok_or_else(|| invalid("missing WIOD industry rows"))?;
    let headers = &rows[..start];
    let country_row = headers
        .iter()
        .rposition(|r| region(wiod_country(cell(r, 4))) && !total(cell(r, 4)))
        .ok_or_else(|| invalid("missing WIOD country row"))?;
    let countries = &headers[country_row];
    let codes = headers
        .iter()
        .rev()
        .find(|r| wiod_ordinal(cell(r, 4)).is_some())
        .ok_or_else(|| invalid("missing WIOD industry numbering row"))?;
    for row in headers {
        for value in row
            .iter()
            .take(4)
            .flat_map(|s| s.split(|c: char| !c.is_ascii_digit()))
        {
            if let Ok(y) = value.parse::<i32>()
                && (1900..=2099).contains(&y)
                && y != year
            {
                return Err(invalid("WIOD workbook year differs from requested year"));
            }
        }
    }
    let mut suppliers = BTreeMap::new();
    let mut factors = BTreeSet::new();
    for (i, row) in rows.iter().enumerate().skip(start) {
        let code = cell(row, 0);
        let name = cell(row, 1).to_ascii_uppercase();
        let factor = cell(row, 3)
            .strip_prefix(['r', 'R'])
            .and_then(|v| v.parse::<u16>().ok());
        // r60 is an intermediate subtotal. r69 reports output by buyer,
        // independently of the supplier total in the last column.
        if factor == Some(60) {
            continue;
        }
        if factor == Some(69) || is_output(code) || is_output(&name) {
            one(&mut axes.output_row, i)?;
            continue;
        }
        if factor == Some(64) || is_primary(code) || is_primary(&name) {
            one(&mut axes.primary, i)?;
            continue;
        }
        if factor == Some(99) || matches!(code, "TXSP" | "TAXSUB" | "TLS") {
            one(&mut axes.taxes, i)?;
            continue;
        }
        // Transport margins have no ordinal on the current-price sheets.
        if matches!(factor, Some(61..=68)) || name == "INTERNATIONAL TRANSPORT MARGINS" {
            if !factors.insert(factor) {
                return Err(invalid("repeated WIOD primary input component"));
            }
            axes.factors.push(i);
            continue;
        }
        if total(code) || total(&name) {
            continue;
        }
        let country = wiod_country(cell(row, 2));
        if !region(country) || total(country) {
            continue;
        }
        let ordinal =
            wiod_ordinal(cell(row, 3)).ok_or_else(|| invalid("invalid WIOD industry number"))?;
        if !(1..=35).contains(&ordinal) {
            continue;
        }
        if code.is_empty() || suppliers.insert((country, ordinal), (i, code)).is_some() {
            return Err(invalid("repeated or blank WIOD supplier"));
        }
    }
    let width = headers.iter().map(Vec::len).max().unwrap_or(0);
    check_width(&rows[start..], width)?;
    for j in 4..width {
        let country = wiod_country(cell(countries, j));
        let code = cell(codes, j);
        if headers.iter().any(|r| {
            let label = cell(r, j);
            label.eq_ignore_ascii_case("Total output") || is_output(&label.to_ascii_uppercase())
        }) {
            one(&mut axes.output, j)?;
            continue;
        }
        // c42 is changes in inventories and valuables, including withdrawals.
        if total(country) || total(code) || wiod_ordinal(code) == Some(36) {
            continue;
        }
        if country.is_empty() && code.is_empty() {
            if rows[start..].iter().any(|row| !cell(row, j).is_empty()) {
                return Err(invalid("nonempty WIOD column without a heading"));
            }
            continue;
        }
        if !region(country) {
            return Err(invalid("unknown WIOD destination"));
        }
        if let Some(ordinal) = wiod_ordinal(code)
            && (1..=35).contains(&ordinal)
        {
            let (i, industry) = suppliers
                .remove(&(country, ordinal))
                .ok_or_else(|| invalid("WIOD buyer has no unique supplier"))?;
            axes.sectors.push(IoSector {
                region: country.into(),
                industry: industry.into(),
            });
            axes.sources.push(i);
            axes.buyers.push(j);
        } else {
            if code.is_empty() {
                return Err(invalid("missing WIOD final-use code"));
            }
            axes.uses.push(FinalUse {
                region: country.into(),
                category: code.into(),
            });
            axes.destinations.push(j);
        }
    }
    if !suppliers.is_empty() {
        return Err(invalid("WIOD production axes disagree"));
    }
    Ok(axes)
}

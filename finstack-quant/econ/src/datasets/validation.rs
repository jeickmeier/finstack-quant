//! Physical layouts, release-specific domains and shared accounting checks.
//!
//! A codebook identifies the intended numeric columns before any row is
//! read. Calendar and measurement checks run on each row. Cross-row checks
//! then enforce coverage and any national accounting identities.

use super::types::{DatasetEntry, DatasetFile, DatasetFrequency, DatasetKey, DatasetVariable};
use crate::{IoSpec, macro_econ::input_output::accounts};
use finstack_quant_core::{Error, Result};
use std::collections::BTreeSet;

pub(super) fn invalid(reason: &str) -> Error {
    Error::Validation(format!("Economic dataset: {reason}"))
}

pub(super) fn text(s: &str) -> bool {
    !s.is_empty() && s.len() <= 1024 && s.trim() == s && !s.chars().any(char::is_control)
}

// Agency attestations stay visible to the researcher. Known third-party
// labels cannot be reassigned to a federal agency by changing metadata.
fn federal(variable: &DatasetVariable) -> bool {
    if !matches!(
        variable.agency.as_deref(),
        Some("BEA" | "BLS" | "Census" | "DOL" | "FRB" | "Treasury" | "FHFA")
    ) || !matches!(variable.transformation.as_bytes(), [b'1'..=b'7'])
    {
        return false;
    }
    let upper = variable.label.to_ascii_uppercase();
    !upper.starts_with("S&P")
        && !matches!(
            upper.as_str(),
            "HWI"
                | "HWIX"
                | "HWIURATIO"
                | "HWIURATIOX"
                | "VIXCLSX"
                | "UMCSENTX"
                | "OILPRICEX"
                | "AAA"
                | "BAA"
                | "AAAFFM"
                | "BAAFFM"
                | "AAA10YM"
                | "BAA10YM"
                | "MORTGAGE30US"
                | "MORTG10YRX"
                | "SPCS20RSA"
                | "SPCS10RSA"
                | "USEPUINDXM"
                | "NIKKEI225"
                | "NASDAQCOM"
        )
}

pub(super) fn codebook<'a>(
    entry: &'a DatasetEntry,
    file: &'a DatasetFile,
) -> Result<&'a [DatasetVariable]> {
    if !entry.variables.is_empty() {
        if !file.variables.is_empty() {
            return Err(invalid("fixed column definitions cannot be overridden"));
        }
        return Ok(&entry.variables);
    }
    if file.variables.len() != entry.columns {
        return Err(invalid(
            "one variable definition is required per selected series",
        ));
    }
    for v in &file.variables {
        if !text(&v.label)
            || v.label.contains([',', '"'])
            || v.label.len() > 128
            || !text(&v.unit)
            || !text(&v.transformation)
        {
            return Err(invalid("invalid variable name, units or transformation"));
        }
        if entry.key == DatasetKey::Pwt {
            if v.agency.is_some() {
                return Err(invalid("FRED agency must be omitted for PWT"));
            }
        } else if !federal(v) {
            return Err(invalid(
                "FRED requires an eligible series, federal agency and transformation code 1–7",
            ));
        }
    }
    Ok(&file.variables)
}

// OECD membership with Costa Rica, 25 May 2021. The sample is a fixed
// country selection, including years before each country's accession.
const OECD: [&str; 38] = [
    "AUS", "AUT", "BEL", "CAN", "CHL", "COL", "CRI", "CZE", "DNK", "EST", "FIN", "FRA", "DEU",
    "GRC", "HUN", "ISL", "IRL", "ISR", "ITA", "JPN", "KOR", "LVA", "LTU", "LUX", "MEX", "NLD",
    "NZL", "NOR", "POL", "PRT", "SVK", "SVN", "ESP", "SWE", "CHE", "TUR", "GBR", "USA",
];

fn period(entry: &DatasetEntry, index: usize) -> Result<String> {
    let per_year = match entry.frequency {
        DatasetFrequency::Annual => 1,
        DatasetFrequency::Monthly => 12,
        DatasetFrequency::Quarterly => 4,
        _ => return Err(invalid("non-temporal layout")),
    };
    let first = entry
        .first_subperiod
        .ok_or_else(|| invalid("missing starting period"))?;
    let offset = index + usize::from(first) - 1;
    let year = usize::from(
        entry
            .first_year
            .ok_or_else(|| invalid("missing starting year"))?,
    ) + offset / per_year;
    let sub = offset % per_year + 1;
    Ok(match per_year {
        12 => format!("{year}-{sub:02}"),
        4 => format!("{year}Q{sub}"),
        _ => year.to_string(),
    })
}

pub(super) fn axes(entry: &DatasetEntry, keys: &[Vec<String>]) -> Result<()> {
    if let Some(n) = entry.entities {
        let rows = entry.rows / n;
        let mut ids = BTreeSet::new();
        for block in keys.chunks_exact(rows) {
            let entity = &block[0][0];
            if n > 1
                && (!ids.insert(entity)
                    || entry.key == DatasetKey::Pwt && !OECD.contains(&entity.as_str()))
            {
                return Err(invalid("duplicate or unrecognized panel entity"));
            }
            for (index, axis) in block.iter().enumerate() {
                if (n > 1 && &axis[0] != entity) || axis[axis.len() - 1] != period(entry, index)? {
                    return Err(invalid("unexpected entity order, date or calendar gap"));
                }
            }
        }
    } else if entry.key == DatasetKey::Wiot {
        if keys[0][0] != "Agriculture" || keys[1][0] != "Manufacturing" {
            return Err(invalid(
                "supplier labels must follow transactions-column order",
            ));
        }
    } else if keys.iter().collect::<BTreeSet<_>>().len() != entry.rows {
        return Err(invalid("duplicate observation identifier"));
    }
    Ok(())
}

pub(super) fn observation(key: DatasetKey, row: &[Option<f64>]) -> Result<()> {
    let valid = match key {
        DatasetKey::Ddcg => matches!(row[1], None | Some(0. | 1.)),
        DatasetKey::FredMd | DatasetKey::FredQd | DatasetKey::Pwt => true,
        DatasetKey::MpShocks => row[..4].iter().all(Option::is_some),
        DatasetKey::Mroz => {
            matches!(row[0], Some(0. | 1.))
                && matches!(row[17], Some(0. | 1.))
                && row[6].is_some() == (row[0] == Some(1.))
                && row[20].is_some() == row[6].is_some()
                && row
                    .iter()
                    .enumerate()
                    .all(|(i, x)| matches!(i, 6 | 20) || x.is_some())
        }
        DatasetKey::Mpdta => {
            row.iter().all(Option::is_some)
                && matches!(row[2], Some(0. | 2004. | 2005. | 2006. | 2007.))
        }
        DatasetKey::Nile => row[0].is_some_and(|x| x > 0.),
        DatasetKey::Wiot => {
            row.iter().all(|v| v.is_some_and(|x| x >= 0.)) && row[4].is_some_and(|x| x > 0.)
        }
        _ => row.iter().all(Option::is_some),
    };
    if !valid {
        return Err(invalid("missing or out-of-domain measurement"));
    }
    Ok(())
}

pub(super) fn table(entry: &DatasetEntry, rows: &[Vec<Option<f64>>]) -> Result<Option<IoSpec>> {
    if (0..entry.columns).any(|j| rows.iter().all(|row| row[j].is_none())) {
        return Err(invalid("entirely unobserved variable"));
    }
    if entry.key == DatasetKey::Mpdta
        && rows
            .as_chunks::<5>()
            .0
            .iter()
            .any(|group| group.iter().any(|row| row[2] != group[0][2]))
    {
        return Err(invalid("minimum-wage cohort varies within county"));
    }
    if entry.key != DatasetKey::Wiot {
        return Ok(None);
    }
    let column = |j: usize| {
        rows.iter()
            .map(|row| row[j].ok_or_else(|| invalid("incomplete account")))
            .collect::<Result<Vec<_>>>()
    };
    let spec = IoSpec {
        sectors: vec!["Agriculture".into(), "Manufacturing".into()],
        transactions: rows
            .iter()
            .map(|row| {
                row[..2]
                    .iter()
                    .copied()
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(|| invalid("incomplete transactions"))
            })
            .collect::<Result<_>>()?,
        final_demand: column(2)?,
        value_added: Some(column(3)?),
        output: Some(column(4)?),
        employment: Some(column(5)?),
        ..IoSpec::default()
    };
    accounts(&spec)?;
    Ok(Some(spec))
}

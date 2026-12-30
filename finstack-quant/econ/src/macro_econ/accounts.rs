//! Common regional axes, checked flows and conversion to the sector model.
//! Producer keys identify both intermediate axes. Final-use columns identify
//! the destination and expenditure category independently of the supplier.

use super::input_output::{accounts, check_row};
use crate::{IoMetadata, IoSpec};
use finstack_quant_core::{Error, Result, math::summation::neumaier_sum};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// A producer on both the supplying and purchasing axes.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct IoSector {
    /// Producing region. The pair of region and industry must be unique.
    pub region: String,
    /// Industry code within the producing region.
    pub industry: String,
}

/// A final-use column keyed by destination and category. Categories can recur across regions.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct FinalUse {
    /// Receiving region, also represented on the production axis.
    pub region: String,
    /// Use within that destination, such as household consumption.
    pub category: String,
}

/// Multi-region transactions and final uses in a single monetary unit and valuation basis.
/// With n producer pairs and m final uses, supply n × n intermediate flows
/// and n × m final sales. Labels must be nonempty and free of surrounding
/// whitespace. Every destination must also occur as a producer region.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RegionalTable {
    /// Unique producer keys shared by both intermediate axes, in source order.
    pub sectors: Vec<IoSector>,
    /// Unique destination and use keys in final-demand column order.
    pub uses: Vec<FinalUse>,
    /// Intermediate flows by supplier row and purchasing industry column.
    pub transactions: Vec<Vec<f64>>,
    /// Final sales by supplier row and final-use column.
    pub demand: Vec<Vec<f64>>,
    /// Reported sector outputs, or omit to derive from total sales.
    pub output: Option<Vec<f64>>,
    /// Reported sector primary inputs, or omit to derive from output less purchases.
    pub value_added: Option<Vec<f64>>,
    /// Geographic coverage, vintage, monetary unit, price basis and source.
    pub metadata: IoMetadata,
}

fn label(s: &str) -> bool {
    !s.is_empty() && s.trim() == s
}

impl RegionalTable {
    /// Return producers' regions once each, ordered by first occurrence.
    ///
    /// # Returns
    ///
    /// Distinct producer labels in sector order, without sorting or
    /// validating the table. A destination alone cannot add a region.
    pub fn regions(&self) -> Vec<String> {
        let mut seen = BTreeSet::new();
        self.sectors
            .iter()
            .filter(|s| seen.insert(&s.region))
            .map(|s| s.region.clone())
            .collect()
    }

    /// Collapse final-use columns to supplier totals without merging producers.
    ///
    /// The national solver keeps every interregional flow. Flat names join region
    /// and industry with a slash, escaping embedded tildes and slashes as in
    /// JSON Pointer. Both margins are checked before any sector can be merged.
    ///
    /// # Returns
    ///
    /// An [`IoSpec`] with checked output and value added, total final sales
    /// per supplier, and unchanged intermediate flows and metadata. Scenario
    /// fields are unset. Use [`crate::regional()`] to retain destination detail.
    ///
    /// # References
    ///
    /// United Nations (2018), [Handbook on Supply, Use and Input-Output Tables
    /// with Extensions and Applications](https://unstats.un.org/unsd/nationalaccount/capdev/resources/details?resourceid=36&resourcetype=handbook),
    /// for aggregating final uses at a common valuation basis.
    ///
    /// # Errors
    ///
    /// Rejects duplicate, empty or padded labels, unknown destinations, missing
    /// provenance, nonfinite or negative flows, inconsistent margins and oversized tables.
    pub fn national(&self) -> Result<IoSpec> {
        let mut spec = self.sector_inputs(false)?;
        let (output, value_added) = accounts(&spec)?;
        spec.output = Some(output);
        spec.value_added = Some(value_added);
        Ok(spec)
    }

    pub(super) fn sector_inputs(&self, signed: bool) -> Result<IoSpec> {
        let n = self.sectors.len();
        let m = self.uses.len();
        crate::check_workspace(
            n.saturating_mul(n.saturating_add(m).saturating_add(32))
                .saturating_add(m.saturating_mul(8)),
        )?;
        if n == 0 || m == 0 || self.demand.len() != n || self.transactions.len() != n {
            return Err(Error::Validation(
                "Regional accounts require production and final-use axes and one row per producer"
                    .into(),
            ));
        }
        let md = &self.metadata;
        md.validate()?;
        let mut producers = BTreeSet::new();
        let mut regions = BTreeSet::new();
        for s in &self.sectors {
            if !label(&s.region) || !label(&s.industry) || !producers.insert(s) {
                return Err(Error::Validation(
                    "Invalid or duplicate regional producer".into(),
                ));
            }
            regions.insert(&s.region);
        }
        let mut uses = BTreeSet::new();
        for u in &self.uses {
            let unspecified = signed && u.region == "Unspecified" && u.category == "DISC";
            if !unspecified && !regions.contains(&u.region)
                || !label(&u.category)
                || !uses.insert(u)
            {
                return Err(Error::Validation(
                    "Unknown destination or invalid or duplicate final use".into(),
                ));
            }
        }
        for row in &self.transactions {
            check_row(row, n, "Intermediate sales", signed)?;
        }
        let final_demand = self
            .demand
            .iter()
            .map(|row| {
                check_row(row, m, "Final sales", signed)?;
                neumaier_sum(row.iter().copied())
            })
            .collect::<Result<_>>()?;
        let escape = |s: &str| s.replace('~', "~0").replace('/', "~1");
        let spec = IoSpec {
            sectors: self
                .sectors
                .iter()
                .map(|s| format!("{}/{}", escape(&s.region), escape(&s.industry)))
                .collect(),
            metadata: Some(md.clone()),
            transactions: self.transactions.clone(),
            final_demand,
            output: self.output.clone(),
            value_added: self.value_added.clone(),
            ..Default::default()
        };
        Ok(spec)
    }
}

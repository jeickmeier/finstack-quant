//! Standard items proposed for the rows of a reported table.

use super::layout::row_keys;
use super::{MappedRow, RowUnit, SourceMapping, SourceTable, TotalChild};
use crate::error::{Error, Result};
use crate::taxonomy::{ItemKind, Taxonomy, fold_label};
use indexmap::{IndexMap, IndexSet};
use serde::{Deserialize, Serialize};

/// Lowest score at which an item is listed as a candidate: half of the
/// words of the label and the alias together are shared.
pub const CANDIDATE_THRESHOLD: f64 = 0.5;

/// Most candidates listed for one row.
pub const MAX_CANDIDATES: usize = 3;

/// Words that carry no meaning in a label and are dropped before comparing.
/// `to` and `from` are kept: they tell "due to" from "due from".
const STOP_WORDS: &[&str] = &["and", "of", "the", "for", "in", "on"];

/// Abbreviations written out before comparing: one or two folded words on
/// the left, the words they stand for on the right.
const ABBREVIATIONS: &[(&str, &str)] = &[
    ("d a", "depreciation amortization"),
    ("da", "depreciation amortization"),
    ("sg a", "selling general administrative"),
    ("sga", "selling general administrative"),
    ("g a", "general administrative"),
    ("r d", "research development"),
    ("pp e", "property plant equipment"),
    ("ppe", "property plant equipment"),
    ("a r", "accounts receivable"),
    ("ar", "accounts receivable"),
    ("a p", "accounts payable"),
    ("ap", "accounts payable"),
    ("rev", "revenue"),
    ("exp", "expense"),
    ("inc", "income"),
    ("dep", "depreciation"),
    ("depr", "depreciation"),
    ("amort", "amortization"),
    ("amortisation", "amortization"),
    ("capitalised", "capitalized"),
    ("cogs", "cost goods sold"),
    ("opex", "operating expense"),
    ("capex", "capital expenditure"),
    ("nwc", "net working capital"),
    ("fcf", "free cash flow"),
    ("st", "short term"),
    ("lt", "long term"),
    ("pretax", "pre tax"),
    ("stockholders", "shareholders"),
    ("stockholder", "shareholder"),
];

/// What [`Taxonomy::suggest`] proposes for one row of a table.
///
/// `source`, `section` and `occurrence` are the fields a mapping row names
/// the row by. Nothing here is applied: a mapping is written by an analyst
/// or an agent, who also states the sign, the scale and the periods.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RowSuggestion {
    /// The row's label as reported.
    pub source: String,

    /// Id of the section the row is in, as the table has it.
    pub section: String,

    /// Which row of that label within the section, counted from 1.
    pub occurrence: u32,

    /// Position of the row in its section, counted from 1.
    pub row: usize,

    /// How sure the proposal is.
    pub status: SuggestionStatus,

    /// The proposed item. Present only when `status` is `exact`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,

    /// Items the label could be, best first, at most
    /// [`MAX_CANDIDATES`] with a score of [`CANDIDATE_THRESHOLD`] or more.
    /// An item with the label as an alias as written comes first; equal
    /// scores are in taxonomy order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub candidates: Vec<SuggestedItem>,
}

/// How sure a [`RowSuggestion`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SuggestionStatus {
    /// The label is an alias, the name or the id of exactly one item, as
    /// written or as the same words, and no earlier row of the table is.
    /// `to` is that item.
    Exact,
    /// The label names exactly one item, and an earlier row of the table
    /// already does (net income on the cash flow statement after the income
    /// statement). Mapping both rows to the item would add them together,
    /// so nothing is proposed; the item is the first candidate.
    Repeated,
    /// The label shares words with one or more items and names none of them
    /// exactly, or names more than one. Nothing is proposed.
    Ranked,
    /// No item shares enough words with the label.
    None,
}

/// One item a label could be.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SuggestedItem {
    /// Taxonomy item id.
    pub item: String,

    /// Share of the distinct words of the label and of the item's closest
    /// alias that both have, from [`CANDIDATE_THRESHOLD`] to `1`. `1` means
    /// the two are the same words.
    pub score: f64,

    /// The alias, name or id of the item that scored, as the taxonomy
    /// writes it.
    pub alias: String,
}

/// What an analyst or agent decides for every row with one label, laid
/// over the suggestion by [`SourceMapping::from_suggestions`].
///
/// Each field states one [`MappedRow`] field; an absent field leaves the
/// suggestion's. Setting any of `to`, `kind` and `ignore` replaces the
/// suggested target with exactly what the decision sets.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RowDecision {
    /// Taxonomy item the row is part of, in place of the suggested one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,

    /// `1` or `-1`: the row's sign against its item, as [`MappedRow::sign`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign: Option<i8>,

    /// Scale of the row, replacing the mapping's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,

    /// Flow or balance, for a row kept without a target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<ItemKind>,

    /// `scalar` for a row that is not money.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<RowUnit>,

    /// Why the row is not imported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ignore: Option<String>,

    /// The rows of the same section the row is the reported total of.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub total_of: Vec<TotalChild>,

    /// Why the row's item is not compared with its derivation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_tie_out: Option<String>,
}

impl SourceMapping {
    /// Write the rows of a mapping from the suggestions and the decisions
    /// on them.
    ///
    /// Each suggestion becomes one row named by its label, its section (the
    /// short name `mapping.sections` gives it, compared as [`fold_label`]
    /// folds it, else the section's id) and its occurrence. An `exact`
    /// suggestion keeps its proposed item; any other row has no target until
    /// a decision gives it one. The decision for the row's label is then laid
    /// over it, as [`RowDecision`] describes. The library proposes no sign,
    /// scale or total: those come only from the decisions.
    ///
    /// # Arguments
    ///
    /// * `mapping` - The mapping's taxonomy, scale, currency, dates, number
    ///   format, sections and columns, with no rows.
    /// * `suggestions` - [`Taxonomy::suggest`] output for the table, in
    ///   table order; the rows keep that order.
    /// * `decisions` - Decisions keyed by source label, compared after
    ///   [`fold_label`]; one decision applies to every row with that label.
    ///
    /// # Errors
    ///
    /// Returns an invalid-input error if `mapping` already has rows, a
    /// decision names a label no suggestion has, or the written mapping fails
    /// [`SourceMapping::validate`] (for example a ranked row with no
    /// decision, which has no target).
    pub fn from_suggestions(
        mapping: SourceMapping,
        suggestions: &[RowSuggestion],
        decisions: &IndexMap<String, RowDecision>,
    ) -> Result<Self> {
        if !mapping.rows.is_empty() {
            return Err(Error::invalid_input(
                "A mapping written from suggestions must start without rows",
            ));
        }
        let decided: IndexMap<String, &RowDecision> = decisions
            .iter()
            .map(|(label, decision)| (fold_label(label), decision))
            .collect();
        let labels: IndexSet<String> = suggestions
            .iter()
            .map(|suggestion| fold_label(&suggestion.source))
            .collect();
        let unknown: Vec<&str> = decisions
            .keys()
            .filter(|label| !labels.contains(&fold_label(label)))
            .map(String::as_str)
            .collect();
        if !unknown.is_empty() {
            return Err(Error::invalid_input(format!(
                "Decisions name labels no suggestion has: {}",
                unknown.join(", ")
            )));
        }
        let sections: IndexMap<String, &String> = mapping
            .sections
            .iter()
            .map(|(id, name)| (fold_label(id), name))
            .collect();
        let rows = suggestions
            .iter()
            .map(|suggestion| {
                let section = sections
                    .get(&fold_label(&suggestion.section))
                    .map_or_else(|| suggestion.section.clone(), |name| (*name).clone());
                let mut row = MappedRow {
                    source: suggestion.source.clone(),
                    section,
                    occurrence: suggestion.occurrence,
                    to: match suggestion.status {
                        SuggestionStatus::Exact => suggestion.to.clone(),
                        _ => None,
                    },
                    sign: 1,
                    scale: None,
                    kind: None,
                    unit: None,
                    ignore: None,
                    total_of: Vec::new(),
                    no_tie_out: None,
                };
                if let Some(decision) = decided.get(&fold_label(&suggestion.source)) {
                    if decision.to.is_some() || decision.kind.is_some() || decision.ignore.is_some()
                    {
                        row.to.clone_from(&decision.to);
                        row.kind = decision.kind;
                        row.ignore.clone_from(&decision.ignore);
                    }
                    row.sign = decision.sign.unwrap_or(row.sign);
                    row.scale = decision.scale.or(row.scale);
                    row.unit = decision.unit.or(row.unit);
                    row.total_of.clone_from(&decision.total_of);
                    row.no_tie_out.clone_from(&decision.no_tie_out);
                }
                row
            })
            .collect();
        let written = Self { rows, ..mapping };
        written.validate()?;
        Ok(written)
    }
}

/// The distinct words of a label as suggestions compare them: folded,
/// abbreviations written out, stop words dropped, plurals made singular.
fn words(label: &str) -> IndexSet<String> {
    // `fold_label` turns an underscore, like all punctuation, into a space.
    let folded = fold_label(label);
    let tokens: Vec<&str> = folded.split(' ').filter(|word| !word.is_empty()).collect();
    let mut expanded: Vec<&str> = Vec::with_capacity(tokens.len());
    let mut index = 0;
    while index < tokens.len() {
        let pair = tokens
            .get(index + 1)
            .map(|next| format!("{} {next}", tokens[index]));
        let long = pair.as_deref().and_then(|pair| {
            ABBREVIATIONS
                .iter()
                .find(|(short, _)| *short == pair)
                .map(|(_, long)| *long)
        });
        if let Some(long) = long {
            expanded.extend(long.split(' '));
            index += 2;
            continue;
        }
        match ABBREVIATIONS
            .iter()
            .find(|(short, _)| *short == tokens[index])
        {
            Some((_, long)) => expanded.extend(long.split(' ')),
            None => expanded.push(tokens[index]),
        }
        index += 1;
    }
    expanded
        .into_iter()
        .filter(|word| !STOP_WORDS.contains(word))
        .map(singular)
        .collect()
}

/// A word without its plural ending (`"revenues"` to `"revenue"`, `"taxes"`
/// to `"tax"`, `"liabilities"` to `"liability"`). Short words and words
/// ending in `ss`, `us` or `is` are kept.
fn singular(word: &str) -> String {
    if word.len() <= 3 || !word.is_ascii() {
        return word.to_string();
    }
    if let Some(stem) = word.strip_suffix("ies") {
        return format!("{stem}y");
    }
    for ending in ["sses", "xes", "ches", "shes"] {
        if word.ends_with(ending) {
            return word[..word.len() - 2].to_string();
        }
    }
    if word.ends_with('s') && !["ss", "us", "is"].iter().any(|end| word.ends_with(end)) {
        return word[..word.len() - 1].to_string();
    }
    word.to_string()
}

/// Share of the distinct words of two labels that both have.
fn overlap(left: &IndexSet<String>, right: &IndexSet<String>) -> f64 {
    let shared = left.intersection(right).count();
    let all = left.len() + right.len() - shared;
    if all == 0 {
        0.0
    } else {
        shared as f64 / all as f64
    }
}

impl Taxonomy {
    /// Propose a standard item for each row of a reported table.
    ///
    /// A label is compared with every item's aliases, name and id as sets of
    /// words: both are folded as [`fold_label`] folds them, common
    /// abbreviations are written out (`D&A`, `SG&A`, `PP&E`, `Rev.`),
    /// connecting words are dropped and plurals made singular, so word order
    /// and punctuation do not matter (`"Revenues, net"` is `"net revenue"`).
    /// The score of an item is the share of the distinct words of the label
    /// and of its closest alias that both have.
    ///
    /// A row gets `to` only when its label names exactly one item and no
    /// earlier row of the table already does; every other row gets ranked
    /// candidates or nothing. A label names the item that has it as an
    /// alias as written (after folding); failing that, the items with an
    /// alias of the same words. Nothing is applied, and
    /// no sign, scale, period or total is proposed: the analyst or agent
    /// who writes the [`SourceMapping`](crate::source::SourceMapping)
    /// states those, and the tie-outs judge the result.
    ///
    /// # Arguments
    ///
    /// * `source` - The reported document. Each row that holds a cell gets
    ///   one entry, in table order; a row with no cell at all (a heading
    ///   row) gets none. The table is not validated here.
    pub fn suggest(&self, source: &SourceTable) -> Vec<RowSuggestion> {
        // Every alias, name and id of every item, folded and as words.
        let known: Vec<(usize, &str, String, IndexSet<String>)> = self
            .items
            .iter()
            .enumerate()
            .flat_map(|(index, item)| {
                item.aliases
                    .iter()
                    .map(String::as_str)
                    .chain([item.name.as_str(), item.id.as_str()])
                    .map(move |alias| {
                        let folded = fold_label(alias);
                        (index, alias, folded, words(alias))
                    })
            })
            .collect();

        let mut proposed: IndexSet<usize> = IndexSet::new();
        let mut suggestions = Vec::new();
        for section in &source.sections {
            let keys = row_keys(section, &section.id);
            for (index, (row, key)) in section.rows.iter().zip(keys).enumerate() {
                if row.is_blank() {
                    continue;
                }
                let folded = fold_label(&row.label);
                let label = words(&row.label);
                // The best alias of each item, first alias first on a tie.
                // An alias that is the label as written scores above one
                // that is the same words only after abbreviations.
                let mut best: IndexMap<usize, (bool, f64, &str)> = IndexMap::new();
                for (item, alias, alias_folded, alias_words) in &known {
                    let verbatim = *alias_folded == folded;
                    let score = overlap(&label, alias_words);
                    if score >= CANDIDATE_THRESHOLD
                        && best.get(item).is_none_or(|(held_verbatim, held, _)| {
                            (verbatim, score) > (*held_verbatim, *held)
                        })
                    {
                        best.insert(*item, (verbatim, score, alias));
                    }
                }
                let mut ranked: Vec<(usize, bool, f64, &str)> = best
                    .into_iter()
                    .map(|(item, (verbatim, score, alias))| (item, verbatim, score, alias))
                    .collect();
                ranked.sort_by(|left, right| {
                    right
                        .1
                        .cmp(&left.1)
                        .then(right.2.total_cmp(&left.2))
                        .then(left.0.cmp(&right.0))
                });
                // The items the label names: those with an alias as
                // written, else those with an alias of the same words.
                let verbatim: Vec<usize> = ranked
                    .iter()
                    .filter(|(_, verbatim, _, _)| *verbatim)
                    .map(|(item, ..)| *item)
                    .collect();
                let exact: Vec<usize> = if verbatim.is_empty() {
                    ranked
                        .iter()
                        .filter(|(_, _, score, _)| *score >= 1.0)
                        .map(|(item, ..)| *item)
                        .collect()
                } else {
                    verbatim
                };
                let (status, to) = match exact.as_slice() {
                    [item] if proposed.insert(*item) => {
                        (SuggestionStatus::Exact, Some(self.items[*item].id.clone()))
                    }
                    [_] => (SuggestionStatus::Repeated, None),
                    _ if ranked.is_empty() => (SuggestionStatus::None, None),
                    _ => (SuggestionStatus::Ranked, None),
                };
                suggestions.push(RowSuggestion {
                    source: row.label.clone(),
                    section: section.id.clone(),
                    occurrence: key.2,
                    row: index + 1,
                    status,
                    to,
                    candidates: ranked
                        .into_iter()
                        .take(MAX_CANDIDATES)
                        .map(|(item, _, score, alias)| SuggestedItem {
                            item: self.items[item].id.clone(),
                            score,
                            alias: alias.to_string(),
                        })
                        .collect(),
                });
            }
        }
        suggestions
    }
}

/// Export one row per suggestion of [`Taxonomy::suggest`], in the order given.
///
/// Columns: `section`, `source` (label as reported), `occurrence` and `row`
/// (counted from 1), `status` (`exact`, `repeated`, `ranked` or `none`), `to`
/// (the proposed item, null unless `exact`), `candidates` (candidate item ids
/// best first, joined by `", "`; empty without one), and `score` and `alias`
/// of the best candidate (null without one).
///
/// # Arguments
///
/// * `rows` - Suggestions returned by [`Taxonomy::suggest`].
///
/// # Errors
///
/// Returns an error if a row position exceeds the signed 64-bit range, a
/// status cannot be written as its wire label, or the columns fail table
/// validation.
pub fn suggestions_table(
    rows: &[RowSuggestion],
) -> crate::error::Result<finstack_quant_core::table::TableEnvelope> {
    use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
    use finstack_quant_core::wire::serde_label;
    let text = |name: &str, read: fn(&RowSuggestion) -> String| {
        TableColumn::new(
            name,
            TableColumnData::String(rows.iter().map(read).collect()),
        )
    };
    let statuses = rows
        .iter()
        .map(|row| serde_label(&row.status))
        .collect::<finstack_quant_core::Result<Vec<_>>>()?;
    Ok(TableEnvelope::new(
        vec![
            text("section", |row| row.section.clone()),
            text("source", |row| row.source.clone()),
            TableColumn::try_nullable_i64("occurrence", rows.iter().map(|row| row.occurrence))?,
            TableColumn::try_nullable_i64("row", rows.iter().map(|row| row.row))?,
            TableColumn::new("status", TableColumnData::String(statuses)),
            TableColumn::nullable_string("to", rows.iter().map(|row| row.to.clone())),
            text("candidates", |row| {
                row.candidates
                    .iter()
                    .map(|candidate| candidate.item.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            }),
            TableColumn::nullable_finite_f64(
                "score",
                rows.iter()
                    .map(|row| row.candidates.first().map(|candidate| candidate.score)),
            ),
            TableColumn::nullable_string(
                "alias",
                rows.iter().map(|row| {
                    row.candidates
                        .first()
                        .map(|candidate| candidate.alias.clone())
                }),
            ),
        ],
        Default::default(),
    )?)
}

#[cfg(test)]
mod tests {
    use super::{
        RowSuggestion, SuggestedItem, SuggestionStatus, singular, suggestions_table, words,
    };
    use finstack_quant_core::table::TableColumnData;

    #[test]
    fn suggestions_table_lists_each_row_with_its_best_candidates() {
        let candidate = |item: &str, score| SuggestedItem {
            item: item.into(),
            score,
            alias: item.into(),
        };
        let rows = vec![
            RowSuggestion {
                source: "Revenue".into(),
                section: "income".into(),
                occurrence: 1,
                row: 1,
                status: SuggestionStatus::Exact,
                to: Some("revenue".into()),
                candidates: vec![candidate("revenue", 1.0)],
            },
            RowSuggestion {
                source: "Other costs".into(),
                section: "income".into(),
                occurrence: 1,
                row: 2,
                status: SuggestionStatus::Ranked,
                to: None,
                candidates: vec![candidate("opex", 0.5), candidate("cogs", 0.5)],
            },
            RowSuggestion {
                source: "Memo".into(),
                section: "income".into(),
                occurrence: 1,
                row: 3,
                status: SuggestionStatus::None,
                to: None,
                candidates: Vec::new(),
            },
        ];
        let table = suggestions_table(&rows).expect("table");
        let column = |name: &str| table.column(name).expect(name).data.clone();
        assert_eq!(
            column("status"),
            TableColumnData::String(vec!["exact".into(), "ranked".into(), "none".into()])
        );
        assert_eq!(
            column("to"),
            TableColumnData::NullableString(vec![Some("revenue".into()), None, None])
        );
        assert_eq!(
            column("candidates"),
            TableColumnData::String(vec!["revenue".into(), "opex, cogs".into(), String::new()])
        );
        assert_eq!(
            column("score"),
            TableColumnData::NullableFloat64(vec![Some(1.0), Some(0.5), None])
        );
    }

    fn joined(label: &str) -> String {
        words(label).into_iter().collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn a_label_becomes_its_words() {
        assert_eq!(joined("Revenues, net"), "revenue net");
        assert_eq!(joined("D&A"), "depreciation amortization");
        assert_eq!(
            joined("Depreciation and amortisation"),
            "depreciation amortization"
        );
        assert_eq!(
            joined("SG&A expenses"),
            "selling general administrative expense"
        );
        assert_eq!(joined("Net PP&E"), "net property plant equipment");
        assert_eq!(
            joined("depreciation_amortization"),
            "depreciation amortization"
        );
        assert_eq!(
            joined("Provision for income taxes (1)"),
            "provision income tax"
        );
    }

    #[test]
    fn a_plural_becomes_singular() {
        for (plural, single) in [
            ("revenues", "revenue"),
            ("taxes", "tax"),
            ("liabilities", "liability"),
            ("losses", "loss"),
            ("sales", "sale"),
            ("gross", "gross"),
            ("basis", "basis"),
            ("surplus", "surplus"),
            ("tax", "tax"),
        ] {
            assert_eq!(singular(plural), single);
        }
    }

    #[test]
    fn from_suggestions_writes_rows_and_lays_decisions_over_them() {
        use super::{RowDecision, SourceMapping};
        use crate::source::TotalChild;
        use indexmap::IndexMap;
        let suggestion = |source: &str, status, to: Option<&str>| RowSuggestion {
            source: source.into(),
            section: "Profit and loss".into(),
            occurrence: 1,
            row: 1,
            status,
            to: to.map(Into::into),
            candidates: Vec::new(),
        };
        let suggestions = [
            suggestion("Turnover", SuggestionStatus::Exact, Some("revenue")),
            suggestion("Adjusted EBITDA", SuggestionStatus::Ranked, None),
            suggestion(
                "Depreciation",
                SuggestionStatus::Exact,
                Some("depreciation"),
            ),
            suggestion("Profit", SuggestionStatus::Exact, Some("net_income")),
        ];
        let mapping: SourceMapping = serde_json::from_value(serde_json::json!({
            "taxonomy": "corporate",
            "sections": { "Profit and loss": "income" },
            "columns": [{ "header": "FY25", "period": "2025" }],
            "rows": []
        }))
        .unwrap();
        let decisions = IndexMap::from([
            (
                "Adjusted EBITDA".to_string(),
                RowDecision {
                    to: Some("ebitda".into()),
                    ..RowDecision::default()
                },
            ),
            (
                "depreciation".to_string(),
                RowDecision {
                    sign: Some(-1),
                    ..RowDecision::default()
                },
            ),
            (
                "Profit".to_string(),
                RowDecision {
                    total_of: vec![TotalChild::Label("Turnover".into())],
                    ..RowDecision::default()
                },
            ),
        ]);
        let written =
            SourceMapping::from_suggestions(mapping.clone(), &suggestions, &decisions).unwrap();
        let rows: Vec<_> = written
            .rows
            .iter()
            .map(|row| {
                (
                    row.section.as_str(),
                    row.to.as_deref(),
                    row.sign,
                    row.total_of.len(),
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("income", Some("revenue"), 1, 0),
                ("income", Some("ebitda"), 1, 0),
                ("income", Some("depreciation"), -1, 0),
                ("income", Some("net_income"), 1, 1),
            ]
        );

        // A ranked row without a decision has no target and fails validation.
        let mut undecided = decisions;
        undecided.shift_remove("Adjusted EBITDA");
        assert!(
            SourceMapping::from_suggestions(mapping.clone(), &suggestions, &undecided).is_err()
        );
        // A decision for a label no row has is rejected.
        let stray = IndexMap::from([("Goodwill".to_string(), RowDecision::default())]);
        assert!(SourceMapping::from_suggestions(mapping, &suggestions, &stray).is_err());
    }
}

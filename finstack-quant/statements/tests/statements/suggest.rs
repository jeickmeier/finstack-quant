//! Suggestions, alias packs and the diff of a saved mapping.
#![allow(clippy::expect_used)]

use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::source::{
    CANDIDATE_THRESHOLD, MAX_CANDIDATES, MappingDiff, RowSuggestion, SourceMapping, SourceTable,
    SuggestionStatus,
};
use finstack_quant_statements::taxonomy::Taxonomy;
use indexmap::IndexMap;

const DOCUMENT: &str = include_str!("../data/source/three_statements.md");
const MAPPING: &str = include_str!("../data/source/three_statements.mapping.json");
const LABELS: &str = include_str!("../data/source/label_variants.json");

fn corporate() -> Taxonomy {
    Taxonomy::load("corporate").expect("bundled taxonomy")
}

/// The suggestion for one label on its own.
fn suggest_label(taxonomy: &Taxonomy, label: &str) -> RowSuggestion {
    let table = SourceTable::from_rows("statement", &["FY2024"], &[(label, vec![Some(1.0)])])
        .expect("table");
    taxonomy.suggest(&table).remove(0)
}

/// A suggestion as the golden file records it: the proposal, or the ranked
/// candidates with their scores to two places when nothing is proposed.
fn golden_entry(label: &str, suggestion: &RowSuggestion) -> serde_json::Value {
    let mut entry = serde_json::json!({ "label": label, "status": suggestion.status });
    match &suggestion.to {
        Some(to) => entry["to"] = to.as_str().into(),
        None if suggestion.candidates.is_empty() => {}
        None => {
            entry["candidates"] = suggestion
                .candidates
                .iter()
                .map(|candidate| {
                    serde_json::json!([candidate.item, (candidate.score * 100.0).round() / 100.0])
                })
                .collect();
        }
    }
    entry
}

/// Slice 5 exit evidence: labels as filings write them, each with the item
/// it must be proposed for, the candidates it must be ranked against, or
/// nothing.
#[test]
fn real_world_labels_get_the_recorded_suggestions() {
    let taxonomy = corporate();
    let golden: Vec<serde_json::Value> = serde_json::from_str(LABELS).expect("golden");
    assert!(golden.len() > 100, "{} labels", golden.len());
    let mut wrong = Vec::new();
    for expected in &golden {
        let label = expected["label"].as_str().expect("label");
        let actual = golden_entry(label, &suggest_label(&taxonomy, label));
        if &actual != expected {
            wrong.push(format!("expected {expected}\n  actual {actual}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));

    // The file is more than the alias list restated: it holds labels with
    // no exact item and labels that must not be proposed at all.
    let count = |status: &str| golden.iter().filter(|e| e["status"] == status).count();
    assert!(count("ranked") >= 10 && count("none") >= 20, "{golden:?}");
}

#[test]
fn a_near_miss_is_ranked_and_never_proposed() {
    let taxonomy = corporate();
    for (label, item) in [
        ("Deferred revenue", "revenue"),
        ("Adjusted EBITDA", "ebitda"),
        ("Restricted cash", "cash"),
    ] {
        let suggestion = suggest_label(&taxonomy, label);
        assert_eq!(suggestion.status, SuggestionStatus::Ranked, "{label}");
        assert_eq!(suggestion.to, None, "{label}");
        assert_eq!(suggestion.candidates[0].item, item, "{label}");
        assert!(suggestion.candidates[0].score < 1.0, "{label}");
    }
    for label in [
        "Interest income",
        "Net income attributable to noncontrolling interests",
        "Goodwill",
        "Other",
    ] {
        let suggestion = suggest_label(&taxonomy, label);
        assert_eq!(suggestion.status, SuggestionStatus::None, "{label}");
        assert!(suggestion.candidates.is_empty(), "{label}");
    }
    // Two items share the words; neither is proposed, and equal scores keep
    // taxonomy order.
    let both = suggest_label(&taxonomy, "Total liabilities and equity");
    assert_eq!(both.status, SuggestionStatus::Ranked);
    let items: Vec<&str> = both.candidates.iter().map(|c| c.item.as_str()).collect();
    assert_eq!(items[..2], ["total_liabilities", "total_equity"]);
    assert_eq!(both.candidates[0].score, both.candidates[1].score);
    assert!(both.candidates.len() <= MAX_CANDIDATES);
    assert!(
        both.candidates
            .iter()
            .all(|candidate| candidate.score >= CANDIDATE_THRESHOLD)
    );
}

#[test]
fn a_parsed_document_is_suggested_row_by_row() {
    let source = SourceTable::from_markdown(DOCUMENT).expect("markdown");
    let suggestions = corporate().suggest(&source);
    let find = |section: &str, label: &str, occurrence: u32| {
        suggestions
            .iter()
            .find(|s| {
                s.section.contains(section) && s.source == label && s.occurrence == occurrence
            })
            .unwrap_or_else(|| panic!("no suggestion for {label}"))
    };

    // The footnote mark and the emphasis are gone; the alias carries it.
    let revenue = find("Operations", "Revenue¹", 1);
    assert_eq!(revenue.to.as_deref(), Some("revenue"));
    assert_eq!(revenue.row, 1);
    assert_eq!(revenue.candidates[0].item, "revenue");
    assert_eq!(revenue.candidates[0].score, 1.0);

    // A heading row holds no cell and gets no entry.
    assert!(
        !suggestions
            .iter()
            .any(|s| s.source == "Operating expenses:")
    );
    assert!(!suggestions.iter().any(|s| s.source == "Assets"));

    // A repeated label keeps its occurrence, so the entry names its row.
    assert_eq!(
        find("Operations", "Other", 2).status,
        SuggestionStatus::None
    );

    // Net income is on the income statement first. Mapping the cash flow
    // statement's row to the same item would add the two, so it is flagged.
    assert_eq!(
        find("Operations", "Net income", 1).to.as_deref(),
        Some("net_income")
    );
    let repeated = find("Cash Flows", "Net income", 1);
    assert_eq!(repeated.status, SuggestionStatus::Repeated);
    assert_eq!(repeated.to, None);
    assert_eq!(repeated.candidates[0].item, "net_income");
    // "Gross margin" is an alias of gross profit; the percentage row below
    // the reported gross profit is not proposed for it a second time.
    assert_eq!(
        find("Operations", "Gross margin", 1).status,
        SuggestionStatus::Repeated
    );

    // Every proposal is an item, and no item is proposed twice.
    let taxonomy = corporate();
    let proposed: Vec<&str> = suggestions.iter().filter_map(|s| s.to.as_deref()).collect();
    assert!(
        proposed
            .iter()
            .all(|item| taxonomy.get_item(item).is_some())
    );
    let distinct: indexmap::IndexSet<&str> = proposed.iter().copied().collect();
    assert_eq!(distinct.len(), proposed.len());

    // Every proposal agrees with the mapping an analyst confirmed for this
    // document.
    let mapping = SourceMapping::from_json_str(MAPPING).expect("mapping");
    for suggestion in suggestions.iter().filter(|s| s.to.is_some()) {
        let section = mapping
            .sections
            .get(&suggestion.section)
            .unwrap_or(&suggestion.section);
        let confirmed = mapping
            .rows
            .iter()
            .find(|row| {
                &row.section == section
                    && row.occurrence == suggestion.occurrence
                    && finstack_quant_statements::taxonomy::fold_label(&row.source)
                        == finstack_quant_statements::taxonomy::fold_label(&suggestion.source)
            })
            .unwrap_or_else(|| panic!("{} is not in the mapping", suggestion.source));
        assert_eq!(confirmed.to, suggestion.to, "{}", suggestion.source);
    }
}

#[test]
fn a_suggestion_round_trips_without_its_empty_fields() {
    let taxonomy = corporate();
    let exact = suggest_label(&taxonomy, "Net sales");
    let json = serde_json::to_value(&exact).expect("json");
    assert_eq!(
        json,
        serde_json::json!({
            "source": "Net sales", "section": "statement", "occurrence": 1, "row": 1,
            "status": "exact", "to": "revenue",
            "candidates": [{ "item": "revenue", "score": 1.0, "alias": "net sales" }],
        })
    );
    assert_eq!(
        serde_json::from_value::<RowSuggestion>(json).expect("back"),
        exact
    );
    let none = serde_json::to_value(suggest_label(&taxonomy, "Goodwill")).expect("json");
    assert_eq!(
        none,
        serde_json::json!({
            "source": "Goodwill", "section": "statement", "occurrence": 1, "row": 1,
            "status": "none",
        })
    );
}

#[test]
fn no_two_bundled_items_share_an_alias_as_suggestions_read_it() {
    // Each alias on its own must propose its own item: were two items to
    // share the words of an alias, neither could be proposed for it.
    for id in Taxonomy::builtin_ids() {
        let taxonomy = Taxonomy::load(id).expect("bundled taxonomy");
        for item in &taxonomy.items {
            for alias in item.aliases.iter().chain([&item.name, &item.id]) {
                let suggestion = suggest_label(&taxonomy, alias);
                assert_eq!(
                    suggestion.to.as_deref(),
                    Some(item.id.as_str()),
                    "alias '{alias}' of '{}': {suggestion:?}",
                    item.id
                );
            }
        }
    }
}

fn aliases(pairs: &[(&str, &[&str])]) -> IndexMap<String, Vec<String>> {
    pairs
        .iter()
        .map(|(item, labels)| {
            (
                (*item).to_string(),
                labels.iter().map(|label| (*label).to_string()).collect(),
            )
        })
        .collect()
}

#[test]
fn a_firm_alias_teaches_the_next_suggestion() {
    let taxonomy = corporate();
    assert_eq!(
        suggest_label(&taxonomy, "Fee income").status,
        SuggestionStatus::None
    );

    let pack = aliases(&[
        ("revenue", &["Fee income", "Net Sales"]),
        ("cogs", &["Fulfilment"]),
    ]);
    let taught = taxonomy.clone().with_aliases(&pack).expect("aliases");
    assert_eq!(
        suggest_label(&taught, "Fee income:").to.as_deref(),
        Some("revenue")
    );
    assert_eq!(
        suggest_label(&taught, "Fulfilment").to.as_deref(),
        Some("cogs")
    );

    // The variant, the items and their derivations are unchanged, and a
    // label the item already had is not added again.
    assert_eq!(taught.id, taxonomy.id);
    let revenue = taught.get_item("revenue").expect("revenue");
    let before = taxonomy.get_item("revenue").expect("revenue");
    assert_eq!(revenue.aliases.len(), before.aliases.len() + 1);
    assert_eq!(taught.clone().with_aliases(&pack).expect("again"), taught);

    // It stands in for the original where a mapping names the taxonomy.
    let source = SourceTable::from_markdown(DOCUMENT).expect("markdown");
    let mapping = SourceMapping::from_json_str(MAPPING).expect("mapping");
    let mut builder = ModelBuilder::new("borrower");
    builder
        .periods("2024Q1..2025Q4", Some("2025Q2"))
        .expect("periods");
    builder.taxonomy(taught).expect("taxonomy");
    builder.import_mapped(&source, &mapping).expect("import");
}

#[test]
fn an_alias_pack_is_validated() {
    let taxonomy = corporate();
    for (pack, expected) in [
        (aliases(&[("revenues", &["Fees"])]), "no item 'revenues'"),
        (
            aliases(&[("cogs", &["Net sales"])]),
            "already an alias of 'revenue'",
        ),
        (aliases(&[("cogs", &[" - "])]), "is blank"),
        (
            aliases(&[("cogs", &["Fees"]), ("opex", &["FEES."])]),
            "already an alias of 'cogs'",
        ),
    ] {
        let error = taxonomy
            .clone()
            .with_aliases(&pack)
            .expect_err(expected)
            .to_string();
        assert!(error.contains(expected), "{error}");
    }
}

fn diff(document: &str) -> MappingDiff {
    let source = SourceTable::from_markdown(document).expect("markdown");
    SourceMapping::from_json_str(MAPPING)
        .expect("mapping")
        .diff(&source)
        .expect("diff")
}

/// What `import_mapped` rejects `document` for, one problem per entry.
fn import_problems(document: &str) -> Vec<String> {
    let source = SourceTable::from_markdown(document).expect("markdown");
    let mapping = SourceMapping::from_json_str(MAPPING).expect("mapping");
    let mut builder = ModelBuilder::new("borrower");
    builder
        .periods("2024Q1..2025Q4", Some("2025Q3"))
        .expect("periods");
    builder.taxonomy(corporate()).expect("taxonomy");
    match builder.import_mapped(&source, &mapping) {
        Ok(_) => Vec::new(),
        Err(error) => error
            .to_string()
            .split_once("Cannot import: ")
            .expect("import error")
            .1
            .split("; ")
            .map(str::to_string)
            .collect(),
    }
}

/// The next quarter's report: a new period column, a renamed row, a new
/// row and a row that is no longer reported.
fn next_quarter() -> String {
    let document = DOCUMENT
        .replace(
            "| Q2 2025 | Q2 2024 | % change |",
            "| Q3 2025 | Q2 2024 | % change |",
        )
        .replace("| Cost of sales |", "| Cost of revenue |")
        .replace(
            "| **Operating income** |",
            "| Restructuring charges | (9) | – | n/m | (9) | (9) |\n| **Operating income** |",
        )
        .replace("| Inventories | 300 | 310 |\n", "");
    assert_ne!(document, DOCUMENT);
    document
}

/// Slice 5 exit evidence: the saved mapping against the same document
/// reports nothing; against the next period's it reports only what changed.
#[test]
fn a_second_period_reports_only_the_changed_rows() {
    let same = diff(DOCUMENT);
    assert!(same.is_empty(), "{same:?}");
    assert_eq!(
        serde_json::to_value(&same).expect("json"),
        serde_json::json!({})
    );
    assert!(import_problems(DOCUMENT).is_empty());

    let changed = diff(&next_quarter());
    assert_eq!(
        serde_json::to_value(&changed).expect("json"),
        serde_json::json!({
            "new_rows": [
                { "source": "Cost of revenue", "section": "income", "occurrence": 1, "row": 2 },
                { "source": "Restructuring charges", "section": "income", "occurrence": 1,
                  "row": 8 },
            ],
            "gone_rows": [
                { "source": "Cost of sales", "section": "income", "to": "cogs", "sign": -1 },
                { "source": "Inventories", "section": "balance", "to": "inventory" },
            ],
            "new_columns": [{ "header": "Q3 2025", "section": "income", "column": 1 }],
        })
    );
    assert!(!changed.is_empty());
    // The key metrics table still has a "Q2 2025" column, so that entry of
    // the mapping is still in use.
    assert!(changed.gone_columns.is_empty());

    // A renamed row is one gone and one new; the suggestion for the new row
    // is the item the gone row was mapped to.
    let source = SourceTable::from_markdown(&next_quarter()).expect("markdown");
    let suggestions = corporate().suggest(&source);
    let renamed = suggestions
        .iter()
        .find(|s| s.source == "Cost of revenue")
        .expect("suggestion");
    assert_eq!(renamed.to, changed.gone_rows[0].to);
}

#[test]
fn every_diff_entry_is_a_problem_the_import_reports() {
    let document = next_quarter()
        .replace(
            "| Q2 2025 | Q2 2024 | LTM Jun-25 |",
            "| Q3 2025 | Q2 2024 | LTM Jun-25 |",
        )
        .replace("## Key metrics", "## Key performance indicators");
    let changed = diff(&document);
    let problems = import_problems(&document);

    let mut expected: Vec<String> = Vec::new();
    for row in &changed.new_rows {
        expected.push(format!(
            "source row '{}' (section '{}') is not in the mapping",
            row.source, row.section
        ));
    }
    for row in &changed.gone_rows {
        expected.push(format!(
            "mapping row '{}' (section '{}') is not in the source table",
            row.source, row.section
        ));
    }
    for column in &changed.new_columns {
        expected.push(format!(
            "column {} '{}' (section '{}') has no entry in the mapping",
            column.column, column.header, column.section
        ));
    }
    for column in &changed.gone_columns {
        expected.push(format!(
            "mapping column '{}' is not in the source table",
            column.header.as_deref().expect("header")
        ));
    }
    for section in &changed.gone_sections {
        expected.push(format!(
            "mapping section '{section}' is not in the source table"
        ));
    }
    // Import also reports what follows from a gone row: a total row that
    // still names it.
    let (follow_on, mut reported): (Vec<String>, Vec<String>) = problems
        .into_iter()
        .partition(|problem| problem.starts_with("total row "));
    assert_eq!(follow_on.len(), 2, "{follow_on:?}");
    reported.sort();
    expected.sort();
    assert_eq!(reported, expected);

    assert_eq!(changed.gone_sections, ["Key metrics"]);
    assert_eq!(changed.gone_columns.len(), 1);
    assert_eq!(changed.gone_columns[0].header.as_deref(), Some("Q2 2025"));
    // The renamed section keeps its own id, and its rows are all new.
    assert!(
        changed
            .new_rows
            .iter()
            .any(|row| row.section == "Key performance indicators"
                && row.source == "Adjusted EBITDA")
    );
    assert!(changed.gone_rows.iter().any(|row| row.section == "metrics"));
}

#[test]
fn a_diff_ignores_what_an_import_ignores() {
    // A heading row and a spacer column hold no cell and are never new; a
    // repeated label is matched by its occurrence.
    let source = SourceTable::from_markdown(
        "## Income\n\
         | | FY2024 | | FY2023 |\n|---|---|---|---|\n\
         | Costs: | | | |\n\
         | Other | 1 | | 2 |\n\
         | Other | 3 | | 4 |\n\
         | Other | 5 | | 6 |\n",
    )
    .expect("markdown");
    let mapping = SourceMapping::from_json_str(
        r#"{ "taxonomy": "corporate",
             "columns": [ { "header": "FY2024", "period": "2024" },
                          { "header": "FY2023", "period": "2023" } ],
             "rows": [ { "source": "Other", "section": "income", "kind": "flow" },
                       { "source": "other", "section": "Income", "occurrence": 2,
                         "ignore": "immaterial" },
                       { "source": "Other", "section": "income", "occurrence": 4,
                         "kind": "flow" } ] }"#,
    )
    .expect("mapping");
    let changed = mapping.diff(&source).expect("diff");
    assert_eq!(
        serde_json::to_value(&changed).expect("json"),
        serde_json::json!({
            "new_rows": [{ "source": "Other", "section": "Income", "occurrence": 3, "row": 4 }],
            "gone_rows": [{ "source": "Other", "section": "income", "occurrence": 4,
                            "kind": "flow" }],
        })
    );
    let back: MappingDiff =
        serde_json::from_value(serde_json::to_value(&changed).expect("json")).expect("back");
    assert_eq!(back, changed);
}

#[test]
fn a_diff_rejects_inputs_it_cannot_compare() {
    let source = SourceTable::from_markdown(
        "## Income\n| | FY2024 |\n|---|---|\n| Revenue | 1 |\n\
         ## Operations\n| | FY2024 |\n|---|---|\n| Revenue | 1 |\n",
    )
    .expect("markdown");
    let mapping = SourceMapping::from_json_str(
        r#"{ "taxonomy": "corporate", "sections": { "Operations": "income" },
             "columns": [ { "header": "FY2024", "period": "2024" } ],
             "rows": [ { "source": "Revenue", "section": "income", "to": "revenue" } ] }"#,
    )
    .expect("mapping");
    let error = mapping.diff(&source).expect_err("clash").to_string();
    assert!(error.contains("would both be 'income'"), "{error}");

    let mut invalid = mapping;
    invalid.scale = 0.0;
    let table = SourceTable::from_rows("income", &["FY2024"], &[("Revenue", vec![Some(1.0)])])
        .expect("table");
    assert!(invalid.diff(&table).is_err());
}

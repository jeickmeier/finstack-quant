//! Reading the pipe tables of a parsed document into a [`SourceTable`].

use super::{SourceCell, SourceRow, SourceSection, SourceTable};
use crate::error::{Error, Result};
use crate::taxonomy::fold_label;
use indexmap::IndexSet;

impl SourceTable {
    /// Read the pipe tables of a markdown document, as a document parser
    /// emits them.
    ///
    /// Structural only: every cell is kept as text, and no number, period,
    /// scale or sign is read here. A [`SourceMapping`](super::SourceMapping)
    /// gives the cells their meaning when it is applied.
    ///
    /// - Each table with at least one value column is a section. The first
    ///   column holds the labels; the rest are value columns. A table of one
    ///   column holds no figures and is not a section.
    /// - A section's id is the nearest heading above its table, since the
    ///   table before it: a `#` heading or a line that is wholly bold. A
    ///   table with no such heading, or whose heading an earlier section
    ///   already took, is `table_<n>`, counting sections from 1.
    /// - Cell text loses its emphasis marks, backslash escapes and line
    ///   breaks. An empty cell is a missing cell. A row with nothing in any
    ///   cell is dropped; a row with a label and no figures (a heading row
    ///   such as "Current assets") is kept.
    ///
    /// # Arguments
    ///
    /// * `text` - Markdown text holding one or more pipe tables: a header
    ///   row, a delimiter row (`| --- | ---: |`), then one row per line.
    ///   Pipes at the edges are optional and a literal pipe is written `\|`.
    ///
    /// # Errors
    ///
    /// Returns an invalid-input error naming the line of a row or delimiter
    /// row whose cell count differs from its table's header, or when the text holds no
    /// table with a value column. Returns the [`SourceTable::validate`]
    /// error otherwise.
    pub fn from_markdown(text: &str) -> Result<Self> {
        let lines: Vec<&str> = text.lines().collect();
        let mut sections: Vec<SourceSection> = Vec::new();
        let mut taken = IndexSet::new();
        let mut heading: Option<String> = None;
        let mut index = 0;
        while index < lines.len() {
            let Some(header) = table_start(&lines, index)? else {
                if let Some(text) = heading_text(lines[index]) {
                    heading = Some(text);
                }
                index += 1;
                continue;
            };
            let mut rows = Vec::new();
            index += 2;
            while let Some(cells) = lines.get(index).and_then(|line| split_row(line)) {
                if cells.len() != header.len() {
                    return Err(Error::invalid_input(format!(
                        "Markdown line {}: the row has {} cells and its table has {} columns",
                        index + 1,
                        cells.len(),
                        header.len()
                    )));
                }
                index += 1;
                if cells.iter().all(String::is_empty) {
                    continue;
                }
                let mut cells = cells.into_iter();
                rows.push(SourceRow {
                    label: cells.next().unwrap_or_default(),
                    cells: cells
                        .map(|cell| (!cell.is_empty()).then_some(SourceCell::Text(cell)))
                        .collect(),
                });
            }
            let named = heading.take();
            if header.len() < 2 {
                continue;
            }
            let id = named
                .filter(|name| {
                    let folded = fold_label(name);
                    !folded.is_empty() && !taken.contains(&folded)
                })
                .unwrap_or_else(|| format!("table_{}", sections.len() + 1));
            taken.insert(fold_label(&id));
            sections.push(SourceSection {
                id,
                headers: header.into_iter().skip(1).collect(),
                rows,
            });
        }
        if sections.is_empty() {
            return Err(Error::invalid_input(
                "The markdown text has no pipe table with a value column",
            ));
        }
        let table = Self { sections };
        table.validate()?;
        Ok(table)
    }
}

/// The header cells of a table starting at `index`: a row of cells followed
/// by a delimiter row of the same width.
///
/// A delimiter row of another width is an error: the table under it would
/// otherwise be passed over without a word.
fn table_start(lines: &[&str], index: usize) -> Result<Option<Vec<String>>> {
    let Some(header) = split_row(lines[index]) else {
        return Ok(None);
    };
    let Some(delimiter) = lines.get(index + 1).and_then(|line| split_row(line)) else {
        return Ok(None);
    };
    let is_rule = |cell: &String| {
        let rule = cell.trim_start_matches(':').trim_end_matches(':');
        !rule.is_empty() && rule.chars().all(|c| c == '-')
    };
    if !delimiter.iter().all(is_rule) {
        return Ok(None);
    }
    if delimiter.len() != header.len() {
        return Err(Error::invalid_input(format!(
            "Markdown line {}: the delimiter row has {} cells and the header above it has {}",
            index + 2,
            delimiter.len(),
            header.len()
        )));
    }
    Ok(Some(header))
}

/// The cleaned cells of one table row, or `None` for a line that is not one.
fn split_row(line: &str) -> Option<Vec<String>> {
    let line = line.trim();
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut piped = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                cell.push('|');
                chars.next();
            }
            '|' => {
                piped = true;
                cells.push(std::mem::take(&mut cell));
            }
            _ => cell.push(c),
        }
    }
    if !piped {
        return None;
    }
    // A pipe at an edge opens or closes the row; it does not add a cell.
    if !cell.trim().is_empty() {
        cells.push(cell);
    }
    if line.starts_with('|') {
        cells.remove(0);
    }
    Some(cells.iter().map(|cell| clean(cell)).collect())
}

/// The text of a heading line: `## Title`, or a line that is wholly bold.
fn heading_text(line: &str) -> Option<String> {
    let line = line.trim();
    let hashes = line.chars().take_while(|c| *c == '#').count();
    let text = if (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') {
        clean(line[hashes..].trim_end_matches('#'))
    } else if ["**", "__"]
        .iter()
        .any(|mark| line.len() > 4 && line.starts_with(mark) && line.ends_with(mark))
    {
        clean(line)
    } else {
        return None;
    };
    (!text.is_empty()).then_some(text)
}

/// Cell text without its markdown: line breaks become spaces, bold marks and
/// the emphasis or code marks around the whole cell are dropped, a backslash escape is the
/// character it escapes, and runs of spaces collapse.
fn clean(cell: &str) -> String {
    let mut text = cell.trim().to_string();
    for line_break in ["<br>", "<br/>", "<br />", "<BR>"] {
        text = text.replace(line_break, " ");
    }
    let text = text.replace("**", "");
    let mut text = text.trim();
    loop {
        let unwrapped = ["__", "*", "_", "`"].iter().find_map(|mark| {
            (text.len() > 2 * mark.len())
                .then(|| text.strip_prefix(*mark)?.strip_suffix(*mark))
                .flatten()
        });
        match unwrapped {
            Some(inner) => text = inner.trim(),
            None => break,
        }
    }
    let mut cleaned = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match chars.peek() {
            Some(next) if c == '\\' && next.is_ascii_punctuation() => {}
            _ => cleaned.push(c),
        }
    }
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(cell: &str) -> Option<SourceCell> {
        Some(SourceCell::Text(cell.to_string()))
    }

    #[test]
    fn tables_headings_and_cells_are_read_as_written() {
        let table = SourceTable::from_markdown(
            "# Acme Corp\n\
             Some prose | with a pipe, and no table under it.\n\
             \n\
             ## Consolidated Statements of Operations\n\
             ($ in thousands)\n\
             \n\
             | | Q2 2025 | Q2 2024 | |\n\
             |---|---:|:---:|---|\n\
             | **Revenue**¹ | $ 1,200 | 1,100 | |\n\
             | Cost of sales | (700) | \\- | |\n\
             | | | | |\n\
             | **Operating expenses:** | | | |\n\
             |   Selling \\| marketing<br>expense | `50` | *n/a* | |\n\
             \n\
             | Note | Text |\n\
             | --- | --- |\n\
             | 1 | Unaudited |\n\
             \n\
             **Consolidated Balance Sheets**\n\
             \n\
             Assets | Jun 30, 2025\n\
             --- | ---\n\
             Cash | 10\n\
             \n\
             | Only labels |\n\
             | --- |\n\
             | Not a section |\n\
             \n\
             ## Consolidated statements of operations\n\
             | Segment | Q2 2025 |\n\
             | --- | --- |\n\
             | Hardware | 900 |\n",
        )
        .expect("valid markdown");
        let ids: Vec<_> = table.sections.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "Consolidated Statements of Operations",
                "table_2",
                "Consolidated Balance Sheets",
                "table_4",
            ]
        );
        let income = &table.sections[0];
        assert_eq!(income.headers, ["Q2 2025", "Q2 2024", ""]);
        let labels: Vec<_> = income.rows.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "Revenue¹",
                "Cost of sales",
                "Operating expenses:",
                "Selling | marketing expense",
            ]
        );
        assert_eq!(income.rows[0].cells, [text("$ 1,200"), text("1,100"), None]);
        assert_eq!(income.rows[1].cells, [text("(700)"), text("-"), None]);
        assert!(income.rows[2].is_blank());
        assert_eq!(income.rows[3].cells, [text("50"), text("n/a"), None]);
        assert_eq!(table.sections[2].headers, ["Jun 30, 2025"]);
        assert_eq!(table.sections[2].rows[0].cells, [text("10")]);
    }

    #[test]
    fn a_ragged_row_and_a_text_with_no_table_are_errors() {
        let error = SourceTable::from_markdown("| a | b |\n| --- | --- |\n| x | 1 | 2 |\n")
            .expect_err("ragged row")
            .to_string();
        assert!(
            error.contains("Markdown line 3: the row has 3 cells and its table has 2 columns"),
            "{error}"
        );
        let error = SourceTable::from_markdown(
            "| a | b |\n| --- | --- |\n| x | 1 |\n\n| c | d | e |\n| --- | --- |\n| y | 2 | 3 |\n",
        )
        .expect_err("short delimiter row")
        .to_string();
        assert!(
            error.contains(
                "Markdown line 6: the delimiter row has 2 cells and the header above it has 3"
            ),
            "{error}"
        );
        for text in [
            "",
            "no table here",
            "| a |\n| --- |\n| x |\n",
            "| a | b |\n",
        ] {
            let error = SourceTable::from_markdown(text)
                .expect_err("no table")
                .to_string();
            assert!(
                error.contains("no pipe table with a value column"),
                "{error}"
            );
        }
    }
}

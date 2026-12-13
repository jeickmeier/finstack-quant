//! The grammar of one text cell of a parsed statement.
//!
//! A numeric frame never reaches this module: its cells are numbers already.
//! Text cells come from [`SourceTable::from_markdown`](super::SourceTable::from_markdown),
//! and are read here, strictly, when a mapping is applied. Nothing is
//! coerced: a cell that is not one of the forms below is an error.

use super::{DashMeaning, NumberFormat};

/// What one text cell holds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum CellValue {
    /// No observation: an empty cell, a word for "not available", or a dash
    /// the mapping reads as missing.
    Missing,
    /// A figure in the document's own units.
    Number(f64),
    /// A percentage, as a fraction (`12.3%` is `0.123`).
    Percent(f64),
}

/// Why a text cell could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CellError {
    /// The cell is a dash and the mapping does not say what a dash means.
    Dash,
    /// The cell is not a number in the mapping's number format.
    Unreadable,
}

const NOT_AVAILABLE: [&str; 6] = ["n/a", "na", "n.a.", "nm", "n/m", "n.m."];
const CURRENCY_MARKS: [char; 12] = ['$', '€', '£', '¥', '₹', '₩', '₽', '₺', '₪', '₫', '₱', '฿'];
const DASHES: [char; 4] = ['-', '\u{2212}', '\u{2013}', '\u{2014}'];
/// Hyphen-minus, minus sign and en dash: the forms a parser gives a minus.
const MINUS: [char; 3] = ['-', '\u{2212}', '\u{2013}'];

/// Read one text cell.
///
/// Accepted forms, after currency marks are dropped: an empty cell or `n/a`,
/// `na`, `n.a.`, `nm`, `n/m`, `n.m.` (missing); a lone dash (zero or missing
/// as `dash` states); a number in `format` with an optional sign, written as
/// a leading or trailing minus or as parentheses; and any of those numbers
/// followed by `%`.
pub(crate) fn read_cell(
    text: &str,
    format: NumberFormat,
    dash: Option<DashMeaning>,
) -> Result<CellValue, CellError> {
    let stripped = without_currency_mark(text).ok_or(CellError::Unreadable)?;
    let mut body = stripped.trim();
    if body.is_empty() && text.trim().is_empty() {
        return Ok(CellValue::Missing);
    }
    if NOT_AVAILABLE.contains(&body.to_lowercase().as_str()) {
        return Ok(CellValue::Missing);
    }
    let mut chars = body.chars();
    if let (Some(only), None) = (chars.next(), chars.next())
        && DASHES.contains(&only)
    {
        return match dash {
            Some(DashMeaning::Zero) => Ok(CellValue::Number(0.0)),
            Some(DashMeaning::Missing) => Ok(CellValue::Missing),
            None => Err(CellError::Dash),
        };
    }

    let mut percent = false;
    let mut negative = false;
    if let Some(rest) = body.strip_suffix('%') {
        percent = true;
        body = rest.trim_end();
    }
    if let Some(inner) = body
        .strip_prefix('(')
        .and_then(|rest| rest.strip_suffix(')'))
    {
        negative = true;
        body = inner.trim();
        if let Some(rest) = body.strip_suffix('%') {
            if percent {
                return Err(CellError::Unreadable);
            }
            percent = true;
            body = rest.trim_end();
        }
    }
    let unsigned = body
        .strip_prefix(MINUS)
        .map(str::trim_start)
        .or_else(|| body.strip_suffix(&MINUS[..2]).map(str::trim_end));
    if let Some(rest) = unsigned {
        if negative {
            return Err(CellError::Unreadable);
        }
        negative = true;
        body = rest;
    }

    let mut digits = read_digits(body, format).ok_or(CellError::Unreadable)?;
    if percent {
        // Shift the decimal point in the text, so `43.8%` is the double
        // nearest 0.438 and not 43.8 divided by 100.
        digits.push_str("e-2");
    }
    let magnitude: f64 = digits.parse().map_err(|_| CellError::Unreadable)?;
    let value = if negative { -magnitude } else { magnitude };
    Ok(if percent {
        CellValue::Percent(value)
    } else {
        CellValue::Number(value)
    })
}

/// `text` without its currency mark. At most one is accepted, and not inside
/// the number: `$ 1,234`, `($1,234)` and `1,234 €` have one, `1$234` and
/// `$$5` are not numbers.
fn without_currency_mark(text: &str) -> Option<String> {
    let is_mark = |c: char| CURRENCY_MARKS.contains(&c);
    let Some(at) = text.find(is_mark) else {
        return Some(text.to_string());
    };
    let (before, rest) = text.split_at(at);
    let after: String = rest.chars().skip(1).collect();
    let in_number = |c: char| c.is_ascii_digit() || c == '.' || c == ',';
    let inside =
        before.trim_end().ends_with(in_number) && after.trim_start().starts_with(in_number);
    (!after.contains(is_mark) && !inside).then(|| format!("{before}{after}"))
}

/// Read an unsigned number, as plain digits with a dot decimal: digits,
/// grouped in threes or not grouped, with an optional decimal part.
fn read_digits(text: &str, format: NumberFormat) -> Option<String> {
    let (is_group, decimal): (fn(char) -> bool, char) = match format {
        NumberFormat::CommaDot => (|c| c == ',', '.'),
        NumberFormat::DotComma => (|c| c == '.', ','),
        NumberFormat::SpaceComma => (
            |c| matches!(c, ' ' | '\u{a0}' | '\u{202f}' | '\u{2009}'),
            ',',
        ),
    };
    let (whole, fraction) = match text.split_once(decimal) {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (text, None),
    };
    let all_digits = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit());
    if fraction.is_some_and(|fraction| !all_digits(fraction)) {
        return None;
    }
    let mut digits = String::new();
    if whole.contains(is_group) {
        for (index, group) in whole.split(is_group).enumerate() {
            let sized = if index == 0 {
                (1..=3).contains(&group.len())
            } else {
                group.len() == 3
            };
            if !sized || !all_digits(group) {
                return None;
            }
            digits.push_str(group);
        }
    } else if all_digits(whole) {
        digits.push_str(whole);
    } else if !(whole.is_empty() && fraction.is_some()) {
        return None;
    }
    if let Some(fraction) = fraction {
        digits.push('.');
        digits.push_str(fraction);
    }
    Some(digits)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Result<CellValue, CellError> {
        read_cell(text, NumberFormat::CommaDot, Some(DashMeaning::Zero))
    }

    #[test]
    fn numbers_signs_and_currency_marks() {
        for (text, expected) in [
            ("1234", 1234.0),
            ("1,234", 1234.0),
            ("1,234,567.89", 1_234_567.89),
            ("0.5", 0.5),
            (".5", 0.5),
            ("(1,234)", -1234.0),
            ("( 1,234 )", -1234.0),
            ("-1,234", -1234.0),
            ("\u{2212}1,234", -1234.0),
            ("\u{2013} 1,234", -1234.0),
            ("1,234-", -1234.0),
            ("$ 1,234", 1234.0),
            ("$(1,234)", -1234.0),
            ("($1,234)", -1234.0),
            ("-$1,234.50", -1234.5),
            ("1,234 €", 1234.0),
            ("0", 0.0),
        ] {
            assert_eq!(read(text), Ok(CellValue::Number(expected)), "{text}");
        }
    }

    #[test]
    fn missing_dash_and_percent() {
        for text in ["", "  ", "n/a", "N/A", "NA", "nm", "n.m.", "$"] {
            let expected = if text == "$" {
                Err(CellError::Unreadable)
            } else {
                Ok(CellValue::Missing)
            };
            assert_eq!(read(text), expected, "{text:?}");
        }
        for dash in ["-", "\u{2013}", "\u{2014}", "\u{2212}", "$ -", "$\u{2014}"] {
            assert_eq!(read(dash), Ok(CellValue::Number(0.0)), "{dash}");
            assert_eq!(
                read_cell(dash, NumberFormat::CommaDot, Some(DashMeaning::Missing)),
                Ok(CellValue::Missing)
            );
            assert_eq!(
                read_cell(dash, NumberFormat::CommaDot, None),
                Err(CellError::Dash)
            );
        }
        for (text, fraction) in [
            ("12.3%", 0.123),
            ("(12.3%)", -0.123),
            ("(12.3)%", -0.123),
            ("-5 %", -0.05),
            ("43.8%", 0.438),
            (".5%", 0.005),
        ] {
            assert_eq!(read(text), Ok(CellValue::Percent(fraction)), "{text}");
        }
    }

    #[test]
    fn other_number_formats() {
        let dot_comma = |text| read_cell(text, NumberFormat::DotComma, None);
        assert_eq!(dot_comma("1.234,56"), Ok(CellValue::Number(1234.56)));
        assert_eq!(dot_comma("(1.234)"), Ok(CellValue::Number(-1234.0)));
        assert_eq!(dot_comma("1,5"), Ok(CellValue::Number(1.5)));
        assert_eq!(dot_comma("1,234.56"), Err(CellError::Unreadable));
        let space_comma = |text| read_cell(text, NumberFormat::SpaceComma, None);
        assert_eq!(space_comma("1 234,56"), Ok(CellValue::Number(1234.56)));
        assert_eq!(space_comma("1\u{a0}234"), Ok(CellValue::Number(1234.0)));
        // In the default format a dot is the decimal point, never a group.
        assert_eq!(read("1.234"), Ok(CellValue::Number(1.234)));
    }

    #[test]
    fn nothing_else_is_coerced() {
        for text in [
            "1,23",
            "12,34,567",
            "1,2345",
            "1.2.3",
            "1,234.",
            "1e3",
            "4.5x",
            "1,234 (1)",
            "1,234a",
            "(1,234",
            "-(1,234)",
            "(-1,234)",
            "--1",
            "1 234",
            "abc",
            "12.3%%",
            "(12%)%",
            "USD 5",
            "see note",
            "1$234",
            "12€50",
            "$$5",
            "$ 5 $",
            "1,$234",
        ] {
            assert_eq!(read(text), Err(CellError::Unreadable), "{text}");
        }
    }
}

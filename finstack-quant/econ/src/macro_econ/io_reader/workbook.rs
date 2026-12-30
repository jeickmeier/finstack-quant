//! Streaming worksheet cells, bounded before rectangularization.
//! Keep sheet selection separate from numeric conversion so replacements
//! can be traced back to the original worksheet coordinates.

use super::reader::{CELL_LIMIT, COLUMN_LIMIT, Grid, INPUT_LIMIT, IoSheet, ROW_LIMIT, invalid};
use calamine::{Data, DataRef, Reader, Xls, XlsOptions, Xlsx};
use finstack_quant_core::Result;
use std::{collections::BTreeSet, io::Cursor};

fn choose(names: &[String], sheet: Option<&IoSheet>) -> Result<usize> {
    let mut seen = BTreeSet::new();
    if names.len() > 1024
        || names
            .iter()
            .any(|name| name.trim().is_empty() || !seen.insert(name.to_lowercase()))
    {
        return Err(invalid("invalid worksheet names or count"));
    }
    match sheet {
        Some(IoSheet::Name(s)) => names.iter().position(|name| name == s),
        Some(IoSheet::Index(i)) => (*i < names.len()).then_some(*i),
        None => (names.len() == 1).then_some(0),
    }
    .ok_or_else(|| invalid("missing or ambiguous worksheet"))
}

#[derive(Default)]
struct Cells {
    data: Vec<(usize, usize, String)>,
    size: usize,
}

impl Cells {
    fn push(&mut self, row: usize, col: usize, value: String) -> Result<()> {
        self.size = self.size.saturating_add(value.len());
        if row >= 1_048_576
            || col >= 16_384
            || self.data.len() >= CELL_LIMIT
            || self.size > INPUT_LIMIT
        {
            return Err(invalid("worksheet cell limit exceeded"));
        }
        self.data.push((row, col, value));
        Ok(())
    }
    fn grid(mut self, name: String) -> Result<Grid> {
        let Some(&(mut top, mut left, _)) = self.data.first() else {
            return Err(invalid("empty worksheet"));
        };
        let (mut bottom, mut right) = (top, left);
        for &(i, j, _) in &self.data {
            top = top.min(i);
            left = left.min(j);
            bottom = bottom.max(i);
            right = right.max(j);
        }
        let (height, width) = (bottom - top + 1, right - left + 1);
        if height > ROW_LIMIT || width > COLUMN_LIMIT || height.saturating_mul(width) > CELL_LIMIT {
            return Err(invalid("worksheet area limit exceeded"));
        }
        self.data.sort_unstable_by_key(|(i, j, _)| (*i, *j));
        let mut rows = vec![vec![String::new(); width]; height];
        let mut previous = None;
        for (r, c, value) in self.data {
            if previous == Some((r, c)) {
                return Err(invalid("duplicate worksheet coordinate"));
            }
            previous = Some((r, c));
            rows[r - top][c - left] = value;
        }
        Ok(Grid {
            rows,
            sheet: Some(name),
            offsets: (top, left),
        })
    }
}

pub(super) fn xlsx(bytes: Cursor<&[u8]>, sheet: Option<&IoSheet>) -> Result<Grid> {
    let mut book = Xlsx::new(bytes).map_err(invalid)?;
    let names = book.sheet_names();
    let selected = choose(&names, sheet)?;
    let name = names[selected].clone();
    let mut reader = book.worksheet_cells_reader(&name).map_err(invalid)?;
    let mut cells = Cells::default();
    while let Some(cell) = reader.next_cell().map_err(invalid)? {
        let (i, j) = cell.get_position();
        let text = match cell.get_value() {
            DataRef::Empty => continue,
            DataRef::String(s) | DataRef::DateTimeIso(s) | DataRef::DurationIso(s) => s.clone(),
            DataRef::SharedString(s) => (*s).to_owned(),
            DataRef::Float(x) => x.to_string(),
            DataRef::Int(x) => x.to_string(),
            DataRef::Bool(v) => v.to_string(),
            DataRef::DateTime(x) => format!("date({x})"),
            DataRef::Error(e) => e.to_string(),
        };
        cells.push(i as usize, j as usize, text)?;
    }
    cells.grid(name)
}

pub(super) fn xls(bytes: &[u8], sheet: Option<&IoSheet>) -> Result<Grid> {
    // Unlike XLSX, BIFF must be read as a workbook. Charge *all*
    // sheet and formula ranges, including unused intermediate cells.
    let mut options = XlsOptions::default();
    options.max_cells = CELL_LIMIT;
    let mut book = Xls::new_with_options(Cursor::new(bytes), options).map_err(invalid)?;
    let names = book.sheet_names();
    let name = names[choose(&names, sheet)?].clone();
    let range = book.worksheet_range(&name).map_err(invalid)?;
    let (top, left) = range.start().ok_or_else(|| invalid("empty worksheet"))?;
    let mut rows = Vec::with_capacity(range.height());
    let mut size = 0usize;
    for row in range.rows() {
        let mut fields = Vec::with_capacity(row.len());
        for cell in row {
            let value = match cell {
                Data::DateTime(x) => format!("date({x})"),
                _ => cell.to_string(),
            };
            size = size.saturating_add(value.len());
            if size > INPUT_LIMIT {
                return Err(invalid("excessive worksheet text"));
            }
            fields.push(value);
        }
        rows.push(fields);
    }
    Ok(Grid {
        rows,
        sheet: Some(name),
        offsets: (top as usize, left as usize),
    })
}

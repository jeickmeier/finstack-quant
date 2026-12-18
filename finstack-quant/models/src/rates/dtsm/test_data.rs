//! Loading fixed, independently tabulated yield and factor rows.

pub(super) fn fixture_rows<const N: usize>(csv: &str) -> Vec<[f64; N]> {
    csv.lines()
        .map(|row| {
            let fields: Vec<_> = row
                .split(',')
                .map(|item| item.parse::<f64>().expect("fixed numeric input"))
                .collect();
            fields.try_into().expect("fixture column count")
        })
        .collect()
}

pub(super) fn panel_inputs(csv: &str) -> Vec<Vec<f64>> {
    fixture_rows::<10>(csv).into_iter().map(Vec::from).collect()
}

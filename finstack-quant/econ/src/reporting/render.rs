//! Render validated numeric tables as CSV, text, HTML and LaTeX.
//!
//! CSV keeps full precision and raw label text. Display tables round only
//! at formatting time and move common coverage attributes into the caption.

use super::{
    estimates::invalid,
    types::{ReportBand, ReportFit},
};
use finstack_quant_core::{
    Error, Result,
    math::elementary::powi,
    table::{TableColumnData as Data, TableColumnRole, TableEnvelope},
};

fn plain(text: &str) -> String {
    text.replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
}

fn html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn latex(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\textbackslash{}"),
            '&' | '%' | '$' | '#' | '_' | '{' | '}' => {
                out.push('\\');
                out.push(c);
            }
            '~' => out.push_str("\\textasciitilde{}"),
            '^' => out.push_str("\\textasciicircum{}"),
            '<' => out.push_str("\\textless{}"),
            '>' => out.push_str("\\textgreater{}"),
            '|' => out.push_str("\\textbar{}"),
            '\r' | '\n' | '\t' => out.push(' '),
            _ => out.push(c),
        }
    }
    out
}

// Keep small nonzero p-values and numerical cutoffs distinct from zero.
fn number(x: f64, digits: usize) -> String {
    if x != 0. && (x.abs() < powi(10., -(digits as i32)) || x.abs() >= 1e9) {
        format!("{x:.digits$e}")
    } else {
        format!("{x:.digits$}")
    }
}

fn cell(data: &Data, i: usize, digits: Option<usize>) -> Result<String> {
    let x = match data {
        Data::String(v) => return Ok(v[i].clone()),
        Data::Int64(v) => return Ok(v[i].to_string()),
        Data::Boolean(v) => return Ok(v[i].to_string()),
        Data::Float64(v) => v[i],
        Data::NullableFloat64(v) => match v[i] {
            Some(x) => x,
            None => {
                return Ok(if digits.is_some() {
                    "NA".into()
                } else {
                    String::new()
                });
            }
        },
        _ => return Err(invalid("unsupported report column type")),
    };
    Ok(match digits {
        None => x.to_string(),
        Some(p) => number(x, p),
    })
}

fn row(out: &mut ReportFit, values: &[String], heading: bool) {
    out.html.push_str("<tr>");
    for (j, value) in values.iter().enumerate() {
        if j != 0 {
            out.text.push('\t');
            out.latex.push_str(" & ");
        }
        out.text.push_str(&plain(value));
        out.html.push_str(if heading {
            "<th scope=\"col\">"
        } else {
            "<td>"
        });
        out.html.push_str(&html(value));
        out.html.push_str(if heading { "</th>" } else { "</td>" });
        out.latex.push_str(&latex(value));
    }
    out.text.push('\n');
    out.html.push_str("</tr>\n");
    out.latex.push_str(" \\\\\n");
}

fn caption(out: &ReportFit, title: &str, band: ReportBand) -> String {
    if band == ReportBand::Unavailable {
        return format!("{title} · intervals unavailable");
    }
    let coverage = if out.simultaneous {
        "Bonferroni"
    } else {
        "pointwise"
    };
    format!(
        "{title} · {coverage} {} intervals at level {}",
        band.label(),
        out.level
    )
}

fn table(
    out: &mut ReportFit,
    title: &str,
    band: ReportBand,
    table: TableEnvelope,
    digits: usize,
) -> Result<String> {
    let mut writer = csv::Writer::from_writer(Vec::new());
    let failure = |e: csv::Error| Error::Computation(format!("Report CSV encoding failed: {e}"));
    let header: Vec<_> = table.get_columns().iter().map(|c| c.name.clone()).collect();
    writer.write_record(&header).map_err(failure)?;
    if table.get_row_count() != 0 {
        // Trailing attribute columns describe the entire table. Show them
        // once in the caption, leaving the estimates and bounds side by side.
        let count = table
            .get_columns()
            .partition_point(|c| c.role != Some(TableColumnRole::Attribute));
        let columns = &table.get_columns()[..count];
        let alignment: String = columns
            .iter()
            .map(|c| {
                if matches!(c.data, Data::String(_)) {
                    'l'
                } else {
                    'r'
                }
            })
            .collect();
        let title = caption(out, title, band);
        out.text.push_str(&format!("\n{title}\n"));
        out.html.push_str(&format!(
            "<table><caption>{}</caption>\n<thead>",
            html(&title)
        ));
        out.latex.push_str(&format!(
            "\\paragraph{{{}}}\n\\begin{{tabular}}{{{alignment}}}\n",
            latex(&title)
        ));
        row(out, &header[..count], true);
        out.html.push_str("</thead>\n<tbody>\n");
        out.latex.push_str("\\hline\n");
        for i in 0..table.get_row_count() {
            let record = table
                .get_columns()
                .iter()
                .map(|c| cell(&c.data, i, None))
                .collect::<Result<Vec<_>>>()?;
            writer.write_record(record).map_err(failure)?;
            let values = columns
                .iter()
                .map(|c| cell(&c.data, i, Some(digits)))
                .collect::<Result<Vec<_>>>()?;
            row(out, &values, false);
        }
        out.html.push_str("</tbody>\n</table>\n");
        out.latex.push_str("\\end{tabular}\n");
    }
    let bytes = writer
        .into_inner()
        .map_err(|e| Error::Computation(format!("Report CSV flush failed: {e}")))?;
    String::from_utf8(bytes).map_err(|_| Error::Computation("Invalid UTF-8 report".into()))
}

fn paragraph(out: &mut ReportFit, s: &str) {
    out.text.push_str(&plain(s));
    out.text.push('\n');
    out.html.push_str(&format!("<p>{}</p>\n", html(s)));
    out.latex.push_str(&format!("{}\\par\n", latex(s)));
}

pub(super) fn export(out: &mut ReportFit, digits: usize) -> Result<()> {
    let (coefficients, predictions) = out.tables()?;
    let mut summary = vec![out.model.clone(), format!("n = {}", out.n_obs)];
    if out.weights.is_some() {
        summary.push("analytic weights".into());
    }
    for (label, value) in [
        ("rank", out.rank),
        ("residual df", out.residual_df),
        ("reference df", out.reference_df),
        ("horizon", (out.horizon != 0).then_some(out.horizon)),
    ] {
        if let Some(n) = value {
            summary.push(format!("{label} = {n}"));
        }
    }
    paragraph(out, &summary.join(" · "));
    for (label, value) in [
        ("Log likelihood", out.log_likelihood),
        ("Null log likelihood", out.null_log_likelihood),
        ("AIC", out.aic),
        ("BIC", out.bic),
        ("R squared", out.r_squared),
        ("Spectral radius", out.spectral_radius),
        ("Rank cutoff", out.cutoff),
        ("Coefficient critical value", out.critical),
    ] {
        if let Some(x) = value {
            paragraph(out, &format!("{label} = {}", number(x, digits)));
        }
    }
    out.csv = table(
        out,
        "Coefficients",
        out.coefficient_band,
        coefficients,
        digits,
    )?;
    out.prediction_csv = table(out, "Predictions", out.prediction_band, predictions, digits)?;
    for i in 0..out.warnings.len() {
        paragraph(out, &format!("Warning · {}", out.warnings[i]));
    }
    // The log ends with a copy of the warnings already printed above.
    for i in 0..out.log.len().saturating_sub(out.warnings.len()) {
        paragraph(out, &format!("Log · {}", out.log[i]));
    }
    if let Some(message) = &out.replication {
        paragraph(out, &format!("Replication · {message}"));
    }
    Ok(())
}

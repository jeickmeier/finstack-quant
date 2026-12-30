use super::{
    estimates::{finite, invalid},
    types::ReportFit,
};
use finstack_quant_core::{
    Error, Result,
    table::{TableColumnData as Data, TableEnvelope},
};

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
            '\r' | '\n' | '\t' => out.push(' '),
            _ => out.push(c),
        }
    }
    out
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
    finite(x)?;
    Ok(match digits {
        None => x.to_string(),
        Some(p) => format!("{x:.p$}"),
    })
}

fn row(out: &mut ReportFit, values: &[String], heading: bool) {
    let tag = if heading { "th" } else { "td" };
    out.html.push_str("<tr>");
    for (j, value) in values.iter().enumerate() {
        if j != 0 {
            out.text.push('\t');
            out.latex.push_str(" & ");
        }
        out.text.push_str(
            &value
                .replace('\n', "\\n")
                .replace('\r', "\\r")
                .replace('\t', "\\t"),
        );
        out.html
            .push_str(&format!("<{tag}>{}</{tag}>", html(value)));
        out.latex.push_str(&latex(value));
    }
    out.text.push('\n');
    out.html.push_str("</tr>\n");
    out.latex.push_str(" \\\\\n");
}

fn table(out: &mut ReportFit, title: &str, table: TableEnvelope, digits: usize) -> Result<String> {
    let mut writer = csv::Writer::from_writer(Vec::new());
    let failure = |e: csv::Error| Error::Computation(format!("Report CSV encoding failed: {e}"));
    let header: Vec<_> = table.columns.iter().map(|c| c.name.clone()).collect();
    writer.write_record(&header).map_err(failure)?;
    if table.row_count != 0 {
        out.text.push_str(&format!("\n{title}\n"));
        out.html
            .push_str(&format!("<table><caption>{title}</caption>\n"));
        out.latex.push_str(&format!(
            "\\paragraph{{{title}}}\n\\begin{{tabular}}{{{}}}\n",
            "l".repeat(header.len())
        ));
        row(out, &header, true);
        for i in 0..table.row_count {
            let values = |p| {
                table
                    .columns
                    .iter()
                    .map(|c| cell(&c.data, i, p))
                    .collect::<Result<Vec<_>>>()
            };
            writer.write_record(values(None)?).map_err(failure)?;
            row(out, &values(Some(digits))?, false);
        }
        out.html.push_str("</table>\n");
        out.latex.push_str("\\end{tabular}\n");
    }
    let bytes = writer
        .into_inner()
        .map_err(|e| Error::Computation(format!("Report CSV flush failed: {e}")))?;
    String::from_utf8(bytes).map_err(|_| Error::Computation("Invalid UTF-8 report".into()))
}
fn paragraph(out: &mut ReportFit, s: &str) {
    out.text.push_str(s);
    out.text.push('\n');
    out.html.push_str(&format!("<p>{}</p>\n", html(s)));
    out.latex.push_str(&format!("{}\\par\n", latex(s)));
}

pub(super) fn export(out: &mut ReportFit, digits: usize) -> Result<()> {
    paragraph(
        out,
        &format!(
            "{} · n = {} · {} coverage {}",
            out.model,
            out.n_obs,
            if out.simultaneous {
                "Bonferroni"
            } else {
                "Pointwise"
            },
            out.level
        ),
    );
    for (label, value) in [
        ("Log likelihood", out.log_likelihood),
        ("Null log likelihood", out.null_log_likelihood),
        ("AIC", out.aic),
        ("BIC", out.bic),
        ("R squared", out.r_squared),
        ("Spectral radius", out.spectral_radius),
    ] {
        if let Some(x) = value {
            paragraph(out, &format!("{label} = {x:.digits$}"));
        }
    }
    let coefficients = out.to_table()?;
    out.csv = table(out, "Coefficients", coefficients, digits)?;
    let predictions = out.to_prediction_table()?;
    out.prediction_csv = table(out, "Predictions", predictions, digits)?;
    for message in out
        .warnings
        .clone()
        .into_iter()
        .chain(out.replication.clone())
    {
        paragraph(out, &message);
    }
    Ok(())
}

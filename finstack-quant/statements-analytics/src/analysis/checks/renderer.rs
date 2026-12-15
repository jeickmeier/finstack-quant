//! Plain-text output for a completed statement check suite.

use finstack_quant_statements::checks::{CheckReport, Severity};

/// Render the report as plain text with severity sections.
///
/// Layout:
/// ```text
/// ══ Check Report ══
/// 5 checks: 3 passed, 2 failed | 1 error, 2 warnings, 1 info
///
/// ── ERRORS ──
/// [ERROR] Balance Sheet Articulation — 2025Q1
///   Balance sheet does not articulate …
///   Materiality: 50.00 (2.50% of total_assets)
///   Nodes: total_assets, total_liabilities, total_equity
/// …
/// ```
///
/// # Arguments
///
/// * `report` - Completed check results and summary counts to format.
pub fn render_check_report_text(report: &CheckReport) -> String {
    let s = &report.summary;
    let mut out = String::with_capacity(1024);

    out.push_str("══ Check Report ══\n");
    out.push_str(&format!(
        "{} checks: {} passed, {} failed | {} errors, {} warnings, {} infos\n",
        s.total_checks, s.passed, s.failed, s.errors, s.warnings, s.infos,
    ));

    for (severity, header) in &[
        (Severity::Error, "ERRORS"),
        (Severity::Warning, "WARNINGS"),
        (Severity::Info, "INFO"),
    ] {
        let findings = report.findings_by_severity(*severity);
        if findings.is_empty() {
            continue;
        }

        out.push_str(&format!("\n── {header} ──\n"));
        for f in &findings {
            let badge = match f.severity {
                Severity::Error => "[ERROR]",
                Severity::Warning => "[WARN] ",
                Severity::Info => "[INFO] ",
            };

            let period_str = f
                .period
                .as_ref()
                .map_or(String::new(), |p| format!(" — {p}"));

            out.push_str(&format!("{badge} {}{period_str}\n", f.check_id));
            out.push_str(&format!("  {}\n", f.message));

            if let Some(ref m) = f.materiality {
                out.push_str(&match m.relative {
                    Some(ratio) => format!(
                        "  Materiality: {:.2} ({:.2}% of {})\n",
                        m.absolute,
                        ratio * 100.0,
                        m.reference_label,
                    ),
                    None => format!(
                        "  Materiality: {:.2} (reference {})\n",
                        m.absolute, m.reference_label,
                    ),
                });
            }

            if !f.nodes.is_empty() {
                let node_list: Vec<&str> = f.nodes.iter().map(|n| n.as_str()).collect();
                out.push_str(&format!("  Nodes: {}\n", node_list.join(", ")));
            }
        }
    }

    out
}

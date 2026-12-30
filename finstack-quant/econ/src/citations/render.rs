//! Produce a bibliography from already resolved publications and data credits.
//!
//! Keep canonical text unchanged in the records. Escape for the requested
//! destination only while rendering. Unresolved keys stay outside the text.

use super::{CitationEntry, CitationFormat};

fn html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
fn tex(s: &str) -> String {
    let mut t = String::new();
    for c in s.chars() {
        match c {
            '\\' => t.push_str("\\textbackslash{}"),
            '~' => t.push_str("\\textasciitilde{}"),
            '^' => t.push_str("\\textasciicircum{}"),
            '$' | '%' | '_' | '{' | '}' | '#' | '&' => {
                t.push('\\');
                t.push(c);
            }
            _ => t.push(c),
        }
    }
    t
}
fn aea(e: &CitationEntry) -> String {
    let mut a = String::new();
    for (i, p) in e.authors.iter().enumerate() {
        if i == 0 {
            a = format!("{}, {}", p.family, p.given);
        } else {
            a.push(',');
            if i + 1 == e.authors.len() {
                a.push_str(" and");
            }
            a.push_str(&format!(" {} {}", p.given, p.family));
        }
    }
    if !a.ends_with('.') {
        a.push('.');
    }
    let dot = if e.title.ends_with('?') { "" } else { "." };
    let mut s = if e.volume.is_none() && e.number.is_none() {
        format!("{a} {}. {}. {}", e.year, e.title, e.venue)
    } else {
        format!("{a} {}. “{}{dot}” {}", e.year, e.title, e.venue)
    };
    if let Some(v) = &e.volume {
        s.push_str(&format!(" {v}"));
    }
    if let Some(n) = &e.number {
        if e.volume.is_some() {
            s.push_str(&format!(" ({})", n.replace('-', "–")));
        } else {
            s.push_str(&format!(" {n}"));
        }
    }
    if let Some(p) = &e.pages {
        s.push_str(&format!(": {}", p.replace('-', "–")));
    }
    s.push('.');
    s
}
fn bib(e: &CitationEntry) -> String {
    let (kind, field) = if e.volume.is_some() {
        ("article", "journal")
    } else if e.number.is_some() {
        ("techreport", "institution")
    } else {
        ("book", "publisher")
    };
    let authors = e
        .authors
        .iter()
        .map(|p| match p.given.split_once(", ") {
            Some((given, suffix)) => format!("{}, {suffix}, {given}", p.family),
            None => format!("{}, {}", p.family, p.given),
        })
        .collect::<Vec<_>>()
        .join(" and ");
    let mut s = format!(
        "@{kind}{{{},\n  author = {{{}}},\n  year = {{{}}},\n  title = {{{{{}}}}},\n  {field} = {{{}}}",
        e.key,
        tex(&authors),
        e.year,
        tex(&e.title),
        tex(&e.venue)
    );
    for (label, value) in [
        ("volume", &e.volume),
        ("number", &e.number),
        ("pages", &e.pages),
        ("doi", &e.doi),
    ] {
        if let Some(x) = value {
            let item = if label == "doi" {
                x.clone()
            } else {
                x.replace('-', "--")
            };
            s.push_str(&format!(",\n  {label} = {{{item}}}"));
        }
    }
    if e.doi.is_none() {
        s.push_str(&format!(",\n  url = {{{}}}", e.url));
    }
    s.push_str("\n}");
    s
}
pub(super) fn render(entries: &[CitationEntry], data: &[String], format: CitationFormat) -> String {
    use CitationFormat::*;
    if entries.is_empty() && data.is_empty() {
        return String::new();
    }
    let mut lines = Vec::new();
    for e in entries {
        lines.push(match format {
            Aea => format!("{} {}", aea(e), e.url),
            Bibtex => bib(e),
            Html => format!(
                "<li>{} <a href=\"{}\">{}</a></li>",
                html(&aea(e)),
                html(&e.url),
                html(&e.url)
            ),
            Latex => format!(
                "\\bibitem{{{}}} {} \\texttt{{{}}}",
                e.key,
                tex(&aea(e)),
                tex(&e.url)
            ),
        });
    }
    for (i, s) in data.iter().enumerate() {
        let id = i + 1;
        lines.push(match format {
            Aea => s.clone(),
            Bibtex => format!("@misc{{data{id},\n  note = {{{}}}\n}}", tex(s)),
            Html => format!("<li>{}</li>", html(s)),
            Latex => format!("\\bibitem{{data{id}}} {}", tex(s)),
        });
    }
    let text = lines.join("\n");
    match format {
        Html => format!("<ol>\n{text}\n</ol>"),
        Latex => format!("\\begin{{thebibliography}}{{99}}\n{text}\n\\end{{thebibliography}}"),
        _ => text,
    }
}

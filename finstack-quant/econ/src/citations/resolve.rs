//! Select references from method and fit metadata without rerunning estimation.
//!
//! A family identifies the base works. A fit can add references for selected
//! options and narrow the interpretation of a calibration. Explicit keys
//! come last and retain their first occurrence.

use super::{
    CitationFit, CitationMethod as Method, CitationSource as Fit, CitationSpec, CriticalReference,
    catalog, render,
};
use crate::{
    Covariance, HacKernel, IdentificationMethod as Id, LinearDesign, RootLagSearch, RootMethod,
    SteadySolver,
};
use finstack_quant_core::{Error, Result};
use std::collections::BTreeSet;

fn method_of(f: &Fit) -> Method {
    match f {
        Fit::Linear(_) => Method::Linear,
        Fit::Kpss(_) => Method::Kpss,
        Fit::Adf(_) => Method::Adf,
        Fit::UnitRoot(_) => Method::UnitRoot,
        Fit::EngleGranger(_) => Method::EngleGranger,
        Fit::Johansen(_) => Method::Johansen,
        Fit::Identify(_) => Method::Identify,
        Fit::SteadyState(_) => Method::SteadyState,
    }
}

fn critical(method: Method, fit: Option<&Fit>) -> Option<CriticalReference> {
    let (variant, terms, tail, grid, interpolation, boundary, accuracy) = match method {
        Method::Kpss => (
            "KPSS Table 1",
            "constant or linear trend",
            "right",
            "Asymptotic 1, 2.5, 5, 10 percent",
            "Linear probability between adjacent statistics",
            "Censor beyond endpoints and return p_bound",
            "Published to three decimals, no finite-sample correction",
        ),
        Method::Adf | Method::EngleGranger => {
            let (variant, terms) = if method == Method::Adf {
                ("ADF tau, MacKinnon N=1", "none, constant or linear trend")
            } else {
                ("Residual tau, MacKinnon N=2", "constant or linear trend")
            };
            (
                variant,
                terms,
                "left",
                "2010 Tables 2 and 3, 1, 5, 10 percent, 30 sizes from 20 to 1400",
                "Cubic or lower polynomial in 1/T, separate 1994 asymptotic probability",
                "Extrapolate outside the simulation grid. Probability saturates at zero and one",
                "Rounded response surface coefficients, no exact finite-sample size guarantee",
            )
        }
        Method::Johansen => (
            "Johansen trace and maximum eigenvalue",
            "cases I, III and V",
            "right",
            "Asymptotic 1, 5, 10 percent for one to twelve common trends",
            "Direct lookup by remaining dimension",
            "Two to twelve variables only",
            "Tabulated to four decimals, no finite-sample correction",
        ),
        Method::UnitRoot => (
            "Gaussian null simulation",
            "selected deterministic and seasonal terms",
            "statistic-specific",
            "Simulate at the supplied sample length and repeat searches",
            "Strict tail order statistic, inclusive plus-one probability",
            "Reject inadequate simulation budgets",
            "Minimum probability 1/(B+1). Marginal inference under the stated Gaussian null",
        ),
        _ => return None,
    };
    let deterministic = match fit {
        Some(Fit::Kpss(f)) => format!("{:?}", f.regression),
        Some(Fit::Adf(f)) => format!("{:?}", f.regression),
        Some(Fit::EngleGranger(f)) => format!("{:?}", f.regression),
        Some(Fit::Johansen(f)) => format!("{:?}", f.spec.regression),
        Some(Fit::UnitRoot(f)) => format!(
            "{:?}, seasonal dummies {}, shift {:?}, Fourier frequency {:?}",
            f.regression, f.seasonal_dummies, f.shift, f.frequency
        ),
        _ => terms.into(),
    };
    let tail = if let Some(Fit::UnitRoot(f)) = fit {
        if f.tests.iter().all(|s| s.tail == crate::RootTail::Left) {
            "left"
        } else if f.tests.iter().all(|s| s.tail == crate::RootTail::Right) {
            "right"
        } else {
            tail
        }
    } else {
        tail
    };
    Some(CriticalReference {
        variant: variant.into(),
        deterministic,
        tail: tail.into(),
        grid: grid.into(),
        interpolation: interpolation.into(),
        boundary: boundary.into(),
        accuracy: accuracy.into(),
    })
}

fn root_key(m: RootMethod) -> &'static str {
    match m {
        RootMethod::Adf => "dickey1979",
        RootMethod::Kpss => "kpss1992",
        RootMethod::PhillipsPerron => "phillips1988",
        RootMethod::DfGls | RootMethod::Ers => "ers1996",
        RootMethod::NgPerron => "ng2001",
        RootMethod::Hegy => "hegy1990",
        RootMethod::ZivotAndrews => "zivot1992",
        RootMethod::TwoBreakAdf => "lumsdaine1997",
        RootMethod::MinimumLm => "lee2003",
        RootMethod::FourierAdf => "enders2012",
        RootMethod::FourierKpss => "becker2006",
    }
}

fn options(f: &Fit, keys: &mut Vec<&'static str>, choices: &mut Vec<String>) -> Result<()> {
    match f {
        Fit::Linear(x) => {
            if x.weighted {
                keys.push("aitken1936");
            }
            match x.design {
                LinearDesign::Absorbed => keys.push("frisch1933"),
                LinearDesign::Instrumented => keys.push("basmann1957"),
                _ => {}
            }
            match x.method {
                Covariance::Classical => {}
                Covariance::Hc0 | Covariance::Hac { bandwidth: 0, .. } => keys.push("white1980"),
                Covariance::Hc1 | Covariance::Hc2 | Covariance::Hc3 => {
                    keys.extend(["white1980", "mackinnon1985"])
                }
                Covariance::Hac {
                    kernel: HacKernel::Bartlett,
                    ..
                } => keys.push("newey1987"),
                Covariance::Hac { .. } => keys.push("andrews1991"),
                Covariance::Cr0 | Covariance::Cr1 => keys.push("cameron2015"),
                Covariance::Cr0TwoWay | Covariance::Cr1TwoWay => keys.push("cameron2011"),
            }
            let estimator = match x.design {
                LinearDesign::Absorbed => "Absorbed regression",
                LinearDesign::Instrumented => "Instrumental variables",
                _ if x.weighted => "Weighted least squares",
                _ => "Ordinary least squares",
            };
            choices.push(format!(
                "{estimator}, {:?}, weighted {}, SVD projection, covariance {:?}, observations {}",
                x.design, x.weighted, x.method, x.n_obs
            ));
        }
        Fit::Adf(x) => {
            if x.lags > 0 {
                keys.push("said1984");
            }
            surface(x.n_obs, x.lags, choices);
        }
        Fit::EngleGranger(x) => surface(x.residuals.len().saturating_sub(1), x.lags, choices),
        Fit::Johansen(x) => choices.push(format!(
            "{} variables, VAR order {}, observations {}",
            x.spec.names.len(),
            x.spec.lags,
            x.n_obs
        )),
        Fit::Kpss(x) => choices.push(format!(
            "{:?}, Bartlett bandwidth {}, observations {}",
            x.regression, x.bandwidth, x.n_obs
        )),
        Fit::UnitRoot(x) => {
            if x.tests.is_empty() || x.tests.len() > 64 || x.break_periods.len() > 2 {
                return Err(invalid("missing or excessive unit-root metadata"));
            }
            keys.push(root_key(x.method));
            if x.method == RootMethod::Adf && x.lags > 0 {
                keys.push("said1984");
            }
            if let Some(search) = x.lag_search {
                keys.push(match search {
                    RootLagSearch::Aic => "akaike1974",
                    RootLagSearch::Bic => "schwarz1978",
                });
            }
            choices.push(format!(
                "{:?}, {:?} null, {} effective observations, lags {}, search {:?}, bandwidth {:?}, season {:?}, breaks {:?}",
                x.method, x.null, x.n_obs, x.lags, x.lag_search, x.bandwidth, x.season, x.break_periods
            ));
            choices.push(format!(
                "{} simulations, seed {}, level {}",
                x.simulations, x.seed, x.level
            ));
            for t in &x.tests {
                check_text(&t.name)?;
                choices.push(format!("{} {:?} tail", t.name, t.tail));
            }
        }
        Fit::Identify(x) => {
            let choice = match &x.method {
                Id::Cholesky => "Ordered Cholesky".into(),
                Id::LongRun => {
                    keys.push("blanchard1989");
                    "Long-run triangular restrictions".into()
                }
                Id::Supplied { .. } => "Caller-supplied impact".into(),
                Id::System { .. } => "Contemporaneous structural equations".into(),
                Id::Rotations {
                    uhlig,
                    draws,
                    seed,
                    restrictions,
                    budget,
                } => {
                    keys.push(if *uhlig { "uhlig2005" } else { "arias2018" });
                    format!(
                        "Rotations, {} restrictions, Uhlig penalty {uhlig}, draws {draws}, budget {budget}, seed {seed}",
                        restrictions.len()
                    )
                }
                Id::Proxy { target, level, .. } => {
                    keys.push("stock2018");
                    format!("External instrument, target {target}, coverage {level}")
                }
                Id::HorizonShare {
                    target,
                    start,
                    end,
                    zero_impact,
                } => {
                    keys.push("barsky2011");
                    format!(
                        "Horizon share, target {target}, {start} through {end}, zero impact {zero_impact}"
                    )
                }
                Id::FrequencyShare {
                    target,
                    lower,
                    upper,
                    intervals,
                    zero_impact,
                } => {
                    keys.push("angeletos2020");
                    format!(
                        "Frequency share, target {target}, {lower} through {upper}, intervals {intervals}, zero impact {zero_impact}"
                    )
                }
            };
            choices.push(choice);
        }
        Fit::SteadyState(x) => {
            if x.solver == SteadySolver::Analytic {
                keys.clear();
            }
            choices.push(format!("{:?}, iterations {}", x.solver, x.iterations));
        }
    }
    Ok(())
}
fn surface(n: usize, lags: usize, choices: &mut Vec<String>) {
    let range = if (20..=1400).contains(&n) {
        "within simulation range"
    } else {
        "extrapolated"
    };
    choices.push(format!("Lags {lags}, critical-value T = {n}, {range}"));
}
fn invalid(s: &str) -> Error {
    Error::Validation(format!("Invalid citation request: {s}"))
}
fn check_text(s: &str) -> Result<()> {
    if s.trim().is_empty() || s.len() > 2048 || s.chars().any(char::is_control) {
        return Err(invalid(
            "expected single-line nonblank text of at most 2048 bytes",
        ));
    }
    Ok(())
}

/// Resolve methodological publications in first-use order, then append explicit keys.
///
/// # Arguments
///
/// * `spec` - Choose a [`crate::CitationMethod`] for the base publications or
///   a [`crate::CitationSource`] for the fitted options in [`crate::CitationSpec`].
///   These choices are mutually exclusive. Omit both when supplying only
///   publication keys or data credits. The combined limit is 512 keys and
///   credits before deduplication. Each must be nonblank and contain at most
///   2048 UTF-8 bytes without control characters. Keys match exactly, including
///   case. The default format is AEA author-year text.
///
/// # Returns
///
/// A [`crate::CitationFit`] with deduplicated publication keys and matching
/// entries, explicit credits, recorded method choices and any applicable
/// critical-value calibration. Unrecognized keys appear in `unknown` and
/// are omitted from `text`. A fitted source contributes metadata only.
/// Resolution does not refit the estimator or verify reported statistics.
///
/// # Examples
///
/// Check the unresolved list before presenting formatted references.
///
/// ```
/// use finstack_quant_econ::{CitationMethod, CitationSpec, citations};
/// # fn main() -> finstack_quant_core::Result<()> {
/// let references = citations(&CitationSpec {
///     method: Some(CitationMethod::Linear),
///     keys: vec!["golub1970".into(), "local-note".into()],
///     ..Default::default()
/// })?;
/// assert_eq!(references.keys, ["golub1970"]);
/// assert_eq!(references.unknown, ["local-note"]);
/// # Ok(())
/// # }
/// ```
///
/// # References
///
/// The example resolves Golub and Reinsch (1970),
/// [Singular Value Decomposition and Least Squares Solutions](https://doi.org/10.1007/BF02163027).
/// Supply the fitted linear result to identify additional references for
/// weighting and covariance choices.
///
/// # Errors
///
/// Rejects ambiguous or empty requests, malformed credits and excessive metadata.
pub fn citations(spec: &CitationSpec) -> Result<CitationFit> {
    if spec.method.is_some() && spec.fit.is_some() {
        return Err(invalid("choose a method or a fit"));
    }
    let method = spec.method.or_else(|| spec.fit.as_ref().map(method_of));
    if method.is_none() && spec.keys.is_empty() && spec.data.is_empty() {
        return Err(invalid("missing method, result, keys or data"));
    }
    if spec.keys.len().saturating_add(spec.data.len()) > 512 {
        return Err(invalid("at most 512 keys and data credits"));
    }
    let mut base = Vec::new();
    let mut choices = Vec::new();
    if let Some(m) = method {
        choices.push(format!("{m:?}"));
        match m {
            Method::Linear => base.push("golub1970"),
            Method::Kpss => base.push("kpss1992"),
            Method::Adf => base.extend(["dickey1979", "mackinnon1994", "mackinnon2010"]),
            Method::EngleGranger => base.extend(["engle1987", "mackinnon1994", "mackinnon2010"]),
            Method::Johansen => base.extend(["johansen1991", "mackinnon1999"]),
            Method::UnitRoot => base.push("phipson2010"),
            Method::Identify => base.push("sims1980"),
            Method::SteadyState => base.push("dennis1996"),
        }
    }
    if let Some(f) = &spec.fit {
        options(f, &mut base, &mut choices)?;
    }
    let mut entries = Vec::new();
    let mut unknown = Vec::new();
    let mut seen = BTreeSet::new();
    for key in base.into_iter().chain(spec.keys.iter().map(String::as_str)) {
        check_text(key)?;
        if seen.insert(key) {
            if let Some(entry) = catalog::lookup(key) {
                entries.push(entry);
            } else {
                unknown.push(key.to_owned());
            }
        }
    }
    let mut data = Vec::new();
    seen.clear();
    for label in &spec.data {
        check_text(label)?;
        if seen.insert(label) {
            data.push(label.clone());
        }
    }
    let keys = entries.iter().map(|e| e.key.clone()).collect();
    let critical = method
        .and_then(|m| critical(m, spec.fit.as_ref()))
        .into_iter()
        .collect();
    let text = render::render(&entries, &data, spec.format);
    Ok(CitationFit {
        keys,
        entries,
        unknown,
        choices,
        data,
        critical,
        format: spec.format,
        text,
    })
}

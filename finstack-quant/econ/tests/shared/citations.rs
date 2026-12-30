//! Publication records and external calibration controls in reference/citations.md.
use finstack_quant_econ::{
    AdfRegression, AdfSpec, CitationFormat as Format, CitationMethod as Method,
    CitationSource as Source, CitationSpec as Spec, Covariance, HacKernel, IdentificationMethod,
    IdentificationSpec, KpssRegression, KpssSpec, LinearSpec, ModelEquation, ModelOp, ModelSpec,
    ModelVariable, RootMethod, RootSpec, VarSpec, adf, citations, identify, kpss, linear,
    steady_state, unit_root,
};

#[test]
fn original_article_and_stable_unknown_keys() {
    let result = citations(&Spec {
        method: Some(Method::Kpss),
        keys: vec![
            "missing".into(),
            "kpss1992".into(),
            "missing".into(),
            "other".into(),
        ],
        ..Default::default()
    })
    .unwrap();
    assert_eq!(result.keys, ["kpss1992"]);
    assert_eq!(result.unknown, ["missing", "other"]);
    let k = &result.entries[0];
    assert_eq!(k.authors[0].given, "Denis");
    assert_eq!(k.authors[3].family, "Shin");
    assert_eq!(k.doi.as_deref(), Some("10.1016/0304-4076(92)90104-Y"));
    assert_eq!(
        result.text,
        concat!(
            "Kwiatkowski, Denis, Peter C. B. Phillips, Peter Schmidt, and Yongcheol Shin. 1992. ",
            "“Testing the Null Hypothesis of Stationarity against the Alternative of a Unit Root: ",
            "How Sure Are We That Economic Time Series Have a Unit Root?” ",
            "Journal of Econometrics 54 (1–3): 159–178. https://doi.org/10.1016/0304-4076(92)90104-Y"
        )
    );
    assert_eq!(result.critical[0].tail, "right");
}

#[test]
fn independent_bibliographic_record_and_escaped_credits() {
    let spec = Spec {
        keys: vec!["sims1980".into()],
        format: Format::Bibtex,
        ..Default::default()
    };
    assert_eq!(
        citations(&spec).unwrap().text,
        concat!(
            "@article{sims1980,\n  author = {Sims, Christopher A.},\n  year = {1980},\n",
            "  title = {{Macroeconomics and Reality}},\n  journal = {Econometrica},\n",
            "  volume = {48},\n  number = {1},\n  pages = {1--48},\n  doi = {10.2307/1912017}\n}"
        )
    );
    let credit = "Nile <A&B> 2020_#1 5%".to_string();
    let spec = Spec {
        format: Format::Html,
        data: vec![credit.clone(), credit],
        ..spec
    };
    let html = citations(&spec).unwrap();
    assert_eq!(html.data.len(), 1);
    assert_eq!(
        html.text,
        concat!(
            "<ol>\n<li>Sims, Christopher A. 1980. “Macroeconomics and Reality.” Econometrica 48 (1): 1–48. ",
            "<a href=\"https://doi.org/10.2307/1912017\">https://doi.org/10.2307/1912017</a></li>\n",
            "<li>Nile &lt;A&amp;B&gt; 2020_#1 5%</li>\n</ol>"
        )
    );
    let latex = citations(&Spec {
        format: Format::Latex,
        ..spec
    })
    .unwrap();
    assert_eq!(
        latex.text,
        concat!(
            "\\begin{thebibliography}{99}\n\\bibitem{sims1980} Sims, Christopher A. 1980. ",
            "“Macroeconomics and Reality.” Econometrica 48 (1): 1–48. \\texttt{https://doi.org/10.2307/1912017}\n",
            "\\bibitem{data1} Nile <A\\&B> 2020\\_\\#1 5\\%\n\\end{thebibliography}"
        )
    );
}

#[test]
fn fitted_covariance_and_weighting_take_precedence_over_defaults() {
    let regression = linear(
        &[2., 1., -2., 0., 1., -1., 1., -2.],
        &[3., 1., 0., -2., 1., -1., 2., -1.],
        &LinearSpec {
            names: vec!["revision".into()],
            intercept: true,
            covariance: Covariance::Hac {
                bandwidth: 1,
                kernel: HacKernel::Bartlett,
            },
            level: 0.95,
            weights: Some(vec![1., 2., 1., 2., 1., 2., 1., 2.]),
            periods: None,
            clusters: None,
            other_clusters: None,
        },
    )
    .unwrap();
    let request = Spec {
        fit: Some(Source::Linear(Box::new(regression))),
        keys: vec!["newey1987".into(), "white1980".into()],
        ..Default::default()
    };
    let result = citations(&request).unwrap();
    assert_eq!(
        result.keys,
        ["golub1970", "aitken1936", "newey1987", "white1980"]
    );
    assert!(result.choices[1].contains("Bartlett"));
    assert!(
        citations(&Spec {
            method: Some(Method::Kpss),
            ..request
        })
        .is_err()
    );
}

#[test]
fn fitted_identification_and_solver_are_credited() {
    let model = identify(&IdentificationSpec {
        spec: VarSpec {
            names: vec!["output".into(), "rate".into()],
            lags: 1,
            intercept: false,
            horizon: 2,
        },
        coefficients: vec![0.4, 0.2, 0., 0.5],
        covariance: vec![4., 2., 2., 2.],
        innovations: None,
        periods: None,
        method: IdentificationMethod::LongRun,
    })
    .unwrap();
    let id = citations(&Spec {
        fit: Some(Source::Identify(Box::new(model))),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(id.keys, ["sims1980", "blanchard1989"]);
    assert!(id.choices[1].contains("Long-run"));
    let model = ModelSpec::builder()
        .variable(ModelVariable {
            name: "x".into(),
            ..Default::default()
        })
        .equation(ModelEquation {
            label: "equilibrium".into(),
            residual: vec![ModelOp::Current("x".into())],
            ..Default::default()
        });
    let solution = steady_state(&model).unwrap();
    let state = citations(&Spec {
        fit: Some(Source::SteadyState(Box::new(solution))),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(state.keys, ["dennis1996"]);
    assert!(state.choices[1].contains("Newton"));
}

const SERIES: [f64; 24] = [
    2., 1., 3., 2., 4., 5., 3., 4., 2., 5., 4., 7., 8., 8., 3., 6., 2., 1., 3., 1., 3., 6., 4., 2.,
];

#[test]
fn published_stationary_null_quantiles_are_ordered() {
    for (regression, expected) in [
        (KpssRegression::Constant, [0.347, 0.463, 0.574, 0.739]),
        (KpssRegression::Trend, [0.119, 0.146, 0.176, 0.216]),
    ] {
        let test = kpss(
            &SERIES,
            &KpssSpec {
                regression,
                bandwidth: 2,
            },
        )
        .unwrap();
        let grid = [
            test.critical_10pct,
            test.critical_5pct,
            test.critical_2_5pct,
            test.critical_1pct,
        ];
        assert_eq!(grid, expected);
        assert!(grid.windows(2).all(|w| w[0] < w[1]));
        let report = citations(&Spec {
            fit: Some(Source::Kpss(test)),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(report.keys, ["kpss1992"]);
        assert_eq!(report.critical[0].tail, "right");
    }
}

#[test]
fn finite_sample_quantiles_do_not_masquerade_as_simulated_ones() {
    let spec = AdfSpec {
        lags: 0,
        regression: AdfRegression::Constant,
    };
    let test = adf(
        &[
            1., 2., 4., 1., 0., -1., 3., 1., 2., -2., 2., 5., 4., -1., 0., 1., 2., 5., 2., 2., 0.,
            2., 3., 1., -2., -1., 2., 1., 2., 1., 1., 5., 4., 1., 0., 3., 3., 4., 1., -2., 0., 3.,
            5., 2., 0., 1., 2., 1., 4., -2., 2., 0., 4., 5., 0., 1., 3., 1., 2., -2., 2., 2., 3.,
            1., 2., -1., 3., 2., 5., 2., 1., 3., 2., 1., 1., 0., 5., 1., 2., 1., 2., 5., 4., 2.,
            1., -1., 3., 2., 4., -2., 1., 3., 0., 1., 0., -1., 4., 1., 3., -2., 2.,
        ],
        &spec,
    )
    .unwrap();
    assert_eq!(test.n_obs, 100);
    assert!((test.critical_1pct + 3.497501033).abs() < 1e-13);
    assert!((test.critical_5pct + 2.89090644).abs() < 1e-13);
    assert!((test.critical_10pct + 2.5824349).abs() < 1e-13);
    assert!(test.critical_1pct < test.critical_5pct && test.critical_5pct < test.critical_10pct);
    let short = adf(&SERIES[..12], &spec).unwrap();
    let report = citations(&Spec {
        fit: Some(Source::Adf(short)),
        ..Default::default()
    })
    .unwrap();
    assert!(report.choices[1].contains("extrapolated"));
    assert_eq!(
        report.keys,
        ["dickey1979", "mackinnon1994", "mackinnon2010"]
    );
    let root = unit_root(&RootSpec {
        y: SERIES.to_vec(),
        periods: None,
        method: RootMethod::Adf,
        regression: AdfRegression::Constant,
        lags: 1,
        lag_search: None,
        bandwidth: None,
        season: None,
        seasonal_dummies: None,
        breaks: None,
        shift: None,
        trim: None,
        frequency: None,
        max_frequency: None,
        simulations: 39,
        seed: 107,
        level: 0.05,
    })
    .unwrap();
    let report = citations(&Spec {
        fit: Some(Source::UnitRoot(Box::new(root))),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(report.keys, ["phipson2010", "dickey1979", "said1984"]);
    assert!(report.choices[2].contains("39 simulations, seed 107"));
    assert_eq!(report.critical[0].variant, "Gaussian null simulation");
}

#[test]
fn malformed_credits_are_distinct_from_unknown_publications() {
    assert!(citations(&Spec::default()).is_err());
    for credit in ["", " \t", "x\ny"] {
        assert!(
            citations(&Spec {
                data: vec![credit.into()],
                ..Default::default()
            })
            .is_err()
        );
    }
    assert!(
        citations(&Spec {
            keys: vec!["x".into(); 513],
            ..Default::default()
        })
        .is_err()
    );
    let result = citations(&Spec {
        keys: vec!["unknown".into()],
        ..Default::default()
    })
    .unwrap();
    assert!(result.entries.is_empty());
    assert_eq!(result.unknown, ["unknown"]);
}

#[test]
fn catalogue_data_credit_is_preserved_verbatim() {
    use finstack_quant_econ::{DatasetKey, DatasetSpec, dataset};
    let edition = dataset(&DatasetSpec {
        key: Some(DatasetKey::Nile),
        vintage: Some("1978".into()),
        file: None,
    })
    .unwrap();
    let source = &edition.catalogue[0];
    let report = citations(&Spec {
        method: Some(Method::Kpss),
        data: vec![
            source.provider.clone(),
            source.attribution.clone(),
            source.url.clone(),
        ],
        ..Default::default()
    })
    .unwrap();
    assert_eq!(
        report.data,
        [
            "Nile at Aswan historical record as tabulated by Cobb",
            "Cobb (1978), Biometrika 65, Table 1",
            "https://stat.ethz.ch/R-manual/R-devel/library/datasets/html/Nile.html"
        ]
    );
    assert!(report.text.contains("Cobb (1978), Biometrika 65, Table 1"));
}

#[test]
fn edition_specific_entries_preserve_original_urls_and_identifiers() {
    let result = citations(&Spec {
        method: Some(Method::Johansen),
        keys: vec![
            "mackinnon2010".into(),
            "mackinnon1999".into(),
            "cameron2011".into(),
        ],
        format: Format::Html,
        ..Default::default()
    })
    .unwrap();
    assert_eq!(
        result.keys,
        [
            "johansen1991",
            "mackinnon1999",
            "mackinnon2010",
            "cameron2011"
        ]
    );
    assert_eq!(result.entries[0].authors[0].given, "Søren");
    assert_eq!(
        result.entries[1].doi.as_deref(),
        Some("10.1002/(SICI)1099-1255(199909/10)14:5<563::AID-JAE530>3.0.CO;2-R")
    );
    assert!(result.text.contains("%3C563::AID-JAE530%3E"));
    assert!(result.entries[2].doi.is_none());
    assert_eq!(result.entries[2].number.as_deref(), Some("1227"));
    assert!(
        result
            .text
            .contains("Journal of Business &amp; Economic Statistics")
    );
}

#[test]
fn secondary_edition_and_surname_suffix_survive_bibtex() {
    let spec = Spec {
        keys: vec!["dennis1996".into(), "mackinnon2010".into()],
        format: Format::Bibtex,
        ..Default::default()
    };
    let report = citations(&spec).unwrap();
    assert!(
        report
            .text
            .contains("@book{dennis1996,\n  author = {Dennis, Jr., J. E. and Schnabel, Robert B.}")
    );
    assert!(report.text.contains("@techreport{mackinnon2010,"));
    assert!(report.text.contains("number = {1227}"));
    assert!(report.text.contains(
        "url = {https://qed.econ.queensu.ca/faculty/mackinnon/working-papers/qed_wp_1227.pdf}"
    ));
}

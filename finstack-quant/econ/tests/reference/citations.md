# Method references and critical values

The [reference resolver](../../src/citations/resolve.rs) accepts a
method, a typed fitted result, an ordered list of publication keys, or
data credits. A fitted result already determines its method. Giving
both fails. The [examples](../shared/citations.rs) use production fits
and published records. No upstream bibliography, reference tables,
software installation or network access is needed at run time.

## Using the resolver

A fixed-order test and a simulation-calibrated test can use the same
statistic with different reference laws. Pass the actual result when
the choice matters. The following Python example uses the stationary
null and the level specification.

```python
from finstack_quant import econ

test = econ.kpss([2.0, 1.0, 3.0, 2.0, 4.0, 5.0, 3.0, 4.0], {"regression": "constant", "bandwidth": 1})
references = econ.citations({
    "fit": {"kpss": test},
    "keys": ["kpss1992"],
    "data": ["Synthetic annual levels, eight observations"],
    "format": "aea",
})
print(references["text"])
print(references["critical"])
print(references["unknown"])
```

Use `CitationSpec` and `citations` in Rust, or `econ.citations` in the
WASM facade. The equivalent method-only request is
`{"method":"kpss","format":"aea"}`. A request with only
`{"keys":["sims1980","blanchard1989"],"format":"bibtex"}` resolves
those two publications in that order. The caller can pass provider,
attribution, release and source URL directly from the
[example catalogue](../../src/datasets/types.rs). A caller using a
synthetic file should record that fact in its credit.

The resolver relies on the result's recorded choices. It cannot infer a
file, vintage, optional algorithm, hidden preprocessing step or external
source from numeric estimates. It does not authenticate fit contents.
For these eight families, supply data credits explicitly. For another
family supply publication keys directly. Keys are case-sensitive and
deduplicated by first occurrence, including unrecognized keys in their
own list. Review `unknown` before publication. Blank credits and control
characters fail. The 512-record limit and 2048 UTF-8 bytes per credit
bound escaped output.

## Original records and statistical choices

The [local catalogue](../../src/citations/catalog.rs) stores names,
year, article or monograph title, venue, volume, issue, pages and
edition-specific DOI or URL. DOI spelling is preserved. The resolver
URL percent-encodes angle brackets in older Wiley identifiers. The
[formatters](../../src/citations/render.rs) use full page numbers in
AEA text, UTF-8 names and protected titles in BibTeX, escaped HTML list
items, or an escaped LaTeX bibliography. Data credits are supplied as
plain text, rendered independently of publication metadata. BibTeX
uses a separate miscellaneous entry per distinct credit. No untrusted
text becomes an HTML link target or citation key.

| Input | Keys and routing |
| --- | --- |
| `linear` | [golub1970](https://doi.org/10.1007/BF02163027) for the SVD projection. Add [aitken1936](https://doi.org/10.1017/S0370164600014346) for weighting, [frisch1933](https://doi.org/10.2307/1907330) for partialling out effects or [basmann1957](https://doi.org/10.2307/1907743) for the instrument space. |
| Sampling covariance | [white1980](https://doi.org/10.2307/1912934) for HC0 including zero-bandwidth HAC, with [mackinnon1985](https://doi.org/10.1016/0304-4076%2885%2990158-7) for HC1–HC3. Positive Bartlett bandwidth uses [newey1987](https://doi.org/10.2307/1913610), other windows [andrews1991](https://doi.org/10.2307/2938229). One and two cluster axes select [cameron2015](https://doi.org/10.3368/jhr.50.2.317) and [cameron2011](https://doi.org/10.1198/jbes.2010.07136) respectively. |
| `kpss`, `adf` | [kpss1992](https://doi.org/10.1016/0304-4076%2892%2990104-Y), [dickey1979](https://doi.org/10.1080/01621459.1979.10482531) and, for positive augmentation order, [said1984](https://doi.org/10.1093/biomet/71.3.599). ADF adds the probability and cutoff references below. |
| `engle_granger`, `johansen` | [engle1987](https://doi.org/10.2307/1913236) or [johansen1991](https://doi.org/10.2307/2938278) with the appropriate distribution references below. |
| `unit_root` | [phipson2010](https://doi.org/10.2202/1544-6115.1585) documents the plus-one principle. The experiment draws Gaussian null paths. A fitted result adds its statistic family and, if selected, [akaike1974](https://doi.org/10.1109/TAC.1974.1100705) or [schwarz1978](https://doi.org/10.1214/aos/1176344136). |
| Simulated root variants | Alongside KPSS and ADF, [phillips1988](https://doi.org/10.1093/biomet/75.2.335), [ers1996](https://doi.org/10.2307/2171846), [ng2001](https://doi.org/10.1111/1468-0262.00256), [hegy1990](https://doi.org/10.1016/0304-4076%2890%2990080-D), [zivot1992](https://doi.org/10.1080/07350015.1992.10509904), [lumsdaine1997](https://doi.org/10.1162/003465397556791), [lee2003](https://doi.org/10.1162/003465303772815961), [enders2012](https://doi.org/10.1016/j.econlet.2012.04.081) and [becker2006](https://doi.org/10.1111/j.1467-9892.2006.00478.x). The minimum LM citation gives the two-break formulation. The result records the actual breaks. |
| `identify` | [sims1980](https://doi.org/10.2307/1912017) for the VAR framework. Long-run restrictions add [blanchard1989](https://www.jstor.org/stable/1827924), restricted rotations [arias2018](https://doi.org/10.3982/ECTA14468) or [uhlig2005](https://doi.org/10.1016/j.jmoneco.2004.05.007) for a penalty. Proxies select [stock2018](https://doi.org/10.1111/ecoj.12593), horizon shares [barsky2011](https://doi.org/10.1016/j.jmoneco.2011.03.001) and frequency shares [angeletos2020](https://doi.org/10.1257/aer.20181174). |
| `steady_state` | [dennis1996](https://doi.org/10.1137/1.9781611971200) covers the numerical Newton and trust-region strategies. Verification of supplied analytic levels omits the numerical reference. |

## Calibration controls

* [KPSS, Table 1](https://doi.org/10.1016/0304-4076%2892%2990104-Y)
  supplies the asymptotic upper-tail points at 10%, 5%, 2.5% and 1%.
  For a constant they are 0.347, 0.463, 0.574 and 0.739. With a linear
  trend they are 0.119, 0.146, 0.176 and 0.216. Both rows are strictly
  increasing as the tail probability falls. The
  [implementation](../../src/persistence/statistics.rs) interpolates
  probability between adjacent statistics. It returns the closest
  endpoint and a directional bound beyond the table. Three-place
  publication precision limits an interpolated probability.
* [mackinnon2010, Tables 2 and 3](https://qed.econ.queensu.ca/faculty/mackinnon/working-papers/qed_wp_1227.pdf#page=14)
  gives lower-tail quantiles at 1%, 5% and 10%. The 30 simulation
  lengths span 20 to 1400. The inverse-sample-size response surface
  includes up to a cubic term. The [ADF fit](../../src/series/adf.rs)
  uses N = 1 and effective regression length T, with no deterministic
  term, a constant or a linear trend. For a constant at T = 100, the
  printed coefficients yield −3.497501033, −2.89090644 and −2.5824349.
  The Rust tolerance of 1e−13 covers polynomial evaluation against
  the printed numbers. Statistical sampling error is larger. For example,
  the published standard error of the limiting 5% cutoff is 0.000068.
  The [Engle–Granger fit](../../src/cointegration.rs) uses N = 2,
  the first-stage length less one, and a constant or trend. The resolver
  flags extrapolation outside the grid. In both cases the asymptotic
  p-value uses [mackinnon1994](https://doi.org/10.1080/07350015.1994.10510005)
  with piecewise normal-score polynomials and endpoint saturation.
* [mackinnon1999](https://doi.org/10.1002/%28SICI%291099-1255%28199909/10%2914:5%3C563::AID-JAE530%3E3.0.CO%3B2-R)
  supplies asymptotic Johansen rank references. The
  [system test](../../src/cointegration.rs) indexes the 10%, 5% and 1%
  upper tails by one to twelve remaining trends and cases I, III or V.
  Trace and maximum-eigenvalue rows have four published decimals.
  There is no interpolation to other levels, deterministic cases or
  larger systems.
* The [simulation study](roots.md) and
  [repeated-sample test](../roots.rs) use 100 independent samples,
  39 null replications per sample and marginal size 10%. The predeclared
  binomial interval of 1–23 rejections applies separately to stationary
  KPSS, PP, BIC-selected ADF, Fourier ADF and the HEGY zero-frequency
  test. Simulations repeat all searches. Inclusive tail counts give a
  minimum p-value of 0.025 in this design. The comparison qualifies the
  specified Gaussian experiments only.

The [independent R check](shared_r.md) describes the KPSS interpolation
points and the fixed ADF polynomial controls. The standalone ARDL,
panel-root and bubble calibrations have their own evidence in
[distributed lags](distributed.md), [panel roots](panel_roots.md)
and [bubbles](../../../../goldens/data/econ/bubbles.md). These families have no runtime resolver
variant here. Publication links document the method and its limits,
without asserting equivalence to every implementation in the literature.

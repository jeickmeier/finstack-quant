# Historical SIMM v2.6 correction provenance

Source: [ISDA SIMM v2.6 official methodology](https://www.isda.org/a/b4ugE/ISDA-SIMM_v2.6_PUBLIC.pdf), retrieved and visually checked 2026-09-09. SHA256: `57e9d2e9e080e27abc92197923b019e40eb2fe60d9c82ce2a0f8238b7c4bf8e0`.

The former `simm_schedule_parity.rs` attributed self-captured numbers to this PDF but did not reproduce its tables. Replacements are independent transcriptions from the printed pages below. No Bloomberg/QuantLib expectations or tolerances changed.

| Input | Official location | Correction |
|---|---|---|
| IR weights, all three currency groups | D.1, p14 | e.g. regular USD 5Y 60bp; JPY 23bp; high-volatility 97bp |
| IR correlation matrix and intercurrency | D.2, pp14-15 | 66 distinct tenor pairs; subcurve 0.993; intercurrency 0.32 |
| Credit qualifying issuer correlation and vega | E, pp16-18 | same issuer 0.93, different issuer 0.46, residual 0.50; VRW 0.76 |
| Non-qualifying residual | F, pp18-19 | RW 1300bp, VRW 0.76, raw delta threshold USD0.5mm/bp |
| Equity residual | G, pp19-21 | RW 50%, VRW 0.45, HVR 0.60 |
| Commodity | H, pp22-23 | all 17 weights, within-bucket correlations and HVR 0.74; VRW 0.55 |
| FX | I, pp24-25 | USD regular/high weights 7.4/14.7; correlations 0.50/0.25/-0.05; VRW 0.48, HVR 0.57 |
| Delta and vega concentration | J, pp26-28 | Convert published USD millions to absolute dollars; compare raw delta or defined vega risk exposure before risk weighting |
| Cross-class correlations | K, p29 | all 15 distinct pairs, e.g. IR/CQ 4%, IR/equity 7% |
| Curvature | B, paragraph 11, pp7-8 | SF=min(1,14 days/expiry)/2 before factor netting; squared correlations; class theta/lambda; separate residual aggregation; IR HVR adjustment |

`production_simm_csa_audit.rs` supplies dimensional and hand-formula vectors. The implementation remains historical and indicative: product classes, subcurve delta/vega and selected factor/classification dimensions remain outside the supported input shape. Equity and non-qualifying credit use residual classification. This is not certification against an ISDA licensed implementation.

## Multi-class detail worksheet

`simm_v26_detail.json` holds the independently calculated USD reference for
`detail_fixture` at 15 January 2025 with a 20-business-day MPOR. It uses the
historical tables above and the indicative residual classification described
here. Amounts through the class level are for 10 days. The final breakdown and
total use the square root of two scale. The test allows 1e-9 relative error
for floating-point aggregation and conversion to decimal money.

The worksheet uses signed quadratic forms with the published correlations.

- The USD 2Y and 10Y DV01s net to 1,500 million. The concentration multiplier
  is √(1500/330). The 66 bp and 60 bp weights use 80% tenor correlation. EUR
  and JPY 5Y weights are 60 and 23 bp. Currency correlation is 32%, scaled by
  the ratio of the smaller to the larger concentration factor.
- Financial credit uses 90 bp and 46% issuer correlation, with 38% across
  financial and sovereign. The residual 343 bp bucket is added separately.
  Nonqualifying credit uses 1300 bp and 50% correlation.
- Residual equities use 50% with no cross-name offset. FX delta uses 7.4 and
  14.7 with 25% correlation. Commodity buckets 2 and 12 use 29 and 21 with
  28% correlation. The two regular FX vega pairs use 50% correlation.
- The two-week curvature factors are 500 and 250. The 99.5% normal quantile
  is 2.5758293035489004. Apply the 47% IR historical volatility adjustment
  per paragraph 11 and the six-class matrix on page 29.

No calculator output or live parameter lookup supplies a reference amount.

# MODELS-AND-VALUATIONS-CREDIT-06: Recovery dilution, LGD, EAD and priority allocation

- Decision status: **Accepted — full package on 2026-11-12**, including the scoped CORE-NUMERICS-12 amendment.
- Implementation status: Checked dilution, EAD, workout, stress, beta recovery, named illustrative scenarios and the entity solver are implemented. The shared gate tracks cross-language and product verification.
- Validation status: Independent formula, range, allocation and replay cases are described below. The scenarios carry no empirical or regulatory qualification.
- Audit date: 2026-11-05.
- Source revision: `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.

## Accepted decision for checked exposure, loss and recovery allocations

1. **Use explicitly selected models and a common amount basis.** Exposure,
   dilution, workout, downturn, beta recovery and the priority waterfall
   are separately invoked. Binary64 amounts are scenario values on one
   caller-supplied currency, monetary scale and financial basis. The caller
   supplies valuation or observation dates where required by that basis.
   Validate inputs before zero identities. Check required finite results,
   range and loss of positive amounts. Actual settlement or posting uses
   the accepted money and rounding contract. [Core money](../core-conventions/012-money-decimal-precision.md).

2. **Retain explicit recovery dilution rules.** Require base recovery
   `R0` in `[0,1]` and finite nonnegative current notional `N`. The
   dilution variants require finite positive reference notional `N0`.
   At zero notional return zero. For positive notional through `N0`,
   return `R0`. A constant uses `R0` at all positive notionals and stores
   no reference notional. Above `N0`, the inverse rule is `R0*N0/N`, the
   inverse-power rule is `R0*(N0/N)^a` for `0<a<=1`, and the floored
   inverse rule is `max(f,R0*N0/N)`. Floored linear decline uses
   `max(f,R0*(1−s*(N/N0−1)))` for finite `s>=0`. Each declared floor
   satisfies `0<=f<=R0`. Evaluate ratios and products in scale, including
   deciding whether an explicit floor binds without overflowing a ratio.
   Fail if a required positive rate is lost. Keep the named floor and
   base plateau as model rules and remove the blanket output clamp.
   These rules model recovery as a fraction of the selected claim. A
   declining fraction can coexist with increasing cash recovery. The
   bond owns flat versus dynamic selection, accreted notional at the
   applicable default event, and settlement. [Bond structural simulation](../valuations-bonds/08-merton-simulation.md).

3. **Require explicit CCF and distinguish observed LEQ.** For finite
   nonnegative drawn `D` and undrawn `U`, require a caller-supplied
   projected CCF in `[0,1]` and compute `EAD=D+CCF*U` with checked
   arithmetic. A fully drawn exposure has `U=0`. A full-draw projection
   explicitly supplies `CCF=1`. Remove the generic 75% revolver preset.
   Check commitment `D+U` separately. Compute utilization `D/(D+U)`
   with scaling even when the commitment amount itself is out of range.
   Zero commitment has unavailable utilization. Zero EAD is valid.
   For finite nonnegative observed EAD on the stated default measurement
   basis, compute raw LEQ `(EAD_observed−D)/U` for `U>0`, retaining
   negative and above-one observations. `U=0` gives unavailable LEQ.
   The caller owns the reference drawn and undrawn basis, the observation
   window, and any subsequent estimation of CCF. [OCC study of observed loan equivalency](https://www.occ.gov/publications-and-resources/publications/economics/working-papers-archived/pub-econ-working-paper-2009-2.pdf),
   [ECL exposure policy](../statements-analytics-credit/12-ecl-exposure-and-pd.md).

4. **Keep one bounded, co-timed workout scenario.** Require finite
   positive EAD, explicitly supplied finite nonnegative resolution
   duration `T`, finite nonnegative annual effective discount rate `r`
   and explicit finite nonnegative direct and indirect EAD cost rates
   `c_d,c_i`. Admit an explicitly empty collateral list. Each eligible
   piece has a unique ID, finite nonnegative pre-haircut value `V_i` and
   explicit haircut `h_i` in `[0,1]`. Asset class describes the input.
   Gross proceeds are `G=min(EAD,Σ V_i*(1−h_i))`; accumulate up to the
   cap after validating all pieces. Both receipts and costs occur at
   resolution in this profile. Compute signed present net proceeds
   `W=(G−EAD*(c_d+c_i))*exp(−T*log1p(r))` with checked scaling. Expose
   `W`, bounded net recovery `max(W,0)`, recovery rate from bounded net
   recovery divided directly by EAD, and `LGD=1−recovery_rate`. Preserve
   a representable small recovery rate even when LGD rounds to one.
   Remove the extra LGD clamp and embedded duration, rate and cost
   defaults. Claimant-available proceeds are caller-prepared. A pledge,
   haircut, expense or estate distribution enters only once. Dated
   receipts, expenses and post-default draw measurement belong to a
   separate economic-loss policy. [Basel Committee guidance on LGD measurement](https://www.bis.org/publications/200507-guidelines-guidance-estimation-loss-given-default-paragraph-468-framework-document).

5. **Keep downturn adjustment as an explicit stress heuristic.** For
   base LGD `L` and correlation `ρ` in `[0,1]`, finite sensitivity `s>=0`
   and normal quantile probability `q` in `[.5,1)`, use
   `min(1,L+s*sqrt(ρ)*Φ⁻¹(q)*sqrt(L*(1−L)))`. The median, zero
   sensitivity, zero correlation and zero dispersion leave the base
   unchanged. Treat the cap as part of the formula and evaluate it
   without overflowing an unneeded intermediate. Rename the regulatory
   floor variant to `AddOnAndFloor` with `min(1,max(L+add_on,floor))`
   and explicit `add_on,floor` in `[0,1]`. Fail unresolved calculations.
   Remove automatic and regulatory-labelled presets. Scenario parameters
   and any current jurisdiction-specific qualification belong to their
   owners. [Basel downturn LGD background](https://www.bis.org/publications/200507-guidelines-guidance-estimation-loss-given-default-paragraph-468-framework-document).

6. **Derive checked beta recovery shapes from explicit moments.** Require
   finite `0<m<1`, positive finite deviation `s` and representable
   `0<v=s²<m(1−m)`. Derive `α=m*(m(1−m)−v)/v` and
   `β=(1−m)*(m(1−m)−v)/v` in scale. Require both shapes finite and
   positive, without requiring their sum to be finite. Serialize only
   the input moments. Rebuild and validate the derived shapes on restore.
   The interior mode is available only when both shapes exceed one and
   uses the checked ratio of `α−1` to `(α−1)+(β−1)`. Mean LGD is `1−m`.
   Reuse the accepted checked beta sampler. The seeded batch requires
   explicit `u64` PCG seed and stream, checked count and allocation,
   fixed draw order and atomic failure. Zero requested draws return an
   empty batch. [Beta sampling](../core-numerics/beta-gamma-sampling.md),
   [PCG profile](../core-numerics/pseudorandom-and-bridge.md).

7. **Check the beta inverse on the actual returned value.** Require
   finite `p` in `[0,1]` with exact endpoints. For interior `p`, reuse
   the bounded incomplete-beta and inverse-beta routines, require
   `0<x<1`, and check the smaller supplied tail on the returned `x`.
   Compare `log F(x)` with `log(p)` for `p<=.5`. For `p>.5` compare
   the directly evaluated log survival with `log1p(−p)`. Require an
   absolute log residual at most `1e−8`.
   Reject a failed gate, unresolved arithmetic or exhaustion. No
   all-shape quantile accuracy claim follows from the numerical gate.
   This includes a scoped amendment to CORE-NUMERICS-12's API boundary
   for one Rust beta-quantile entry used by `BetaRecovery`. The
   incomplete-beta routines remain internal, and host exposure remains
   on the existing recovery model. [Accepted core amendment](../core-numerics/distribution-functions.md#accepted-amendment-checked-rust-beta-quantile),
   [NIST beta identities](https://dlmf.nist.gov/8.17).

8. **Require explicitly selected frozen recovery assumptions.** Admit
   a versioned snapshot with an exact ID, qualified source or declared
   scenario provenance, observation window when applicable, recovery
   basis, population and class mapping. Validate unique canonical
   seniority classes and each row's moments. A snapshot can cover a
   subset. An absent requested class or ID fails. Remove default-first
   listing, implicit seniority selection and the existing approximate
   agency-labelled recovery IDs from financial lookup. Existing numbers
   used in examples may be explicitly labelled illustrative assumptions.
   Remove implicit workout and downturn selections independently of
   credit rating-factor and PD-scale data. No rating or waterfall label
   implies a beta recovery class. [PD and rating-data decisions](02-pd-scales-and-rating-data.md),
   [empirical default and recovery research](https://www.jstor.org/stable/10.1086/497044).

9. **Solve recoveries by legal entity.** *Replaced on 2026-12-29: the first
   version shared one estate by rank.* A structure lists entities, collateral
   pools, claims and intercompany loans in one currency.
   A pool pays its liens by rank, and what is left belongs to the entity that
   owns it. An entity pays its administrative cost and then its claims by
   rank, pro rata within a rank. A claim counts in full at every obligor,
   less only what collateral of that same obligor paid, and at no more than a
   guarantee's cap. An entity's surplus goes to its owner. A payment on an
   intercompany loan goes to the lender, which pays its own creditors with it.
   The caller owns the validity of claims, guarantees and liens, and any
   consolidation of the entities. [UNCITRAL insolvency guidance](https://uncitral.un.org/sites/default/files/media-documents/uncitral/en/05-80722_ebook.pdf).

10. **Fix the payment order, the start and the rounding.** No creditor
    receives more than it is owed. Its pools pay first and then its obligors,
    in the order the claim lists them, each up to what is still unpaid.
    Without an order the answer is not unique: in 627 of 3,000 random
    structures it depended on which entity was processed first. With the
    order, none did.
    Payments can run in a circle, so the rules repeat, starting with no
    payments, until none moves by a millionth of a minor unit. A structure
    that does not settle is an error.
    Round once, at the end, and all payments together. Each goes up or down
    to a whole minor unit so that every claim, every entity and the
    distributable value add up exactly, with the smallest total change that
    allows this. Rounding the claims first and their sources after them did
    not: two payers could then pay a cent more or less than they have. With
    one payer the largest remainder gets the odd unit. Costs, claims, loans
    and surpluses in that order, and then the identifier, decide ties, so the
    order of the inputs has no effect. A zero claim has no recovery rate.

11. **Restore validated state and reconcile actual consumers.** Use
    private immutable model inputs, strict variants and the same
    validation on direct construction and restore. Keep outputs with
    computed allocation and provenance claims as result views. Rust
    owns formulas, units, arithmetic and failure semantics. Reconcile
    Python, WASM, generated schemas and declarations, parity, pricing
    overrides, and the UI workout and waterfall routes and fixtures.
    Propagate checked recovery through both Merton bond default branches
    and checked EAD/downturn adjustments through statements ECL. The
    bond owns event timing and settlement. ECL owns its measurement,
    scenario selection and exposure policy. The workout calculator,
    beta moments and waterfall do not silently substitute for each
    other or for the separate portfolio recovery dependence model.
    [Portfolio recovery dependence](10-portfolio-loss-and-correlated-recovery.md).

## Implementation

- Dynamic recovery validates the current balance in both Merton bond default
  branches. Constant state has no reference notional. EAD requires an explicit
  projected CCF and keeps raw observed LEQ separate.
- Workout collateral uses unique unsigned 32-bit IDs. Resolution duration,
  annual effective rate and cost inputs are required. Signed proceeds are
  distinct from bounded recovery and the rate is computed directly. Stress
  scenarios admit zero and unit correlation and reject submedian quantiles.
  `AddOnAndFloor` takes explicit fractions. ECL calls the same adjuster.
- Beta recovery serializes only its moments. Restore derives positive
  shapes and requires a represented positive variance. A seeded batch
  takes both PCG seed and stream. The shared core inverse checks the
  supplied tail on the returned value.
- The [embedded scenarios](../../../../finstack-quant/models/data/credit/credit_assumptions.v1.json)
  identify their population, basis and classes. Both are illustrative and
  have no historical observation window. There is no default recovery choice.
  Restoring a named snapshot verifies its frozen fields.
- The entity solver replaced the former single-estate allocation on 2026-12-29.

## Evidence

The 2026-12-30 models run passed 15 dynamic recovery, 59 LGD and 11 legal-entity allocation cases. These counts refer only to the selected cases.

Owners: [dynamic_recovery.rs](../../../../finstack-quant/models/src/credit/dynamic_recovery.rs), [LGD implementations](../../../../finstack-quant/models/src/credit/lgd), [entity_recovery.rs](../../../../finstack-quant/models/src/credit/entity_recovery.rs), [registry.rs](../../../../finstack-quant/models/src/credit/registry.rs). [entity_recovery.rs tests](../../../../finstack-quant/models/tests/models/entity_recovery.rs) check cases worked by hand (structural subordination, guarantees and caps, deficiencies, a double dip and a circle of loans) and 60 random groups against a [separate Python solution](../../../../goldens/generators/academic/entity_recovery_reference.py); inline LGD tests check domains, beta moments and formulas; none establishes empirical default-loss calibration. References: [LGD](../../../REFERENCES.md#schuermann-2004-lgd), [Recovery dependence](../../../REFERENCES.md#altman-et-al-2005-recovery).

### Independent review evidence

- With `R0=.4,N0=1e−300,N=1e300,a=.5`, the inverse-power recovery is
  about `4e−301`. The raw ratio underflows. For a floored linear curve
  with `R0=.4,N0=100,s=.5,f=.1`, moving from `N=100` to `120` reduces
  the fraction from `.4` to `.36` and increases cash from `40` to `43.2`.
  Drawn `60` and undrawn `40` yield LEQ `−.5` at observed EAD `40`
  and `1.5` at `120`. At equal maximum binary64 balances, utilization
  remains `.5` even though their total commitment overflows.
- At EAD `100`, gross proceeds `50`, costs of `5%` and `3%`, annual
  effective rate `.10` and resolution in two years, bounded LGD is
  `0.6528925620` with co-timed costs. The same costs at default yield
  `0.6667768595`. With no gross proceeds, raw loss exceeds EAD and the
  co-timed bounded model gives LGD `1`. A positive recovery fraction of
  `1e−22` survives direct division even when LGD rounds to one.
- In the existing stress formula `L=.45,ρ=.15,s=.4,q=.01` gives
  `0.2707051230`. The downturn domain rejects that probability.
  With `m=.5,s=3e−155`, both beta shapes are about `1.3889e308` even
  though their sum overflows. With `m=.5,s=1e−200`, represented
  variance vanishes. For `Beta(2,1)` at the largest binary64 `p<1`,
  the nearest interior quantile has a log-tail residual about `log 2`,
  which the proposed inverse gate rejects.
- Estate `100` with a single full net pledged pool of `120` is
  inconsistent even if its secured claim is only `20`. At estate
  `130` that claim receives `20` secured and leaves `110` for general
  distribution. For an estate of `100`, two same-rank `100` claims,
  `45` exclusively pledged to the first and a junior `50` claim,
  exact recoveries are `2000/31`, `1100/31`, and zero. Three equal
  deficiencies sharing one unit have equal rounded thirds with
  compensated total one. In the scalar reproduction, the current
  last-row rule gives that row two ulps more than the other shares.
- Independent formula checks and source test inspection cover these
  particular cases. Production qualification still requires range,
  inverse-tail, sampling, conservation, restore, host, product and
  source-applicability evidence.

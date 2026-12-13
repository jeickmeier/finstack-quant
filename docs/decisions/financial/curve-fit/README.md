# Curve fitting methodology inventory

**Decision status:** Draft. No record in this scope is accepted. The crate is built on the proposals of the [toolkit specification](../../../plans/todo/CURVE-FITTING-TOOLKIT-SPEC.md); its open decisions and notes are proposals until the owner confirms them, and each record here states which proposal it rests on.

**Scope:** All **4 Rust source files** in `finstack-quant/curve_fit/src`, inventoried on 2026-12-12. There are **0 algorithm-bearing files**, **4 support files**, **0 decision records** and **0 algorithm-level inventory rows**. [coverage.json](coverage.json) holds each file's classification and SHA-256; the hashes are of the files at the commit that last changed the ledger.

The crate fits penalized additive curves to a table: one natural cubic spline carries the level, categorical terms add offsets, and a declarative model spec names every column, penalty and control. The scope is generic numeric data. It has no instrument, Money, currency, Date, calendar or day-count model; the response unit is a label the spec carries and the crate never converts.

The model spec and its structural rules are the only content so far. They select no numerical method, so they carry no record. Records arrive with the code that implements each calculation: the spline basis and its curvature penalty, the categorical coding, the weight schemes, the robust scale and threshold, and the identifiability checks.

## Algorithm-level inventory

The [curve-fit follow-ups](../FOLLOW_UPS.md#curve-fit) own pending choices and qualification work.

| Calculation / supported inputs | Implemented method / material variants | Actual selection | Decision record | Implementation / validation evidence |
|---|---|---|---|---|

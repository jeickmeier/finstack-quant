# Multi-region input-output accounts, D116

## Scope and conventions

`regional` uses supplier rows in both matrices. Each intermediate column
identifies a purchasing region and industry. A final column identifies a
destination and use category. Output is total sales. Value added is output
less each industry's purchases of intermediate inputs. The input monetary
unit, valuation basis, source and year apply throughout.

Apply each label map once, keeping unmapped labels. Sum purchases and sales
before normalizing so that the grouped technology uses the actual output
weights. Preserve the first appearance of each distinct region-industry and
destination-category pair. See the [pymrio aggregation examples](https://pymrio.readthedocs.io/en/latest/notebooks/aggregation_examples.html)
and [account equations](https://pymrio.readthedocs.io/en/latest/math.html).
The national solver checks the global system. Each reported inverse block
includes indirect requirements through third regions. Domestic sales remain
in those blocks and contribute zero to the diagonal of the bilateral trade
matrices. Regional extraction selects active producers after mapping and
uses the same link removal convention as national extraction. It removes
final sales by supplier under complete, partial and forward extraction.

## Hand controls and independent calculations

The schema example uses the stage 11 two-region design. In the direction
A to B, intermediate sales of 5 plus household sales of 5 give exports of
10. In the reverse direction, 20 plus 10 give 30. The regional integration
case splits A into steel and fuel, with B's steel producer interleaved.
It separates household and government consumption. The monetary unit is
one million USD. Inputs are synthetic.

A second assignment designates the middle demand column as A investment.
B then has no final-use columns. Its intermediate purchases from A are 5
and it exports 20 of intermediates plus 30 of final sales to A.

| Producer | A steel | B steel | A fuel | A home | B home | A state | Output | Value added |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| A steel | 12 | 3 | 0 | 40 | 3 | 2 | 60 | 36 |
| B steel | 12 | 0 | 8 | 6 | 20 | 4 | 50 | 45 |
| A fuel | 0 | 2 | 8 | 24 | 2 | 4 | 40 | 24 |

Merging fuel into steel restores intermediate rows (20, 5) and (20, 0).
Dividing the first row's second sale by purchaser output 50 gives 0.1.
Dividing instead by supplier output 100 gives 0.05. Inverting the two
systems by the two-by-two determinant formula gives A-to-B requirements
0.1282051282051282 and allocation 0.06410256410256411.

Merging regions alone gives steel and fuel outputs 110 and 40,
intermediate rows (27, 8) and (2, 8), and value added 81 and 24.
Merging both axes leaves intermediate sales 45, household sales 95 and
government sales 10. Gross output is 150 and value added is 105. Foreign
trade vanishes. The technical coefficient is 0.3 and the inverse is 10/7.

Complete A removal leaves B's final sales of 30 with no domestic intermediate
requirements. Displaced production is (60, 20, 40). The remaining controls
were prepared offline in R 4.6.1 by direct solution for counterfactual levels
using `solve(diag(2) - technology, demand)`. In the two-sector model the
counterfactual matrices below apply a half-share to each affected flow once.
Losses subtract solved output from the original levels (100, 50).

| Mode | Row A | Row B | Final sales | A loss | B loss |
| --- | --- | --- | --- | ---: | ---: |
| Backward | (0.1, 0.1) | (0.1, 0) | (75, 30) | 12.35955056179775 | 11.23595505617978 |
| Forward | (0.1, 0.05) | (0.2, 0) | (37.5, 30) | 56.17977528089887 | 11.23595505617978 |
| Partial | (0.1, 0.05) | (0.1, 0) | (37.5, 30) | 56.42458100558660 | 15.64245810055866 |

Exact integer flows use exact comparisons. The absolute bound 1e−11 on
solves allows for roundoff in the two independent calculation paths on
these well-conditioned small systems. The dense API returns every ordered
block and checks workspace before constructing them. Use the sparse
operation when only selected requirements are needed.

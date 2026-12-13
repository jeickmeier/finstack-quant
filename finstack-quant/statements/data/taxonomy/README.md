# Standard line-item taxonomy

JSON documents naming the standard line items of a statement layout. Each
file is `include_str!`-embedded at compile time and loaded with
`Taxonomy::load(id)`; a firm's own document loads with
`Taxonomy::from_json_str`.

## Files

| File | Variant | Items |
|------|---------|-------|
| `corporate.json` | `corporate` | 47: income statement, balance sheet, cash flow statement and scheduled debt service |

## File format

Each file deserializes into `taxonomy::Taxonomy` with `deny_unknown_fields`:

```json
{
  "id": "corporate",
  "schema_version": 1,
  "items": [
    {
      "id": "ebitda",
      "name": "EBITDA",
      "statement": "income",
      "kind": "flow",
      "normal_sign": "either",
      "description": "EBIT plus the depreciation and amortization included in reported costs.",
      "aliases": ["ebitda", "reported ebitda"],
      "derivation": "ebit + depreciation_amortization"
    }
  ]
}
```

| Field | Meaning |
|-------|---------|
| `id` | Node id the item has in a model. Unqualified. |
| `statement` | `income`, `balance`, `cash_flow` or `debt_service`. |
| `kind` | `flow` rolls up by summing; `stock` rolls up to the period-end balance. |
| `normal_sign` | `positive`, or `either` for an item that is legitimately signed. |
| `aliases` | Labels borrowers report the item under. Compared after folding case, punctuation and spacing; one folded label belongs to one item. |
| `derivation` | Formula over other items that equals this item by accounting identity. |

## Rules

- A derivation is an identity (`gross_profit = revenue - cogs`). An
  approximation is never a derivation: an item with no exact identity has
  none, and a metric that needs it is unavailable until the model supplies
  the item.
- An item id means the same thing in every variant that has it. A variant
  adds and omits items; it does not redefine one.
- Every model node a bundled `fin.*` metric reads is a `corporate` item. A
  test enforces it.

## How a model uses it

`ModelBuilder::taxonomy(taxonomy)` sets it. `build()` then adds every item
the model does not define whose derivation inputs exist, repeating so one
derived item feeds the next; gives a forecast-only node of an item's id the
derivation as its formula; and gives an item's node the rollup method of its
`kind` when it declares none. A node the model defined with values or a
formula is never replaced.

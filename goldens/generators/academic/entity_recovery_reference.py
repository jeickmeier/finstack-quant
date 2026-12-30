"""Reference recoveries for random groups of entities.

Implements the cited rules on its own, with 40-digit decimals and payments
settled to 1e-20, and shares no code with the engine. Run it from the repository
root, then move the output to ``finstack-quant/models/tests/fixtures/``:

    uv run --no-sync python -m goldens.generators.academic.entity_recovery_reference > entity_recovery.json

References:
- Ivanhoe Building & Loan Ass'n v. Orr, 295 U.S. 243 (1935): a creditor proves its
  full claim against an obligor, whatever another party's property paid.
- 11 U.S.C. section 506(a): an undersecured claim is unsecured for the deficiency.
"""

from __future__ import annotations

from decimal import Decimal, getcontext
import json
import random
import sys
from typing import Any

getcontext().prec = 40
ZERO = Decimal(0)


def share(cash: Decimal, rows: list[tuple[Any, Decimal, Decimal]]) -> dict[Any, Decimal]:
    """Split cash over (key, counted amount, most payable) rows of one rank."""
    if sum(row[2] for row in rows) <= cash:
        return {key: most for key, _, most in rows}
    paid = {key: ZERO for key, _, _ in rows}
    # The creditor that needs the smallest share of its claim is filled first.
    waiting = sorted((row for row in rows if row[1] > 0), key=lambda row: row[2] / row[1])
    while waiting:
        fraction = cash / sum(row[1] for row in waiting)
        key, counted, most = waiting[0]
        if most > fraction * counted:
            return paid | {key: fraction * counted for key, counted, _ in waiting}
        paid[key] = most
        cash -= most
        waiting.pop(0)
    return paid


def solve(group: dict[str, Any]) -> dict[str, Any]:
    """Repeat payment rounds from nothing until they stop changing."""
    owner = {("entity", e["id"]): e.get("owner") for e in group["entities"]}
    owner |= {("pool", p["id"]): p["entity"] for p in group["pools"]}
    value = {("entity", e["id"]): Decimal(e["assets"]) for e in group["entities"]}
    value |= {("pool", p["id"]): Decimal(p["value"]) for p in group["pools"]}
    cost = {("entity", e["id"]): Decimal(e["cost"]) for e in group["entities"]}
    payers = {
        c["id"]: [(("pool", lien["pool"]), lien["rank"], None) for lien in c["liens"]]
        + [(("entity", o["entity"]), o["rank"], o["cap"]) for o in c["obligors"]]
        for c in group["claims"]
    }
    owed = {c["id"]: Decimal(c["amount"]) for c in group["claims"]}
    paid = {}
    surplus = dict.fromkeys(value, ZERO)
    while True:
        cash = dict(value)
        for payer, amount in surplus.items():
            if owner[payer]:
                cash["entity", owner[payer]] += amount
        for loan in group["intercompany"]:
            cash["entity", loan["lender"]] += paid.get(("loan", loan["id"]), ZERO)
        now, left, costs = {}, {}, {}
        for payer in value:
            costs[payer] = min(cash[payer], cost.get(payer, ZERO))
            pot = cash[payer] - costs[payer]
            ranks = {}
            for claim, sources in payers.items():
                for place, (source, rank, cap) in enumerate(sources):
                    if source != payer:
                        continue
                    before = sources[:place]
                    earlier = sum((paid.get((claim, s[0]), ZERO) for s in before), ZERO)
                    pledged = sum(
                        (
                            paid.get((claim, s[0]), ZERO)
                            for s in before
                            if s[0][0] == "pool" and payer == ("entity", owner[s[0]])
                        ),
                        ZERO,
                    )
                    counted = owed[claim] - pledged
                    if cap is not None:
                        counted = min(counted, Decimal(cap))
                    most = max(ZERO, min(counted, owed[claim] - earlier))
                    ranks.setdefault(rank, []).append(((claim, payer), counted, most))
            for loan in group["intercompany"]:
                if payer == ("entity", loan["borrower"]):
                    amount = Decimal(loan["amount"])
                    ranks.setdefault(loan["rank"], []).append((("loan", loan["id"]), amount, amount))
            for rank in sorted(ranks):
                shares = share(pot, ranks[rank])
                now |= shares
                pot -= sum(shares.values())
            left[payer] = pot
        moved = max([abs(now[key] - paid.get(key, ZERO)) for key in now] + [abs(left[p] - surplus[p]) for p in left])
        paid, surplus = now, left
        if moved < Decimal("1e-20"):
            break
    return {
        "claims": [f"{sum((paid[c['id'], p[0]] for p in payers[c['id']]), ZERO):.8f}" for c in group["claims"]],
        "intercompany": [f"{paid['loan', loan['id']]:.8f}" for loan in group["intercompany"]],
        "outside_equity": f"{sum((v for p, v in surplus.items() if not owner[p]), ZERO):.8f}",
        "costs": f"{sum(costs.values()):.8f}",
    }


def draw(rng: random.Random) -> dict[str, Any]:
    """Draw a group of 2 to 6 entities in whole amounts."""
    names = [f"E{i}" for i in range(rng.randint(2, 6))]
    entities = [
        {
            "id": name,
            "assets": rng.randint(0, 1000),
            "cost": rng.choice([0, 0, 10, 50]),
            "owner": rng.choice(names[:i]) if i and rng.random() < 0.8 else None,
        }
        for i, name in enumerate(names)
    ]
    pools = [
        {"id": f"P{i}", "entity": rng.choice(names), "value": rng.randint(0, 600)} for i in range(rng.randint(0, 3))
    ]
    claims = [
        {
            "id": f"C{i}",
            "amount": rng.randint(0, 1000),
            "liens": [
                {"pool": pool["id"], "rank": rng.randint(1, 2)}
                for pool in rng.sample(pools, min(len(pools), rng.randint(0, 2)))
            ],
            "obligors": [
                {
                    "entity": name,
                    "rank": rng.randint(1, 3),
                    "cap": rng.randint(10, 400) if rng.random() < 0.2 else None,
                }
                for name in rng.sample(names, rng.randint(1, min(3, len(names))))
            ],
        }
        for i in range(rng.randint(1, 7))
    ]
    intercompany = []
    for i in range(rng.randint(0, 4)):
        lender, borrower = rng.sample(names, 2)
        intercompany.append({
            "id": f"I{i}",
            "lender": lender,
            "borrower": borrower,
            "amount": rng.randint(0, 600),
            "rank": rng.randint(1, 3),
        })
    return {"entities": entities, "pools": pools, "claims": claims, "intercompany": intercompany}


if __name__ == "__main__":
    groups = [draw(random.Random(seed)) for seed in range(60)]
    sys.stdout.write("[\n" + ",\n".join(json.dumps({"group": g, "expected": solve(g)}) for g in groups) + "\n]\n")

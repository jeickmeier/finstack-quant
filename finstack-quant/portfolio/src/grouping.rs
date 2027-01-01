//! Book-hierarchy aggregation.
//!
//! Rolls portfolio valuations up the parent/child book tree defined by
//! [`Book::child_book_ids`](crate::book::Book::child_book_ids), summing each book's own positions together with
//! every descendant book's total.
//!
//! Flat, single-attribute slicing (by rating, sector, currency, …) is left to
//! the caller: Python consumers get it from `pandas.DataFrame.groupby` over the
//! position DataFrame, which is more flexible than any fixed Rust helper.

use crate::Result;
use crate::book::{Book, BookId};
use crate::valuation::PortfolioValuation;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_core::{FxHashMap, FxHashSet};
use indexmap::IndexMap;

const MAX_BOOK_GROUPING_RECURSION_DEPTH: usize = crate::book::MAX_BOOK_DEPTH;

/// Aggregate portfolio values by book hierarchy with recursive rollup.
///
/// Traversal follows each book's [`Book::child_book_ids`] links only (not the
/// optional [`Book::parent_id`] field), which must form an acyclic tree/forest.
///
/// Computes total value for each book by summing:
/// 1. Direct position values in the book
/// 2. Recursively aggregated values from child books
///
/// This enables multi-level reporting (e.g., Americas > Credit > IG).
///
/// # Arguments
///
/// * `valuation` - Pre-computed valuation results providing per-position values.
/// * `books` - Book hierarchy definition.
/// * `base_currency` - Currency used when adding monetary amounts.
///
/// # Returns
///
/// [`Result`] with an [`IndexMap`] of book IDs to aggregated [`Money`].
/// Includes both direct and rolled-up values from child books.
///
/// # Errors
///
/// Returns an error for a missing referenced book or position valuation, a
/// book-limit breach, a book map key mismatch, duplicate position or child
/// memberships (including diamond DAGs), a cycle or excessive depth in
/// `child_book_ids`, or an incompatible/overflowing monetary addition.
///
/// # Example
///
/// ```rust
/// # use finstack_quant_core::{currency::Currency, config::FinstackConfig};
/// # use finstack_quant_core::market_data::{context::MarketContext, scalars::MarketScalar};
/// # use finstack_quant_valuations::instruments::equity::spot::Equity;
/// # use finstack_quant_portfolio::{Portfolio, position::{Position,PositionUnit},types::Entity};
/// # use time::macros::date;
/// # use std::sync::Arc;
/// # fn main() -> Result<(),Box<dyn std::error::Error>> {
/// let as_of = date!(2025-11-20);
/// let equity = Equity::new("ABC","ABC",Currency::USD, 1.0, "USD").with_spot_id("ABC");
/// let lot = Position::new("lot","fund","ABC",Arc::new(equity),2.,PositionUnit::Units)?;
/// let portfolio = Portfolio::builder("desk").as_of(as_of)
///     .base_currency(Currency::USD).entity(Entity::new("fund"))
///     .book(finstack_quant_portfolio::book::Book::new("americas", None))
///     .position(lot.with_book("americas")).build()?;
/// # let usd = finstack_quant_core::market_data::term_structures::DiscountCurve::flat(
/// #     "USD", as_of, 0.03, finstack_quant_core::dates::DayCount::Act365F)?;
/// let market = MarketContext::new().insert(usd)?.insert_price("ABC",MarketScalar::unitless(100.)?);
/// use finstack_quant_portfolio::{grouping::aggregate_by_book,valuation::value_portfolio};
/// let valuation = value_portfolio(&portfolio,&market,&FinstackConfig::default(),&Default::default())?;
/// let totals = aggregate_by_book(&valuation,portfolio.books(),Currency::USD)?;
/// assert_eq!(totals["americas"].amount(),200.);
/// # Ok(())
/// # }
/// ```
pub fn aggregate_by_book(
    valuation: &PortfolioValuation,
    books: &IndexMap<BookId, Book>,
    base_currency: Currency,
) -> Result<IndexMap<BookId, Money>> {
    validate_book_tree(books)?;

    let mut book_totals: IndexMap<BookId, Money> = IndexMap::with_capacity(books.len());

    fn compute_book_total<'a>(
        book_id: &'a BookId,
        books: &'a IndexMap<BookId, Book>,
        valuation: &PortfolioValuation,
        base_currency: Currency,
        memo: &mut FxHashMap<&'a BookId, Money>,
    ) -> Result<Money> {
        if let Some(&cached) = memo.get(book_id) {
            return Ok(cached);
        }

        let book = books
            .get(book_id)
            .ok_or_else(|| crate::Error::InvalidInput(format!("Book not found: {book_id}")))?;

        let mut terms = Vec::with_capacity(book.position_ids.len() + book.child_book_ids.len());

        for pos_id in &book.position_ids {
            let value = valuation.position_values.get(pos_id).ok_or_else(|| {
                crate::Error::invalid_input(format!(
                    "valuation is missing book position '{pos_id}'"
                ))
            })?;
            terms.push(value.value_base);
        }

        for child_id in &book.child_book_ids {
            let child_total = compute_book_total(child_id, books, valuation, base_currency, memo)?;
            terms.push(child_total);
        }

        let total = Money::zero(base_currency).checked_sum(terms)?;
        memo.insert(book_id, total);
        Ok(total)
    }

    let mut memo: FxHashMap<&BookId, Money> = FxHashMap::default();
    for book_id in books.keys() {
        let total = compute_book_total(book_id, books, valuation, base_currency, &mut memo)?;
        book_totals.insert(book_id.clone(), total);
    }

    Ok(book_totals)
}

/// Validate that `books` forms an acyclic, bounded-depth forest along
/// [`Book::child_book_ids`] with unique position assignments and matching map keys.
fn validate_book_tree(books: &IndexMap<BookId, Book>) -> Result<()> {
    if books.len() > crate::book::MAX_BOOKS {
        return Err(crate::Error::invalid_input(format!(
            "Portfolio has {} books; maximum is {}",
            books.len(),
            crate::book::MAX_BOOKS
        )));
    }

    let mut position_owners: FxHashMap<&crate::types::PositionId, &BookId> = FxHashMap::default();
    let mut child_parents: FxHashMap<&BookId, &BookId> = FxHashMap::default();

    for (book_id, book) in books {
        if book_id != &book.id {
            return Err(crate::Error::invalid_input(format!(
                "book map key '{book_id}' does not match embedded id '{}'",
                book.id
            )));
        }
        for pos_id in &book.position_ids {
            if let Some(first_book) = position_owners.insert(pos_id, book_id) {
                return Err(crate::Error::invalid_input(format!(
                    "position '{pos_id}' is assigned more than once, in books '{first_book}' and '{book_id}'"
                )));
            }
        }
        for child_id in &book.child_book_ids {
            if !books.contains_key(child_id) {
                return Err(crate::Error::InvalidInput(format!(
                    "Book not found: {child_id}"
                )));
            }
            if let Some(first_parent) = child_parents.insert(child_id, book_id) {
                return Err(crate::Error::invalid_input(format!(
                    "book '{child_id}' is listed more than once by parents '{first_parent}' and '{book_id}'"
                )));
            }
        }
    }

    let mut depths: FxHashMap<&BookId, usize> = FxHashMap::default();
    let mut visiting: FxHashSet<&BookId> = FxHashSet::default();
    for book_id in books.keys() {
        if depths.contains_key(book_id) {
            continue;
        }
        let mut path = Vec::new();
        let mut current = Some(book_id);
        let mut depth = 0;
        while let Some(id) = current {
            if let Some(&cached) = depths.get(id) {
                depth = cached;
                break;
            }
            if !visiting.insert(id) {
                return Err(crate::Error::invalid_input(format!(
                    "Book hierarchy contains a cycle at '{id}'"
                )));
            }
            path.push(id);
            current = child_parents.get(id).copied();
        }
        for id in path.into_iter().rev() {
            depth += 1;
            depths.insert(id, depth);
            visiting.remove(id);
            if depth > MAX_BOOK_GROUPING_RECURSION_DEPTH {
                return Err(crate::Error::invalid_input(format!(
                    "Book aggregation exceeded maximum recursion depth of {MAX_BOOK_GROUPING_RECURSION_DEPTH}"
                )));
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::book::Book;
    use crate::valuation::PortfolioValuation;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::money::Money;
    use time::macros::date;

    fn empty_valuation() -> PortfolioValuation {
        PortfolioValuation {
            as_of: date!(2024 - 01 - 01),
            position_values: IndexMap::new(),
            total_base_currency: Money::from((0_i64, Currency::USD)),
            by_entity: IndexMap::new(),
            degraded_positions: Vec::new(),
            fx_collapse_policy: finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
            provenance: None,
        }
    }

    #[test]
    fn aggregate_by_book_rejects_cycles() {
        let mut root = Book::new("root", Some("Root".to_string()));
        root.add_child(BookId::from("child"));

        let mut child = Book::new("child", Some("Child".to_string())).with_parent("root");
        child.add_child(BookId::from("root"));

        let books = IndexMap::from([(BookId::from("root"), root), (BookId::from("child"), child)]);

        let err = aggregate_by_book(&empty_valuation(), &books, Currency::USD)
            .expect_err("cyclic hierarchy should fail");
        assert!(err.to_string().contains("cycle"), "unexpected error: {err}");
    }

    #[test]
    fn aggregate_by_book_rejects_missing_position_value() {
        let mut book = Book::new("root", Some("Root".to_string()));
        book.add_position(crate::types::PositionId::new("MISSING_POSITION"));
        let books = IndexMap::from([(BookId::from("root"), book)]);

        let err = aggregate_by_book(&empty_valuation(), &books, Currency::USD)
            .expect_err("missing book position value must fail grouping");
        let message = err.to_string();
        assert!(
            message.contains("missing book position") && !message.contains("MO-3"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn aggregate_by_book_rejects_excessive_depth() {
        let mut books = IndexMap::new();
        for i in 0..=MAX_BOOK_GROUPING_RECURSION_DEPTH {
            let id = BookId::from(format!("book_{i}"));
            let mut book = Book::new(id.clone(), None);
            if i > 0 {
                book = book.with_parent(format!("book_{}", i - 1));
            }
            if i < MAX_BOOK_GROUPING_RECURSION_DEPTH {
                book.add_child(BookId::from(format!("book_{}", i + 1)));
            }
            books.insert(id, book);
        }

        let err = aggregate_by_book(&empty_valuation(), &books, Currency::USD)
            .expect_err("deep hierarchy should fail");
        assert!(
            err.to_string().contains("maximum recursion depth"),
            "unexpected error: {err}"
        );
    }

    fn usd(text: &str) -> Money {
        Money::from_decimal_str(text, Currency::USD).expect("valid USD decimal")
    }

    fn valuation_with_money_positions(entries: &[(&str, Money)]) -> PortfolioValuation {
        use crate::types::{EntityId, PositionId};
        use crate::valuation::PositionValue;
        use std::sync::Arc;

        let mut position_values = IndexMap::with_capacity(entries.len());
        for &(id, money) in entries {
            position_values.insert(
                PositionId::new(id),
                PositionValue {
                    position_id: PositionId::new(id),
                    entity_id: EntityId::new("E"),
                    value_native: money,
                    value_base: money,
                    fx_rate: None,
                    fx_triangulated: None,
                    metric_scale: 1.0,
                    risk_metrics_complete: true,
                    risk_error: None,
                    inapplicable_metrics: Vec::new(),
                    metric_bases: Arc::default(),
                    valuation_result: None,
                },
            );
        }
        PortfolioValuation {
            as_of: date!(2024 - 01 - 01),
            position_values,
            total_base_currency: Money::zero(Currency::USD),
            by_entity: IndexMap::new(),
            degraded_positions: Vec::new(),
            fx_collapse_policy: finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
            provenance: None,
        }
    }

    fn valuation_with_positions(entries: &[(&str, i64)]) -> PortfolioValuation {
        let money_entries: Vec<(&str, Money)> = entries
            .iter()
            .map(|&(id, amount)| (id, Money::from((amount, Currency::USD))))
            .collect();
        let mut valuation = valuation_with_money_positions(&money_entries);
        valuation.total_base_currency = Money::zero(Currency::USD)
            .checked_sum(money_entries.iter().map(|&(_, money)| money))
            .expect("valid sum");
        valuation
    }

    #[test]
    fn aggregate_by_book_rejects_diamond_dag_and_duplicate_memberships() {
        let valuation = valuation_with_positions(&[("P1", 100)]);

        // Diamond DAG: root -> [a, b], a -> [shared], b -> [shared].
        let mut root = Book::new("root", None);
        root.add_child(BookId::from("a"));
        root.add_child(BookId::from("b"));
        let mut a = Book::new("a", None);
        a.add_child(BookId::from("shared"));
        let mut b = Book::new("b", None);
        b.add_child(BookId::from("shared"));
        let mut shared = Book::new("shared", None);
        shared.add_position("P1".into());
        let diamond = IndexMap::from([
            (BookId::from("root"), root),
            (BookId::from("a"), a),
            (BookId::from("b"), b),
            (BookId::from("shared"), shared),
        ]);
        let err = aggregate_by_book(&valuation, &diamond, Currency::USD)
            .expect_err("diamond DAG must be rejected to prevent double-counting");
        assert!(matches!(err, crate::Error::InvalidInput(_)), "got {err:?}");

        // Duplicate position_id within a single book.
        let mut dup_pos_same = Book::new("root", None);
        dup_pos_same.position_ids = vec!["P1".into(), "P1".into()];
        let books_dup_same = IndexMap::from([(BookId::from("root"), dup_pos_same)]);
        assert!(matches!(
            aggregate_by_book(&valuation, &books_dup_same, Currency::USD),
            Err(crate::Error::InvalidInput(_))
        ));

        // Duplicate position_id across two distinct books.
        let mut book_a = Book::new("a", None);
        book_a.add_position("P1".into());
        let mut book_b = Book::new("b", None);
        book_b.add_position("P1".into());
        let books_dup_cross =
            IndexMap::from([(BookId::from("a"), book_a), (BookId::from("b"), book_b)]);
        assert!(matches!(
            aggregate_by_book(&valuation, &books_dup_cross, Currency::USD),
            Err(crate::Error::InvalidInput(_))
        ));

        // Duplicate child_book_id within a single book.
        let mut dup_child = Book::new("root", None);
        dup_child.child_book_ids = vec![BookId::from("child"), BookId::from("child")];
        let child = Book::new("child", None);
        let books_dup_child = IndexMap::from([
            (BookId::from("root"), dup_child),
            (BookId::from("child"), child),
        ]);
        assert!(matches!(
            aggregate_by_book(&valuation, &books_dup_child, Currency::USD),
            Err(crate::Error::InvalidInput(_))
        ));

        // Book map key disagrees with embedded book.id.
        let mismatched_key = IndexMap::from([(BookId::from("KEY_A"), Book::new("KEY_B", None))]);
        assert!(matches!(
            aggregate_by_book(&valuation, &mismatched_key, Currency::USD),
            Err(crate::Error::InvalidInput(_))
        ));
    }

    #[test]
    fn aggregate_by_book_enforces_depth_limit_independent_of_insertion_order() {
        // 513-level chain inserted leaf-first must still fail depth limit.
        let mut too_deep_leaf_first = IndexMap::new();
        for i in (0..=MAX_BOOK_GROUPING_RECURSION_DEPTH).rev() {
            let id = BookId::from(format!("book_{i}"));
            let mut book = Book::new(id.clone(), None);
            if i < MAX_BOOK_GROUPING_RECURSION_DEPTH {
                book.add_child(BookId::from(format!("book_{}", i + 1)));
            }
            too_deep_leaf_first.insert(id, book);
        }
        let err = aggregate_by_book(&empty_valuation(), &too_deep_leaf_first, Currency::USD)
            .expect_err("leaf-first 513-level chain must fail");
        assert!(
            err.to_string().contains("maximum recursion depth"),
            "unexpected error: {err}"
        );

        // 512-level chain inserted leaf-first is at the exact limit and succeeds.
        let mut exact_limit_leaf_first = IndexMap::new();
        for i in (0..MAX_BOOK_GROUPING_RECURSION_DEPTH).rev() {
            let id = BookId::from(format!("book_{i}"));
            let mut book = Book::new(id.clone(), None);
            if i + 1 < MAX_BOOK_GROUPING_RECURSION_DEPTH {
                book.add_child(BookId::from(format!("book_{}", i + 1)));
            }
            exact_limit_leaf_first.insert(id, book);
        }
        let totals = aggregate_by_book(&empty_valuation(), &exact_limit_leaf_first, Currency::USD)
            .expect("512-level chain is within limit");
        assert_eq!(totals.len(), MAX_BOOK_GROUPING_RECURSION_DEPTH);
    }

    #[test]
    fn aggregate_by_book_rolls_up_independent_exact_totals() {
        let valuation = valuation_with_positions(&[
            ("P_ROOT", 100),
            ("P_CHILD", -30),
            ("P_ROOT2", 25),
            ("P_UNASSIGNED", 5),
        ]);
        let mut root = Book::new("root", None);
        root.add_position("P_ROOT".into());
        root.add_child(BookId::from("child"));
        let mut child = Book::new("child", None);
        child.add_position("P_CHILD".into());
        let mut root_2 = Book::new("root_2", None);
        root_2.add_position("P_ROOT2".into());

        let books = IndexMap::from([
            (BookId::from("root"), root),
            (BookId::from("child"), child),
            (BookId::from("root_2"), root_2),
        ]);
        let totals = aggregate_by_book(&valuation, &books, Currency::USD).expect("rollup");
        assert_eq!(totals["root"], Money::from((70_i64, Currency::USD)));
        assert_eq!(totals["child"], Money::from((-30_i64, Currency::USD)));
        assert_eq!(totals["root_2"], Money::from((25_i64, Currency::USD)));
    }

    #[test]
    fn aggregate_by_book_reconciles_cent_scale_and_sub_minor_order_invariance() {
        use crate::Portfolio;
        use crate::position::{Position, PositionUnit};
        use crate::types::Entity;
        use crate::valuation::value_portfolio;
        use finstack_quant_core::config::FinstackConfig;
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::market_data::scalars::MarketScalar;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_valuations::instruments::equity::spot::Equity;
        use std::sync::Arc;

        // End-to-end single-book $0.01-scale reconciliation against value_portfolio:
        // exact sum 1e26 + 0.004 + 0.004 = 100000000000000000000000000.008 rounds
        // once half-even to 100000000000000000000000000.01 regardless of order.
        let as_of = date!(2025 - 11 - 20);
        let usd_curve = DiscountCurve::flat("USD", as_of, 0.03, DayCount::Act365F).expect("curve");
        let market = MarketContext::new()
            .insert(usd_curve)
            .expect("insert curve")
            .insert_price("EQ_0", MarketScalar::unitless(1e26).expect("scalar"))
            .insert_price("EQ_1", MarketScalar::unitless(0.004).expect("scalar"))
            .insert_price("EQ_2", MarketScalar::unitless(0.004).expect("scalar"));

        let cent_expected = usd("100000000000000000000000000.01");
        let build_portfolio = |order: [(&str, &str); 3]| {
            let mut builder = Portfolio::builder("CENT_RECONCILE")
                .as_of(as_of)
                .base_currency(Currency::USD)
                .entity(Entity::new("FUND"))
                .book(Book::new("ROOT", None));
            for (pos_id, eq_id) in order {
                let eq = Equity::new(eq_id, eq_id, Currency::USD, 1.0, "USD").with_spot_id(eq_id);
                let pos = Position::new(
                    pos_id,
                    "FUND",
                    eq_id,
                    Arc::new(eq),
                    1.0,
                    PositionUnit::Units,
                )
                .expect("position")
                .with_book("ROOT");
                builder = builder.position(pos);
            }
            builder.build().expect("portfolio")
        };

        for order in [
            [("P0", "EQ_0"), ("P1", "EQ_1"), ("P2", "EQ_2")],
            [("P2", "EQ_2"), ("P1", "EQ_1"), ("P0", "EQ_0")],
        ] {
            let portfolio = build_portfolio(order);
            let valuation = value_portfolio(
                &portfolio,
                &market,
                &FinstackConfig::default(),
                &Default::default(),
            )
            .expect("portfolio valuation");
            let totals = aggregate_by_book(&valuation, portfolio.books(), Currency::USD)
                .expect("book aggregation");
            assert_eq!(valuation.total_base_currency, cent_expected);
            assert_eq!(totals["ROOT"], cent_expected);
        }

        // Sub-minor-unit order invariance across direct positions and child books:
        // exact sum 6.000...2 + 6.000...2 + 0.000...4 = 12.000...08 rounds once
        // half-even to 12.000000000000000000000000001.
        let sub_minor_expected = usd("12.000000000000000000000000001");
        let sub_minor_valuation = valuation_with_money_positions(&[
            ("P0", usd("6.0000000000000000000000000002")),
            ("P1", usd("6.0000000000000000000000000002")),
            ("P2", usd("0.0000000000000000000000000004")),
        ]);

        for pos_order in [["P0", "P1", "P2"], ["P2", "P1", "P0"]] {
            let mut root = Book::new("ROOT", None);
            for pos_id in pos_order {
                root.add_position(pos_id.into());
            }
            let books = IndexMap::from([(BookId::from("ROOT"), root)]);
            let totals = aggregate_by_book(&sub_minor_valuation, &books, Currency::USD)
                .expect("sub-minor direct aggregation");
            assert_eq!(totals["ROOT"], sub_minor_expected);
        }

        for child_order in [["C0", "C1", "C2"], ["C2", "C1", "C0"]] {
            let mut root = Book::new("ROOT", None);
            for child_id in child_order {
                root.add_child(BookId::from(child_id));
            }
            let mut c0 = Book::new("C0", None).with_parent("ROOT");
            c0.add_position("P0".into());
            let mut c1 = Book::new("C1", None).with_parent("ROOT");
            c1.add_position("P1".into());
            let mut c2 = Book::new("C2", None).with_parent("ROOT");
            c2.add_position("P2".into());
            let books = IndexMap::from([
                (BookId::from("ROOT"), root),
                (BookId::from("C0"), c0),
                (BookId::from("C1"), c1),
                (BookId::from("C2"), c2),
            ]);
            let totals = aggregate_by_book(&sub_minor_valuation, &books, Currency::USD)
                .expect("sub-minor child-book aggregation");
            assert_eq!(totals["ROOT"], sub_minor_expected);
        }
    }

    #[test]
    fn aggregate_by_book_handles_offsetting_overflow_and_rejects_unhedged_overflow() {
        let offsetting_valuation = valuation_with_money_positions(&[
            ("P_POS", usd("10000000000000000000000000000")),
            ("P_CENT", usd("0.01")),
            ("P_NEG", usd("-10000000000000000000000000000")),
        ]);
        let one_cent = usd("0.01");

        // Single book: [1e28, 0.01, -1e28] and [1e28, -1e28, 0.01].
        for order in [["P_POS", "P_CENT", "P_NEG"], ["P_POS", "P_NEG", "P_CENT"]] {
            let mut root = Book::new("ROOT", None);
            for pos_id in order {
                root.add_position(pos_id.into());
            }
            let books = IndexMap::from([(BookId::from("ROOT"), root)]);
            let totals = aggregate_by_book(&offsetting_valuation, &books, Currency::USD)
                .expect("offsetting single book should succeed");
            assert_eq!(totals["ROOT"], one_cent);
        }

        // Sibling child books: ROOT -> [CHILD_A(1e28), CHILD_B(0.01), CHILD_C(-1e28)].
        for child_order in [
            ["CHILD_A", "CHILD_B", "CHILD_C"],
            ["CHILD_C", "CHILD_B", "CHILD_A"],
        ] {
            let mut root = Book::new("ROOT", None);
            for child_id in child_order {
                root.add_child(BookId::from(child_id));
            }
            let mut child_a = Book::new("CHILD_A", None).with_parent("ROOT");
            child_a.add_position("P_POS".into());
            let mut child_b = Book::new("CHILD_B", None).with_parent("ROOT");
            child_b.add_position("P_CENT".into());
            let mut child_c = Book::new("CHILD_C", None).with_parent("ROOT");
            child_c.add_position("P_NEG".into());
            let books = IndexMap::from([
                (BookId::from("ROOT"), root),
                (BookId::from("CHILD_A"), child_a),
                (BookId::from("CHILD_B"), child_b),
                (BookId::from("CHILD_C"), child_c),
            ]);
            let totals = aggregate_by_book(&offsetting_valuation, &books, Currency::USD)
                .expect("offsetting sibling child books should succeed");
            assert_eq!(totals["ROOT"], one_cent);
            assert_eq!(totals["CHILD_A"], usd("10000000000000000000000000000"));
            assert_eq!(totals["CHILD_B"], one_cent);
            assert_eq!(totals["CHILD_C"], usd("-10000000000000000000000000000"));
        }

        // Mixed direct + child books: ROOT(direct=1e28) -> [CHILD_B(0.01), CHILD_C(-1e28)].
        let mut mixed_root = Book::new("ROOT", None);
        mixed_root.add_position("P_POS".into());
        mixed_root.add_child(BookId::from("CHILD_B"));
        mixed_root.add_child(BookId::from("CHILD_C"));
        let mut child_b = Book::new("CHILD_B", None).with_parent("ROOT");
        child_b.add_position("P_CENT".into());
        let mut child_c = Book::new("CHILD_C", None).with_parent("ROOT");
        child_c.add_position("P_NEG".into());
        let mixed_books = IndexMap::from([
            (BookId::from("ROOT"), mixed_root),
            (BookId::from("CHILD_B"), child_b),
            (BookId::from("CHILD_C"), child_c),
        ]);
        let mixed_totals = aggregate_by_book(&offsetting_valuation, &mixed_books, Currency::USD)
            .expect("offsetting mixed direct and child books should succeed");
        assert_eq!(mixed_totals["ROOT"], one_cent);

        // Transient Decimal::MAX exceedance: [5e28, 5e28, -5e28] -> 5e28 USD.
        let five_e28 = usd("50000000000000000000000000000");
        let transient_valuation = valuation_with_money_positions(&[
            ("P0", five_e28),
            ("P1", five_e28),
            ("P2", usd("-50000000000000000000000000000")),
        ]);
        let mut single_transient = Book::new("ROOT", None);
        single_transient.add_position("P0".into());
        single_transient.add_position("P1".into());
        single_transient.add_position("P2".into());
        let single_transient_totals = aggregate_by_book(
            &transient_valuation,
            &IndexMap::from([(BookId::from("ROOT"), single_transient)]),
            Currency::USD,
        )
        .expect("transient single-book exceedance should cancel");
        assert_eq!(single_transient_totals["ROOT"], five_e28);

        let mut parent_transient = Book::new("ROOT", None);
        parent_transient.add_child(BookId::from("C0"));
        parent_transient.add_child(BookId::from("C1"));
        parent_transient.add_child(BookId::from("C2"));
        let mut c0 = Book::new("C0", None).with_parent("ROOT");
        c0.add_position("P0".into());
        let mut c1 = Book::new("C1", None).with_parent("ROOT");
        c1.add_position("P1".into());
        let mut c2 = Book::new("C2", None).with_parent("ROOT");
        c2.add_position("P2".into());
        let child_transient_totals = aggregate_by_book(
            &transient_valuation,
            &IndexMap::from([
                (BookId::from("ROOT"), parent_transient),
                (BookId::from("C0"), c0),
                (BookId::from("C1"), c1),
                (BookId::from("C2"), c2),
            ]),
            Currency::USD,
        )
        .expect("transient child-book exceedance should cancel");
        assert_eq!(child_transient_totals["ROOT"], five_e28);

        // Unhedged [1e28, 0.01] must fail with ConversionOverflow (single book & child book).
        let mut unhedged_book = Book::new("ROOT", None);
        unhedged_book.add_position("P_POS".into());
        unhedged_book.add_position("P_CENT".into());
        let unhedged_err = aggregate_by_book(
            &offsetting_valuation,
            &IndexMap::from([(BookId::from("ROOT"), unhedged_book)]),
            Currency::USD,
        )
        .expect_err("unhedged 1e28 + 0.01 must overflow");
        assert!(
            matches!(
                unhedged_err,
                crate::Error::Core(finstack_quant_core::Error::Input(
                    finstack_quant_core::InputError::ConversionOverflow
                ))
            ),
            "expected ConversionOverflow, got {unhedged_err:?}"
        );

        let mut unhedged_parent = Book::new("ROOT", None);
        unhedged_parent.add_child(BookId::from("OVERFLOW_CHILD"));
        unhedged_parent.add_child(BookId::from("OFFSET_CHILD"));
        let mut overflow_child = Book::new("OVERFLOW_CHILD", None).with_parent("ROOT");
        overflow_child.add_position("P_POS".into());
        overflow_child.add_position("P_CENT".into());
        let mut offset_child = Book::new("OFFSET_CHILD", None).with_parent("ROOT");
        offset_child.add_position("P_NEG".into());
        let child_overflow_err = aggregate_by_book(
            &offsetting_valuation,
            &IndexMap::from([
                (BookId::from("ROOT"), unhedged_parent),
                (BookId::from("OVERFLOW_CHILD"), overflow_child),
                (BookId::from("OFFSET_CHILD"), offset_child),
            ]),
            Currency::USD,
        )
        .expect_err("unrepresentable child subtotal must overflow");
        assert!(
            matches!(
                child_overflow_err,
                crate::Error::Core(finstack_quant_core::Error::Input(
                    finstack_quant_core::InputError::ConversionOverflow
                ))
            ),
            "expected ConversionOverflow, got {child_overflow_err:?}"
        );

        // Currency mismatch against base_currency fails cleanly.
        let eur_valuation =
            valuation_with_money_positions(&[("P_EUR", Money::from((100_i64, Currency::EUR)))]);
        let mut eur_book = Book::new("ROOT", None);
        eur_book.add_position("P_EUR".into());
        let mismatch_err = aggregate_by_book(
            &eur_valuation,
            &IndexMap::from([(BookId::from("ROOT"), eur_book)]),
            Currency::USD,
        )
        .expect_err("EUR position in USD rollup must fail");
        assert!(
            matches!(
                mismatch_err,
                crate::Error::Core(finstack_quant_core::Error::CurrencyMismatch {
                    expected: Currency::USD,
                    actual: Currency::EUR
                })
            ),
            "expected CurrencyMismatch, got {mismatch_err:?}"
        );
    }
}

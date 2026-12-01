//! Portfolio struct and core operations.
//!
//! A portfolio represents a book of positions held by one or more entities.
//! The module provides helpers for traversing positions, filtering by tags, and
//! validating structural invariants before valuation takes place.

use crate::book::{Book, BookId};
use crate::dependencies::DependencyIndex;
use crate::error::{Error, Result};
use crate::position::Position;
use crate::types::{Entity, EntityId, PositionId};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_EVALUATION_STATE_ID: AtomicU64 = AtomicU64::new(1);

fn next_evaluation_state_id() -> u64 {
    NEXT_EVALUATION_STATE_ID.fetch_add(1, Ordering::Relaxed)
}

/// A portfolio of positions across multiple entities.
///
/// The portfolio holds a flat list of positions, each referencing an entity
/// and instrument. Positions can be grouped and aggregated by entity or by
/// arbitrary attributes (tags). Optional book hierarchy provides multi-level
/// organizational structure.
#[derive(Clone, Debug)]
pub struct Portfolio {
    /// Unique identifier for this portfolio
    pub id: String,

    /// Human-readable name
    pub name: Option<String>,

    /// Base currency for aggregation
    pub base_currency: Currency,

    /// Valuation date
    pub as_of: Date,

    /// Entities that own positions
    pub entities: IndexMap<EntityId, Entity>,

    /// Flat list of positions (not serialized directly due to Instrument trait).
    ///
    /// Instruments behind `Arc` must be immutable after construction. The
    /// portfolio assumes no interior mutability: concurrent reads are safe, but
    /// mutating an instrument after adding it to a portfolio is undefined at
    /// the application level.
    pub(crate) positions: Vec<Position>,

    /// Index mapping position ID → index in `positions` for O(1) lookup.
    ///
    /// Rebuilt automatically via [`rebuild_index`] when constructing a portfolio
    /// through the builder or `from_spec`.
    pub(crate) position_index: FxHashMap<PositionId, usize>,

    /// Inverted index mapping market factor keys to affected position indices.
    ///
    /// Rebuilt together with `position_index` via [`rebuild_index`].
    /// Enables selective repricing when only a subset of market data changes.
    pub(crate) dependency_index: DependencyIndex,

    /// Optional hierarchical book organization
    pub books: IndexMap<BookId, Book>,

    /// Portfolio-level tags
    pub tags: IndexMap<String, String>,

    /// Additional metadata
    pub meta: IndexMap<String, serde_json::Value>,

    /// Process-unique identity for the portfolio's position/instrument state.
    ///
    /// This is intentionally request-local and non-serialized. Selective
    /// valuation uses it only to prove that a prior result was produced from
    /// the same immutable position state. Clones retain the identity until a
    /// public position mutation assigns a fresh state ID.
    pub(crate) evaluation_state_id: u64,
}

/// Serializable portfolio specification.
///
/// This struct allows portfolios to be serialized and deserialized by storing
/// positions as `PositionSpec` rather than `Position` (which contains non-serializable
/// `Arc<dyn Instrument>`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PortfolioSpec {
    /// Portfolio identifier
    pub id: String,
    /// Human-readable name
    pub name: Option<String>,
    /// Base currency for aggregation
    pub base_currency: Currency,
    /// Valuation date
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub as_of: Date,
    /// Entities that own positions
    pub entities: IndexMap<EntityId, Entity>,
    /// Positions as serializable specs
    pub positions: Vec<crate::position::PositionSpec>,
    /// Optional hierarchical book organization
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub books: IndexMap<BookId, Book>,
    /// Portfolio-level tags
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub tags: IndexMap<String, String>,
    /// Additional metadata
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub meta: IndexMap<String, serde_json::Value>,
}

impl Portfolio {
    /// Create a [`crate::PortfolioBuilder`] for constructing a portfolio.
    ///
    /// This is the single canonical entry point for portfolio construction.
    /// The builder validates invariants on [`crate::PortfolioBuilder::build`].
    ///
    /// # Arguments
    ///
    /// * `id` - Stable string identifier used for lookup and serialization of this object
    #[must_use]
    pub fn builder(id: impl Into<String>) -> crate::PortfolioBuilder {
        crate::PortfolioBuilder::new(id)
    }

    /// Copy the portfolio into a builder with its holdings and metadata.
    #[must_use]
    pub fn to_builder(&self) -> crate::PortfolioBuilder {
        crate::PortfolioBuilder::from_portfolio(self)
    }

    /// Make a copy of this portfolio with one additional position.
    ///
    /// # Arguments
    /// * `position` - Validated holding. Its ID must be unique and its
    ///   entity and book must belong to the portfolio, if provided.
    ///
    /// # Errors
    /// Returns an error on duplicate IDs or unknown entities or books.
    pub fn with_position(&self, position: Position) -> Result<Self> {
        self.to_builder().position(position).build()
    }

    /// Rebuild both derived caches: the position-ID lookup and the
    /// market-factor dependency index.
    ///
    /// Call this after mutating `positions` directly to keep the O(1) lookup
    /// and the selective-repricing index valid.
    pub(crate) fn rebuild_index(&mut self) {
        self.position_index = self
            .positions
            .iter()
            .enumerate()
            .map(|(i, p)| (p.position_id.clone(), i))
            .collect();
        self.dependency_index = DependencyIndex::build(&self.positions);
        self.evaluation_state_id = next_evaluation_state_id();
    }

    /// Borrow all positions as an immutable slice.
    ///
    /// # Returns
    ///
    /// All stored positions in insertion order.
    pub fn positions(&self) -> &[Position] {
        &self.positions
    }

    /// Iterate over entity identifiers in registration order.
    pub fn get_entity_ids(&self) -> impl ExactSizeIterator<Item = &EntityId> {
        self.entities.keys()
    }

    /// Iterate over position identifiers in position insertion order.
    pub fn get_position_ids(&self) -> impl ExactSizeIterator<Item = &PositionId> {
        self.positions()
            .iter()
            .map(|position| &position.position_id)
    }

    /// Append a position and incrementally update derived indices.
    ///
    /// This is O(k) where k is the number of market dependencies for the
    /// position, rather than O(N) for a full rebuild.
    ///
    /// # Arguments
    ///
    /// * `position` - Position to append to the portfolio.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] if a position with the same
    /// `position_id` is already present, or the position names an unknown book.
    /// A successful append also updates the book's position membership.
    /// Silently appending a duplicate would leave a
    /// duplicate row in the internal `positions` vector that all
    /// iteration-based aggregators would double-count, while the
    /// `position_index` map and [`Self::get_position`] would only see the
    /// new row.
    pub fn add_position(&mut self, position: Position) -> Result<()> {
        if self.position_index.contains_key(&position.position_id) {
            return Err(Error::invalid_input(format!(
                "Duplicate position ID: {}",
                position.position_id
            )));
        }
        if let Some(book_id) = &position.book_id {
            let book = self.books.get_mut(book_id).ok_or_else(|| {
                Error::invalid_input(format!(
                    "Position '{}' references non-existent book '{}'",
                    position.position_id, book_id
                ))
            })?;
            book.add_position(position.position_id.clone());
        }
        let idx = self.positions.len();
        self.position_index
            .insert(position.position_id.clone(), idx);
        self.dependency_index.add_position(idx, &position);
        self.positions.push(position);
        self.evaluation_state_id = next_evaluation_state_id();
        Ok(())
    }

    /// Replace all positions and refresh derived indices.
    ///
    /// # Arguments
    ///
    /// * `positions` - Complete replacement position vector.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] if the replacement vector contains
    /// duplicate position IDs or references an unknown book. Book memberships
    /// are rebuilt from the replacement positions. The portfolio is left unchanged on error.
    pub fn set_positions(&mut self, positions: Vec<Position>) -> Result<()> {
        check_position_ids_and_books(&positions, &self.books)?;
        for book in self.books.values_mut() {
            book.position_ids.clear();
        }
        for position in &positions {
            if let Some(book_id) = &position.book_id
                && let Some(book) = self.books.get_mut(book_id)
            {
                book.position_ids.push(position.position_id.clone());
            }
        }
        self.positions = positions;
        self.rebuild_index();
        Ok(())
    }

    /// Get a position by identifier (O(1) via index).
    ///
    /// # Arguments
    ///
    /// * `position_id` - Identifier of the position to locate.
    ///
    /// # Returns
    ///
    /// The matching position, if present.
    pub fn get_position(&self, position_id: &str) -> Option<&Position> {
        self.position_index
            .get(position_id)
            .and_then(|&idx| self.positions.get(idx))
    }

    /// Read-only access to the dependency index for inspection and testing.
    ///
    /// # Returns
    ///
    /// Borrowed dependency index rebuilt alongside the position lookup cache.
    pub fn dependency_index(&self) -> &DependencyIndex {
        &self.dependency_index
    }

    /// Validate the portfolio structure.
    ///
    /// Checks that:
    /// - All position IDs are unique
    /// - All positions reference valid entities
    /// - Dummy entity exists if needed
    /// - Position book references point to existing books
    /// - Book position references point to existing positions
    /// - Book memberships and parent/child references agree in both directions
    /// - Each position and child book has at most one membership
    /// - Book hierarchy contains no cycles and stays within resource limits
    ///
    /// # Returns
    ///
    /// `Ok(())` when all portfolio invariants hold.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidInput`] when duplicate position IDs are found,
    /// [`Error::UnknownEntity`] when a position references an entity
    /// that is not present in [`Portfolio::entities`], or when a cycle is detected
    /// in the book hierarchy.
    pub fn validate(&self) -> Result<()> {
        for position in &self.positions {
            if !self.entities.contains_key(&position.entity_id) {
                return Err(Error::UnknownEntity {
                    position_id: position.position_id.clone(),
                    entity_id: position.entity_id.clone(),
                });
            }
        }
        // Book references are checked before hierarchy traversal so missing
        // books or positions fail directly instead of being treated as empty groups.
        let seen_ids = check_position_ids_and_books(&self.positions, &self.books)?;
        let mut first_issue = None;
        let memberships = crate::book::validate_books(&self.books, &seen_ids, |issue| {
            if first_issue.is_none() {
                first_issue = Some(issue.message);
            }
        });
        if let Some(message) = first_issue {
            return Err(Error::invalid_input(message));
        }
        for position in &self.positions {
            let membership = memberships.get(&position.position_id).copied();
            if membership != position.book_id.as_ref() {
                return Err(Error::invalid_input(format!(
                    "Position '{}' book_id {:?} disagrees with book membership {:?}",
                    position.position_id, position.book_id, membership
                )));
            }
        }
        Ok(())
    }

    /// Convert this portfolio to a serializable specification.
    ///
    /// Converts all positions to `PositionSpec` by extracting their instrument
    /// JSON representations. Positions whose instruments don't support serialization
    /// will have `instrument_spec: None` and cannot be fully reconstructed.
    ///
    /// # Returns
    ///
    /// A `PortfolioSpec` that can be serialized to JSON.
    pub fn to_spec(&self) -> PortfolioSpec {
        PortfolioSpec {
            id: self.id.clone(),
            name: self.name.clone(),
            base_currency: self.base_currency,
            as_of: self.as_of,
            entities: self.entities.clone(),
            positions: self.positions.iter().map(|p| p.to_spec()).collect(),
            books: self.books.clone(),
            tags: self.tags.clone(),
            meta: self.meta.clone(),
        }
    }

    /// Reconstruct a Portfolio from a specification.
    ///
    /// # Arguments
    ///
    /// * `spec` - The portfolio specification to reconstruct
    ///
    /// # Returns
    ///
    /// Rebuilt runtime portfolio with caches refreshed and validation applied.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] if:
    /// - Any position specification cannot be converted to a position
    /// - Portfolio validation fails (duplicate IDs, unknown entities)
    pub fn from_spec(spec: PortfolioSpec) -> Result<Self> {
        let positions: Result<Vec<_>> = spec
            .positions
            .into_iter()
            .map(crate::position::Position::from_spec)
            .collect();

        let positions = positions?;

        let mut portfolio = Self {
            id: spec.id,
            name: spec.name,
            base_currency: spec.base_currency,
            as_of: spec.as_of,
            entities: spec.entities,
            positions,
            position_index: FxHashMap::default(),
            dependency_index: DependencyIndex::default(),
            evaluation_state_id: 0,
            books: spec.books,
            tags: spec.tags,
            meta: spec.meta,
        };

        portfolio.rebuild_index();

        portfolio.validate()?;

        Ok(portfolio)
    }
}

/// Reject duplicate position IDs and positions that name an unknown book.
///
/// Returns the set of position IDs for the book-membership checks that follow.
fn check_position_ids_and_books<'a>(
    positions: &'a [Position],
    books: &IndexMap<BookId, Book>,
) -> Result<finstack_quant_core::FxHashSet<&'a PositionId>> {
    let mut seen_ids = finstack_quant_core::FxHashSet::default();
    for position in positions {
        if !seen_ids.insert(&position.position_id) {
            return Err(Error::invalid_input(format!(
                "Duplicate position ID: {}",
                position.position_id
            )));
        }
        if let Some(book_id) = &position.book_id
            && !books.contains_key(book_id)
        {
            return Err(Error::invalid_input(format!(
                "Position '{}' references non-existent book '{}'",
                position.position_id, book_id
            )));
        }
    }
    Ok(seen_ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::book::Book;
    use crate::position::{Position, PositionUnit};
    use crate::types::{Entity, PositionId};
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations::instruments::rates::deposit::Deposit;
    use std::sync::Arc;
    use time::macros::date;

    fn test_position_with_book(book_id: &str) -> Position {
        let as_of = date!(2024 - 01 - 01);
        let dep = Deposit::builder()
            .id("DEP_BOOK_TEST".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .start_date(as_of)
            .maturity(date!(2024 - 02 - 01))
            .day_count(finstack_quant_core::dates::DayCount::Act360)
            .discount_curve_id("USD".into())
            .fixed_rate_opt(Some(
                rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
            ))
            .build()
            .expect("test instrument should build");
        Position::new(
            "POS_BOOK_TEST",
            "ACME",
            "DEP_BOOK_TEST",
            Arc::new(dep),
            1.0,
            PositionUnit::Units,
        )
        .expect("test position should build")
        .with_book(book_id)
    }

    #[test]
    fn test_portfolio_creation() {
        let portfolio = Portfolio::builder("FUND_A")
            .base_currency(Currency::USD)
            .as_of(date!(2024 - 01 - 01))
            .build()
            .expect("test should succeed");

        assert_eq!(portfolio.id, "FUND_A");
        assert_eq!(portfolio.base_currency, Currency::USD);
        assert_eq!(portfolio.as_of, date!(2024 - 01 - 01));
        assert!(portfolio.entities.is_empty());
        assert!(portfolio.positions.is_empty());
    }

    #[test]
    fn test_portfolio_validation() {
        let portfolio = Portfolio::builder("FUND_A")
            .base_currency(Currency::USD)
            .as_of(date!(2024 - 01 - 01))
            .entity(Entity::new("ACME"))
            .build()
            .expect("test should succeed");

        assert!(portfolio.validate().is_ok());
    }

    #[test]
    fn minor3_validate_rejects_position_book_reference_to_missing_book() {
        let portfolio = Portfolio::builder("FUND_A")
            .base_currency(Currency::USD)
            .as_of(date!(2024 - 01 - 01))
            .entity(Entity::new("ACME"))
            .position(test_position_with_book("MISSING_BOOK"))
            .build()
            .expect_err("minor 3: missing position book reference must fail validation");

        assert!(
            portfolio.to_string().contains("non-existent book"),
            "minor 3: unexpected validation error: {portfolio}"
        );
    }

    #[test]
    fn minor3_validate_rejects_book_reference_to_missing_position() {
        let mut book = Book::new("BOOK_A", Some("Book A".to_string()));
        book.add_position(PositionId::new("MISSING_POSITION"));
        let portfolio = Portfolio::builder("FUND_A")
            .base_currency(Currency::USD)
            .as_of(date!(2024 - 01 - 01))
            .book(book)
            .build()
            .expect_err("minor 3: missing book position reference must fail validation");

        assert!(
            portfolio.to_string().contains("non-existent position"),
            "minor 3: unexpected validation error: {portfolio}"
        );
    }
    fn book_portfolio() -> Portfolio {
        Portfolio::builder("BOOK_TEST")
            .base_currency(Currency::USD)
            .as_of(date!(2024 - 01 - 01))
            .entity(Entity::new("ACME"))
            .book(Book::new("ROOT", None))
            .book(Book::new("CHILD", None).with_parent("ROOT"))
            .position(test_position_with_book("CHILD"))
            .build()
            .expect("valid book portfolio")
    }

    #[test]
    fn with_book_and_position_mutations_keep_reciprocal_memberships() {
        let mut portfolio = book_portfolio();
        let valuation = crate::valuation::value_portfolio(
            &portfolio,
            &crate::test_utils::build_test_market(),
            &finstack_quant_core::config::FinstackConfig::default(),
            &crate::valuation::PortfolioValuationOptions {
                strict_risk: true,
                metrics: crate::valuation::RequestedMetrics::Only(Vec::new()),
            },
        )
        .expect("price the constructed book");
        let totals = crate::grouping::aggregate_by_book(
            &valuation,
            &portfolio.books,
            portfolio.base_currency,
        )
        .expect("roll up the constructed book");
        assert!(valuation.total_base_currency.amount() > 0.0);
        assert_eq!(totals["ROOT"], valuation.total_base_currency);
        assert_eq!(totals["CHILD"], valuation.total_base_currency);
        assert_eq!(
            portfolio.books["CHILD"].position_ids,
            vec![PositionId::new("POS_BOOK_TEST")]
        );
        let mut extra = test_position_with_book("ROOT");
        extra.position_id = PositionId::new("EXTRA");
        portfolio
            .add_position(extra.clone())
            .expect("append position");
        assert_eq!(
            portfolio.books["ROOT"].position_ids,
            vec![PositionId::new("EXTRA")]
        );
        portfolio.validate().expect("consistent append");
        portfolio
            .set_positions(vec![extra])
            .expect("replace positions");
        assert!(portfolio.books["CHILD"].position_ids.is_empty());
        portfolio.validate().expect("consistent replacement");
        let snapshot = portfolio.to_spec();
        assert!(
            portfolio
                .set_positions(vec![test_position_with_book("MISSING")])
                .is_err()
        );
        assert_eq!(
            portfolio.to_spec().positions.len(),
            snapshot.positions.len()
        );
        portfolio
            .validate()
            .expect("failed replacement leaves valid state");
    }

    #[test]
    fn native_books_reject_duplicate_membership_and_dangling_parent() {
        let mut portfolio = book_portfolio();
        portfolio
            .books
            .get_mut("ROOT")
            .expect("root")
            .position_ids
            .push(PositionId::new("POS_BOOK_TEST"));
        assert!(
            portfolio
                .validate()
                .expect_err("duplicate membership")
                .to_string()
                .contains("more than once")
        );
        let mut portfolio = book_portfolio();
        portfolio
            .books
            .get_mut("ROOT")
            .expect("root")
            .child_book_ids
            .clear();
        portfolio.books.get_mut("CHILD").expect("child").parent_id = Some("MISSING".into());
        assert!(
            portfolio
                .validate()
                .expect_err("dangling parent")
                .to_string()
                .contains("missing parent")
        );
    }

    #[test]
    fn native_books_reject_nonreciprocal_memberships_and_parent_edges() {
        let mut portfolio = book_portfolio();
        portfolio
            .books
            .get_mut("CHILD")
            .expect("child")
            .position_ids
            .clear();
        assert!(
            portfolio
                .validate()
                .expect_err("missing reciprocal membership")
                .to_string()
                .contains("disagrees")
        );
        let mut portfolio = book_portfolio();
        portfolio
            .books
            .get_mut("ROOT")
            .expect("root")
            .child_book_ids
            .clear();
        assert!(
            portfolio
                .validate()
                .expect_err("missing reciprocal child")
                .to_string()
                .contains("does not list")
        );
    }
}

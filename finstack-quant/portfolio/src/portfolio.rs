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
    entities: IndexMap<EntityId, Entity>,

    /// Flat list of positions (not serialized directly due to Instrument trait).
    ///
    /// Instruments behind `Arc` must be immutable after construction. The
    /// portfolio assumes no interior mutability: concurrent reads are safe, but
    /// mutating an instrument after adding it to a portfolio is undefined at
    /// the application level.
    positions: Vec<Position>,

    /// Index mapping position ID → index in `positions` for O(1) lookup.
    ///
    /// Rebuilt automatically via [`Portfolio::rebuild_index`] when constructing a portfolio
    /// through the builder or `from_spec`.
    pub(crate) position_index: FxHashMap<PositionId, usize>,

    /// Inverted index mapping market factor keys to affected position indices.
    ///
    /// Rebuilt together with `position_index` via [`Portfolio::rebuild_index`].
    /// Enables selective repricing when only a subset of market data changes.
    pub(crate) dependency_index: DependencyIndex,

    /// Optional hierarchical book organization
    books: IndexMap<BookId, Book>,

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
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PortfolioSpec {
    /// Portfolio identifier
    pub id: String,
    /// Human-readable name
    pub name: Option<String>,
    /// Base currency for aggregation
    pub base_currency: Currency,
    /// Valuation date
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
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

/// Validated parts passed to [`Portfolio::from_parts`] and
/// [`Portfolio::from_parts_with_dependency_index`].
pub(crate) struct PortfolioParts {
    pub(crate) id: String,
    pub(crate) name: Option<String>,
    pub(crate) base_currency: Currency,
    pub(crate) as_of: Date,
    pub(crate) entities: IndexMap<EntityId, Entity>,
    pub(crate) positions: Vec<Position>,
    pub(crate) books: IndexMap<BookId, Book>,
    pub(crate) tags: IndexMap<String, String>,
    pub(crate) meta: IndexMap<String, serde_json::Value>,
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
        let dependency_index = DependencyIndex::build(&self.positions);
        self.install_indices(dependency_index);
    }

    /// Populate `position_index`, install a pre-built `dependency_index`, and
    /// assign a fresh `evaluation_state_id`.
    pub(crate) fn install_indices(&mut self, dependency_index: DependencyIndex) {
        debug_assert_eq!(
            dependency_index.indexed_position_count(),
            self.positions.len(),
            "pre-built DependencyIndex position count must match portfolio.positions.len()"
        );
        self.position_index = self
            .positions
            .iter()
            .enumerate()
            .map(|(i, p)| (p.position_id.clone(), i))
            .collect();
        self.dependency_index = dependency_index;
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

    /// Borrow all registered entities keyed by entity identifier.
    ///
    /// # Returns
    ///
    /// Registered entities in insertion order.
    pub fn entities(&self) -> &IndexMap<EntityId, Entity> {
        &self.entities
    }

    /// Borrow all registered books keyed by book identifier.
    ///
    /// # Returns
    ///
    /// Registered books in insertion order.
    pub fn books(&self) -> &IndexMap<BookId, Book> {
        &self.books
    }

    /// Look up a registered entity by identifier.
    ///
    /// # Arguments
    ///
    /// * `entity_id` - Exact entity identifier to locate.
    ///
    /// # Returns
    ///
    /// The matching entity, if present.
    pub fn get_entity(&self, entity_id: &str) -> Option<&Entity> {
        self.entities.get(entity_id)
    }

    /// Look up a registered book by identifier.
    ///
    /// # Arguments
    ///
    /// * `book_id` - Exact book identifier to locate.
    ///
    /// # Returns
    ///
    /// The matching book, if present.
    pub fn get_book(&self, book_id: &str) -> Option<&Book> {
        self.books.get(book_id)
    }

    /// Insert or replace an entity keyed by its embedded [`Entity::id`].
    ///
    /// # Arguments
    ///
    /// * `entity` - Entity metadata record to store under `entity.id`.
    pub fn add_entity(&mut self, entity: Entity) {
        self.entities.insert(entity.id.clone(), entity);
    }

    /// Return the entity registered under `entity_id`, creating a default
    /// [`Entity`] if it is not yet present.
    ///
    /// # Arguments
    ///
    /// * `entity_id` - Identifier of the entity to look up or insert.
    ///
    /// # Returns
    ///
    /// Immutable reference to the stored or newly created entity.
    pub fn ensure_entity(&mut self, entity_id: EntityId) -> &Entity {
        self.entities
            .entry(entity_id.clone())
            .or_insert_with(|| Entity::new(entity_id))
    }

    /// Construct a portfolio from validated parts and rebuild derived indices.
    pub(crate) fn from_parts(parts: PortfolioParts) -> Self {
        let mut portfolio = Self {
            id: parts.id,
            name: parts.name,
            base_currency: parts.base_currency,
            as_of: parts.as_of,
            entities: parts.entities,
            positions: parts.positions,
            position_index: FxHashMap::default(),
            dependency_index: DependencyIndex::default(),
            books: parts.books,
            tags: parts.tags,
            meta: parts.meta,
            evaluation_state_id: 0,
        };
        portfolio.rebuild_index();
        portfolio
    }

    /// Construct a portfolio from parts with a pre-built [`DependencyIndex`].
    pub(crate) fn from_parts_with_dependency_index(
        parts: PortfolioParts,
        dependency_index: DependencyIndex,
    ) -> Self {
        let mut portfolio = Self {
            id: parts.id,
            name: parts.name,
            base_currency: parts.base_currency,
            as_of: parts.as_of,
            entities: parts.entities,
            positions: parts.positions,
            position_index: FxHashMap::default(),
            dependency_index: DependencyIndex::default(),
            books: parts.books,
            tags: parts.tags,
            meta: parts.meta,
            evaluation_state_id: 0,
        };
        portfolio.install_indices(dependency_index);
        portfolio
    }

    /// Replace every position's instrument in order and refresh derived indices.
    pub(crate) fn replace_instruments(
        &mut self,
        instruments: Vec<Box<dyn finstack_quant_valuations::instruments::Instrument>>,
    ) -> Result<()> {
        let position_count = self.positions.len();
        let instrument_count = instruments.len();
        if position_count != instrument_count {
            return Err(Error::scenario(
                finstack_quant_core::ErrorKind::Validation,
                format!(
                    "scenario engine returned {instrument_count} instruments for {position_count} portfolio positions"
                ),
            ));
        }
        for (position, modified_inst) in self.positions.iter_mut().zip(instruments) {
            position.instrument = std::sync::Arc::from(modified_inst);
        }
        self.rebuild_index();
        Ok(())
    }

    /// Mutable access to `books` for unit tests constructing invalid states.
    #[cfg(test)]
    pub(crate) fn books_mut(&mut self) -> &mut IndexMap<BookId, Book> {
        &mut self.books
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
    /// Returns [`Error::UnknownEntity`] if `position.entity_id` is not present in
    /// [`Portfolio::entities`], or [`Error::InvalidInput`] if a position with the
    /// same `position_id` is already present, the quantity is invalid,
    /// `position.instrument_id` disagrees with `position.instrument.id()`, or the
    /// position names an unknown book. A successful append also updates the book's
    /// position membership. The portfolio is left unchanged on error.
    pub fn add_position(&mut self, position: Position) -> Result<()> {
        if self.position_index.contains_key(&position.position_id) {
            return Err(Error::invalid_input(format!(
                "Duplicate position ID: {}",
                position.position_id
            )));
        }
        validate_position_for_portfolio(&position, &self.entities, &self.books)?;
        if let Some(book_id) = &position.book_id
            && let Some(book) = self.books.get_mut(book_id)
        {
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
    /// Returns [`Error::UnknownEntity`] if any position references an entity not
    /// in [`Portfolio::entities`], or [`Error::InvalidInput`] if the replacement
    /// vector contains duplicate position IDs, invalid quantities, mismatched
    /// instrument IDs, or unknown book references. Book memberships are rebuilt
    /// from the replacement positions. The portfolio is left unchanged on error.
    pub fn set_positions(&mut self, positions: Vec<Position>) -> Result<()> {
        check_positions_for_portfolio(&positions, &self.entities, &self.books)?;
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
    /// - Entity map keys match embedded [`Entity::id`] values
    /// - All position IDs are unique
    /// - All positions reference valid entities
    /// - All position quantities are finite and within unit bounds
    /// - All position `instrument_id` values match `position.instrument.id()`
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
    /// Returns [`Error::UnknownEntity`] when a position references an entity
    /// that is not present in [`Portfolio::entities`], or [`Error::InvalidInput`]
    /// when entity map keys disagree, duplicate position IDs are found,
    /// position quantities or instrument IDs are invalid, or book hierarchy
    /// invariants fail.
    pub fn validate(&self) -> Result<()> {
        for (entity_id, entity) in &self.entities {
            if entity_id != &entity.id {
                return Err(Error::invalid_input(format!(
                    "Entity map key '{entity_id}' does not match embedded id '{}'",
                    entity.id
                )));
            }
        }
        // Position and book references are checked before hierarchy traversal so
        // missing books, invalid holdings, or missing positions fail directly.
        let seen_ids = check_positions_for_portfolio(&self.positions, &self.entities, &self.books)?;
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

/// Validate one position against a portfolio's entity and book maps.
fn validate_position_for_portfolio(
    position: &Position,
    entities: &IndexMap<EntityId, Entity>,
    books: &IndexMap<BookId, Book>,
) -> Result<()> {
    if !entities.contains_key(&position.entity_id) {
        return Err(Error::UnknownEntity {
            position_id: position.position_id.clone(),
            entity_id: position.entity_id.clone(),
        });
    }
    crate::position::validate_position_quantity(position.quantity, position.unit).map_err(
        |err| match err {
            Error::InvalidInput(message) => {
                Error::invalid_input(format!("{message} (position_id: {})", position.position_id))
            }
            other => other,
        },
    )?;
    if position.instrument_id != position.instrument.id() {
        return Err(Error::invalid_input(format!(
            "Position '{}' instrument_id '{}' does not match instrument id '{}'",
            position.position_id,
            position.instrument_id,
            position.instrument.id()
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
    Ok(())
}

/// Reject unknown entities, duplicate position IDs, invalid quantities,
/// mismatched instrument IDs, and positions that name an unknown book.
///
/// Returns the set of position IDs for the book-membership checks that follow.
fn check_positions_for_portfolio<'a>(
    positions: &'a [Position],
    entities: &IndexMap<EntityId, Entity>,
    books: &IndexMap<BookId, Book>,
) -> Result<finstack_quant_core::FxHashSet<&'a PositionId>> {
    let mut seen_ids = finstack_quant_core::FxHashSet::default();
    for position in positions {
        if !entities.contains_key(&position.entity_id) {
            return Err(Error::UnknownEntity {
                position_id: position.position_id.clone(),
                entity_id: position.entity_id.clone(),
            });
        }
        if !seen_ids.insert(&position.position_id) {
            return Err(Error::invalid_input(format!(
                "Duplicate position ID: {}",
                position.position_id
            )));
        }
        validate_position_for_portfolio(position, entities, books)?;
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
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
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
            &crate::test_utils::market_with_usd(),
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
        // USD 1m, 31 Act/360 days at 4.5%, unit discount factor.
        assert_eq!(valuation.total_base_currency.amount(), 1_003_875.);
        assert_eq!(totals["ROOT"].amount(), 1_003_875.);
        assert_eq!(totals["CHILD"].amount(), 1_003_875.);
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

    #[test]
    fn validate_checks_quantity_entity_id_and_instrument_id() {
        for bad_quantity in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut portfolio = book_portfolio();
            portfolio.positions[0].quantity = bad_quantity;
            let err = portfolio
                .validate()
                .expect_err("non-finite quantity must fail validation");
            assert!(
                matches!(&err, Error::InvalidInput(msg) if msg.contains("finite")),
                "unexpected error for {bad_quantity}: {err:?}"
            );
        }

        for bad_pct in [100.01, -100.01] {
            let mut portfolio = book_portfolio();
            portfolio.positions[0].unit = PositionUnit::Percentage;
            portfolio.positions[0].quantity = bad_pct;
            let err = portfolio
                .validate()
                .expect_err("out-of-range percentage must fail validation");
            assert!(
                matches!(&err, Error::InvalidInput(msg) if msg.contains("Percentage quantity")),
                "unexpected error for {bad_pct}: {err:?}"
            );
        }

        for boundary_pct in [-100.0, 100.0] {
            let mut portfolio = book_portfolio();
            portfolio.positions[0].unit = PositionUnit::Percentage;
            portfolio.positions[0].quantity = boundary_pct;
            portfolio
                .validate()
                .expect("boundary percentage must pass validation");
        }

        let mut bad_entity_key = book_portfolio();
        bad_entity_key
            .entities
            .insert(EntityId::new("WRONG_KEY"), Entity::new("ACTUAL_ID"));
        let entity_err = bad_entity_key
            .validate()
            .expect_err("entity map key mismatch must fail validation");
        assert!(
            matches!(&entity_err, Error::InvalidInput(msg) if msg.contains("WRONG_KEY") && msg.contains("ACTUAL_ID")),
            "unexpected error: {entity_err:?}"
        );

        let mut mismatched_pos = test_position_with_book("CHILD");
        mismatched_pos.instrument_id = "WRONG_INST_ID".to_string();
        let inst_err = Portfolio::builder("MISMATCH")
            .base_currency(Currency::USD)
            .as_of(date!(2024 - 01 - 01))
            .entity(Entity::new("ACME"))
            .book(Book::new("CHILD", None))
            .position(mismatched_pos)
            .build()
            .expect_err("instrument_id mismatch must fail build/validate");
        assert!(
            matches!(&inst_err, Error::InvalidInput(msg) if msg.contains("WRONG_INST_ID") && msg.contains("DEP_BOOK_TEST")),
            "unexpected error: {inst_err:?}"
        );
    }

    #[test]
    fn add_position_and_set_positions_enforce_invariants_atomically() {
        let mut portfolio = Portfolio::builder("ATOMIC")
            .base_currency(Currency::USD)
            .as_of(date!(2024 - 01 - 01))
            .entity(Entity::new("ACME"))
            .book(Book::new("ROOT", None))
            .build()
            .expect("empty portfolio");

        let mut unknown_entity = test_position_with_book("ROOT");
        unknown_entity.entity_id = EntityId::new("GHOST");
        let err = portfolio
            .add_position(unknown_entity.clone())
            .expect_err("unknown entity must fail add_position");
        assert!(matches!(err, Error::UnknownEntity { .. }), "got {err:?}");
        assert!(portfolio.positions().is_empty());
        assert!(portfolio.books["ROOT"].position_ids.is_empty());

        let mut mismatched_inst = test_position_with_book("ROOT");
        mismatched_inst.instrument_id = "OTHER".to_string();
        let err = portfolio
            .add_position(mismatched_inst.clone())
            .expect_err("mismatched instrument_id must fail add_position");
        assert!(matches!(err, Error::InvalidInput(_)), "got {err:?}");
        assert!(portfolio.positions().is_empty());
        assert!(portfolio.books["ROOT"].position_ids.is_empty());

        let mut invalid_qty = test_position_with_book("ROOT");
        invalid_qty.unit = PositionUnit::Percentage;
        invalid_qty.quantity = 150.0;
        let err = portfolio
            .add_position(invalid_qty.clone())
            .expect_err("out-of-range quantity must fail add_position");
        assert!(matches!(err, Error::InvalidInput(_)), "got {err:?}");
        assert!(portfolio.positions().is_empty());
        assert!(portfolio.books["ROOT"].position_ids.is_empty());

        // Seed one valid position, then verify set_positions leaves it intact on every failure.
        let valid = test_position_with_book("ROOT");
        portfolio.add_position(valid.clone()).expect("valid add");

        assert!(matches!(
            portfolio.set_positions(vec![unknown_entity]),
            Err(Error::UnknownEntity { .. })
        ));
        assert!(matches!(
            portfolio.set_positions(vec![mismatched_inst]),
            Err(Error::InvalidInput(_))
        ));
        assert!(matches!(
            portfolio.set_positions(vec![invalid_qty]),
            Err(Error::InvalidInput(_))
        ));

        assert_eq!(portfolio.positions().len(), 1);
        assert_eq!(portfolio.positions()[0], valid);
        assert_eq!(
            portfolio.books["ROOT"].position_ids,
            vec![PositionId::new("POS_BOOK_TEST")]
        );
        portfolio.validate().expect("portfolio remains valid");
    }
}

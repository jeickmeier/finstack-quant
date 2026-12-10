//! JSON import/export for financial instruments.
//!
//! This module provides a tagged union for all instrument types and helpers
//! for loading instruments from JSON files with strict validation.

use super::commodity::commodity_asian_option::CommodityAsianOption;
use super::commodity::commodity_forward::CommodityForward;
use super::commodity::commodity_future::CommodityFuture;
use super::commodity::commodity_future_option::CommodityFutureOption;
use super::commodity::commodity_spot_option::CommoditySpotOption;
use super::commodity::commodity_spread_option::CommoditySpreadOption;
use super::commodity::commodity_swap::CommoditySwap;
use super::commodity::commodity_swaption::CommoditySwaption;
use super::composite::CompositeInstrument;
use super::credit_derivatives::cds::CreditDefaultSwap;
use super::credit_derivatives::cds_index::CdsIndex;
use super::credit_derivatives::cds_option::CdsOption;
use super::credit_derivatives::cds_tranche::CdsTranche;
use super::equity::autocallable::Autocallable;
use super::equity::cliquet_option::CliquetOption;
use super::equity::dcf_equity::DiscountedCashFlow;
use super::equity::equity_future::EquityFuture;
use super::equity::equity_future_option::EquityFutureOption;
use super::equity::equity_option::EquityOption;
use super::equity::equity_total_return_future::EquityTotalReturnFuture;
use super::equity::equity_trs::EquityTotalReturnSwap;
use super::equity::private_markets_fund::PrivateMarketsFund;
use super::equity::real_estate::RealEstateAsset;
use super::equity::spot::Equity;
use super::equity::variance_swap::VarianceSwap;
use super::equity::vol_index_future::VolatilityIndexFuture;
use super::equity::vol_index_future_option::VolatilityIndexFutureOption;
use super::exotics::asian_option::AsianOption;
use super::exotics::barrier_option::BarrierOption;
use super::exotics::basket::Basket;
use super::exotics::callable_range_accrual::CallableRangeAccrual;
use super::exotics::lookback_option::LookbackOption;
use super::exotics::range_accrual::RangeAccrual;
use super::exotics::snowball::Snowball;
use super::exotics::tarn::Tarn;
use super::fixed_income::asset_backed_facility::AssetBackedFacility;
use super::fixed_income::bond::Bond;
use super::fixed_income::bond_future::BondFuture;
use super::fixed_income::cmo::AgencyCmo;
use super::fixed_income::convertible::ConvertibleBond;
use super::fixed_income::dollar_roll::DollarRoll;
use super::fixed_income::fi_trs::FiIndexTotalReturnSwap;
use super::fixed_income::inflation_linked_bond::InflationLinkedBond;
use super::fixed_income::mbs_passthrough::AgencyMbsPassthrough;
use super::fixed_income::revolving_credit::RevolvingCredit;
use super::fixed_income::structured_credit::{StructuredCredit, StructuredCreditTranche};
use super::fixed_income::tba::AgencyTba;
use super::fixed_income::term_loan::TermLoan;
use super::fx::fx_barrier_option::FxBarrierOption;
use super::fx::fx_digital_option::FxDigitalOption;
use super::fx::fx_forward::FxForward;
use super::fx::fx_future::FxFuture;
use super::fx::fx_future_option::FxFutureOption;
use super::fx::fx_option::FxOption;
use super::fx::fx_spot::FxSpot;
use super::fx::fx_swap::FxSwap;
use super::fx::fx_touch_option::FxTouchOption;
use super::fx::fx_variance_swap::FxVarianceSwap;
use super::fx::ndf::Ndf;
use super::fx::quanto_option::QuantoOption;
use super::rates::basis_swap::BasisSwap;
use super::rates::cap_floor::CapFloor;
use super::rates::cms_option::CmsOption;
use super::rates::cms_spread_option::CmsSpreadOption;
use super::rates::cms_swap::CmsSwap;
use super::rates::deposit::Deposit;
use super::rates::fra::ForwardRateAgreement;
use super::rates::inflation_cap_floor::InflationCapFloor;
use super::rates::inflation_swap::{InflationSwap, YoYInflationSwap};
use super::rates::ir_future::InterestRateFuture;
use super::rates::ir_future_option::InterestRateFutureOption;
use super::rates::irs::InterestRateSwap;
use super::rates::repo::Repo;
use super::rates::swaption::{BermudanSwaption, Swaption};
use super::rates::xccy_swap::XccySwap;
use super::*;
use finstack_quant_core::Result;
use finstack_quant_core::contract::{
    ContractError, LoadLimits, ValidationReport, deserialize_json_value, parse_json_value,
};
use serde::{Deserialize, Serialize};

use finstack_quant_valuations_core::instruments::envelope::InstrumentSchema;

/// Versioned envelope for JSON instrument definitions.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct InstrumentEnvelope {
    /// Required v1 instrument contract marker.
    pub schema: InstrumentSchema,
    /// The instrument definition
    pub instrument: InstrumentJson,
}

/// The closed-world instrument registry: one row per persisted `type` tag.
///
/// Row form: `kind: Variant(Type) => "tag" @ "category" = example; "summary";`
/// where `kind` is `plain` (payload stored inline in [`InstrumentJson`]) or
/// `boxed` (stored as `Box<Type>`), and `summary` is the one-sentence
/// description the schema index shows for the tag.
macro_rules! with_instrument_json_registry {
    ($callback:ident $(, $extra:expr_2021 )* $(,)?) => {
        $callback! {
            [$($extra),*]
            plain: Bond(Bond) => "bond" @ "fixed_income" = Bond::example();
                "Fixed- or floating-rate cash bond with a coupon schedule.";
            plain: ConvertibleBond(ConvertibleBond) => "convertible_bond" @ "fixed_income" = ConvertibleBond::example();
                "Corporate bond convertible into a fixed number of shares.";
            plain: InflationLinkedBond(InflationLinkedBond) => "inflation_linked_bond" @ "fixed_income" = InflationLinkedBond::example();
                "Bond whose principal and coupons index to a price level.";
            plain: TermLoan(TermLoan) => "term_loan" @ "fixed_income" = TermLoan::example();
                "Amortising leveraged loan with call protection and covenants.";
            plain: RevolvingCredit(RevolvingCredit) => "revolving_credit" @ "fixed_income" = RevolvingCredit::example();
                "Committed revolver with drawn/undrawn balances and commitment fees.";
            plain: AgencyMbsPassthrough(AgencyMbsPassthrough) => "agency_mbs_passthrough" @ "fixed_income" = AgencyMbsPassthrough::example();
                "Agency mortgage pass-through priced off a prepayment model.";
            plain: AgencyTba(AgencyTba) => "agency_tba" @ "fixed_income" = AgencyTba::example();
                "To-be-announced agency MBS forward trade.";
            plain: AgencyCmo(AgencyCmo) => "agency_cmo" @ "fixed_income" = AgencyCmo::example();
                "Agency CMO tranche carved from a collateral pool.";
            plain: DollarRoll(DollarRoll) => "dollar_roll" @ "fixed_income" = DollarRoll::example();
                "Simultaneous TBA sale and forward repurchase.";
            plain: InterestRateSwap(InterestRateSwap) => "interest_rate_swap" @ "rates" = InterestRateSwap::example();
                "Vanilla fixed-versus-floating interest-rate swap.";
            plain: BasisSwap(BasisSwap) => "basis_swap" @ "rates" = BasisSwap::example();
                "Floating-versus-floating swap between two indices or tenors.";
            plain: XccySwap(XccySwap) => "xccy_swap" @ "rates" = XccySwap::example();
                "Cross-currency swap with notional exchange and a basis spread.";
            plain: InflationSwap(InflationSwap) => "inflation_swap" @ "rates" = InflationSwap::example();
                "Zero-coupon inflation swap on a price index.";
            plain: YoYInflationSwap(YoYInflationSwap) => "yoy_inflation_swap" @ "rates" = YoYInflationSwap::example();
                "Year-on-year inflation swap.";
            plain: InflationCapFloor(InflationCapFloor) => "inflation_cap_floor" @ "rates" = InflationCapFloor::example();
                "Cap or floor on realised inflation.";
            plain: ForwardRateAgreement(ForwardRateAgreement) => "forward_rate_agreement" @ "rates" = ForwardRateAgreement::example();
                "Single-period forward rate agreement.";
            plain: Swaption(Swaption) => "swaption" @ "rates" = Swaption::example();
                "European option to enter an interest-rate swap.";
            plain: BermudanSwaption(BermudanSwaption) => "bermudan_swaption" @ "rates" = BermudanSwaption::example();
                "Bermudan-exercise swaption valued on a short-rate lattice.";
            plain: InterestRateFuture(InterestRateFuture) => "interest_rate_future" @ "rates" = InterestRateFuture::example();
                "Exchange-traded short-rate future.";
            plain: InterestRateFutureOption(InterestRateFutureOption) => "interest_rate_future_option" @ "rates" = InterestRateFutureOption::example();
                "Listed or bilateral option on an interest-rate futures price.";
            plain: CapFloor(CapFloor) => "cap_floor" @ "rates" = CapFloor::example();
                "Strip of caplets or floorlets on a floating index.";
            plain: CmsSwap(CmsSwap) => "cms_swap" @ "rates" = CmsSwap::example();
                "Swap paying a constant-maturity swap rate.";
            plain: CmsOption(CmsOption) => "cms_option" @ "rates" = CmsOption::example();
                "Option on a constant-maturity swap rate.";
            plain: Deposit(Deposit) => "deposit" @ "rates" = Deposit::example();
                "Money-market deposit quoted as a simple rate.";
            plain: Repo(Repo) => "repo" @ "rates" = Repo::example();
                "Repurchase agreement against posted collateral.";
            plain: CreditDefaultSwap(CreditDefaultSwap) => "credit_default_swap" @ "credit_derivatives" = CreditDefaultSwap::example();
                "Single-name CDS priced on the ISDA standard model.";
            plain: CdsIndex(CdsIndex) => "cds_index" @ "credit_derivatives" = CdsIndex::example();
                "Standardised CDS index such as CDX or iTraxx.";
            plain: CdsTranche(CdsTranche) => "cds_tranche" @ "credit_derivatives" = CdsTranche::example();
                "Synthetic index tranche priced with a correlation model.";
            plain: CdsOption(CdsOption) => "cds_option" @ "credit_derivatives" = CdsOption::example();
                "Payer or receiver option on a CDS or CDS index.";
            plain: Equity(Equity) => "equity" @ "equity" = Equity::example();
                "Cash equity position.";
            plain: EquityOption(EquityOption) => "equity_option" @ "equity" = EquityOption::example();
                "European or American option on a single equity.";
            plain: AsianOption(AsianOption) => "asian_option" @ "exotics" = AsianOption::example();
                "Option on an average of observed fixings.";
            plain: BarrierOption(BarrierOption) => "barrier_option" @ "exotics" = BarrierOption::example();
                "Knock-in or knock-out option on a monitored barrier.";
            plain: LookbackOption(LookbackOption) => "lookback_option" @ "exotics" = LookbackOption::example();
                "Option struck on the path maximum or minimum.";
            plain: VarianceSwap(VarianceSwap) => "variance_swap" @ "equity" = VarianceSwap::example();
                "Swap on realised variance against a strike.";
            plain: VolatilityIndexFuture(VolatilityIndexFuture) => "volatility_index_future" @ "equity" = VolatilityIndexFuture::example();
                "Future on a volatility index such as VIX.";
            plain: VolatilityIndexFutureOption(VolatilityIndexFutureOption) => "volatility_index_future_option" @ "equity" = VolatilityIndexFutureOption::example();
                "Exchange-listed option on a volatility-index future.";
            plain: FxSpot(FxSpot) => "fx_spot" @ "fx" = FxSpot::example();
                "Spot foreign-exchange trade.";
            plain: FxSwap(FxSwap) => "fx_swap" @ "fx" = FxSwap::example();
                "Near- and far-leg FX swap.";
            plain: FxForward(FxForward) => "fx_forward" @ "fx" = FxForward::example();
                "Outright FX forward.";
            plain: Ndf(Ndf) => "ndf" @ "fx" = Ndf::example();
                "Non-deliverable forward cash-settled against a fixing.";
            plain: FxOption(FxOption) => "fx_option" @ "fx" = FxOption::example();
                "Vanilla European FX option.";
            plain: FxDigitalOption(FxDigitalOption) => "fx_digital_option" @ "fx" = FxDigitalOption::example();
                "FX option paying a fixed amount if in the money.";
            plain: FxTouchOption(FxTouchOption) => "fx_touch_option" @ "fx" = FxTouchOption::example();
                "FX option paying on barrier touch or no-touch.";
            plain: FxBarrierOption(FxBarrierOption) => "fx_barrier_option" @ "fx" = FxBarrierOption::example();
                "FX option with a knock-in or knock-out barrier.";
            plain: FxVarianceSwap(FxVarianceSwap) => "fx_variance_swap" @ "fx" = FxVarianceSwap::example();
                "Swap on realised FX variance.";
            plain: QuantoOption(QuantoOption) => "quanto_option" @ "fx" = QuantoOption::example();
                "Option on a foreign asset settled in the domestic currency at a fixed rate.";
            plain: CommoditySpotOption(CommoditySpotOption) => "commodity_spot_option" @ "commodity" = CommoditySpotOption::example();
                "Option on spot commodity with observed-spot exercise and explicit cash or physical settlement.";
            plain: CommodityAsianOption(CommodityAsianOption) => "commodity_asian_option" @ "commodity" = CommodityAsianOption::example();
                "Commodity option on an average settlement price.";
            plain: CommodityForward(CommodityForward) => "commodity_forward" @ "commodity" = CommodityForward::example();
                "Forward on a commodity reference price.";
            plain: CommoditySwap(CommoditySwap) => "commodity_swap" @ "commodity" = CommoditySwap::example();
                "Fixed-versus-floating commodity swap on an average price.";
            plain: CommoditySwaption(CommoditySwaption) => "commodity_swaption" @ "commodity" = CommoditySwaption::example();
                "Option to enter a commodity swap.";
            plain: CommoditySpreadOption(CommoditySpreadOption) => "commodity_spread_option" @ "commodity" = CommoditySpreadOption::example();
                "Option on the spread between two commodity legs.";
            plain: CommodityFuture(CommodityFuture) => "commodity_future" @ "commodity" = CommodityFuture::example();
                "Linear listed future on a single or average observed price.";
            plain: CommodityFutureOption(CommodityFutureOption) => "commodity_future_option" @ "commodity" = CommodityFutureOption::example();
                "Exchange-listed option on a commodity future.";
            plain: FxFuture(FxFuture) => "fx_future" @ "fx" = FxFuture::example();
                "Exchange-listed future on a deliverable currency pair.";
            plain: FxFutureOption(FxFutureOption) => "fx_future_option" @ "fx" = FxFutureOption::example();
                "Exchange-listed option on an FX future.";
            plain: EquityFuture(EquityFuture) => "equity_future" @ "equity" = EquityFuture::example();
                "Listed equity future with optional fixed-currency quanto.";
            plain: EquityFutureOption(EquityFutureOption) => "equity_future_option" @ "equity" = EquityFutureOption::example();
                "Exchange-listed option on an equity future.";
            plain: EquityTotalReturnFuture(EquityTotalReturnFuture) => "equity_total_return_future" @ "equity" = EquityTotalReturnFuture::example();
                "Listed equity total-return future and financing spread.";
            plain: Autocallable(Autocallable) => "autocallable" @ "equity" = Autocallable::example();
                "Structured note that redeems early when a barrier is met.";
            plain: CliquetOption(CliquetOption) => "cliquet_option" @ "equity" = CliquetOption::example();
                "Series of forward-starting options with local and global caps.";
            plain: RangeAccrual(RangeAccrual) => "range_accrual" @ "exotics" = RangeAccrual::example();
                "Coupon accruing only on days the index sits inside a range.";
            plain: Tarn(Tarn) => "tarn" @ "exotics" = Tarn::example();
                "Target-redemption note that terminates once cumulative coupons hit a cap.";
            plain: Snowball(Snowball) => "snowball" @ "exotics" = Snowball::example();
                "Path-dependent note whose coupon builds on the previous one.";
            plain: CmsSpreadOption(CmsSpreadOption) => "cms_spread_option" @ "rates" = CmsSpreadOption::example();
                "Option on the spread between two CMS rates.";
            plain: TrsEquity(EquityTotalReturnSwap) => "trs_equity" @ "equity" = EquityTotalReturnSwap::example();
                "Equity total-return swap versus a funding leg.";
            plain: TrsFixedIncomeIndex(FiIndexTotalReturnSwap) => "trs_fixed_income_index" @ "fixed_income" = FiIndexTotalReturnSwap::example();
                "Total-return swap on a fixed-income index versus a funding leg.";
            plain: Basket(Basket) => "basket" @ "exotics" = Basket::example();
                "Weighted basket of constituents priced as one position.";
            plain: PrivateMarketsFund(PrivateMarketsFund) => "private_markets_fund" @ "equity" = PrivateMarketsFund::example();
                "Closed-end fund with a commitment schedule and distribution waterfall.";
            plain: RealEstateAsset(RealEstateAsset) => "real_estate_asset" @ "equity" = RealEstateAsset::example();
                "Direct property asset with rent roll and exit assumptions.";
            plain: DiscountedCashFlow(DiscountedCashFlow) => "discounted_cash_flow" @ "equity" = DiscountedCashFlow::example();
                "Enterprise DCF valuation with an explicit forecast and terminal value.";
            boxed: CallableRangeAccrual(CallableRangeAccrual) => "callable_range_accrual" @ "exotics" = CallableRangeAccrual::example();
                "Range accrual with issuer call rights.";
            boxed: BondFuture(BondFuture) => "bond_future" @ "fixed_income" = BondFuture::example();
                "Exchange-traded bond future with a deliverable basket and CTD.";
            boxed: StructuredCredit(StructuredCredit) => "structured_credit" @ "fixed_income" = StructuredCredit::example();
                "ABS/CLO/RMBS/CMBS deal: collateral pool, tranches and waterfall.";
            boxed: StructuredCreditTranche(StructuredCreditTranche) => "structured_credit_tranche" @ "fixed_income" = StructuredCreditTranche::example();
                "Individual note priced on its originating collateral waterfall.";
            boxed: AssetBackedFacility(AssetBackedFacility) => "asset_backed_facility" @ "fixed_income" = AssetBackedFacility::example();
                "Warehouse line against a collateral pool: advance rates, concentration limits, borrowing base.";
            boxed: LeveredRealEstateEquity(crate::instruments::equity::real_estate::LeveredRealEstateEquity) => "levered_real_estate_equity" @ "equity" = crate::instruments::equity::real_estate::LeveredRealEstateEquity::example();
                "Property equity net of its financing stack.";
            boxed: Composite(CompositeInstrument) => "composite" @ "composite" = CompositeInstrument::example();
                "Resolved cross-asset synthetic instrument with immutable leg quantities.";
        }
    };
}
/// Spell one registry row's payload storage.
///
/// `plain` rows store the instrument inline in [`InstrumentJson`]; `boxed`
/// rows store it as `Box<T>` to keep the enum small. Every other part of a
/// row is shared, so the callbacks below dispatch on the row kind only here.
macro_rules! instrument_payload {
    (ty plain $ty:ty) => { $ty };
    (ty boxed $ty:ty) => { Box<$ty> };
    (wrap plain $value:expr_2021) => { $value };
    (wrap boxed $value:expr_2021) => { Box::new($value) };
    (boxed plain $value:expr_2021) => { Box::new($value) as Box<dyn Instrument> };
    (boxed boxed $value:expr_2021) => { $value as Box<dyn Instrument> };
    (unwrap plain $value:expr_2021) => { $value };
    (unwrap boxed $value:expr_2021) => { *$value };
    (as_dyn plain $value:expr_2021) => { $value as &dyn Instrument };
    (as_dyn boxed $value:expr_2021) => { $value.as_ref() as &dyn Instrument };
    (as_dyn_mut plain $value:expr_2021) => { $value as &mut dyn Instrument };
    (as_dyn_mut boxed $value:expr_2021) => { $value.as_mut() as &mut dyn Instrument };
}

/// Equality probe for [`InstrumentJson::semantic_eq`], resolved per payload type
/// by autoref specialization.
///
/// `(&EqProbe(a, b)).probe_eq()` finds [`EqViaPartialEq::probe_eq`] by value
/// when the payload type implements `PartialEq`, and otherwise falls back to
/// [`EqUnavailable::probe_eq`], which needs one more autoref. The choice is made
/// at each concrete call site in the generated `match`, so the payload types
/// keep their own `PartialEq` decisions and no type has to opt in.
struct EqProbe<'a, T>(&'a T, &'a T);

/// The `PartialEq` arm of [`EqProbe`]: compares the two payloads.
trait EqViaPartialEq {
    /// `Some(a == b)`.
    fn probe_eq(&self) -> Option<bool>;
}

impl<T: PartialEq> EqViaPartialEq for EqProbe<'_, T> {
    fn probe_eq(&self) -> Option<bool> {
        Some(self.0 == self.1)
    }
}

/// The fallback arm of [`EqProbe`] for payload types without `PartialEq`.
trait EqUnavailable {
    /// `None`: the payload type has no typed equality.
    fn probe_eq(&self) -> Option<bool>;
}

impl<T> EqUnavailable for &EqProbe<'_, T> {
    fn probe_eq(&self) -> Option<bool> {
        None
    }
}

macro_rules! define_instrument_json {
    (
        []
        $($kind:ident: $variant:ident($ty:ty) => $tag:literal @ $category:literal = $example:expr_2021; $summary:literal;)*
    ) => {
        mod instrument_variant {
            $(
                #[allow(non_snake_case)]
                pub(crate) mod $variant {
                    use super::super::*;

                    #[derive(Debug, Clone, Serialize, Deserialize)]
                    #[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
                    #[serde(
                        rename_all = "snake_case",
                        tag = "type",
                        content = "spec",
                        deny_unknown_fields
                    )]
                    #[cfg_attr(feature = "json-schema", schemars(rename = $tag))]
                    pub(crate) enum Wire<'a> {
                        #[serde(rename = $tag)]
                        Instrument(std::borrow::Cow<'a, $ty>),
                    }
                }
            )*
        }

        /// Canonical tagged union of all supported instrument serde types.
        #[derive(Debug, Clone, Serialize, Deserialize)]
        #[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
        #[serde(tag = "type", content = "spec", rename_all = "snake_case", deny_unknown_fields)]
        #[non_exhaustive]
        pub enum InstrumentJson {
            $(
                #[doc = concat!("Canonical `", $tag, "` instrument payload.")]
                #[serde(rename = $tag)]
                $variant(instrument_payload!(ty $kind $ty)),
            )*
        }

        impl InstrumentJson {
            /// Return this payload's canonical persisted `type` discriminator.
            #[must_use]
            pub const fn type_tag(&self) -> &'static str {
                match self {
                    $(Self::$variant(_) => $tag,)*
                }
            }

            /// Borrow the payload as a runtime instrument.
            pub(crate) fn as_dyn_instrument(&self) -> &dyn Instrument {
                match self {
                    $(Self::$variant(instrument) => instrument_payload!(as_dyn $kind instrument),)*
                }
            }

            /// Borrow the payload mutably as a runtime instrument.
            pub(crate) fn as_dyn_instrument_mut(&mut self) -> &mut dyn Instrument {
                match self {
                    $(Self::$variant(instrument) => instrument_payload!(as_dyn_mut $kind instrument),)*
                }
            }

            /// Typed equality of two payloads, for the instrument types whose Rust
            /// type implements `PartialEq`.
            ///
            /// Persistence tests use it to check a decode → encode → decode round trip
            /// left the value unchanged, beyond the canonical bytes.
            ///
            /// # Arguments
            ///
            /// * `other` - The payload to compare with `self`.
            ///
            /// # Returns
            ///
            /// `Some(true)` or `Some(false)` when both payloads are of the same
            /// instrument type and that type implements `PartialEq`; `None` when it
            /// does not; `Some(false)` when the instrument types differ.
            #[must_use]
            pub fn semantic_eq(&self, other: &Self) -> Option<bool> {
                match (self, other) {
                    $((Self::$variant(first), Self::$variant(second)) => (&EqProbe(first, second)).probe_eq(),)*
                    _ => Some(false),
                }
            }

            /// Box a payload without domain validation; callers must validate before pricing.
            pub(crate) fn into_boxed_unchecked(self) -> Box<dyn Instrument> {
                match self {
                    $(Self::$variant(instrument) => instrument_payload!(boxed $kind instrument),)*
                }
            }
        }

        /// Every canonical instrument discriminator, in registry order; read it
        /// through [`crate::schema::instrument_types`].
        pub(crate) const INSTRUMENT_TYPES: &[&str] = &[$($tag,)*];

        /// Return the canonical instrument registry used by serde, schemas, fixtures,
        /// runtime schema lookup, and binding tag exposure.
        ///
        /// Built once lazily and cached for the process lifetime.
        #[must_use]
        pub fn instrument_registry() -> &'static [InstrumentRegistryEntry] {
            static REGISTRY: std::sync::OnceLock<Vec<InstrumentRegistryEntry>> =
                std::sync::OnceLock::new();
            REGISTRY.get_or_init(|| vec![$({
                fn examples() -> Result<Vec<serde_json::Value>> {
                    let spec: $ty = $example?;
                    let value = serde_json::to_value(InstrumentEnvelope::new(
                        InstrumentJson::$variant(instrument_payload!(wrap $kind spec)),
                    ))
                    .map_err(|error| {
                        schema_example_error(concat!("serialize ", $tag, " example"), error)
                    })?;
                    serde_json::from_value::<SingleInstrumentEnvelope<
                        instrument_variant::$variant::Wire<'static>,
                    >>(value.clone())
                    .map_err(|error| {
                        schema_example_error(concat!("validate ", $tag, " example"), error)
                    })?;
                    Ok(vec![value])
                }

                InstrumentRegistryEntry {
                    tag: $tag,
                    category: $category,
                    #[cfg(feature = "json-schema")]
                    artifact: finstack_quant_core::schema::SchemaArtifact::new::<
                        SingleInstrumentEnvelope<instrument_variant::$variant::Wire<'static>>,
                    >(
                        concat!("schemas/instruments/1/", $category, "/", $tag, ".schema.json"),
                        concat!("https://finstack_quant.dev/schemas/instrument/1/", $category, "/", $tag, ".schema.json"),
                        $tag,
                        "Canonical single-instrument v1 envelope generated from its serde type.",
                    )
                    .with_packager(finstack_quant_valuations_core::schema::package_valuations_schema)
                    .with_kind(finstack_quant_core::schema::SchemaKind::Input)
                    .with_summary($summary)
                    .with_examples(examples),
                    fixture_path: concat!("tests/instruments/json_examples/", $tag, ".json"),
                    examples,
                }
            },)*])
        }

        /// The registry-backed tagged union of a runtime instrument.
        ///
        /// Recognizes every concrete runtime type in the instrument registry and
        /// clones it into its canonical [`InstrumentJson`] variant. Custom or
        /// otherwise unregistered [`Instrument`] implementations give `None`.
        /// Conversion itself is infallible; serialization of the returned tagged
        /// union may still fail through the serializer used by the caller.
        ///
        /// # Arguments
        ///
        /// * `instrument` - Runtime instrument to convert; only its concrete type and
        ///   contents matter.
        ///
        /// # Returns
        ///
        /// `Some(InstrumentJson)` for a registered runtime type, or `None` for an
        /// unregistered implementation.
        pub fn instrument_json_of(instrument: &dyn Instrument) -> Option<InstrumentJson> {
            type Converter = fn(&dyn std::any::Any) -> Option<InstrumentJson>;
            static DISPATCH: std::sync::OnceLock<
                std::collections::HashMap<std::any::TypeId, Converter>,
            > = std::sync::OnceLock::new();
            let table = DISPATCH.get_or_init(|| {
                let mut map = std::collections::HashMap::with_capacity(INSTRUMENT_TYPES.len());
                $(
                    map.insert(
                        std::any::TypeId::of::<$ty>(),
                        (|value: &dyn std::any::Any| {
                            value.downcast_ref::<$ty>().map(|instrument| {
                                InstrumentJson::$variant(instrument_payload!(wrap $kind instrument.clone()))
                            })
                        }) as Converter,
                    );
                )*
                map
            });
            let value = instrument.as_any();
            table
                .get(&(*value).type_id())
                .and_then(|convert| convert(value))
        }

        $(
            impl From<$ty> for InstrumentJson {
                fn from(instrument: $ty) -> Self {
                    Self::$variant(instrument_payload!(wrap $kind instrument))
                }
            }

            impl TryFrom<InstrumentJson> for $ty {
                type Error = finstack_quant_core::Error;

                /// Extract the concrete payload, rejecting any other `type`
                /// with `Error::Validation`.
                fn try_from(instrument: InstrumentJson) -> Result<Self> {
                    match instrument {
                        InstrumentJson::$variant(inner) => Ok(instrument_payload!(unwrap $kind inner)),
                        other => Err(instrument_type_mismatch($tag, other.type_tag())),
                    }
                }
            }
        )*
    };
}

with_instrument_json_registry!(define_instrument_json);

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct SingleInstrumentEnvelope<T> {
    schema: InstrumentSchema,
    instrument: T,
}

/// Complete generated-contract metadata for one instrument discriminator.
pub struct InstrumentRegistryEntry {
    /// Canonical persisted `type` value.
    pub tag: &'static str,
    /// Stable asset-class directory below `schemas/instruments/1`.
    pub category: &'static str,
    /// Schema artifact generated from the concrete serde type.
    #[cfg(feature = "json-schema")]
    pub artifact: finstack_quant_core::schema::SchemaArtifact,
    /// Canonical generated fixture path relative to this crate.
    pub fixture_path: &'static str,
    examples: fn() -> Result<Vec<serde_json::Value>>,
}

impl InstrumentRegistryEntry {
    /// Generate deterministic examples from the instrument's Rust provider.
    ///
    /// # Errors
    ///
    /// Returns an error when the Rust example cannot be constructed,
    /// serialized, or deserialized through its single-instrument envelope.
    pub fn examples(&self) -> Result<Vec<serde_json::Value>> {
        (self.examples)()
    }
}

fn schema_example_error(
    context: &str,
    error: impl std::fmt::Display,
) -> finstack_quant_core::Error {
    finstack_quant_core::Error::Internal(format!("{context}: {error}"))
}

/// Market dependencies of a JSON-tagged instrument.
///
/// Routes through [`InstrumentJson::into_boxed`] so JSON-loaded instruments
/// stay on the same dependency path as trait-object pricing.
///
/// # Arguments
///
/// * `instrument` - Tagged instrument definition; it is validated and boxed
///   before its dependencies are read.
///
/// # Errors
///
/// Returns the validation error of the instrument payload or the dependency
/// error of the runtime instrument.
pub fn market_dependencies_of(
    instrument: &InstrumentJson,
) -> finstack_quant_core::Result<crate::instruments::MarketDependencies> {
    instrument.validate_for_pricing()?;
    instrument.as_dyn_instrument().market_dependencies()
}

/// Error for a payload whose `type` is not the one the caller asked for.
///
/// Shared by every generated `TryFrom<InstrumentJson>` impl, so each typed
/// entry point reports the same message.
pub(crate) fn instrument_type_mismatch(expected: &str, actual: &str) -> finstack_quant_core::Error {
    finstack_quant_core::Error::Validation(format!(
        "expected instrument type `{expected}`, got `{actual}`"
    ))
}

impl InstrumentJson {
    // Both definitions would carry the same schema marker in an envelope.
    // Comparing the tagged payloads avoids cloning either subtree.
    pub(crate) fn same_definition(&self, other: &Self) -> Result<bool> {
        use finstack_quant_core::canonical::content_hash;
        Ok(content_hash(self)? == content_hash(other)?)
    }

    /// Validate this payload without cloning or consuming its concrete instrument.
    ///
    /// Runs the same domain validation that [`Self::into_boxed`] and the
    /// envelope loaders apply before pricing.
    ///
    /// # Errors
    ///
    /// Returns the concrete instrument's validation error when its state is
    /// not priceable.
    pub fn validate_for_pricing(&self) -> Result<()> {
        self.as_dyn_instrument().validate_for_pricing()
    }

    /// Convert this JSON representation into a boxed instrument trait object.
    ///
    /// For instruments using a Spec pattern (e.g., TermLoan), this performs
    /// the spec-to-runtime conversion. For direct instrument types, it boxes
    /// them immediately.
    ///
    /// # Errors
    ///
    /// Returns an error if spec validation fails during conversion.
    pub fn into_boxed(self) -> Result<Box<dyn Instrument>> {
        self.validate_for_pricing()?;
        Ok(self.into_boxed_unchecked())
    }
}

impl InstrumentEnvelope {
    /// Create the canonical v1 envelope for an instrument payload.
    ///
    /// # Arguments
    ///
    /// * `instrument` - Fully specified tagged instrument payload to wrap with
    ///   the current persistence schema marker.
    #[must_use]
    pub fn new(instrument: InstrumentJson) -> Self {
        Self {
            schema: InstrumentSchema::Instrument,
            instrument,
        }
    }

    /// Consume this validated wire envelope and build its runtime instrument.
    ///
    /// # Errors
    ///
    /// Returns an error when the concrete instrument cannot be constructed or
    /// violates its domain or pricing invariants.
    pub fn into_boxed(self) -> Result<Box<dyn Instrument>> {
        self.instrument.into_boxed()
    }

    /// Compute the versioned SHA-256 hash of this envelope's canonical JSON.
    ///
    /// # Errors
    ///
    /// Returns an error if the envelope contains a non-finite number or cannot
    /// be serialized to the core canonical JSON representation.
    pub fn content_hash(&self) -> Result<String> {
        finstack_quant_core::canonical::content_hash(self)
    }

    /// Decode an envelope under one byte/depth/structure policy before domain validation.
    pub(crate) fn decode_bytes(
        bytes: &[u8],
        limits: &LoadLimits,
    ) -> std::result::Result<Self, ContractError> {
        deserialize_json_value(parse_json_value(bytes, limits)?, limits)
    }

    /// Decode a parsed envelope using the same strict structure policy.
    pub(crate) fn decode_value(
        value: serde_json::Value,
        limits: &LoadLimits,
    ) -> std::result::Result<Self, ContractError> {
        deserialize_json_value(value, limits)
    }

    /// Load a persisted instrument envelope under strict contract policy.
    ///
    /// # Arguments
    ///
    /// * `bytes` - Complete UTF-8 JSON encoding of an instrument envelope.
    /// * `limits` - Resource policy bounding input size, JSON depth, and
    ///   retained diagnostics.
    ///
    /// # Errors
    ///
    /// Returns [`ContractError`] for malformed JSON, resource-limit failures,
    /// a missing envelope, malformed or unsupported schema markers, invalid
    /// instrument shape, or failed instrument validation.
    pub fn from_slice_strict(
        bytes: &[u8],
        limits: &LoadLimits,
    ) -> std::result::Result<(Box<dyn Instrument>, ValidationReport), ContractError> {
        let envelope = Self::decode_bytes(bytes, limits)?;
        let instrument = envelope.into_boxed()?;
        Ok((instrument, ValidationReport::default()))
    }
}

#[cfg(test)]
mod tests {
    use finstack_quant_core::types::Attributes;
    use rust_decimal::Decimal;

    use super::*;
    use crate::instruments::rates::{
        FloatLegSpec, cap_floor::RateOptionType, repo::CollateralSpec,
    };
    use finstack_quant_valuations_core::instruments::envelope::{
        MAX_JSON_BYTES, instrument_load_error,
    };

    fn load(json: &str) -> Result<Box<dyn Instrument>> {
        let limits = LoadLimits::default().with_max_bytes(MAX_JSON_BYTES);
        InstrumentEnvelope::from_slice_strict(json.as_bytes(), &limits)
            .map(|(instrument, _)| instrument)
            .map_err(instrument_load_error)
    }
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use time::Month;

    #[test]
    fn nested_instrument_input_objects_are_closed() {
        let schema = serde_json::to_value(schemars::schema_for!(InstrumentEnvelope))
            .expect("instrument envelope schema");
        for definition in [
            "CallPut",
            "CallPutSchedule",
            "CmoTranche",
            "CmoWaterfall",
            "DeliverableBond",
            "DilutionEvent",
            "DilutionSecurity",
            "DrawRepayEvent",
            "EquityBridge",
            "FutureContractSpecs",
            "PacCollar",
            "RevolvingCreditFees",
            "SabrParameters",
            "PriceTrigger",
            "TrancheStructure",
            "ValuationDiscounts",
        ] {
            assert_eq!(
                schema["$defs"][definition]["additionalProperties"], false,
                "{definition} must reject unknown fields"
            );
        }
    }

    #[test]
    fn test_bond_json_roundtrip() {
        let bond = Bond::fixed(
            "TEST-BOND",
            Money::from((1_000_000_i64, Currency::USD)),
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
            Date::from_calendar_date(2024, Month::January, 1).expect("Valid test date"),
            Date::from_calendar_date(2034, Month::January, 1).expect("Valid test date"),
            finstack_quant_core::dates::StubKind::ShortFront,
            "USD-OIS",
        )
        .expect("Bond::fixed should succeed with valid parameters");

        let json = InstrumentJson::Bond(bond.clone());
        let serialized =
            serde_json::to_string(&json).expect("JSON serialization should succeed in test");
        let deserialized: InstrumentJson =
            serde_json::from_str(&serialized).expect("JSON deserialization should succeed in test");

        match deserialized {
            InstrumentJson::Bond(b) => {
                assert_eq!(b.id, bond.id);
                assert_eq!(b.notional, bond.notional);
            }
            _ => panic!("Expected Bond variant"),
        }
    }

    #[test]
    fn test_envelope_roundtrip() {
        let bond = Bond::fixed(
            "TEST-BOND",
            Money::from((1_000_000_i64, Currency::USD)),
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
            Date::from_calendar_date(2024, Month::January, 1).expect("Valid test date"),
            Date::from_calendar_date(2034, Month::January, 1).expect("Valid test date"),
            finstack_quant_core::dates::StubKind::ShortFront,
            "USD-OIS",
        )
        .expect("Bond::fixed should succeed with valid parameters");

        let envelope = InstrumentEnvelope {
            schema: InstrumentSchema::CURRENT,
            instrument: InstrumentJson::Bond(bond.clone()),
        };

        let serialized = serde_json::to_string_pretty(&envelope)
            .expect("JSON serialization should succeed in test");
        let deserialized: InstrumentEnvelope =
            serde_json::from_str(&serialized).expect("JSON deserialization should succeed in test");

        assert_eq!(deserialized.schema, envelope.schema);
        match deserialized.instrument {
            InstrumentJson::Bond(b) => {
                assert_eq!(b.id, bond.id);
            }
            _ => panic!("Expected Bond variant"),
        }
    }

    #[test]
    fn test_envelope_from_str() {
        // Use Bond which is simpler and fully tested
        let json = r#"{
            "schema": "finstack_quant.instrument/1",
            "instrument": {
                "type": "bond",
                "spec": {
                    "id": "BOND-FROM-STR",
                    "notional": { "amount": "1000000", "currency": "USD" },
                    "issue_date": "2024-01-01",
                    "maturity": "2034-01-01",
                    "cashflow_spec": {
                        "fixed": {
                            "coupon_type": "cash",
                            "rate": "0.05",
                            "frequency": { "count": 6, "unit": "months" },
                            "day_count": "30_360",
                            "business_day_convention": "following",
                            "calendar_id": "weekends_only",
                            "stub": "none",
                            "end_of_month": false,
                            "payment_lag_days": 0
                        }
                    },
                    "quote_compounding": {"periodic": 2},
                    "discount_curve_id": "USD-OIS",
                    "credit_curve_id": null,
                    "call_put": null,

                    "attributes": { "tags": [], "meta": {} },
                    "settlement_days": null,
                    "ex_coupon_days": null
                }
            }
        }"#;

        let instrument = load(json).expect("Instrument envelope parsing should succeed in test");
        assert_eq!(instrument.id(), "BOND-FROM-STR");
    }

    #[test]
    fn test_envelope_from_value_rejects_bare_tagged_instrument() {
        let bond = Bond::fixed(
            "TEST-BARE",
            Money::from((1_000_000_i64, Currency::USD)),
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
            Date::from_calendar_date(2024, Month::January, 1).expect("Valid test date"),
            Date::from_calendar_date(2034, Month::January, 1).expect("Valid test date"),
            finstack_quant_core::dates::StubKind::ShortFront,
            "USD-OIS",
        )
        .expect("Bond::fixed should succeed with valid parameters");

        let value =
            serde_json::to_value(InstrumentJson::Bond(bond)).expect("serialize tagged instrument");
        let error = load(&value.to_string())
            .err()
            .expect("tagged instrument payload must include the v1 envelope");
        assert!(error.to_string().contains("envelope"), "{error}");
    }

    #[test]
    fn strict_instrument_loader_requires_envelope_and_reports_schema_failures() {
        let bond = Bond::fixed(
            "STRICT-BOND",
            Money::from((1_000_000_i64, Currency::USD)),
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
            Date::from_calendar_date(2024, Month::January, 1).expect("valid date"),
            Date::from_calendar_date(2034, Month::January, 1).expect("valid date"),
            finstack_quant_core::dates::StubKind::ShortFront,
            "USD-OIS",
        )
        .expect("valid bond");
        let tagged = InstrumentJson::Bond(bond);
        let bare = serde_json::to_vec(&tagged).expect("serialize tagged instrument");
        let error = InstrumentEnvelope::from_slice_strict(&bare, &LoadLimits::default())
            .err()
            .expect("strict loading rejects bare instrument payloads");
        let ContractError::Report(report) = error else {
            panic!("expected structured report");
        };
        assert_eq!(report.diagnostics[0].code, "contract/structure-invalid");

        for schema in [
            "finstack_quant.instrument/0",
            "finstack_quant.instrument/2",
            "finstack_quant.instrument/not-a-version",
        ] {
            let envelope = serde_json::json!({"schema": schema, "instrument": tagged});
            let error = InstrumentEnvelope::from_slice_strict(
                &serde_json::to_vec(&envelope).expect("serialize envelope"),
                &LoadLimits::default(),
            )
            .err()
            .expect("invalid schema must fail");
            let ContractError::Report(report) = error else {
                panic!("expected structured schema report");
            };
            assert!(
                matches!(
                    report.diagnostics[0].code.as_str(),
                    "contract/version-unsupported"
                        | "contract/schema-malformed"
                        | "contract/structure-invalid"
                ),
                "precise schema diagnostic expected: {:?}",
                report.diagnostics[0]
            );
        }
    }

    #[test]
    fn test_unknown_fields_rejected() {
        // Test with Bond and an extra unknown field
        let json = r#"{
            "schema": "finstack_quant.instrument/1",
            "instrument": {
                "type": "bond",
                "spec": {
                    "id": "BOND-001",
                    "notional": { "amount": "1000000", "currency": "USD" },
                    "issue_date": "2024-01-01",
                    "maturity": "2034-01-01",
                    "cashflow_spec": {
                        "fixed": {
                            "coupon_type": "cash",
                            "rate": "0.05",
                            "frequency": { "count": 6, "unit": "months" },
                            "day_count": "30_360",
                            "business_day_convention": "following",
                            "calendar_id": "weekends_only",
                            "stub": "none",
                            "end_of_month": false,
                            "payment_lag_days": 0
                        }
                    },
                    "quote_compounding": {"periodic": 2},
                    "discount_curve_id": "USD-OIS",
                    "credit_curve_id": null,
                    "call_put": null,
                    "attributes": { "tags": [], "meta": {} },
                    "settlement_days": null,
                    "ex_coupon_days": null,
                    "unknown_field": "should_fail"
                }
            }
        }"#;

        let result = load(json);
        assert!(result.is_err());
    }

    #[test]
    fn test_unsupported_schema_version() {
        let json = r#"{
            "schema": "finstack_quant.instrument/999",
            "instrument": {
                "type": "bond",
                "spec": {
                    "id": "BOND-001",
                    "notional": { "amount": "1000000", "currency": "USD" },
                    "issue_date": "2024-01-01",
                    "maturity": "2034-01-01",
                    "cashflow_spec": {
                        "fixed": {
                            "coupon_type": "cash",
                            "rate": "0.05",
                            "frequency": { "count": 6, "unit": "months" },
                            "day_count": "30_360",
                            "business_day_convention": "following",
                            "calendar_id": "weekends_only",
                            "stub": "none",
                            "end_of_month": false,
                            "payment_lag_days": 0
                        }
                    },
                    "quote_compounding": {"periodic": 2},
                    "discount_curve_id": "USD-OIS",
                    "credit_curve_id": null,
                    "call_put": null,
                    "attributes": { "tags": [], "meta": {} },
                    "settlement_days": null,
                    "ex_coupon_days": null
                }
            }
        }"#;

        let result = load(json);
        assert!(result.is_err());
    }

    #[test]
    fn test_unknown_type_rejected() {
        let json = r#"{
            "schema": "finstack_quant.instrument/1",
            "instrument": {
                "type": "totally_unknown_instrument",
                "spec": {}
            }
        }"#;

        let result = load(json);
        assert!(result.is_err());
    }

    #[test]
    fn unknown_variant_error_lists_canonical_dispatch_tags() {
        let error = serde_json::from_value::<InstrumentJson>(serde_json::json!({
            "type": "totally_unknown_instrument",
            "spec": {}
        }))
        .expect_err("unknown type should fail");
        let message = error.to_string();

        for tag in [
            "commodity_swaption",
            "commodity_spread_option",
            "trs_equity",
            "trs_fixed_income_index",
        ] {
            assert!(
                message.contains(tag),
                "unknown variant message should list {tag}, got: {message}"
            );
        }
    }

    #[test]
    fn boxed_payloads_keep_their_allocation() {
        macro_rules! assert_allocation_preserved {
            ($variant:ident, $ty:ty) => {{
                let instrument = Box::new(<$ty>::example().expect("example"));
                let original: *const $ty = instrument.as_ref();
                let loaded = InstrumentJson::$variant(instrument).into_boxed_unchecked();
                let concrete = loaded.as_any().downcast_ref::<$ty>().expect("same type");
                assert!(std::ptr::eq(original, concrete));
            }};
        }

        assert_allocation_preserved!(CallableRangeAccrual, CallableRangeAccrual);
        assert_allocation_preserved!(BondFuture, BondFuture);
        assert_allocation_preserved!(StructuredCredit, StructuredCredit);
        assert_allocation_preserved!(AssetBackedFacility, AssetBackedFacility);
        assert_allocation_preserved!(
            LeveredRealEstateEquity,
            crate::instruments::equity::real_estate::LeveredRealEstateEquity
        );
        assert_allocation_preserved!(Composite, CompositeInstrument);
    }

    #[test]
    fn test_structured_credit_deserializes_into_boxed_variant() {
        let structured_credit = StructuredCredit::example().expect("example");
        let structured_credit_id = structured_credit.id.clone();
        let json = serde_json::to_value(InstrumentJson::StructuredCredit(Box::new(
            structured_credit,
        )))
        .expect("StructuredCredit JSON serialization should succeed");

        match serde_json::from_value::<InstrumentJson>(json)
            .expect("StructuredCredit JSON deserialization should succeed")
        {
            InstrumentJson::StructuredCredit(instrument) => {
                assert_eq!(instrument.id, structured_credit_id)
            }
            _ => panic!("Expected StructuredCredit variant"),
        }
    }

    // Note: IRS and TermLoan tests skipped - complex builder patterns
    // The serialization/deserialization works but proper construction
    // requires detailed leg specifications beyond scope of simple unit tests

    #[test]
    fn test_cds_roundtrip() {
        let cds = CreditDefaultSwap::example().expect("example");

        let json = InstrumentJson::CreditDefaultSwap(cds.clone());
        let serialized =
            serde_json::to_string(&json).expect("JSON serialization should succeed in test");
        let deserialized: InstrumentJson =
            serde_json::from_str(&serialized).expect("JSON deserialization should succeed in test");

        match deserialized {
            InstrumentJson::CreditDefaultSwap(i) => {
                assert_eq!(i.id, cds.id);
                assert_eq!(i.notional, cds.notional);
            }
            _ => panic!("Expected CreditDefaultSwap variant"),
        }
    }

    #[test]
    fn test_fx_swap_roundtrip() {
        let fx_swap = FxSwap::builder()
            .id(InstrumentId::new("FXSWAP-TEST"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .near_date(Date::from_calendar_date(2024, Month::January, 3).expect("Valid test date"))
            .far_date(Date::from_calendar_date(2024, Month::July, 3).expect("Valid test date"))
            .notional(Money::from((1_000_000_i64, Currency::EUR)))
            .domestic_discount_curve_id("USD-OIS".into())
            .foreign_discount_curve_id("EUR-OIS".into())
            .near_rate_opt(Some(1.10))
            .far_rate_opt(Some(1.12))
            .attributes(Attributes::new())
            .build()
            .expect("FxSwap builder should succeed with valid test data");

        let json = InstrumentJson::FxSwap(fx_swap.clone());
        let serialized =
            serde_json::to_string(&json).expect("JSON serialization should succeed in test");
        let deserialized: InstrumentJson =
            serde_json::from_str(&serialized).expect("JSON deserialization should succeed in test");

        match deserialized {
            InstrumentJson::FxSwap(i) => {
                assert_eq!(i.id, fx_swap.id);
                assert_eq!(i.base_currency, fx_swap.base_currency);
            }
            _ => panic!("Expected FxSwap variant"),
        }
    }

    #[test]
    fn test_basis_swap_roundtrip() {
        use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};

        let start = Date::from_calendar_date(2024, Month::January, 1).expect("Valid test date");
        let end = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");

        let primary_leg = FloatLegSpec {
            end_of_month: false,
            fixing_calendar_id: None,
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: CurveId::new("USD-SOFR-3M"),
            discount_curve_id: CurveId::new("USD-OIS"),
            start,
            end,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("usny".into()),
            stub: StubKind::ShortFront,
            spread_bp: Decimal::from(5),
            payment_lag_days: 0,
            reset_lag_days: 0,
            compounding: Default::default(),
        };

        let reference_leg = FloatLegSpec {
            end_of_month: false,
            fixing_calendar_id: None,
            index_id: "USD-SOFR-1M".into(),
            forward_curve_id: CurveId::new("USD-SOFR-1M"),
            discount_curve_id: CurveId::new("USD-OIS"),
            start,
            end,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("usny".into()),
            stub: StubKind::ShortFront,
            spread_bp: Decimal::ZERO,
            payment_lag_days: 0,
            reset_lag_days: 0,
            compounding: Default::default(),
        };

        let swap = BasisSwap::new(
            "BASIS-TEST",
            Money::from((10_000_000_i64, Currency::USD)),
            primary_leg,
            reference_leg,
        )
        .expect("BasisSwap construction should succeed in test");

        let json = InstrumentJson::BasisSwap(swap.clone());
        let serialized =
            serde_json::to_string(&json).expect("JSON serialization should succeed in test");
        let deserialized: InstrumentJson =
            serde_json::from_str(&serialized).expect("JSON deserialization should succeed in test");

        match deserialized {
            InstrumentJson::BasisSwap(i) => {
                assert_eq!(i.id, swap.id);
                assert_eq!(
                    i.primary_leg.discount_curve_id,
                    swap.primary_leg.discount_curve_id
                );
                assert_eq!(i.primary_leg.calendar_id.as_deref(), Some("usny"));
            }
            _ => panic!("Expected BasisSwap variant"),
        }
    }

    #[test]
    fn test_fx_spot_roundtrip() {
        let fx_spot = FxSpot::builder()
            .id(InstrumentId::new("EURUSD"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .notional(Money::from((1_000_000_i64, Currency::EUR)))
            .quoted_spot(1.10)
            .settlement_date(
                Date::from_calendar_date(2024, Month::January, 15).expect("Valid test date"),
            )
            .base_calendar_id("TARGET".into())
            .quote_calendar_id("USNY".into())
            .build()
            .expect("valid FX spot");

        let json = InstrumentJson::FxSpot(fx_spot.clone());
        let serialized =
            serde_json::to_string(&json).expect("JSON serialization should succeed in test");
        let deserialized: InstrumentJson =
            serde_json::from_str(&serialized).expect("JSON deserialization should succeed in test");

        match deserialized {
            InstrumentJson::FxSpot(i) => {
                assert_eq!(i.id, fx_spot.id);
                assert_eq!(i.base_currency, fx_spot.base_currency);
                assert_eq!(i.quote_currency, fx_spot.quote_currency);
                assert_eq!(i.base_calendar_id.as_deref(), Some("TARGET"));
                assert_eq!(i.quote_calendar_id.as_deref(), Some("USNY"));
            }
            _ => panic!("Expected FxSpot variant"),
        }
    }

    fn remove_spec_key(value: &mut serde_json::Value, key: &str) {
        value
            .get_mut("spec")
            .and_then(serde_json::Value::as_object_mut)
            .expect("InstrumentJson should serialize with an object spec")
            .remove(key);
    }

    #[test]
    fn legacy_instrument_tags_are_rejected() {
        // schema-rejection-test
        for tag in [
            "yo_y_inflation_swap",
            "target_redemption_note",
            "inverse_floater",
            "equity_trs",
            "fi_trs",
            "fixed_income_trs",
        ] {
            let error = serde_json::from_value::<InstrumentJson>(serde_json::json!({
                "type": tag,
                "spec": {}
            }))
            .expect_err("legacy instrument tags must be rejected");
            assert!(
                error.to_string().contains("unknown variant")
                    || error.to_string().contains("did not match any variant"),
                "unexpected error for {tag}: {error}"
            );
        }
    }

    #[test]
    fn test_basis_swap_defaults_when_optional_fields_omitted() {
        use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};

        let start = Date::from_calendar_date(2026, Month::January, 1).expect("Valid test date");
        let end = Date::from_calendar_date(2027, Month::January, 1).expect("Valid test date");

        let primary_leg = FloatLegSpec {
            end_of_month: false,
            fixing_calendar_id: None,
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: CurveId::new("USD-SOFR-3M"),
            discount_curve_id: CurveId::new("USD-OIS"),
            start,
            end,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("usny".into()),
            stub: StubKind::ShortFront,
            spread_bp: Decimal::from(5),
            payment_lag_days: 0,
            reset_lag_days: 0,
            compounding: Default::default(),
        };
        let reference_leg = FloatLegSpec {
            end_of_month: false,
            fixing_calendar_id: None,
            index_id: "USD-SOFR-1M".into(),
            forward_curve_id: CurveId::new("USD-SOFR-1M"),
            discount_curve_id: CurveId::new("USD-OIS"),
            start,
            end,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("usny".into()),
            stub: StubKind::ShortFront,
            spread_bp: Decimal::ZERO,
            payment_lag_days: 0,
            reset_lag_days: 0,
            compounding: Default::default(),
        };
        let swap = BasisSwap::new(
            "BASIS-DEFAULTS",
            Money::from((10_000_000_i64, Currency::USD)),
            primary_leg,
            reference_leg,
        )
        .expect("BasisSwap construction should succeed in test");
        let mut json = serde_json::to_value(InstrumentJson::BasisSwap(swap))
            .expect("BasisSwap JSON serialization should succeed");
        remove_spec_key(&mut json, "allow_calendar_fallback");
        remove_spec_key(&mut json, "allow_same_curve");

        let deserialized: InstrumentJson =
            serde_json::from_value(json).expect("BasisSwap JSON deserialization should succeed");
        match deserialized {
            InstrumentJson::BasisSwap(i) => {
                assert!(!i.allow_calendar_fallback);
                assert!(!i.allow_same_curve);
                assert_eq!(
                    i.primary_leg.business_day_convention,
                    BusinessDayConvention::ModifiedFollowing
                );
                assert_eq!(i.primary_leg.stub, StubKind::ShortFront);
            }
            _ => panic!("Expected BasisSwap variant"),
        }
    }

    #[test]
    fn test_cap_floor_defaults_when_optional_fields_omitted() {
        use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};

        let option = CapFloor::new(crate::instruments::rates::cap_floor::CapFloorParams {
            id: InstrumentId::new("IROPT-DEFAULTS"),
            rate_option_type: RateOptionType::Cap,
            notional: Money::from((1_000_000_i64, Currency::USD)),
            strike: 0.03,
            start_date: Date::from_calendar_date(2026, Month::January, 1).expect("Valid test date"),
            maturity: Date::from_calendar_date(2028, Month::January, 1).expect("Valid test date"),
            frequency: Some(Tenor::quarterly()),
            day_count: DayCount::Act360,
            discount_curve_id: CurveId::new("USD-OIS"),
            index_id: None,
            forward_curve_id: CurveId::new("USD-SOFR-3M"),
            vol_surface_id: CurveId::new("USD-CAPFLOOR-VOL"),
        })
        .expect("valid strike");
        let mut json = serde_json::to_value(InstrumentJson::CapFloor(option))
            .expect("CapFloor JSON serialization should succeed");
        assert_eq!(
            json.pointer("/type").and_then(serde_json::Value::as_str),
            Some("cap_floor")
        );
        remove_spec_key(&mut json, "stub");
        remove_spec_key(&mut json, "business_day_convention");

        let deserialized: InstrumentJson = serde_json::from_value(json.clone())
            .expect("CapFloor JSON deserialization should succeed");
        match deserialized {
            InstrumentJson::CapFloor(i) => {
                assert_eq!(i.stub, StubKind::ShortFront);
                assert_eq!(
                    i.business_day_convention,
                    BusinessDayConvention::ModifiedFollowing
                );
            }
            _ => panic!("Expected CapFloor variant"),
        }

        let mut rejected_json = json;
        rejected_json["type"] = serde_json::Value::String("interest_rate_option".into());
        serde_json::from_value::<InstrumentJson>(rejected_json)
            .expect_err("retired interest_rate_option tag must be rejected");
    }

    #[test]
    fn test_repo_default_business_day_convention_when_omitted() {
        use finstack_quant_core::dates::BusinessDayConvention;

        let repo = Repo::term(
            "REPO-DEFAULTS",
            Money::from((10_000_000_i64, Currency::USD)),
            CollateralSpec::new("UST-10Y", 1000.0, "UST_10Y_PRICE"),
            0.0525,
            Date::from_calendar_date(2025, Month::January, 2).expect("Valid test date"),
            Date::from_calendar_date(2025, Month::January, 9).expect("Valid test date"),
            CurveId::new("USD-OIS"),
        )
        .expect("Repo::term should succeed for test setup");
        let mut json = serde_json::to_value(InstrumentJson::Repo(repo))
            .expect("Repo JSON serialization should succeed");
        remove_spec_key(&mut json, "business_day_convention");

        let deserialized: InstrumentJson =
            serde_json::from_value(json).expect("Repo JSON deserialization should succeed");
        match deserialized {
            InstrumentJson::Repo(i) => {
                assert_eq!(
                    i.business_day_convention,
                    BusinessDayConvention::ModifiedFollowing
                );
            }
            _ => panic!("Expected Repo variant"),
        }
    }

    #[test]
    fn test_inflation_linked_bond_defaults_when_optional_fields_omitted() {
        use finstack_quant_core::dates::{BusinessDayConvention, StubKind};

        let bond = InflationLinkedBond::example().expect("example");
        let mut json = serde_json::to_value(InstrumentJson::InflationLinkedBond(bond))
            .expect("InflationLinkedBond JSON serialization should succeed");
        remove_spec_key(&mut json, "business_day_convention");
        remove_spec_key(&mut json, "stub");

        let deserialized: InstrumentJson = serde_json::from_value(json)
            .expect("InflationLinkedBond JSON deserialization should succeed");
        match deserialized {
            InstrumentJson::InflationLinkedBond(i) => {
                assert_eq!(
                    i.business_day_convention,
                    BusinessDayConvention::ModifiedFollowing
                );
                assert_eq!(i.stub, StubKind::ShortFront);
            }
            _ => panic!("Expected InflationLinkedBond variant"),
        }
    }

    #[test]
    fn test_cds_tranche_default_business_day_convention_when_omitted() {
        use finstack_quant_core::dates::BusinessDayConvention;

        let tranche = CdsTranche::example().expect("example");
        let mut json = serde_json::to_value(InstrumentJson::CdsTranche(tranche))
            .expect("CdsTranche JSON serialization should succeed");
        remove_spec_key(&mut json, "business_day_convention");

        let deserialized: InstrumentJson =
            serde_json::from_value(json).expect("CdsTranche JSON deserialization should succeed");
        match deserialized {
            InstrumentJson::CdsTranche(i) => {
                assert_eq!(
                    i.business_day_convention,
                    BusinessDayConvention::ModifiedFollowing
                );
            }
            _ => panic!("Expected CdsTranche variant"),
        }
    }

    #[test]
    fn test_cds_option_defaults_when_optional_fields_omitted() {
        let option = CdsOption::example().expect("CdsOption example is valid");
        let mut json = serde_json::to_value(InstrumentJson::CdsOption(option))
            .expect("CdsOption JSON serialization should succeed");
        remove_spec_key(&mut json, "underlying_is_index");
        remove_spec_key(&mut json, "coupon_bp");
        remove_spec_key(&mut json, "index_factor");
        remove_spec_key(&mut json, "realized_loss");

        let deserialized: InstrumentJson =
            serde_json::from_value(json).expect("CdsOption JSON deserialization should succeed");
        match deserialized {
            InstrumentJson::CdsOption(i) => {
                assert!(!i.underlying_is_index);
                assert!(i.coupon_bp.is_none());
                assert_eq!(i.index_factor, 1.0);
                assert_eq!(i.realized_loss, 0.0);
            }
            _ => panic!("Expected CdsOption variant"),
        }
    }

    #[test]
    fn test_equity_option_default_discrete_dividends_when_omitted() {
        let option = EquityOption::example().expect("EquityOption example is valid");
        let mut json = serde_json::to_value(InstrumentJson::EquityOption(option))
            .expect("EquityOption JSON serialization should succeed");
        remove_spec_key(&mut json, "discrete_dividends");

        let deserialized: InstrumentJson =
            serde_json::from_value(json).expect("EquityOption JSON deserialization should succeed");
        match deserialized {
            InstrumentJson::EquityOption(i) => {
                assert!(i.discrete_dividends.is_empty());
            }
            _ => panic!("Expected EquityOption variant"),
        }
    }

    /// Verifies that every registry example validates against the generated root schema.
    #[test]
    fn test_instrument_schema_union_parity() {
        let entries = instrument_registry();
        assert_eq!(entries.len(), INSTRUMENT_TYPES.len());
        for entry in entries {
            for envelope in entry.examples().expect("registry example builds") {
                let type_schema = format!("{}.schema.json", entry.tag);
                for selector in ["instrument.schema.json", &type_schema] {
                    let failures = crate::schema::validate(selector, &envelope)
                        .unwrap_or_else(|err| panic!("{} schema {selector}: {err}", entry.tag));
                    assert!(
                        failures.is_empty(),
                        "{} schema {selector}: {failures:?}",
                        entry.tag
                    );
                }
            }
        }
    }

    #[test]
    fn test_loader_builds_non_legacy_type() {
        // RevolvingCredit is in the registry but was absent from the old statements
        // `Generic` brute-force list (Bond/IRS/TermLoan/Deposit/FRA/Repo). It must
        // build through the canonical registry.
        let rcf = crate::instruments::fixed_income::revolving_credit::RevolvingCredit::example()
            .expect("example RevolvingCredit should construct");
        let tagged = serde_json::to_value(InstrumentEnvelope::new(
            InstrumentJson::RevolvingCredit(rcf),
        ))
        .expect("InstrumentJson serialization should succeed in test");

        let provider = load(&tagged.to_string());
        assert!(
            provider.is_ok(),
            "revolving_credit must build via the canonical registry"
        );
    }

    #[test]
    fn test_loader_rejects_unknown_type() {
        let provider = load(
            &serde_json::json!({
                "schema": "finstack_quant.instrument/1",
                "instrument": {"type": "not_a_real_instrument", "spec": {}}
            })
            .to_string(),
        );
        assert!(provider.is_err(), "unknown type tag must error");
    }

    // ── W48: input-size cap regression tests ────────────────────────────────

    /// The strict loader must return a clear `Err` (not panic / OOM) when the
    /// input stream exceeds `MAX_JSON_BYTES`.
    #[test]
    fn test_loader_rejects_oversized_input() {
        let oversized = " ".repeat(MAX_JSON_BYTES + 1);

        let result = load(&oversized);
        assert!(
            result.is_err(),
            "the loader must reject input larger than MAX_JSON_BYTES"
        );

        let err_msg = result.err().unwrap().to_string();
        assert!(
            err_msg.contains("exceeds limit"),
            "error message should name the size limit, got: {err_msg}"
        );
    }

    /// A valid, normal-sized instrument JSON must still load successfully after
    /// the byte-cap guard is in place.
    #[test]
    fn test_loader_accepts_normal_sized_input() {
        let json = r#"{
            "schema": "finstack_quant.instrument/1",
            "instrument": {
                "type": "bond",
                "spec": {
                    "id": "BOND-SIZE-OK",
                    "notional": { "amount": "1000000", "currency": "USD" },
                    "issue_date": "2024-01-01",
                    "maturity": "2034-01-01",
                    "cashflow_spec": {
                        "fixed": {
                            "coupon_type": "cash",
                            "rate": "0.05",
                            "frequency": { "count": 6, "unit": "months" },
                            "day_count": "30_360",
                            "business_day_convention": "following",
                            "calendar_id": "weekends_only",
                            "stub": "none",
                            "end_of_month": false,
                            "payment_lag_days": 0
                        }
                    },
                    "quote_compounding": {"periodic": 2},
                    "discount_curve_id": "USD-OIS",
                    "credit_curve_id": null,
                    "call_put": null,

                    "attributes": { "tags": [], "meta": {} },
                    "settlement_days": null,
                    "ex_coupon_days": null
                }
            }
        }"#;

        let result = load(json);
        assert!(
            result.is_ok(),
            "the loader must accept valid normal-sized input"
        );
        assert_eq!(result.unwrap().id(), "BOND-SIZE-OK");
    }

    /// Loading exactly `MAX_JSON_BYTES` of whitespace (invalid JSON
    /// but within the size limit) must fail with a parse error, not a size
    /// error.  This confirms the boundary condition is `> MAX_JSON_BYTES`,
    /// not `>= MAX_JSON_BYTES`.
    #[test]
    fn test_loader_at_exact_limit_gives_parse_error_not_size_error() {
        let exactly_at_limit = " ".repeat(MAX_JSON_BYTES);
        let result = load(&exactly_at_limit);
        // Must fail (all spaces is not valid JSON), but the error must NOT
        // mention the size limit — it should be a JSON parse error.
        assert!(result.is_err());
        let err_msg = result.err().unwrap().to_string();
        assert!(
            !err_msg.contains("exceeds limit"),
            "at exact limit the error should be a parse error, not a size-limit error, got: {err_msg}"
        );
    }

    #[cfg(feature = "json-schema")]
    #[test]
    fn every_registered_instrument_has_a_distinct_index_summary() {
        let mut seen: std::collections::BTreeMap<&str, &str> = std::collections::BTreeMap::new();
        for entry in instrument_registry() {
            let summary = entry.artifact.summary;
            assert!(
                !summary.is_empty(),
                "instrument {} has no index summary",
                entry.tag
            );
            if let Some(other) = seen.insert(summary, entry.tag) {
                panic!("{} and {} share an index summary", other, entry.tag);
            }
        }
    }

    #[test]
    fn instrument_registry_is_cached_and_json_of_dispatches_plain_and_boxed() {
        let first = instrument_registry();
        let second = instrument_registry();
        assert!(std::ptr::eq(first.as_ptr(), second.as_ptr()));
        assert_eq!(first.len(), INSTRUMENT_TYPES.len());

        let bond = Bond::example().expect("bond example");
        assert!(matches!(
            instrument_json_of(&bond),
            Some(InstrumentJson::Bond(_))
        ));

        let composite = CompositeInstrument::example().expect("composite example");
        assert!(matches!(
            instrument_json_of(&composite),
            Some(InstrumentJson::Composite(_))
        ));
    }
}

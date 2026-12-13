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
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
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
    (arc plain $value:expr_2021) => { std::sync::Arc::new($value.clone()) as std::sync::Arc<dyn Instrument> };
    (arc boxed $value:expr_2021) => { std::sync::Arc::new((**$value).clone()) as std::sync::Arc<dyn Instrument> };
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
                    #[derive(schemars::JsonSchema)]
                    #[serde(
                        rename_all = "snake_case",
                        tag = "type",
                        content = "spec",
                        deny_unknown_fields
                    )]
                    #[schemars(rename = $tag)]
                    pub(crate) enum Wire<'a> {
                        #[serde(rename = $tag)]
                        Instrument(std::borrow::Cow<'a, $ty>),
                    }
                }
            )*
        }

        /// Canonical tagged union of all supported instrument serde types.
        #[derive(Debug, Clone, Serialize, Deserialize)]
        #[derive(schemars::JsonSchema)]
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

            /// Box a payload without domain validation; callers must validate before pricing.
            pub(crate) fn into_boxed_unchecked(self) -> Box<dyn Instrument> {
                match self {
                    $(Self::$variant(instrument) => instrument_payload!(boxed $kind instrument),)*
                }
            }

            /// Clone a payload directly into a shared trait object.
            pub(crate) fn clone_arc(&self) -> std::sync::Arc<dyn Instrument> {
                match self {
                    $(Self::$variant(instrument) => instrument_payload!(arc $kind instrument),)*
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

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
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

fn opt_f64_bits_eq_finite(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => x.is_finite() && x.to_bits() == y.to_bits(),
        _ => false,
    }
}

fn equity_bitwise_eq_and_finite(a: &Equity, b: &Equity) -> bool {
    a.id == b.id
        && a.ticker == b.ticker
        && a.currency == b.currency
        && opt_f64_bits_eq_finite(a.quantity, b.quantity)
        && opt_f64_bits_eq_finite(a.quoted_spot, b.quoted_spot)
        && a.spot_id == b.spot_id
        && a.div_yield_id == b.div_yield_id
        && a.discount_curve_id == b.discount_curve_id
        && a.discrete_dividends.len() == b.discrete_dividends.len()
        && a.discrete_dividends
            .iter()
            .zip(&b.discrete_dividends)
            .all(|((d1, v1), (d2, v2))| d1 == d2 && v1.is_finite() && v1.to_bits() == v2.to_bits())
        && a.instrument_pricing_overrides.is_empty()
        && b.instrument_pricing_overrides.is_empty()
        && a.metric_pricing_overrides.is_empty()
        && b.metric_pricing_overrides.is_empty()
        && a.scenario_pricing_overrides.is_empty()
        && b.scenario_pricing_overrides.is_empty()
        && a.attributes == b.attributes
}

impl InstrumentJson {
    // Both definitions would carry the same schema marker in an envelope.
    // Comparing the tagged payloads avoids cloning either subtree.
    pub(crate) fn same_definition(&self, other: &Self) -> Result<bool> {
        if std::ptr::eq(self, other) {
            return Ok(true);
        }
        if std::mem::discriminant(self) != std::mem::discriminant(other) {
            return Ok(false);
        }
        if let (Self::Equity(a), Self::Equity(b)) = (self, other)
            && equity_bitwise_eq_and_finite(a, b)
        {
            return Ok(true);
        }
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
#[path = "tests/json_loader.rs"]
mod tests;

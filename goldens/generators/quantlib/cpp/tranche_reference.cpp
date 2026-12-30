// QuantLib C++ reference for CDS tranche goldens.
//
// The Python QuantLib package exposes no synthetic CDO; the C++ library does,
// under ql/experimental/credit. This program prices one tranche of a
// homogeneous pool under a one-factor Gaussian copula at flat correlation and
// prints JSON for goldens/generators/quantlib/tranche.py, which owns every input.
//
// Usage:
//   tranche_reference <valuation yyyy-mm-dd> <maturity yyyy-mm-dd> <names>
//                     <hazard> <recovery> <correlation> <attach> <detach>
//                     <discount rate> <running coupon>
//
// Hazard and discount rates are flat and continuous on Act/365F. Expected
// tranche loss is reported as a fraction of the tranche notional at the
// maturity date, from two QuantLib loss models: the recursive model (exact
// conditional loss distribution, 25-point Gauss-Hermite factor quadrature) and
// the bucketed homogeneous-pool model (midpoint factor rule), as an independent
// check. The protection buyer's DV01 is the central difference of
// MidPointCDOEngine NPVs under a +/-1bp parallel move of the discount rate,
// per unit of tranche notional, on a quarterly Act/360 schedule from the
// valuation date (weekends-only calendar, Following).

#include <ql/currencies/america.hpp>
#include <ql/experimental/credit/basket.hpp>
#include <ql/experimental/credit/constantlosslatentmodel.hpp>
#include <ql/experimental/credit/defaultprobabilitykey.hpp>
#include <ql/experimental/credit/homogeneouspooldef.hpp>
#include <ql/experimental/credit/issuer.hpp>
#include <ql/experimental/credit/midpointcdoengine.hpp>
#include <ql/experimental/credit/pool.hpp>
#include <ql/experimental/credit/recursivelossmodel.hpp>
#include <ql/experimental/credit/syntheticcdo.hpp>
#include <ql/quotes/simplequote.hpp>
#include <ql/settings.hpp>
#include <ql/termstructures/credit/flathazardrate.hpp>
#include <ql/termstructures/yield/flatforward.hpp>
#include <ql/time/calendars/weekendsonly.hpp>
#include <ql/time/daycounters/actual360.hpp>
#include <ql/time/daycounters/actual365fixed.hpp>
#include <ql/time/schedule.hpp>
#include <ql/version.hpp>

#include <cstdio>
#include <iostream>
#include <string>
#include <vector>

using namespace QuantLib;

namespace {

Date parse_date(const std::string& iso) {
    const int year = std::stoi(iso.substr(0, 4));
    const int month = std::stoi(iso.substr(5, 2));
    const int day = std::stoi(iso.substr(8, 2));
    return {static_cast<Day>(day), static_cast<Month>(month), static_cast<Year>(year)};
}

}  // namespace

int main(int argc, char** argv) {
    if (argc != 11) {
        std::cerr << "usage: tranche_reference <valuation> <maturity> <names> <hazard> <recovery> "
                     "<correlation> <attach> <detach> <discount rate> <running coupon>\n";
        return 2;
    }
    const Date valuation = parse_date(argv[1]);
    const Date maturity = parse_date(argv[2]);
    const Size names = std::stoul(argv[3]);
    const Real hazard = std::stod(argv[4]);
    const Real recovery = std::stod(argv[5]);
    const Real correlation = std::stod(argv[6]);
    const Real attach = std::stod(argv[7]);
    const Real detach = std::stod(argv[8]);
    const Real discount_rate = std::stod(argv[9]);
    const Real coupon = std::stod(argv[10]);

    Settings::instance().evaluationDate() = valuation;

    auto curve = ext::make_shared<FlatHazardRate>(valuation, hazard, Actual365Fixed());
    const DefaultProbKey key = NorthAmericaCorpDefaultKey(USDCurrency(), SeniorSec, Period(), 1.0);
    std::vector<std::pair<DefaultProbKey, Handle<DefaultProbabilityTermStructure>>> probabilities{
        {key, Handle<DefaultProbabilityTermStructure>(curve)}};

    auto pool = ext::make_shared<Pool>();
    std::vector<std::string> issuer_names;
    for (Size i = 0; i < names; ++i) {
        issuer_names.push_back("issuer-" + std::to_string(i));
        pool->add(issuer_names.back(), Issuer(probabilities), key);
    }
    const std::vector<Real> notionals(names, 1.0);
    const std::vector<Real> recoveries(names, recovery);
    Handle<Quote> rho(ext::make_shared<SimpleQuote>(correlation));

    auto latent = ext::make_shared<GaussianConstantLossLM>(
        rho, recoveries, LatentModelIntegrationType::GaussianQuadrature, names,
        GaussianCopulaPolicy::initTraits());

    auto basket = ext::make_shared<Basket>(valuation, issuer_names, notionals, pool, attach, detach);
    const Real tranche_notional = basket->trancheNotional();

    // Bucket width of one name's loss over the tranche's [0, detach] span and a
    // fine factor grid, so the bucketing error sits well below the reference's.
    const Size buckets = static_cast<Size>(detach * names * 1000);
    basket->setLossModel(
        ext::make_shared<HomogGaussPoolLossModel>(latent, buckets, 7.0, -7.0, 2000));
    const Real homogeneous = basket->expectedTrancheLoss(maturity) / tranche_notional;

    basket->setLossModel(ext::make_shared<RecursiveLossModel<GaussianCopulaPolicy>>(latent));
    const Real recursive = basket->expectedTrancheLoss(maturity) / tranche_notional;

    auto rate = ext::make_shared<SimpleQuote>(discount_rate);
    Handle<YieldTermStructure> discount(
        ext::make_shared<FlatForward>(valuation, Handle<Quote>(rate), Actual365Fixed(), Continuous));
    const Schedule schedule(valuation, maturity, Period(3, Months), WeekendsOnly(), Following,
                            Following, DateGeneration::Forward, false);
    SyntheticCDO cdo(basket, Protection::Buyer, schedule, 0.0, coupon, Actual360(), Following);
    cdo.setPricingEngine(ext::make_shared<MidPointCDOEngine>(discount));
    // The engine does not observe its discount curve, so each bump forces a reprice.
    auto npv = [&](Real shifted) {
        rate->setValue(shifted);
        cdo.recalculate();
        return cdo.NPV();
    };
    const Real dv01 = (npv(discount_rate + 1e-4) - npv(discount_rate - 1e-4)) / 2.0 / tranche_notional;

    std::printf(
        "{\"quantlib_version\": \"%s\", \"recursive_el_fraction\": %.17g, "
        "\"homogeneous_el_fraction\": %.17g, \"midpoint_dv01_per_unit\": %.17g}\n",
        QL_VERSION, recursive, homogeneous, dv01);
    return 0;
}

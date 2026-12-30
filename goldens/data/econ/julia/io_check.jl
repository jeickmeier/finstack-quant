# Run in the pinned Julia 1.13.5 project. Only the external package's public API is used.
# Independent references and differences in io.md.
# All data below are synthetic. The study prints observed public outputs and absolute errors.
import MacroEconometricModels as Econ
using LinearAlgebra: SingularException
using SparseArrays: issparse
using Test: @test_throws
println("Julia ", VERSION, " MacroEconometricModels ", pkgversion(Econ))
@assert VERSION == v"1.13.5"
@assert pkgversion(Econ) == v"2.1.0"

const observations = Dict{String,Float64}()
function compare(label, actual, target)
    @assert !haskey(observations, label)
    @assert size(actual) == size(target)
    gap = maximum(abs.(actual .- target))
    observations[label] = gap
    println(gap <= 1e-12 ? "MATCH " : "DIFFERENCE ", label, " maxAbs=", gap, " observed=", actual)
end

function two_sector()
    io = Econ.IOData([20.0 5.0;20.0 0.0], reshape([75.0,30.0],2,1), [60.0 45.0]; sectors=["A","B"])
    compare("hand.output", Econ.leontief(io).x,[100.,50.])
    compare("hand.technical", Econ.technical_coefficients(io), [0.2 0.1; 0.2 0.0])
    compare("hand.allocation", Econ.allocation_coefficients(io), [0.2 0.05; 0.4 0.0])
    compare("hand.demand", Econ.io_impact(io,[7.8,0.]).by_sector,[10.,2.])
    compare("hand.value_added", Econ.io_impact(io,[7.8,0.]; kind=:va).by_sector,[6.,1.8])
    compare("hand.cost_push", Econ.io_price_model(io;dva=[0.078,0.],mode=:leontief).dp,[0.10,0.01])
    compare("hand.ghosh", Econ.io_price_model(io;dva=[0.078,0.],mode=:ghosh).dp,[0.10,0.04])
    links = Econ.io_linkages(io;forward=:ghosh)
    compare("hand.rasmussen_backward",links.Ui,[1.1428571428571428,0.8571428571428571])
    compare("hand.rasmussen_forward",links.Uj,[0.9333333333333333,1.0666666666666667])
    @assert links.classification == [:backward, :forward]
    stats = Econ.io_network_stats(io)
    compare("hand.concentration_domar", stats.herfindahl, 1.1337868480725624)
    compare("hand.upstreamness_leontief", stats.upstreamness, [1.4102564102564104,1.2820512820512822])
    compare("hand.downstreamness", stats.downstreamness, [1.5384615384615385,1.153846153846154])
    compare("hand.weighted_in", stats.in_degree, [0.3,0.2])
    compare("hand.weighted_out", stats.out_degree, [0.4,0.1])
    compare("hand.sample_dispersion", stats.multiplier_dispersion, 0.27196414661021073)
    compare("hand.propagation", stats.apl,
            [1.3986013986013985 1.3076923076923077;1.3076923076923077 2.3076923076923075])
    compare("hand.inverse", Econ.leontief_inverse(io),
            [1.282051282051282 0.1282051282051282; 0.25641025641025644 1.0256410256410258])
    compare("hand.domar", Econ.domar_weights(io), [0.9523809523809523,0.47619047619047616])
    println("CONVENTION Quant gross-output concentration 0.5555555555555556 and Ghosh upstreamness")
    mixed = Econ.io_impact(io,[8.,0.];fix=Dict("B"=>50.))
    compare("hand.fixed_change", mixed.by_sector, [10.,0.])
    compare("hand.requested_demand", mixed.dy, [8.,0.])
    @test_throws SingularException Econ.io_impact(io,[7.8,0.];closed=true)

    # The implicit factor split includes all primary income. Passing factor
    # payments net of profits instead matches the Quant calibration.
    implicit = Econ.production_network(io; mu=1.25)
    compare("implicit.cost", Econ.cost_based_domar(implicit), [0.9523809523809523,0.47619047619047616])
    compare("implicit.revenue", Econ.revenue_based_domar(implicit), [0.8911301464492955,0.428295109146173])
    explicit = Econ.production_network(io; mu=1.25, factors=[40. 35.])
    compare("explicit.cost", Econ.cost_based_domar(explicit), [1.0434782608695652,0.546583850931677])
    compare("explicit.revenue", Econ.revenue_based_domar(explicit), [0.9523809523809523,0.47619047619047616])
end

function households()
    io = Econ.IOData([20.;;], [80.;;], [40.;40.;;]; sectors=["A"], va_cats=["labor","other"])
    Econ.add_extension!(io,"employment",[5.;;]; stressors=["jobs"], unit=["positions"])
    for (kind, opened, closed) in ((:output,1.25,2.5), (:income,1.,1.), (:employment,0.0625,0.125))
        compare("open.$kind", Econ.io_multipliers(io; kind=kind).values, [opened])
        compare("closed.$kind", Econ.io_multipliers(io; kind=kind,closed=true).values, [closed])
    end
    for (mode, share, loss, ratio) in ((:complete,1.,100.,1.25), (:backward,1.,20.,0.25),
                                      (:forward,1.,100.,1.25), (:partial,0.5,55.55555555555556,0.6944444444444444))
        cut = Econ.hypothetical_extraction(io,"A"; mode=mode,share=share)
        compare("cut.$mode.loss", cut.sector_loss, [loss])
        compare("cut.$mode.gdp", cut.loss_pct_gdp, ratio)
    end
end

function reference_flows()
    names = ["food", "utilities", "services"]
    first = Econ.IOData([7.0 10 4;5 3 9;2 7 6], [17.0 8;9 16;31 7],
                        [15.0 13 18;17 9 16]; sectors=names, fd_cats=["households","other"],
                        va_cats=["labor","other"])
    impulse = [1.5,-3.0,5.0]
    direct = [0.06,-0.03,0.01]
    taxes = [-0.01,0.015,0.02]
    compare("R.output", Econ.leontief(first).x,[46.,42.,53.])
    compare("R.demand", Econ.io_impact(first, impulse).by_sector,
            [1.6652434593023244,-2.0606377180232514,5.3326595809108497])
    compare("R.cost_push", Econ.io_price_model(first;dva=direct,dtax=taxes,mode=:leontief).dp,
            [0.06194404069767441,0.006987645348837207,0.04043968023255813])
    compare("R.ghosh", Econ.io_price_model(first;dva=direct,dtax=taxes,mode=:ghosh).dp,
            [0.06280886627906976,0.00033369670542635592,0.03655220445736434])
    compare("R.multipliers",Econ.io_multipliers(first;kind=:output).values,
            [1.4842992974806202,1.7424751695736433,1.5876483769379843])
    # Julia uses all primary inputs for income and normalized final use for closure.
    compare("R.total_income", Econ.io_multipliers(first;kind=:income).values, [1.,1.,1.])
    compare("R.closed_output", Econ.io_multipliers(first;closed=true).values,
            [3.104366737610742,3.596151932793466,3.366200122854374])
    println("CONVENTION Quant uses labor income and explicit household purchases")
    # Match the economic order explicitly. The Rust study also permutes period-two labels.
    second = Econ.IOData([5.0 12 5;8 2 6;4 9 8],[14.0 10;19 17;28 12],
                         [46.,52.,61.]; sectors=names, fd_cats=["households","other"])
    d = Econ.sda(first,second;on=:output,method=:additive,
                 factors=[:fd_destination,:technology,:fd_mix,:fd_level])
    compare("R.sda_change",d.total,[0.,10.,8.])
    compare("R.sda_technology",d.effects[:technology],
            [-2.742494095049126,-2.747821325140661,3.050876055955502])
    compare("R.sda_level",d.effects[:fd_level],
            [5.8963636363636365,5.983636363636363,7.273636363636364])
    compare("R.sda_mix",d.effects[:fd_mix],
            [-3.2795614582167985,5.976514306084404,-1.562128767827582])
    compare("R.sda_destination",d.effects[:fd_destination],
            [0.1256919169023001,0.7876706554199037,-0.7623836517642702])
end

function balancing()
    hand = Econ.ras([1. 1.; 1. 1.], [3.,7.], [4.,6.])
    @assert hand.converged
    compare("hand.ras", hand.X, [1.2 1.8; 2.8 4.2])
    prior = [8.0 -2 0;2 5 -1;-3 1 8]
    rows = [8.,3.,6.]
    cols = [4.,7.,6.]
    r = Econ.ras([8.0 2 0;2 5 1;3 1 8],rows,cols;tol=1e-14,max_iter=1000)
    g = Econ.gras(prior,rows,cols;tol=1e-14,max_iter=1000)
    println("RAS converged=",r.converged," iterations=",r.iterations)
    println("GRAS converged=",g.converged," iterations=",g.iterations)
    compare("R.ras",r.X,[3.5713628619321494 4.428637138067851 0.;
                         0.17331861033251078 2.149222199229584 0.6774591904379097;
                         0.25531852773534153 0.42214066270257067 5.322540809562092])
    compare("R.gras",g.X,[8.457163210582122 -0.45716321058212334 0.;
                          0.47761968543787153 4.941356908815801 -2.418976594253674;
                          -4.934782896019995 2.5158063017663217 8.418976594253673])
    @assert r.converged && g.converged
end

function polar()
    base = Econ.IOData(fill(20.,1,1),fill(80.,1,1),[100.];sectors=["A"])
    current = Econ.IOData(fill(100.,1,1),fill(100.,1,1),[200.];sectors=["A"])
    for (method,expected) in ((:additive,[67.5,32.5]),(:multiplicative,[1.6,1.25]))
        d = Econ.sda(base,current;method=method,factors=[:technology,:final_demand])
        compare("hand.sda_$(method)",[only(d.effects[:technology]),only(d.effects[:final_demand])],expected)
    end
end

function trade_and_incidence()
    io = Econ.IOData([20. 5;20 0], [70. 5;10 20], [60. 45];
                     sectors=["A_good","B_good"], regions=["A","B"],
                     fd_cats=["A_fd","B_fd"], va_cats=["VA"])
    Econ.add_extension!(io, "CO2", [10. 10.]; stressors=["CO2"], unit=["kt"], F_Y=[1. 1.])
    compare("trade.A_to_B", Econ.bilateral_trade(io,"A","B").total, 10.)
    compare("trade.B_to_A", Econ.bilateral_trade(io,"B","A").total, 30.)
    compare("emissions.direct", Econ.intensities(io,"CO2"), [0.1 0.2])
    compare("emissions.multipliers", Econ.emission_multipliers(io,"CO2"),
            [0.1794871794871795 0.21794871794871795])
    footprint = Econ.io_footprint(io,"CO2"; by=:region)
    compare("emissions.production", footprint.production, [10. 10.])
    compare("emissions.consumption", footprint.consumption, [15.743589743589745 6.256410256410257])
    impact = Econ.io_impact(io,[7.8,0.];kind="CO2")
    compare("emissions.by_sector", impact.by_sector, [1.,0.4])
    compare("emissions.total", impact.total, 1.4)
    merged = Econ.io_aggregate(io; region_map=Dict("A"=>"ALL","B"=>"ALL"))
    compare("merged.output", merged.x, [150.])
    compare("merged.value_added", merged.va, [105.;;])
    compare("merged.consumption", Econ.io_footprint(merged,"CO2").total, [22.;;])

    net = Econ.production_network(io)
    weights = [0.9523809523809523,0.47619047619047616]
    compare("competitive.cost", Econ.cost_based_domar(net), weights)
    compare("competitive.revenue", Econ.revenue_based_domar(net), weights)
    response = Econ.baqaee_farhi(net)
    compare("competitive.hulten", response.first_order, weights)
    compare("competitive.hessian", response.second_order, [0. 0.;0. 0.])
    elasticities = Econ.bf_elasticities(net)
    compare("competitive.wage", elasticities.dlogw_dlogA, [0. 0.])
    compare("competitive.price", elasticities.dlogp_dlogA,
            [-1.282051282051282 -0.25641025641025644; -0.1282051282051282 -1.0256410256410258])
    frontier = Econ.bf_misallocation(net)
    compare("competitive.distance", frontier.distance, 0.)
    compare("competitive.harberger", frontier.second_order, 0.)
end

function supply_chain()
    io = Econ.IOData([0. 4 0;0 0 0;0 0 0], [0. 0 0;0 0 10;0 0 2], [4. 6 2];
                     sectors=["A_good","B_good","C_good"], regions=["A","B","C"],
                     fd_cats=["A_fd","B_fd","C_fd"], va_cats=["VA"])
    upstream = Econ.vertical_specialization(io,"A")
    exporter = Econ.vertical_specialization(io,"B")
    compare("chain.A_exports", upstream.gross_exports, 4.)
    compare("chain.A_onward", upstream.vs1, 4.)
    compare("chain.B_exports", exporter.gross_exports, 10.)
    compare("chain.B_import_share", exporter.vs_share, 0.4)
    compare("chain.B_domestic", exporter.domestic_content, 6.)
    compare("chain.C_exports", Econ.gross_exports(io,"C"), [0.])
    compare("chain.A_terms", Econ.export_decomposition(io,"A").terms, [0.,0.,4.,0.,0.,0.,0.,0.,0.])
    b = Econ.export_decomposition(io,"B")
    compare("chain.B_terms", b.terms, [6.,0.,0.,0.,0.,0.,4.,0.,0.])
    compare("chain.B_value_added_ratio", b.vax_ratio, 0.6)

    returning = Econ.IOData([50. 50;0 0], [30. 20;50 0], [100. 0];
                            sectors=["A_good","B_good"], regions=["A","B"],
                            fd_cats=["A_fd","B_fd"], va_cats=["VA"])
    home = Econ.export_decomposition(returning,"A")
    compare("return.A_terms", home.terms, [20.,0.,0.,50.,0.,0.,0.,0.,0.])
    compare("return.A_domestic", home.rdv, 50.)
    compare("return.A_double_counting", home.pdc, 0.)
    compare("return.B_terms", Econ.export_decomposition(returning,"B").terms,
            [0.,0.,0.,0.,0.,0.,50.,0.,0.])
end

function file_input()
    mktempdir() do dir
        path = joinpath(dir,"table.csv")
        write(path,"20,5,75\n20,0,30\n")
        @assert Econ.io_file_digest(path) == "175382a2979338258c3d9373f385956581260b12ec40ba0097d6dedea0edb801"
        io = Econ.parse_io(path; n_sectors=2, n_fd=1, sectors=["A","B"])
        @assert io.sectors == ["A","B"]
        compare("csv.output", io.x, [100.,50.])
        compare("csv.value_added", io.va, [60. 45.])
        compare("csv.impact", Econ.io_impact(io,[7.8,0.]).by_sector, [10.,2.])

        # Synthetic ICIO layout with a separate demand destination for each region.
        labelled = joinpath(dir,"ICIO2023_2020.csv")
        write(labelled, """,USA_S1,CAN_S1,USA_HFCE,CAN_HFCE,OUT
USA_S1,20,5,70,5,100
CAN_S1,20,0,10,20,50
VA,60,45,0,0,105
OUT,100,50,80,25,255
""")
        mrio = Econ.parse_io(labelled; source=:icio, check=true)
        @assert mrio.regions == ["USA","CAN"]
        compare("icio.output", mrio.x, [100.,50.])
        compare("icio.demand", mrio.Y, [70. 5;10 20])
        compare("icio.technical", Econ.technical_coefficients(mrio), [0.2 0.1;0.2 0.])
        compare("icio.exports", Econ.gross_exports(mrio,"USA"), [10.])
        compare("icio.imports", Econ.gross_exports(mrio,"CAN"), [30.])
        Econ.add_extension!(mrio, "CO2", [10. 10.]; stressors=["CO2"], unit=["kt"], F_Y=[1. 1.])
        compare("icio.impact", Econ.io_impact(mrio,[7.8,0.];kind="CO2").total, 1.4)
        net = Econ.production_network(mrio)
        result = Econ.bf_equilibrium(net; dlogA=[0.09531017980432486,0.], tol=1e-13)
        @assert result.converged
        compare("icio.productivity", result.dlogY, 0.09077159981364272)
        compare("icio.hulten", result.hulten, 0.09077159981364272)
    end
end

function nonlinear()
    single = Econ.production_network(Econ.IOData([0.;;], [100.;;], [100.]; sectors=["A"]))
    pair = Econ.IOData([0. 0;0 0], [50.;50.;;], [50. 50.]; sectors=["A","B"])
    for method in (:newton, :fixedpoint)
        baseline = Econ.bf_equilibrium(single; method=method, tol=1e-13)
        @assert baseline.converged
        compare("single.$method.baseline", baseline.dlogY, 0.)
        eq = Econ.bf_equilibrium(single; method=method, dlogA=[0.09531017980432486], tol=1e-13)
        @assert eq.converged
        compare("single.$method.output", eq.dlogY, 0.09531017980432486)
        compare("single.$method.price", eq.p, [0.9090909090909091])
    end
    # Independent CES price-index and demand controls in io.md.
    for (sigma, output, quantities, hessian, curvature) in (
        (0.5, 0.09304003126978581, [0.14183019543921782,0.04652001563489291],
         [-0.125 0.125;0.125 -0.125], -0.125),
        (2.0, 0.09984533496971612, [0.2813953842475833,-0.09984533496971614],
         [0.25 -0.25;-0.25 0.25], 0.25))
        net = Econ.production_network(pair; theta=sigma, sigma=sigma)
        compare("ces.$sigma.hessian", Econ.baqaee_farhi(net).second_order, hessian)
        compare("ces.$sigma.direction", Econ.bf_quadratic(net,[1.,0.]), curvature)
        for method in (:newton, :fixedpoint)
            eq = Econ.bf_equilibrium(net; method=method, dlogA=[0.19062035960864973,0.], tol=1e-13)
            @assert eq.converged
            compare("ces.$sigma.$method.output", eq.dlogY, output)
            compare("ces.$sigma.$method.quantities", eq.dlog_x, quantities)
            compare("ces.$sigma.$method.prices", eq.p, [0.8264462809917356,1.])
            compare("ces.$sigma.$method.wage", eq.w, [1.])
            compare("ces.$sigma.$method.hulten", eq.hulten, 0.09531017980432486)
        end
    end
end

function sparse_controls()
    # These four industries also drive Quant's sparse forward and transposed solves.
    io = Econ.IOData([10. 20 10 0;20 20 0 0;10 0 0 10;0 10 20 10],
                     [60.;60.;80.;60.;;], [60. 50 70 80]; sectors=["A","B","C","D"])
    compare("four.inverse", Econ.leontief_inverse(io),
            [1.1912013536379016 0.29949238578680204 0.1218274111675127 0.013536379018612522;
             0.29780033840947545 1.3248730964467004 0.030456852791878174 0.003384094754653131;
             0.12521150592216582 0.04568527918781726 1.0355329949238579 0.11505922165820644;
             0.06091370558375634 0.15736040609137053 0.233502538071066 1.1370558375634519])
    compare("four.demand_D", Econ.io_impact(io,[0.,0.,0.,1.]).by_sector,
            [0.013536379018612522,0.003384094754653131,0.11505922165820644,1.1370558375634519])
    compare("four.price_D", Econ.io_price_model(io;dva=[0.,0.,0.,1.],mode=:leontief).dp,
            [0.06091370558375634,0.15736040609137053,0.233502538071066,1.1370558375634519])

    # The package accepts a dense table, then stores its production network sparsely.
    wide = Econ.IOData(zeros(512,512), ones(512,1), ones(1,512);
                       sectors=["industry_$i" for i in 1:512])
    net = Econ.production_network(wide; sigma=2.)
    @assert issparse(net.Omega)
    compare("wide.domar", Econ.cost_based_domar(net)[512], 0.001953125)
    compare("wide.common", Econ.bf_quadratic(net,fill(0.1,512)), 0.)
    compare("wide.first", Econ.bf_quadratic(net,[1.;zeros(511)]), 0.001949310302734375)
end

function factors_and_nests()
    single = Econ.IOData([0.;;],[100.;;],[100.];sectors=["A"])
    growth = Econ.bf_equilibrium(Econ.production_network(single); dlogA=[0.09531017980432493],
                                 dlogL=[0.6931471805599453],dlogmu=[0.6931471805599453],tol=1e-13)
    @assert growth.converged
    compare("endowment.output", growth.dlogY, 0.7884573603642703)
    compare("endowment.wage", growth.w, [0.25])
    compare("endowment.profit", growth.profit_share, 0.5)

    two = Econ.IOData([0. 0;0 0],[50.;50.;;],[50. 50.];sectors=["A","B"])
    split = Econ.production_network(two; sigma=2., factors=[50. 0;0 50.])
    supply = Econ.bf_equilibrium(split; dlogL=[1.,0.],tol=1e-13)
    @assert supply.converged
    compare("split.output", supply.dlogY, 0.5618596072403228)
    compare("split.wages", supply.w, [0.4579799818289759,0.7550813375962908])
    compare("split.quantities", supply.dlog_x, [1.,0.])

    goods = Econ.IOData([0. 0 25;0 0 25;0 0 0],[0.;0.;100.;;],[25. 25 50];sectors=["A","B","C"])
    composite = Econ.production_network(goods; nests=:two,theta=[1.,1.,2.],epsilon=[1.,1.,0.5])
    trade = Econ.bf_equilibrium(composite; dlogA=[1.,0.,0.],tol=1e-13)
    @assert trade.converged
    compare("nested.hulten", trade.hulten, 0.25)
    compare("nested.exact", trade.dlogY, 0.2861190370241012)
    compare("nested.direction", Econ.bf_quadratic(composite,[1.,0.,0.]), 0.09375)

    # Fixed real-sector controls from the joint price and wage solve in network_equilibrium.R.
    io = Econ.IOData([20. 5;20 0],[75.;30.;;],[60. 45];sectors=["A","B"])
    for (nests, theta, prices, wages, quantities, growth, profit) in (
        (:single, [0.6,1.4], [0.888542901247423,1.074466924970556],
         [0.9804835076585078,1.0337353300840328], [0.13522107540837797,-0.08748842458852074],
         0.06570397848641238, 0.16508491387338034),
        (:two, [1.8,0.5], [0.8879152866940824,1.0718779750039726],
         [0.9934980217494875,1.0247806641247765], [0.16125068733488726,-0.12356636332264395],
         0.06686570553532713, 0.16387430182493798))
        net = Econ.production_network(io; nests=nests, theta=theta, epsilon=[0.6,1.4],
                                      eta=[0.6,1.4], sigma=1.5, mu=[1.1,1.2],
                                      factors=[30. 10;20.90909090909091 26.66666666666667])
        for method in (:newton,:fixedpoint)
            eq = Econ.bf_equilibrium(net; method=method,dlogA=[0.1,-0.05],dlogL=[0.03,-0.04],
                                      dlogmu=[-0.01,0.02],tol=1e-13)
            @assert eq.converged
            compare("R.$nests.$method.prices", eq.p[1:2], prices)
            compare("R.$nests.$method.wages", eq.w, wages)
            compare("R.$nests.$method.quantities", eq.dlog_x, quantities)
            compare("R.$nests.$method.output", eq.dlogY, growth)
            compare("R.$nests.$method.profit", eq.profit_share, profit)
        end
    end
end

function distortions()
    io = Econ.IOData([0. 0;0 0],[50.;50.;;],[50. 50.];sectors=["A","B"])
    net = Econ.production_network(io; mu=[2.,1.])
    eq = Econ.bf_equilibrium(net; dlogmu=[1.,0.],tol=1e-13)
    @assert eq.converged
    compare("wedge.output", eq.dlogY, -0.26338251539014146)
    compare("wedge.prices", eq.p, [2.145521218972697,0.7892931470571475])
    compare("wedge.profit", eq.profit_share, 0.4080301397071394)
    pieces = Econ.bf_wedge_decomp(net; dlogmu=[1.,0.],tol=1e-13)
    compare("wedge.technology", pieces.technology, 0.)
    compare("wedge.markup", pieces.allocative_mu, -0.5)
    compare("wedge.factor", pieces.allocative_factor, 0.23661748460985857)
    compare("wedge.allocative", pieces.allocative, -0.26338251539014146)
    compare("wedge.factor_revenue", pieces.Lambda_rev, [0.75])
    removal = Econ.bf_equilibrium(net; dlogmu=[-0.6931471805599453,0.],tol=1e-13)
    @assert removal.converged
    compare("wedge.removal", removal.dlogY, 0.0588915178281918)
    for (point, slope) in ((:efficient,0.),(:observed,-0.11552453009332421))
        mis = Econ.bf_misallocation(net; point=point,hessian=:full)
        # This public method uses its own solver tolerance. See incidence.rs for the distance budget.
        @assert abs(mis.distance - 0.0588915178281918) <= 1e-10
        compare("wedge.$point.slope", mis.first_order, slope)
        compare("wedge.$point.harberger", mis.second_order, 0.06005662673977517)
        compare("wedge.$point.hessian", mis.H_mu, [-0.25 0.25;0.25 -0.25])
        compare("wedge.$point.direction",
                Econ.bf_wedge_quadratic(net,[0.6931471805599453,0.];point=point), -0.12011325347955035)
    end
    println("CONVENTION Julia returns efficient curvature at both points here. ",
            "Quant observed markup curvature is -0.10676733642626697.")
end

two_sector()
households()
reference_flows()
balancing()
polar()
trade_and_incidence()
supply_chain()
file_input()
nonlinear()
sparse_controls()
factors_and_nests()
distortions()
println("SUMMARY under_1e-12=",count(<=(1e-12),values(observations)),
        "/",length(observations)," worst=",maximum(values(observations)))
@assert maximum(values(observations)) <= 1e-12

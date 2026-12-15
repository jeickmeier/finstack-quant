# Independently authored comparison on the Finstack RD fixtures. No project
# dependencies beyond the public MacroEconometricModels package and Julia stdlib.
using MacroEconometricModels: MacroEconometricModels, estimate_rdd
using LinearAlgebra: Diagonal, norm
using Printf: @printf

# Input and references from finstack-quant/econ/tests/golden/rd.json
# R 4.6.1 stats::lm.wfit, checked with rdrobust 2.1.2, kernel triangular,
# order 1 (pilot 2), HC0, 95% normal intervals, ties go to the right.
x = [-4.5,-4,-3.5,-2.9,-2,-1.5,-1,-0.3,0,0.2,0.8,1.4,1.9,2.8,3.5,4,4.5]
y = [-3,-2.2,-1.9,-0.2,-1.2,0.6,0.2,1.4,4,4.3,3.9,5.8,5,7.3,7,8.9,9]
d = Float64[0,1,0,1,0,0,1,0,1,1,0,1,1,0,1,0,1]
# h, b, design, conventional, corrected, conventional SE, robust SE,
# conventional CI endpoints, robust CI endpoints, conventional first stage.
references = [
 (3.5,4.5,:sharp,2.3835250835618877,2.3492067307679014,0.32976204134600495,0.34343157273786057,1.73720335905531,3.0298468080684655,1.6760932170477472,3.0223202444880557,nothing),
 (3.5,4.5,:fuzzy,3.3461783733885402,3.1532434513666829,1.7758149046423779,1.7783765136691121,-0.13435488291994968,6.82671162969703,-0.33231046637667871,6.6387973691100441,0.71231261982850835),
 (4.5,3.5,:sharp,2.3612172951552921,1.9223770913904721,0.31943175102922972,0.50747589866432818,1.7351425676194367,2.9872920226911477,0.92774260698629107,2.9170115757946533,nothing),
 (4.5,3.5,:fuzzy,3.5469218826456856,2.0965535920710816,2.0958953348661575,2.9219115548881716,-0.56095748905749776,7.654801254348869,-3.6302878215211618,7.8233950056633255,0.66570885214817188),
 (4.0,4.0,:sharp,2.4066905397770566,2.2128683236586113,0.31850541162398316,0.2925591391215428,1.7824314041129448,3.0309496754411684,1.6394629476323446,2.786273699684878,nothing),
 (4.0,4.0,:fuzzy,3.7598386531676704,2.365505868149862,2.3513797030211845,1.8318924183216436,-0.8487808787323381,8.3684581850676789,-1.2249372953125408,5.9559490316122652,0.64010473900240794),
]
close(a,b) = abs(a-b) <= 1e-10 + 1e-8*abs(b)
fit(y, x, fuzzy, h, b) = estimate_rdd(y,x; cutoff=0.0, kernel=:triangular,
                                     p=1, h, b, conf_level=0.95, fuzzy)

# Diagnostic only. Compare the influence weights under alternative residual
# conventions. Agreement is an empirical observation on these inputs.
function sharp_diagnostic(x,y,h,b)
    sums = zeros(4)
    for take in (x .< 0, x .>= 0)
        z, response = x[take], y[take]
        A = [ones(length(z)) z]
        B = [A z.^2]
        W(t) = Diagonal(sqrt.(max.(1 .- abs.(z)/t, 0)))
        L = (W(h)*A) \ Matrix(W(h))
        P = (W(b)*B) \ Matrix(W(b))
        weights = L[1,:] - (L*(z.^2))[1]*P[3,:]
        main = response - A*(L*response)
        pilot = response - B*(P*response)
        sums .+= [norm(weights .* residual)^2 for residual in
            (pilot, main, main .* (abs.(z) .<= h), ifelse.(abs.(z) .<= h, main, pilot))]
    end
    sqrt.(sums)
end

println("Julia ",VERSION," MacroEconometricModels ",pkgversion(MacroEconometricModels))
println("Values in order: conventional, corrected, conventional SE, robust SE, conventional CI, robust CI")
for ref in references
    h,b,design = ref[1:3]
    r = fit(y,x, design == :fuzzy ? d : nothing,h,b)
    @assert (r.design,r.h,r.b,r.level,r.cutoff,r.kernel,r.p) == (design,h,b,0.95,0.0,:triangular,1)
    values = (r.tau_conventional,r.tau_bias_corrected,r.se_conventional,r.se_robust,
              r.ci_conventional...,r.ci_robust...)
    expected = ref[4:11]
    passed = close.(values,expected)
    @printf("%s h=%.1f b=%.1f n=(%d,%d) positive weights=(%d,%d)\n",
            design,h,b,r.n_left,r.n_right,count(z -> -h < z < 0,x),count(z -> 0 <= z < h,x))
    println("  Julia     ",values)
    println("  Finstack  ",expected)
    println("  Match     ",passed)
    @assert passed[1]
    if design == :sharp
        @assert all(passed[[2,3,5,6]])
        se = sharp_diagnostic(x,y,h,b)
        @assert close(se[1],ref[7])
        println("  SE diagnostics (pilot, main, main within h, mixed) ",se)
    else
        stage = fit(d,x,nothing,h,b)
        reduced = fit(y,x,nothing,h,b)
        @assert close(stage.tau_conventional,ref[12])
        @assert close(r.first_stage,stage.tau_bias_corrected)
        @assert close(r.tau_bias_corrected,reduced.tau_bias_corrected/stage.tau_bias_corrected)
        println("  first_stage Julia=",r.first_stage," Finstack=",ref[12])
    end
end

# Independent exact checks from finstack-quant/econ/tests/causal/rd.rs. Fuzzy
# treatment noise cancels in the ratio when the outcome is linear in receipt.
scores = repeat(collect(-4.:4.); inner=4)
receipt = Float64[j<(s<0 ? 1 : 3) for s in -4:4 for j in 0:3]
for treatment in (nothing,receipt)
    jump = isnothing(treatment) ? 5.0 : 4.0
    outcome = 1 .+ 2scores .+ jump .* (isnothing(treatment) ? scores .>= 0 : receipt)
    r = fit(outcome,scores,treatment,5.0,5.0)
    @assert (r.n_left,r.n_right) == (16,20)
    @assert all(close.((r.tau_conventional,r.tau_bias_corrected,r.se_conventional,r.se_robust),(jump,jump,0.,0.)))
    println("Exact ",r.design, " passed ",(r.tau_conventional,r.tau_bias_corrected,r.se_conventional,r.se_robust))
end

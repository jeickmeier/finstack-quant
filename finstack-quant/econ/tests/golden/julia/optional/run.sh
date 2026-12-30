#!/usr/bin/env bash
# Run from the workspace root. Only --install provisions optional dependencies.
set -euo pipefail
base=finstack-quant/econ/tests/golden/julia
project=$PWD/target/econ-julia/optional
export JULIA_DEPOT_PATH="${JULIA_DEPOT_PATH:-$PWD/target/econ-julia/depot:}"
export JULIA_LOAD_PATH='@:@stdlib' OPENBLAS_NUM_THREADS=1
unset PATH_LICENSE_STRING
if julia_home=$(mise where julia@1.13.5 2>/dev/null); then
  export PATH="$julia_home/bin:$PATH"
fi
cmd=(julia --startup-file=no --threads=1 --project="$project")
if [[ $# == 1 && $1 == --install ]]; then
  mkdir -p "$project"
  cp "$base"/{Project,Manifest}.toml "$project/"
  "${cmd[@]}" -e '
    VERSION == v"1.13.5" || error("Expected Julia 1.13.5")
    using Pkg
    Pkg.add([
        PackageSpec(name="JuMP", version=v"1.33.0"),
        PackageSpec(name="Ipopt", version=v"1.17.3"),
        PackageSpec(name="NonlinearSolve", version=v"4.34.2"),
        PackageSpec(name="PATHSolver", version=v"1.7.9"),
    ]; preserve=Pkg.PRESERVE_ALL)
  '
elif [[ $# != 0 || ! -f "$project/Manifest.toml" ]]; then
  echo "Provision the optional Julia project with bash $base/optional/run.sh --install" >&2
  exit 2
fi
JULIA_PKG_OFFLINE=true "${cmd[@]}" "$base/optional/solvers.jl"

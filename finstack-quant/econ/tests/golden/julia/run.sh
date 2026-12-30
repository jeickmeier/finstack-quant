#!/usr/bin/env bash
# Run from the workspace root. Historical scripts resolve their fixture paths here.
set -euo pipefail
project=finstack-quant/econ/tests/golden/julia
stage=${1:-all}
list=${2:-false}

empirical=(linear_transform gmm panel wild rd did empirical)
series=(correlogram var series)
latent=(latent latent_extended)
structural=(structural bellman structural_presets)
shared=(coverage shared)
studies=(inventory)
case "$stage" in
  8) studies+=("${empirical[@]}") ;;
  9) studies+=("${series[@]}") ;;
  10) studies+=("${latent[@]}") ;;
  11) studies+=(io) ;;
  12) studies+=("${structural[@]}") ;;
  13) studies+=("${shared[@]}") ;;
  all) studies+=("${empirical[@]}" "${series[@]}" "${latent[@]}" io "${structural[@]}" "${shared[@]}") ;;
  *) echo "Unknown Econ stage '$stage'. Choose a stage from 8 through 13, or omit --stage." >&2; exit 2 ;;
esac

for name in "${studies[@]}"; do
  path="$project/${name}_check.jl"
  if [[ ! -f "$path" ]]; then
    echo "Missing Julia study: $path" >&2
    exit 1
  fi
  if [[ "$list" == true ]]; then printf '%s\n' "$path"; fi
done
if [[ "$list" == true ]]; then exit 0; fi

# An installed optional mise tool can have a shim but no global default.
if julia_home=$(mise where julia@1.13.5 2>/dev/null); then
  export PATH="$julia_home/bin:$PATH"
fi
if ! julia --version >/dev/null 2>&1; then
  echo "Julia 1.13.5 is required. Run mise run --tool julia@1.13.5 econ-julia-test with the same flags." >&2
  exit 1
fi
if [[ "$stage" == all || "$stage" == 9 ]]; then
  Rscript --vanilla -e 'if (!requireNamespace("jsonlite", quietly=TRUE)) stop("The Julia VAR study needs R package jsonlite")'
fi

# Exclude global projects. A trailing separator retains Julia's bundled depots.
export JULIA_DEPOT_PATH="${JULIA_DEPOT_PATH:-$PWD/target/econ-julia/depot:}"
export JULIA_LOAD_PATH='@:@stdlib'
export OPENBLAS_NUM_THREADS=1
julia_cmd=(julia --startup-file=no --threads=1 --project="$project")
"${julia_cmd[@]}" -e '
    VERSION == v"1.13.5" || error("Expected Julia 1.13.5, found $VERSION")
    using Pkg
    Pkg.instantiate()
'
for name in "${studies[@]}"; do
  echo "Running ${name}_check.jl"
  "${julia_cmd[@]}" "$project/${name}_check.jl"
done
echo "Completed ${#studies[@]} Julia studies. See the comparison record for reported differences."

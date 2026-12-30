#!/usr/bin/env bash
# Run from the workspace root. Installation is opt-in, including on CI.
set -euo pipefail
golden=finstack-quant/econ/tests/golden
worksheets=finstack-quant/econ/tests/reference
stage=${1:-all}
case "$stage" in
  8|9|10|11|12|13) stages=("$stage") ;;
  all) stages=(8 9 10 11 12 13) ;;
  *) echo "Unknown Econ stage '$stage'. Choose a stage from 8 through 13, or omit --stage." >&2; exit 2 ;;
esac

root="$PWD/target/econ-r"
failures=()
if [[ ${2:-false} == true ]]; then
  # Honor the user's configured CRAN repository during provisioning.
  Rscript - "$root" "${stages[@]}" <<'RS' || failures+=(installation)
args <- commandArgs(TRUE)
lib <- args[1]
if (!dir.exists(lib) && !dir.create(lib, recursive = TRUE)) stop("Unable to create ", lib)
.libPaths(c(lib, .libPaths()))
packages <- list(
    "8" = c("survival", "plm", "systemfit"),
    "9" = c("jsonlite", "urca", "vars", "exuber", "ARDL", "panelvar", "svars"),
    "10" = c("jsonlite", "fracdiff", "x13binary"),
    "11" = "leontief",
    "12" = "stats",
    "13" = c("stats", "MASS")
)
required <- unique(unlist(packages[args[-1]], use.names = FALSE))
missing <- setdiff(required, rownames(installed.packages()))
if (length(missing)) {
    repos <- getOption("repos")
    repos[repos == "@CRAN@"] <- "https://mirror.csclub.uwaterloo.ca/CRAN/"
    install.packages(missing, lib = lib, repos = repos)
}
for (pkg in required) {
    if (!requireNamespace(pkg, quietly = TRUE)) stop("Unable to load R package ", pkg)
}
RS
fi
export R_LIBS="$root${R_LIBS:+:$R_LIBS}"
for stage in "${stages[@]}"; do
  echo "Running Econ R stage $stage"
  if [[ $stage != 10 ]]; then
    Rscript --vanilla "$golden/stage${stage}_packages.R" || failures+=("$stage")
    continue
  fi
  uv run --no-sync python "$worksheets/fractional_check.py" |
    Rscript --vanilla "$worksheets/fractional_check.R" || failures+=(10/fractional)
  uv run --no-sync python "$worksheets/x13.py" published || failures+=(10/published)
  uv run --no-sync python "$worksheets/x13.py" controls || failures+=(10/controls)
  if ! binary=$(Rscript --vanilla -e 'cat(file.path(x13binary::x13path(), "x13ashtml"))'); then
    failures+=(10/x13binary)
    continue
  fi
  if ! mkdir -p "$root" || ! capture=$(mktemp -d "$root/census.XXXXXXXX"); then
    failures+=(10/directory)
    continue
  fi
  reference="$capture/tables"
  echo "Census capture: $reference"
  if uv run --no-sync python "$worksheets/x13.py" capture "$reference" --binary "$binary"; then
    uv run --no-sync python "$worksheets/x13.py" verify "$reference" || failures+=(10/verify)
  else
    failures+=(10/capture)
  fi
done
if (( ${#failures[@]} )); then
  echo "Failed Econ R studies: ${failures[*]}" >&2
  exit 1
fi

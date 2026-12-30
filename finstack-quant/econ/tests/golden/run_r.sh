#!/usr/bin/env bash
# Run from the workspace root. Installation is opt-in, including on CI.
set -euo pipefail
golden=finstack-quant/econ/tests/golden
stage=${1:-all}
case "$stage" in
  8|9|10|11|12) stages=("$stage") ;;
  all) stages=(8 9 10 11 12) ;;
  *) echo "Unknown Econ stage '$stage'. Choose a stage from 8 through 12, or omit --stage." >&2; exit 2 ;;
esac

root="$PWD/target/econ-r"
if [[ ${2:-false} == true ]]; then
  mkdir -p "$root"
  # Honor the user's configured CRAN repository during provisioning.
  Rscript - "$root" "${stages[@]}" <<'RS'
args <- commandArgs(TRUE)
lib <- args[1]
.libPaths(c(lib, .libPaths()))
packages <- list(
    "8" = c("survival", "plm", "systemfit"),
    "9" = c("jsonlite", "urca", "vars", "exuber", "ARDL", "panelvar", "svars"),
    "10" = c("jsonlite", "fracdiff", "x13binary"),
    "11" = "leontief",
    "12" = "stats"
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
  if [[ $stage != 10 ]]; then
    Rscript --vanilla "$golden/stage${stage}_packages.R"
    continue
  fi
  uv run --no-sync python "$golden/fractional_check.py" | Rscript --vanilla "$golden/fractional_check.R"
  uv run --no-sync python "$golden/x13.py" published
  uv run --no-sync python "$golden/x13.py" controls
  binary=$(Rscript --vanilla -e 'cat(file.path(x13binary::x13path(), "x13ashtml"))')
  mkdir -p "$root"
  reference=$(mktemp -d "$root/census.XXXXXXXX")/tables
  echo "Census capture: $reference"
  uv run --no-sync python "$golden/x13.py" capture "$reference" --binary "$binary"
  uv run --no-sync python "$golden/x13.py" verify "$reference"
done

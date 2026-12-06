#!/usr/bin/env bash
set -euo pipefail

usage() {
  printf 'Usage: bash scripts/prune-targets.sh [--dry-run|--apply]\n'
  printf 'Set TUI_TARGET_MAX_AGE_DAYS to a positive whole number (default: 1).\n'
}

report_cleanup() {
  [[ -n ${removed_targets[0]:-} ]] || return 0

  local size
  size=$(awk -v kib="$removed_kib" 'BEGIN {
    count = split("KiB MiB GiB TiB PiB", units)
    unit = 1
    while (kib >= 1024 && unit < count) {
      kib /= 1024
      unit++
    }
    printf (unit == 1 ? "%.0f %s" : "%.1f %s"), kib, units[unit]
  }')

  printf 'Cargo cleanup freed about %s\n' "$size" >&2
  printf '  - %s\n' "${removed_targets[@]}" >&2
}

mode=${1:---dry-run}
case "$mode" in
  -h|--help) usage; exit 0 ;;
  --dry-run|--apply) ;;
  *) usage >&2; exit 2 ;;
esac
if [[ $# -gt 1 ]]; then
  usage >&2
  exit 2
fi

days=${TUI_TARGET_MAX_AGE_DAYS:-1}
if [[ ! $days =~ ^[1-9][0-9]*$ ]]; then
  printf 'TUI_TARGET_MAX_AGE_DAYS must be a positive whole number.\n' >&2
  exit 2
fi

cd -P -- "$(dirname -- "${BASH_SOURCE[0]}")/.."

removed_targets=()
removed_kib=0
trap report_cleanup EXIT

found=0
for crate in ./* ./{apps,games,libs,archive}/*; do
  target=$crate/target
  tag=$target/CACHEDIR.TAG
  [[ ! -L ${crate%/*} && ! -L $crate && -f $crate/Cargo.toml && -d $target && ! -L $target ]] || continue
  [[ -f $tag && ! -L $tag ]] || continue
  IFS= read -r signature < "$tag" || continue
  [[ $signature == 'Signature: 8a477f597d28d172789f06886806bc55' ]] || continue

  # Check descendants as well, since rebuilding may leave target's own mtime alone.
  recent=$(find "$target" -newermt "$days days ago" -print -quit)
  [[ -z $recent ]] || continue
  tracked=$(git --literal-pathspecs ls-files -- "$target")
  [[ -z $tracked ]] || continue

  found=1
  if [[ $mode == --dry-run ]]; then
    printf 'Would remove '
    du -sh "$target"
    continue
  fi

  disk_usage=$(du -sk "$target")

  # pgrep returns 1 when there are no matches. Skip cleanup if the check fails.
  if pgrep -qx 'cargo|rustc|rustdoc'; then
    printf 'Skipping target cleanup while Cargo or Rust tools are running.\n' >&2
    exit 0
  elif [[ $? != 1 ]]; then
    printf 'Could not check for running Rust tools.\n' >&2
    exit 1
  fi

  rm -rf -- "$target"
  removed_targets+=("${target#./}")
  removed_kib=$((removed_kib + ${disk_usage%%[[:space:]]*}))
done

if [[ $mode == --dry-run && $found == 0 ]]; then
  printf 'No Cargo target directories past the age cutoff.\n'
fi

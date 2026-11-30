#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
output_path="${1:-$repo_root/dist/hi-0.12.0-school-cachyos-x86_64.tar.gz}"

if [[ "$(uname -s)" != "Linux" || "$(uname -m)" != "x86_64" ]]; then
  printf 'This package must be built on Linux x86_64.\n' >&2
  exit 1
fi
ldd_version="$(ldd --version 2>/dev/null || true)"
if [[ "$ldd_version" != *"GNU libc"* ]]; then
  printf 'A glibc-based Linux system such as CachyOS is required.\n' >&2
  exit 1
fi

cargo build --release --locked --manifest-path "$repo_root/Cargo.toml"

for model in hi-v3-mixed.bpk hi-v3.bpk hi-v2.bpk; do
  if [[ ! -f "$repo_root/models/$model" ]]; then
    printf 'Missing model: models/%s\n' "$model" >&2
    exit 1
  fi
done

stage_dir="$(mktemp -d "${TMPDIR:-/tmp}/hi-school.XXXXXX")"
trap 'rm -rf "$stage_dir"' EXIT
package_dir="$stage_dir/hi-school"
mkdir -p "$package_dir/models"

cp "$repo_root/target/release/hi" "$package_dir/hi"
if command -v strip >/dev/null 2>&1; then
  strip --strip-unneeded "$package_dir/hi"
fi
cp "$repo_root/models/hi-v3-mixed.bpk" "$package_dir/models/"
cp "$repo_root/models/hi-v3.bpk" "$package_dir/models/"
cp "$repo_root/models/hi-v2.bpk" "$package_dir/models/"
cp "$repo_root/packaging/start-hi.sh" "$package_dir/start-hi.sh"
cp "$repo_root/packaging/START-HERE.txt" "$package_dir/START-HERE.txt"
cp "$repo_root/docs/school-test.md" "$package_dir/SCHOOL-TEST.md"
cp "$repo_root/LICENSE" "$package_dir/LICENSE"
chmod +x "$package_dir/hi" "$package_dir/start-hi.sh"

(
  cd "$package_dir"
  sha256sum hi models/hi-v3-mixed.bpk models/hi-v3.bpk models/hi-v2.bpk > SHA256SUMS
)

output_dir="$(dirname "$output_path")"
mkdir -p "$output_dir"
output_path="$(cd "$output_dir" && pwd)/$(basename "$output_path")"
tar -C "$stage_dir" -czf "$output_path" hi-school
printf 'Created %s\n' "$output_path"
sha256sum "$output_path"

#!/usr/bin/env bash
set -euo pipefail

package_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
cd "$package_dir"

if [[ ! -f ./hi ]]; then
  printf 'HI executable not found. Keep this script in the unpacked HI folder.\n' >&2
  exit 1
fi
if [[ ! -f ./models/hi-v3-mixed.bpk ]]; then
  printf 'Model not found: models/hi-v3-mixed.bpk\n' >&2
  exit 1
fi

chmod +x ./hi
port="${HI_PORT:-4173}"
if [[ ! "$port" =~ ^[1-9][0-9]{0,4}$ ]] || (( port > 65535 )); then
  printf 'Invalid port: %s\n' "$port" >&2
  exit 1
fi

printf 'HI Chess: http://127.0.0.1:%s\n' "$port"
printf 'Game logs: %s/logs\n' "$package_dir"
exec ./hi app --port "$port" "$@"

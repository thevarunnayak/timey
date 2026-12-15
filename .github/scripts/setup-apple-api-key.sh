#!/usr/bin/env bash
set -euo pipefail

# Materializes APPLE_API_KEY_P8 (raw PEM or base64-encoded .p8) to a restricted
# temporary file for Tauri bundler and xcrun notarytool, exporting APPLE_API_KEY_PATH.

if [ -z "${APPLE_API_KEY_P8:-}" ]; then
  exit 0
fi

if [ -z "${APPLE_API_KEY:-}" ]; then
  echo "::error::APPLE_API_KEY must be set when APPLE_API_KEY_P8 is provided."
  exit 1
fi

key_dir="${RUNNER_TEMP:-/tmp}/apple-notary"
mkdir -p "$key_dir"
chmod 700 "$key_dir"

key_path="${key_dir}/AuthKey_${APPLE_API_KEY}.p8"
if printf '%s' "$APPLE_API_KEY_P8" | grep -q "BEGIN PRIVATE KEY"; then
  printf '%s\n' "$APPLE_API_KEY_P8" > "$key_path"
else
  if ! printf '%s' "$APPLE_API_KEY_P8" | base64 --decode > "$key_path" 2>/dev/null; then
    printf '%s' "$APPLE_API_KEY_P8" | base64 -D > "$key_path"
  fi
fi

chmod 600 "$key_path"

if ! grep -q "BEGIN PRIVATE KEY" "$key_path"; then
  rm -f "$key_path"
  echo "::error::APPLE_API_KEY_P8 did not decode to a valid PKCS#8 PEM private key."
  exit 1
fi

if [ -n "${GITHUB_ENV:-}" ]; then
  echo "APPLE_API_KEY_PATH=${key_path}" >> "$GITHUB_ENV"
else
  echo "$key_path"
fi

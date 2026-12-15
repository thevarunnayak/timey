#!/usr/bin/env bash
set -euo pipefail

# Submits a signed macOS DMG to Apple's notarization service and staples the
# ticket if it is not already stapled.

dmg_path="${1:?Usage: notarize-macos-dmg.sh <path-to-dmg>}"

if [ ! -s "$dmg_path" ]; then
  echo "::error::DMG not found or empty: $dmg_path"
  exit 1
fi

if xcrun stapler validate "$dmg_path" >/dev/null 2>&1; then
  echo "DMG already has a valid stapled notarization ticket: $dmg_path"
  exit 0
fi

echo "Submitting DMG for Apple notarization: $dmg_path"

auth_args=()
if [ -n "${APPLE_API_KEY:-}" ] && [ -n "${APPLE_API_ISSUER:-}" ] && [ -n "${APPLE_API_KEY_PATH:-}" ]; then
  auth_args=(--key "$APPLE_API_KEY_PATH" --key-id "$APPLE_API_KEY" --issuer "$APPLE_API_ISSUER")
elif [ -n "${APPLE_ID:-}" ] && [ -n "${APPLE_PASSWORD:-}" ] && [ -n "${APPLE_TEAM_ID:-}" ]; then
  auth_args=(--apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" --team-id "$APPLE_TEAM_ID")
else
  echo "::error::Missing Apple notarization credentials for xcrun notarytool."
  exit 1
fi

notary_output="$(xcrun notarytool submit "$dmg_path" "${auth_args[@]}" --wait --output-format json)"
echo "$notary_output"

if ! printf '%s' "$notary_output" | grep -q '"status"[[:space:]]*:[[:space:]]*"Accepted"'; then
  submission_id="$(printf '%s' "$notary_output" | sed -nE 's/.*"id"[[:space:]]*:[[:space:]]*"([^"]+)".*/\1/p' | head -n1)"
  if [ -n "$submission_id" ]; then
    echo "Fetching Apple notarization log for submission: $submission_id"
    xcrun notarytool log "$submission_id" "${auth_args[@]}" || true
  fi
  echo "::error::Apple notarization did not return status Accepted for $dmg_path"
  exit 1
fi

echo "Stapling notarization ticket to DMG: $dmg_path"
xcrun stapler staple -v "$dmg_path"
xcrun stapler validate -v "$dmg_path"

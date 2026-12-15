#!/usr/bin/env bash
set -euo pipefail

# Validates that macOS Developer ID signing and notarization secrets are
# completely configured for production releases without printing secret values.

is_nonempty_token() {
  local val="${1:-}"
  val="$(printf '%s' "$val" | tr -d '[:space:]')"
  [ -n "$val" ]
}

missing=()

if ! is_nonempty_token "${APPLE_CERTIFICATE:-}"; then
  missing+=("APPLE_CERTIFICATE")
fi
if [ -z "${APPLE_CERTIFICATE_PASSWORD:-}" ]; then
  missing+=("APPLE_CERTIFICATE_PASSWORD")
fi

if is_nonempty_token "${APPLE_SIGNING_IDENTITY:-}"; then
  case "${APPLE_SIGNING_IDENTITY}" in
    "Developer ID Application:"*) ;;
    *)
      echo "::error::APPLE_SIGNING_IDENTITY must be a 'Developer ID Application: ...' identity for direct macOS DMG distribution."
      exit 1
      ;;
  esac
fi

has_api_key=false
has_any_api_key=false
if is_nonempty_token "${APPLE_API_KEY:-}" || is_nonempty_token "${APPLE_API_ISSUER:-}" || is_nonempty_token "${APPLE_API_KEY_P8:-}" || is_nonempty_token "${APPLE_API_KEY_PATH:-}"; then
  has_any_api_key=true
  if is_nonempty_token "${APPLE_API_KEY:-}" && is_nonempty_token "${APPLE_API_ISSUER:-}" && { is_nonempty_token "${APPLE_API_KEY_P8:-}" || is_nonempty_token "${APPLE_API_KEY_PATH:-}"; }; then
    has_api_key=true
  fi
fi

has_apple_id=false
has_any_apple_id=false
if is_nonempty_token "${APPLE_ID:-}" || [ -n "${APPLE_PASSWORD:-}" ] || is_nonempty_token "${APPLE_TEAM_ID:-}"; then
  has_any_apple_id=true
  if is_nonempty_token "${APPLE_ID:-}" && [ -n "${APPLE_PASSWORD:-}" ] && is_nonempty_token "${APPLE_TEAM_ID:-}"; then
    has_apple_id=true
  fi
fi

if [ "$has_any_api_key" = true ] && [ "$has_api_key" = false ]; then
  is_nonempty_token "${APPLE_API_KEY:-}" || missing+=("APPLE_API_KEY")
  is_nonempty_token "${APPLE_API_ISSUER:-}" || missing+=("APPLE_API_ISSUER")
  if ! is_nonempty_token "${APPLE_API_KEY_P8:-}" && ! is_nonempty_token "${APPLE_API_KEY_PATH:-}"; then
    missing+=("APPLE_API_KEY_P8")
  fi
fi

# Only require the remaining Apple ID fields if an App Store Connect API key is not configured
# (APPLE_TEAM_ID may legitimately be set alongside an API key).
if [ "$has_api_key" = false ] && [ "$has_any_apple_id" = true ] && [ "$has_apple_id" = false ]; then
  is_nonempty_token "${APPLE_ID:-}" || missing+=("APPLE_ID")
  [ -n "${APPLE_PASSWORD:-}" ] || missing+=("APPLE_PASSWORD")
  is_nonempty_token "${APPLE_TEAM_ID:-}" || missing+=("APPLE_TEAM_ID")
fi

if [ "$has_api_key" = false ] && [ "$has_apple_id" = false ] && [ "$has_any_api_key" = false ] && [ "$has_any_apple_id" = false ]; then
  missing+=("APPLE_API_KEY + APPLE_API_ISSUER + APPLE_API_KEY_P8 (or APPLE_ID + APPLE_PASSWORD + APPLE_TEAM_ID)")
fi

if [ "${#missing[@]}" -gt 0 ]; then
  echo "::error::Missing required macOS signing/notarization GitHub Actions secrets: ${missing[*]}"
  echo "Production releases cannot publish unsigned or unnotarized macOS artifacts."
  exit 1
fi

if [ "$has_api_key" = true ]; then
  echo "Validated macOS signing certificate secrets and App Store Connect API Key notarization credentials."
else
  echo "Validated macOS signing certificate secrets and Apple ID notarization credentials."
fi

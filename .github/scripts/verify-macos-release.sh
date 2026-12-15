#!/usr/bin/env bash
set -euo pipefail

# Verifies that a macOS DMG and the Timey.app bundle inside it are Developer ID
# signed with Hardened Runtime, notarized, and stapled before release upload.

dmg_path="${1:?Usage: verify-macos-release.sh <path-to-dmg> [app-name]}"
app_name="${2:-Timey.app}"

if [ ! -s "$dmg_path" ]; then
  echo "::error::DMG artifact missing or empty: $dmg_path"
  exit 1
fi

echo "=== Verifying DMG signature: $dmg_path ==="
codesign --verify --verbose=2 "$dmg_path"
dmg_sig_info="$(codesign -dv --verbose=4 "$dmg_path" 2>&1)"
echo "$dmg_sig_info"

if ! printf '%s\n' "$dmg_sig_info" | grep -q "Authority=Developer ID Application:"; then
  echo "::error::DMG is not signed with a Developer ID Application certificate."
  exit 1
fi

if ! printf '%s\n' "$dmg_sig_info" | grep -q "Timestamp="; then
  echo "::error::DMG signature is missing a secure timestamp."
  exit 1
fi

echo "=== Validating DMG stapled notarization ticket ==="
xcrun stapler validate -v "$dmg_path"

echo "=== Assessing DMG with Gatekeeper (spctl) ==="
dmg_spctl="$(spctl --assess --type open --context context:primary-signature -vv "$dmg_path" 2>&1)"
echo "$dmg_spctl"

if ! printf '%s\n' "$dmg_spctl" | grep -q "accepted"; then
  echo "::error::Gatekeeper rejected DMG: $dmg_path"
  exit 1
fi

if ! printf '%s\n' "$dmg_spctl" | grep -q "Notarized Developer ID"; then
  echo "::error::DMG Gatekeeper assessment is not Notarized Developer ID."
  exit 1
fi

mount_dir="$(mktemp -d "${RUNNER_TEMP:-/tmp}/timey-verify-dmg.XXXXXX")"
cleanup() {
  hdiutil detach "$mount_dir" -quiet >/dev/null 2>&1 || true
  rmdir "$mount_dir" >/dev/null 2>&1 || true
}
trap cleanup EXIT

echo "=== Mounting DMG read-only to inspect $app_name ==="
hdiutil attach -readonly -nobrowse -mountpoint "$mount_dir" "$dmg_path" >/dev/null

app_path="${mount_dir}/${app_name}"
if [ ! -d "$app_path" ]; then
  echo "::error::$app_name not found inside mounted DMG: $dmg_path"
  exit 1
fi

if [ ! -f "${app_path}/Contents/_CodeSignature/CodeResources" ]; then
  echo "::error::Missing Contents/_CodeSignature/CodeResources inside $app_name"
  exit 1
fi

echo "=== Verifying $app_name signature (deep + strict) ==="
codesign --verify --deep --strict --verbose=2 "$app_path"
app_sig_info="$(codesign -dv --verbose=4 "$app_path" 2>&1)"
echo "$app_sig_info"

if printf '%s\n' "$app_sig_info" | grep -qE "Signature=adhoc|linker-signed|TeamIdentifier=not set|Sealed Resources=none"; then
  echo "::error::$app_name has an ad-hoc, linker-signed, or unsealed signature."
  exit 1
fi

if ! printf '%s\n' "$app_sig_info" | grep -q "Authority=Developer ID Application:"; then
  echo "::error::$app_name is not signed with a Developer ID Application certificate."
  exit 1
fi

if ! printf '%s\n' "$app_sig_info" | grep -qE "flags=0x[0-9a-fA-F]+\(.*runtime.*\)"; then
  echo "::error::$app_name does not have Hardened Runtime enabled."
  exit 1
fi

if ! printf '%s\n' "$app_sig_info" | grep -q "Timestamp="; then
  echo "::error::$app_name signature is missing a secure timestamp."
  exit 1
fi

echo "=== Inspecting $app_name entitlements ==="
codesign -d --entitlements - "$app_path"

echo "=== Validating $app_name stapled notarization ticket ==="
xcrun stapler validate -v "$app_path"

echo "=== Assessing $app_name with Gatekeeper (spctl) ==="
app_spctl="$(spctl --assess --type execute -vv "$app_path" 2>&1)"
echo "$app_spctl"

if ! printf '%s\n' "$app_spctl" | grep -q "accepted"; then
  echo "::error::Gatekeeper rejected $app_name inside DMG."
  exit 1
fi

if ! printf '%s\n' "$app_spctl" | grep -q "Notarized Developer ID"; then
  echo "::error::$app_name Gatekeeper assessment is not Notarized Developer ID."
  exit 1
fi

echo "Verified signed, hardened, notarized, and stapled macOS release DMG and app bundle: $dmg_path"

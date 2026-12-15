#!/usr/bin/env bash
set -euo pipefail

# Automated behavioral tests for .github/scripts/* using isolated environments
# and mocked Apple CLI tools (does not contact Apple servers or use real secrets).

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
SCRIPTS_DIR="${ROOT_DIR}/.github/scripts"

TMP_ROOT="$(mktemp -d "${TMPDIR:-/tmp}/timey-release-tests.XXXXXX")"
trap 'rm -rf "$TMP_ROOT"' EXIT

assert_fail() {
  local desc="$1"
  shift
  if "$@" >/dev/null 2>&1; then
    echo "FAIL: expected failure for: $desc"
    exit 1
  fi
}

assert_pass() {
  local desc="$1"
  shift
  if ! "$@" >/dev/null 2>&1; then
    echo "FAIL: expected pass for: $desc"
    exit 1
  fi
}

file_mode() {
  local target="$1"
  if stat -f '%Lp' "$target" >/dev/null 2>&1; then
    stat -f '%Lp' "$target"
  else
    stat -c '%a' "$target"
  fi
}

echo "1. Testing validate-apple-signing-env.sh..."

assert_fail "missing all secrets" \
  env -i PATH="$PATH" bash "${SCRIPTS_DIR}/validate-apple-signing-env.sh"

assert_fail "whitespace-only APPLE_CERTIFICATE" \
  env -i PATH="$PATH" APPLE_CERTIFICATE="   " APPLE_CERTIFICATE_PASSWORD="pw" \
  APPLE_API_KEY="K1" APPLE_API_ISSUER="U1" APPLE_API_KEY_P8="PEM" \
  bash "${SCRIPTS_DIR}/validate-apple-signing-env.sh"

assert_fail "missing APPLE_CERTIFICATE_PASSWORD" \
  env -i PATH="$PATH" APPLE_CERTIFICATE="BASE64CERT" \
  APPLE_API_KEY="K1" APPLE_API_ISSUER="U1" APPLE_API_KEY_P8="PEM" \
  bash "${SCRIPTS_DIR}/validate-apple-signing-env.sh"

assert_fail "partial API key tuple" \
  env -i PATH="$PATH" APPLE_CERTIFICATE="BASE64CERT" APPLE_CERTIFICATE_PASSWORD="pw" \
  APPLE_API_KEY="K1" \
  bash "${SCRIPTS_DIR}/validate-apple-signing-env.sh"

assert_fail "partial Apple ID tuple without API key" \
  env -i PATH="$PATH" APPLE_CERTIFICATE="BASE64CERT" APPLE_CERTIFICATE_PASSWORD="pw" \
  APPLE_ID="dev@example.com" \
  bash "${SCRIPTS_DIR}/validate-apple-signing-env.sh"

assert_fail "non-Developer-ID signing identity" \
  env -i PATH="$PATH" APPLE_CERTIFICATE="BASE64CERT" APPLE_CERTIFICATE_PASSWORD="pw" \
  APPLE_SIGNING_IDENTITY="Apple Development: Example" \
  APPLE_API_KEY="K1" APPLE_API_ISSUER="U1" APPLE_API_KEY_P8="PEM" \
  bash "${SCRIPTS_DIR}/validate-apple-signing-env.sh"

secret_sentinel="SUPER_SECRET_SENTINEL_DO_NOT_LOG"
out="$(env -i PATH="$PATH" \
  APPLE_CERTIFICATE="$secret_sentinel" \
  APPLE_CERTIFICATE_PASSWORD="$secret_sentinel" \
  APPLE_SIGNING_IDENTITY="Developer ID Application: Example (TEAM123456)" \
  APPLE_API_KEY="K1" \
  APPLE_API_ISSUER="U1" \
  APPLE_API_KEY_P8="$secret_sentinel" \
  APPLE_TEAM_ID="TEAM123456" \
  bash "${SCRIPTS_DIR}/validate-apple-signing-env.sh" 2>&1)"

if printf '%s' "$out" | grep -q "$secret_sentinel"; then
  echo "FAIL: validate-apple-signing-env.sh leaked secret material in output"
  exit 1
fi

assert_pass "API key + extra APPLE_TEAM_ID" \
  env -i PATH="$PATH" APPLE_CERTIFICATE="BASE64CERT" APPLE_CERTIFICATE_PASSWORD="pw" \
  APPLE_API_KEY="K1" APPLE_API_ISSUER="U1" APPLE_API_KEY_P8="PEM" APPLE_TEAM_ID="TEAM123456" \
  bash "${SCRIPTS_DIR}/validate-apple-signing-env.sh"

assert_pass "Apple ID fallback credentials" \
  env -i PATH="$PATH" APPLE_CERTIFICATE="BASE64CERT" APPLE_CERTIFICATE_PASSWORD="pw" \
  APPLE_ID="dev@example.com" APPLE_PASSWORD="app-specific-password" APPLE_TEAM_ID="TEAM123456" \
  bash "${SCRIPTS_DIR}/validate-apple-signing-env.sh"

echo "2. Testing setup-apple-api-key.sh..."

assert_fail "APPLE_API_KEY_P8 without APPLE_API_KEY" \
  env -i PATH="$PATH" RUNNER_TEMP="$TMP_ROOT" APPLE_API_KEY_P8="PEM" \
  bash "${SCRIPTS_DIR}/setup-apple-api-key.sh"

assert_fail "non-PEM APPLE_API_KEY_P8" \
  env -i PATH="$PATH" RUNNER_TEMP="$TMP_ROOT" APPLE_API_KEY="BADKEY" APPLE_API_KEY_P8="bm90LWEta2V5" \
  bash "${SCRIPTS_DIR}/setup-apple-api-key.sh"

raw_pem="$(printf '%b' '-----BEGIN PRIVATE KEY-----\nTESTKEYDATA\n-----END PRIVATE KEY-----')"
b64_pem="$(printf '%s' "$raw_pem" | base64 | tr -d '\n')"
mock_github_env="${TMP_ROOT}/github_env"
: > "$mock_github_env"

env -i PATH="$PATH" RUNNER_TEMP="$TMP_ROOT" GITHUB_ENV="$mock_github_env" \
  APPLE_API_KEY="KEY123" APPLE_API_KEY_P8="$b64_pem" \
  bash "${SCRIPTS_DIR}/setup-apple-api-key.sh"

expected_key_path="${TMP_ROOT}/apple-notary/AuthKey_KEY123.p8"
test -f "$expected_key_path"
grep -q "BEGIN PRIVATE KEY" "$expected_key_path"
grep -q "APPLE_API_KEY_PATH=${expected_key_path}" "$mock_github_env"

dir_mode="$(file_mode "${TMP_ROOT}/apple-notary")"
key_mode="$(file_mode "$expected_key_path")"
test "$dir_mode" = "700"
test "$key_mode" = "600"

echo "3. Testing notarize-macos-dmg.sh with mocked xcrun..."

MOCK_BIN="${TMP_ROOT}/mock-bin"
mkdir -p "$MOCK_BIN"
dummy_dmg="${TMP_ROOT}/Timey.dmg"
printf 'dummy-dmg-content' > "$dummy_dmg"

cat > "${MOCK_BIN}/xcrun" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
subcmd="${1:-}"
shift || true
if [ "$subcmd" = "stapler" ]; then
  action="${1:-}"
  if [ "$action" = "validate" ]; then
    [ "${MOCK_STAPLED:-0}" = "1" ] && exit 0
    exit 65
  fi
  if [ "$action" = "staple" ]; then
    echo "The staple and validate action worked!"
    exit 0
  fi
elif [ "$subcmd" = "notarytool" ]; then
  action="${1:-}"
  if [ "$action" = "submit" ]; then
    if [ "${MOCK_NOTARY_STATUS:-Accepted}" = "Accepted" ]; then
      echo '{"id":"sub-123","status":"Accepted"}'
      exit 0
    else
      echo '{"id":"sub-bad","status":"Invalid"}'
      exit 0
    fi
  elif [ "$action" = "log" ]; then
    echo '{"logFormatVersion":1,"issues":[{"message":"Mock rejection"}]}'
    exit 0
  fi
fi
exit 1
EOF
chmod +x "${MOCK_BIN}/xcrun"

assert_fail "missing DMG file" \
  env -i PATH="${MOCK_BIN}:$PATH" bash "${SCRIPTS_DIR}/notarize-macos-dmg.sh" "${TMP_ROOT}/missing.dmg"

assert_fail "missing credentials when unstapled" \
  env -i PATH="${MOCK_BIN}:$PATH" MOCK_STAPLED=0 \
  bash "${SCRIPTS_DIR}/notarize-macos-dmg.sh" "$dummy_dmg"

assert_pass "already stapled DMG skips submit" \
  env -i PATH="${MOCK_BIN}:$PATH" MOCK_STAPLED=1 \
  bash "${SCRIPTS_DIR}/notarize-macos-dmg.sh" "$dummy_dmg"

assert_fail "rejected notarization fetches log and fails" \
  env -i PATH="${MOCK_BIN}:$PATH" MOCK_STAPLED=0 MOCK_NOTARY_STATUS="Invalid" \
  APPLE_API_KEY="K1" APPLE_API_ISSUER="U1" APPLE_API_KEY_PATH="$expected_key_path" \
  bash "${SCRIPTS_DIR}/notarize-macos-dmg.sh" "$dummy_dmg"

# Simulate stapler validate succeeding only after staple runs
cat > "${MOCK_BIN}/xcrun" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
state_file="${MOCK_STATE_DIR}/stapled"
subcmd="${1:-}"
shift || true
if [ "$subcmd" = "stapler" ]; then
  action="${1:-}"
  if [ "$action" = "validate" ]; then
    [ -f "$state_file" ] && exit 0
    exit 65
  elif [ "$action" = "staple" ]; then
    touch "$state_file"
    exit 0
  fi
elif [ "$subcmd" = "notarytool" ] && [ "${1:-}" = "submit" ]; then
  echo '{"id":"sub-123","status":"Accepted"}'
  exit 0
fi
exit 1
EOF
chmod +x "${MOCK_BIN}/xcrun"

MOCK_STATE_DIR="${TMP_ROOT}/state-ok"
mkdir -p "$MOCK_STATE_DIR"
assert_pass "accepted notarization staples and validates DMG" \
  env -i PATH="${MOCK_BIN}:$PATH" MOCK_STATE_DIR="$MOCK_STATE_DIR" \
  APPLE_API_KEY="K1" APPLE_API_ISSUER="U1" APPLE_API_KEY_PATH="$expected_key_path" \
  bash "${SCRIPTS_DIR}/notarize-macos-dmg.sh" "$dummy_dmg"
test -f "${MOCK_STATE_DIR}/stapled"

echo "4. Testing verify-macos-release.sh gates with mocked Apple tools..."

cat > "${MOCK_BIN}/xcrun" <<'EOF'
#!/usr/bin/env bash
exit 0
EOF
chmod +x "${MOCK_BIN}/xcrun"

cat > "${MOCK_BIN}/hdiutil" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
cmd="${1:-}"
shift || true
if [ "$cmd" = "attach" ]; then
  mnt=""
  while [ "$#" -gt 0 ]; do
    if [ "$1" = "-mountpoint" ]; then
      mnt="$2"
      break
    fi
    shift
  done
  mkdir -p "${mnt}/Timey.app/Contents/MacOS"
  if [ "${MOCK_WITH_CODESIG:-1}" = "1" ]; then
    mkdir -p "${mnt}/Timey.app/Contents/_CodeSignature"
    printf '<plist/>' > "${mnt}/Timey.app/Contents/_CodeSignature/CodeResources"
  fi
elif [ "$cmd" = "detach" ]; then
  mnt="${1:-}"
  rm -rf "${mnt}/Timey.app" 2>/dev/null || true
fi
EOF
chmod +x "${MOCK_BIN}/hdiutil"

cat > "${MOCK_BIN}/codesign" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
if [ "${1:-}" = "--verify" ]; then
  exit 0
elif [ "${1:-}" = "-d" ]; then
  echo '<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict/></plist>'
  exit 0
elif [ "${1:-}" = "-dv" ]; then
  target="${@: -1}"
  case "$target" in
    *.dmg)
      echo "Authority=${MOCK_DMG_AUTH:-Developer ID Application: Example (TEAM123456)}"
      echo "Timestamp=Dec 15, 2026 at 16:00:00"
      ;;
    *)
      echo "CodeDirectory v=20500 size=123 flags=${MOCK_APP_FLAGS:-0x10000(runtime)} hashes=10+2"
      echo "Authority=${MOCK_APP_AUTH:-Developer ID Application: Example (TEAM123456)}"
      echo "TeamIdentifier=${MOCK_TEAM:-TEAM123456}"
      echo "Sealed Resources=${MOCK_SEALED:-version=2 rules=13 files=2}"
      echo "Timestamp=Dec 15, 2026 at 16:00:00"
      [ "${MOCK_ADHOC:-0}" = "1" ] && echo "Signature=adhoc"
      exit 0
      ;;
  esac
fi
EOF
chmod +x "${MOCK_BIN}/codesign"

cat > "${MOCK_BIN}/spctl" <<'EOF'
#!/usr/bin/env bash
echo "${MOCK_SPCTL_OUT:-accepted (Notarized Developer ID)}"
EOF
chmod +x "${MOCK_BIN}/spctl"

assert_pass "valid mocked signed+notarized DMG and Timey.app" \
  env -i PATH="${MOCK_BIN}:$PATH" RUNNER_TEMP="$TMP_ROOT" \
  bash "${SCRIPTS_DIR}/verify-macos-release.sh" "$dummy_dmg" "Timey.app"

assert_fail "missing Contents/_CodeSignature/CodeResources" \
  env -i PATH="${MOCK_BIN}:$PATH" RUNNER_TEMP="$TMP_ROOT" MOCK_WITH_CODESIG=0 \
  bash "${SCRIPTS_DIR}/verify-macos-release.sh" "$dummy_dmg" "Timey.app"

assert_fail "missing Hardened Runtime flag" \
  env -i PATH="${MOCK_BIN}:$PATH" RUNNER_TEMP="$TMP_ROOT" MOCK_APP_FLAGS="0x0(none)" \
  bash "${SCRIPTS_DIR}/verify-macos-release.sh" "$dummy_dmg" "Timey.app"

assert_fail "ad-hoc signature rejected" \
  env -i PATH="${MOCK_BIN}:$PATH" RUNNER_TEMP="$TMP_ROOT" MOCK_ADHOC=1 \
  bash "${SCRIPTS_DIR}/verify-macos-release.sh" "$dummy_dmg" "Timey.app"

assert_fail "non-Developer-ID DMG authority rejected" \
  env -i PATH="${MOCK_BIN}:$PATH" RUNNER_TEMP="$TMP_ROOT" MOCK_DMG_AUTH="Apple Development: Example" \
  bash "${SCRIPTS_DIR}/verify-macos-release.sh" "$dummy_dmg" "Timey.app"

assert_fail "unnotarized spctl output rejected" \
  env -i PATH="${MOCK_BIN}:$PATH" RUNNER_TEMP="$TMP_ROOT" MOCK_SPCTL_OUT="rejected (source=Unnotarized Developer ID)" \
  bash "${SCRIPTS_DIR}/verify-macos-release.sh" "$dummy_dmg" "Timey.app"

echo "ALL_RELEASE_SCRIPT_TESTS_PASSED"

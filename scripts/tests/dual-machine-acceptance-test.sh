#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
DRIVER="$ROOT/scripts/dual-machine-acceptance.sh"

fail() {
  echo "FAIL: $*" >&2
  exit 1
}

if [[ ! -f "$DRIVER" ]]; then
  echo "dual-machine acceptance driver is missing: $DRIVER" >&2
  exit 1
fi

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
PACKAGE="$TMP/hosting-plan-b-windows-x64.zip"
printf '#!/usr/bin/env sh\nexit 0\n' > "$TMP/fake-asend-cli"
chmod +x "$TMP/fake-asend-cli"
printf 'test-key' > "$TMP/test-key"
printf 'dry-run package fixture' > "$PACKAGE"
mkdir -p "$TMP/bin"
printf '#!/usr/bin/env sh\necho SSH_CALLED >&2\nexit 99\n' > "$TMP/bin/ssh"
chmod +x "$TMP/bin/ssh"

# Help is self-contained and lists the supported cases and setup requirements.
help_out="$("$DRIVER" --help)"
grep -q 'Usage:' <<<"$help_out" || fail "help missing usage"
grep -q 'host42,host43,host44' <<<"$help_out" || fail "help missing case list"
grep -q -- '--dry-run' <<<"$help_out" || fail "help missing dry-run"
grep -q 'ssh' <<<"$help_out" || fail "help missing ssh explanation"

# Missing required remote identity fails as a usage error.
set +e
missing_out="$("$DRIVER" --dry-run 2>&1)"
missing_rc=$?
set -e
[[ $missing_rc -eq 2 ]] || fail "missing host/user must exit 2, got $missing_rc: $missing_out"
grep -q -- '--host' <<<"$missing_out" || fail "missing --host error not shown"
grep -q -- '--user' <<<"$missing_out" || fail "missing --user error not shown"

# Unknown case and missing package fail closed without touching remote hosts.
set +e
bad_case_out="$("$DRIVER" --dry-run --host 192.0.2.10 --user tester --key "$TMP/test-key" \
  --package "$PACKAGE" --local-cli "$TMP/fake-asend-cli" --listen 192.168.124.5 \
  --cases host99 2>&1)"
bad_case_rc=$?
bad_pkg_out="$("$DRIVER" --dry-run --host 192.0.2.10 --user tester --key "$TMP/test-key" \
  --package "$TMP/missing.zip" --local-cli "$TMP/fake-asend-cli" --listen 192.168.124.5 2>&1)"
bad_pkg_rc=$?
set -e
[[ $bad_case_rc -eq 2 ]] || fail "unknown case must exit 2, got $bad_case_rc: $bad_case_out"
[[ $bad_pkg_rc -eq 2 ]] || fail "missing package must exit 2, got $bad_pkg_rc: $bad_pkg_out"
grep -q 'host99' <<<"$bad_case_out" || fail "unknown case error not shown"
grep -q 'missing.zip' <<<"$bad_pkg_out" || fail "missing package error not shown"

# Dry-run prints a deterministic plan with package hash and no remote side effects.
plan="$(PATH="$TMP/bin:$PATH" "$DRIVER" --dry-run --host 192.0.2.10 --user tester --port 2222 \
  --key "$TMP/test-key" --package "$PACKAGE" --local-cli "$TMP/fake-asend-cli" \
  --listen 192.168.124.5 --remote-dir 'C:\asend-acceptance\dual-machine' \
  --run-id unit-dry-run --evidence-dir "$TMP/evidence" --cases host42,host43,host44)"
grep -q 'mode=dry-run' <<<"$plan" || fail "dry-run marker missing"
grep -q 'user=tester' <<<"$plan" || fail "remote user missing"
grep -q 'host=192.0.2.10' <<<"$plan" || fail "remote host missing"
grep -q 'port=2222' <<<"$plan" || fail "port missing"
grep -q 'cases=host42,host43,host44' <<<"$plan" || fail "cases missing"
grep -q 'listen=192.168.124.5' <<<"$plan" || fail "listen missing"
grep -q 'transport=ssh-reverse-tunnel' <<<"$plan" || fail "reverse tunnel marker missing"
grep -q 'verify_host48_replay_ledger' <<<"$plan" || fail "host48 ledger verification step missing"
grep -q 'remote_run_dir=C:\\asend-acceptance\\dual-machine\\run-unit-dry-run' <<<"$plan" \
  || fail "remote run dir missing"
grep -Eq 'package_sha256=[0-9a-f]{64}' <<<"$plan" || fail "package hash missing"
grep -q 'hosting-plan-b-windows-x64.zip' <<<"$plan" || fail "package name missing"
[[ ! -e "$TMP/evidence" ]] || fail "dry-run must not create evidence directory"

echo "dual-machine acceptance script tests passed"

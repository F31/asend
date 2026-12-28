#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
usage() {
  cat <<'EOF'
Usage: scripts/dual-machine-acceptance.sh --host HOST --user USER [options]

Drive real dual-machine hosting acceptance from this Linux host. The Linux
host runs the provider/platform server; the Windows laptop runs short-lived
client commands through SSH (no inbound Windows test ports are required).

Required:
  --host HOST                 Windows laptop IPv4 address or hostname
  --user USER                 Windows SSH user

Options:
  --listen IP                 Optional plan/compatibility label; real traffic uses
                              SSH reverse tunnels (default: 127.0.0.1)
  --port N                    SSH port (default: 22)
  --key PATH                  SSH private key (or configure ssh-agent/config)
  --package PATH              Windows x64 zip (default: target/hosting-plan-b-windows-x64.zip)
  --local-cli PATH            Linux CLI (default: target/debug/asend-cli or target/release/asend-cli)
  --remote-dir PATH           Windows base directory (default: C:\asend-acceptance\dual-machine)
  --run-id ID                 Fresh remote run subdirectory id (default: UTC timestamp)
  --evidence-dir PATH         Local evidence directory (default: evidence/HOST-49/run-<run-id>)
  --cases LIST                Comma-separated: host42,host43,host44 (default: all three)
  --dry-run                   Print the execution plan and package hash; touch nothing
  -h, --help                  Show this help

One-time Windows setup (elevated PowerShell, LAN-restricted key auth only):
  Add-WindowsCapability -Online -Name OpenSSH.Server~~~~0.0.1.0
  Start-Service sshd
  Set-Service -Name sshd -StartupType Automatic
  # Put the lab public key in the Windows user's .ssh\authorized_keys
  # Restrict TCP 22 to the Linux host IP; do not enable password login.

Cases:
  host42    HOST-42 remote read-only platform status/events/replay/denial
  host43    HOST-43 member retrieve after source deletion, SAVED hash, replay, blocked target
  host44    HOST-44 consent, contribution bandwidth window, stop, original untouched

The script preserves all local/server/client logs in --evidence-dir and never
commits, pushes or copies private keys. It does not modify Windows firewall
rules or enable services automatically.
EOF
}

usage_error() {
  echo "error: $*" >&2
  echo "run with --help for usage" >&2
  exit 2
}

fail() {
  echo "FAIL: $*" >&2
  if [[ -n "${EVIDENCE_DIR:-}" && -d "$EVIDENCE_DIR" ]]; then
    echo "FAIL case=${CURRENT_CASE:-setup}: $*" >> "$EVIDENCE_DIR/summary.txt"
  fi
  exit 1
}

now_ms() {
  date +%s%3N
}

free_port() {
  python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()'
}

sha256_file() {
  sha256sum "$1" | awk '{print $1}'
}

field_from_log() {
  local log="$1" name="$2"
  tr -d '\r' < "$log" | tr ' ' '\n' | sed -n "s/^${name}=//p" | head -1
}

need_text() {
  local log="$1" needle="$2"
  tr -d '\r' < "$log" | grep -qF -- "$needle" || fail "missing '$needle' in $log"
}

forbid_text() {
  local log="$1" needle="$2"
  if tr -d '\r' < "$log" | grep -qF -- "$needle"; then
    fail "forbidden text '$needle' leaked in $log"
  fi
}

win_quote() {
  local value="$1"
  if [[ "$value" == *'"'* || "$value" == *$'\n'* ]]; then
    usage_error "remote argument contains unsupported quote/newline: $value"
  fi
  printf '"%s"' "$value"
}

ps_quote() {
  local value="$1"
  printf "'%s'" "${value//\'/\'\'}"
}

HOST=""
USER_NAME=""
PORT="22"
KEY=""
PACKAGE="$ROOT/target/hosting-plan-b-windows-x64.zip"
LOCAL_CLI=""
LISTEN="127.0.0.1"
REMOTE_BASE='C:\asend-acceptance\dual-machine'
RUN_ID="$(date -u +%Y%m%dT%H%M%SZ)"
EVIDENCE_DIR=""
CASES="host42,host43,host44"
DRY_RUN=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    -h|--help)
      usage
      exit 0
      ;;
    --host)
      [[ $# -ge 2 ]] || usage_error "missing value for --host"
      HOST="$2"; shift 2 ;;
    --user)
      [[ $# -ge 2 ]] || usage_error "missing value for --user"
      USER_NAME="$2"; shift 2 ;;
    --port)
      [[ $# -ge 2 ]] || usage_error "missing value for --port"
      PORT="$2"; shift 2 ;;
    --key)
      [[ $# -ge 2 ]] || usage_error "missing value for --key"
      KEY="$2"; shift 2 ;;
    --package)
      [[ $# -ge 2 ]] || usage_error "missing value for --package"
      PACKAGE="$2"; shift 2 ;;
    --local-cli)
      [[ $# -ge 2 ]] || usage_error "missing value for --local-cli"
      LOCAL_CLI="$2"; shift 2 ;;
    --listen)
      [[ $# -ge 2 ]] || usage_error "missing value for --listen"
      LISTEN="$2"; shift 2 ;;
    --remote-dir)
      [[ $# -ge 2 ]] || usage_error "missing value for --remote-dir"
      REMOTE_BASE="$2"; shift 2 ;;
    --run-id)
      [[ $# -ge 2 ]] || usage_error "missing value for --run-id"
      RUN_ID="$2"; shift 2 ;;
    --evidence-dir)
      [[ $# -ge 2 ]] || usage_error "missing value for --evidence-dir"
      EVIDENCE_DIR="$2"; shift 2 ;;
    --cases)
      [[ $# -ge 2 ]] || usage_error "missing value for --cases"
      CASES="$2"; shift 2 ;;
    --dry-run)
      DRY_RUN=1; shift ;;
    *)
      usage_error "unknown argument: $1" ;;
  esac
done

missing_required=()
[[ -n "$HOST" ]] || missing_required+=(--host)
[[ -n "$USER_NAME" ]] || missing_required+=(--user)
[[ ${#missing_required[@]} -eq 0 ]] || usage_error "missing required: ${missing_required[*]}"
[[ "$PORT" =~ ^[0-9]+$ ]] && ((PORT >= 1 && PORT <= 65535)) || usage_error "invalid --port"
[[ "$RUN_ID" =~ ^[A-Za-z0-9._-]+$ ]] || usage_error "invalid --run-id"
[[ -n "$REMOTE_BASE" && "$REMOTE_BASE" != *'"'* && "$REMOTE_BASE" != *$'\n'* ]] \
  || usage_error "invalid --remote-dir"
if [[ -n "$KEY" ]]; then
  [[ -f "$KEY" ]] || usage_error "SSH key does not exist: $KEY"
fi

[[ -f "$PACKAGE" ]] || usage_error "Windows package does not exist: $PACKAGE"
PACKAGE="$(readlink -f "$PACKAGE")"
if [[ -z "$LOCAL_CLI" ]]; then
  if [[ -x "$ROOT/target/debug/asend-cli" ]]; then
    LOCAL_CLI="$ROOT/target/debug/asend-cli"
  elif [[ -x "$ROOT/target/release/asend-cli" ]]; then
    LOCAL_CLI="$ROOT/target/release/asend-cli"
  else
    usage_error "no local asend-cli found; run cargo build -p asend-cli or pass --local-cli"
  fi
fi
[[ -x "$LOCAL_CLI" ]] || usage_error "local CLI is not executable: $LOCAL_CLI"
LOCAL_CLI="$(readlink -f "$LOCAL_CLI")"

[[ "$LISTEN" =~ ^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$ ]] || usage_error "invalid --listen IPv4 address: $LISTEN"

IFS=',' read -r -a CASE_LIST <<< "$CASES"
[[ ${#CASE_LIST[@]} -gt 0 ]] || usage_error "empty --cases"
for case_name in "${CASE_LIST[@]}"; do
  case "$case_name" in
    host42|host43|host44) ;;
    *) usage_error "unknown case '$case_name' (allowed: host42,host43,host44)" ;;
  esac
done
for i in "${!CASE_LIST[@]}"; do
  for j in "${!CASE_LIST[@]}"; do
    if (( i < j )) && [[ "${CASE_LIST[$i]}" == "${CASE_LIST[$j]}" ]]; then
      usage_error "duplicate case '${CASE_LIST[$i]}'"
    fi
  done
done

HAS_42=0
HAS_43=0
HAS_44=0
for case_name in "${CASE_LIST[@]}"; do
  case "$case_name" in
    host42) HAS_42=1 ;;
    host43) HAS_43=1 ;;
    host44) HAS_44=1 ;;
  esac
done

REMOTE_BASE="${REMOTE_BASE%/}"
REMOTE_BASE="${REMOTE_BASE%\\}"
REMOTE_RUN_DIR="${REMOTE_BASE}\\run-${RUN_ID}"
REMOTE_EXTRACT_DIR="${REMOTE_RUN_DIR}\\extracted"
REMOTE_LOG_DIR="${REMOTE_RUN_DIR}\\logs"
REMOTE_HELPER="${REMOTE_RUN_DIR}\\dual-machine-windows-endpoint.ps1"
REMOTE_BIN="${REMOTE_EXTRACT_DIR}\\hosting-plan-b-windows-x64\\asend-cli.exe"
PACKAGE_NAME="$(basename "$PACKAGE")"
REMOTE_PACKAGE="${REMOTE_RUN_DIR}\\${PACKAGE_NAME}"
if [[ -z "$EVIDENCE_DIR" ]]; then
  EVIDENCE_DIR="$ROOT/evidence/HOST-49/run-${RUN_ID}"
fi

PACKAGE_SHA256="$(sha256_file "$PACKAGE")"
EXPECTED_CLI_SHA256=""
SUMS_FILE="$(dirname "$PACKAGE")/hosting-plan-b-windows-x64/SHA256SUMS.txt"
if [[ -f "$SUMS_FILE" ]]; then
  EXPECTED_CLI_SHA256="$(awk '$2=="asend-cli.exe" {print $1; exit}' "$SUMS_FILE")"
fi

if [[ $DRY_RUN -eq 1 ]]; then
  echo "mode=dry-run"
  echo "user=$USER_NAME"
  echo "host=$HOST"
  echo "port=$PORT"
  echo "remote_run_dir=$REMOTE_RUN_DIR"
  echo "remote_bin=$REMOTE_BIN"
  echo "listen=$LISTEN"
  echo "transport=ssh-reverse-tunnel"
  echo "cases=$CASES"
  echo "package=$PACKAGE"
  echo "package_sha256=$PACKAGE_SHA256"
  if [[ -n "$EXPECTED_CLI_SHA256" ]]; then
    echo "expected_cli_sha256=$EXPECTED_CLI_SHA256"
  fi
  echo "local_cli=$LOCAL_CLI"
  echo "evidence_dir=$EVIDENCE_DIR"
  echo "steps=upload_package,verify_hash,extract,verify_cli,run_selected_cases,verify_host48_replay_ledger,collect_logs"
  exit 0
fi

for required_tool in ssh timeout sha256sum tr sed awk grep head readlink date iconv base64 python3 sleep; do
  command -v "$required_tool" >/dev/null 2>&1 || usage_error "required tool not found: $required_tool"
done

mkdir -p "$EVIDENCE_DIR" "$EVIDENCE_DIR/work/http"
WORK_DIR="$EVIDENCE_DIR/work"
HTTP_DIR="$WORK_DIR/http"
SUMMARY_FILE="$EVIDENCE_DIR/summary.txt"
: > "$SUMMARY_FILE"
CURRENT_CASE="setup"

SSH_OPTS=(
  -p "$PORT"
  -o BatchMode=yes
  -o ConnectTimeout=10
  -o StrictHostKeyChecking=accept-new
  -o ServerAliveInterval=5
  -o ServerAliveCountMax=3
)
if [[ -n "$KEY" ]]; then
  SSH_OPTS+=(-i "$KEY")
fi

SERVER_PID=""
APP_TUNNEL_PID=""
HTTP_TUNNEL_PID=""
HTTP_SERVER_PID=""
HTTP_PORT=""
kill_pid() {
  local pid="${1:-}"
  if [[ -n "$pid" ]] && kill -0 "$pid" 2>/dev/null; then
    kill "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
  fi
}
cleanup() {
  kill_pid "${APP_TUNNEL_PID:-}"
  kill_pid "${SERVER_PID:-}"
  kill_pid "${HTTP_TUNNEL_PID:-}"
  kill_pid "${HTTP_SERVER_PID:-}"
}
trap cleanup EXIT

ssh_run() {
  local command="$1"
  timeout "${SSH_COMMAND_TIMEOUT:-120}" ssh "${SSH_OPTS[@]}" "$USER_NAME@$HOST" "$command"
}

remote_powershell() {
  local script="$1"
  local encoded
  encoded="$(ps_encoded_command "$script")"
  ssh_run "powershell -NoProfile -NonInteractive -OutputFormat Text -ExecutionPolicy Bypass -EncodedCommand $encoded"
}

remote_ps() {
  remote_powershell "$1"
}

ps_encoded_command() {
  local script="$1"
  printf '%s' "\$ProgressPreference = 'SilentlyContinue'; \$ErrorActionPreference = 'Stop'; $script" \
    | iconv -f UTF-8 -t UTF-16LE | base64 -w0
}

LAST_TUNNEL_PID=""
start_reverse_tunnel() {
  local log="$1" local_port="$2" remote_port="$3"
  ssh -N -o ExitOnForwardFailure=yes "${SSH_OPTS[@]}" \
    -R "127.0.0.1:${remote_port}:127.0.0.1:${local_port}" \
    "$USER_NAME@$HOST" > "$log" 2>&1 &
  LAST_TUNNEL_PID=$!
  sleep 0.8
  if ! kill -0 "$LAST_TUNNEL_PID" 2>/dev/null; then
    sed -n '1,80p' "$log" >&2 || true
    fail "SSH reverse tunnel exited early: $log"
  fi
}

upload_remote_file() {
  local source="$1" remote_path="$2" log="$3"
  local name staged url script
  name="$(basename "$source")"
  staged="$HTTP_DIR/$name"
  ln -sf "$source" "$staged"
  url="http://127.0.0.1:${HTTP_PORT}/${name}"
  script="\$path = $(ps_quote "$remote_path"); \$parent = Split-Path -Parent \$path; if (\$parent -and -not (Test-Path -LiteralPath \$parent)) { New-Item -ItemType Directory -Force -Path \$parent | Out-Null }; \$wc = New-Object System.Net.WebClient; \$wc.Proxy = \$null; \$wc.DownloadFile($(ps_quote "$url"), \$path); \$wc.Dispose()"
  if ! remote_powershell "$script" > "$log" 2>&1; then
    sed -n '1,80p' "$log" >&2 || true
    rm -f "$staged"
    fail "remote upload download failed: $source -> $remote_path"
  fi
  rm -f "$staged"
}

remote_file_hash() {
  local log="$1" remote_path="$2"
  local script
  script="(Get-FileHash -Algorithm SHA256 -LiteralPath $(ps_quote "$remote_path")).Hash.ToLower()"
  if ! remote_ps "$script" > "$log" 2>&1; then
    fail "remote Get-FileHash failed: $log"
  fi
  tr -d '\r' < "$log" | grep -E '^[0-9a-f]{64}$' | tail -1
}

remote_identity_endpoint() {
  local data_dir="$1" log_prefix="$2" local_log="$3"
  local script
  script="try { & $(ps_quote "$REMOTE_HELPER") -Cli $(ps_quote "$REMOTE_BIN") -DataDir $(ps_quote "$data_dir") -Log $(ps_quote "${log_prefix}.ready.log") -ErrorLog $(ps_quote "${log_prefix}.err.log") -TimeoutSec 20; exit 0 } catch { Write-Error \$_; exit 1 }"
  if ! remote_powershell "$script" > "$local_log" 2>&1; then
    fail "remote identity endpoint helper failed: $local_log"
  fi
  local endpoint
  endpoint="$(tr -d '\r' < "$local_log" | sed -n 's/^endpoint=\([0-9a-f]\{64\}\)$/\1/p' | head -1)"
  [[ -n "$endpoint" ]] || fail "remote endpoint missing in $local_log"
  printf '%s' "$endpoint"
}

remote_cli() {
  local log="$1"
  shift
  local script
  script="& $(ps_quote "$REMOTE_BIN")"
  local arg
  for arg in "$@"; do
    script+=" $(ps_quote "$arg")"
  done
  script+="; exit \$LASTEXITCODE"
  local attempt rc
  for attempt in 1 2 3; do
    set +e
    remote_powershell "$script" > "$log" 2>&1
    rc=$?
    set -e
    if [[ $rc -ne 255 && $rc -ne 124 ]]; then
      return "$rc"
    fi
    if [[ $attempt -lt 3 ]]; then
      mv "$log" "${log}.attempt${attempt}"
      sleep 0.8
    fi
  done
  return "$rc"
}

remote_cli_ok() {
  local log="$1"
  shift
  if remote_cli "$log" "$@"; then
    return 0
  else
    local rc=$?
    sed -n '1,80p' "$log" >&2 || true
    fail "remote command failed rc=$rc: $*"
  fi
}

remote_cli_fail() {
  local log="$1"
  shift
  if remote_cli "$log" "$@"; then
    fail "remote command unexpectedly succeeded: $*"
  fi
}

run_local_cli() {
  local log="$1"
  shift
  if "$LOCAL_CLI" "$@" > "$log" 2>&1; then
    return 0
  else
    local rc=$?
    sed -n '1,80p' "$log" >&2 || true
    fail "local command failed rc=$rc: $*"
  fi
}

member_bandwidth_ledger() {
  local db="$1" group_grant_id="$2"
  python3 - "$db" "$group_grant_id" <<'PY'
import sqlite3
import sys

db, gid = sys.argv[1], sys.argv[2]
conn = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
row = conn.execute(
    "SELECT used_bytes, revision, updated_ms, window_started_ms "
    "FROM hosting_resource_ledger "
    "WHERE scope_kind='grant_bandwidth' AND scope_id=?",
    (bytes.fromhex(gid),),
).fetchone()
if row is None:
    raise SystemExit("bandwidth ledger row not found")
print(
    f"used_bytes={row[0]} revision={row[1]} updated_ms={row[2]} "
    f"window_started_ms={row[3]}"
)
PY
}

start_local_server() {
  local log="$1"
  shift
  "$LOCAL_CLI" "$@" > "$log" 2>&1 &
  SERVER_PID=$!
  local i
  for i in $(seq 1 200); do
    if grep -q 'ready ' "$log" 2>/dev/null; then
      return 0
    fi
    if ! kill -0 "$SERVER_PID" 2>/dev/null; then
      sed -n '1,80p' "$log" >&2 || true
      fail "local server exited before ready: $log"
    fi
    sleep 0.1
  done
  sed -n '1,80p' "$log" >&2 || true
  fail "local server ready timeout: $log"
}

APP_CLIENT_ADDR=""
start_app_tunnel() {
  local local_listen="$1" log="$2"
  local local_port remote_port
  local_port="${local_listen##*:}"
  remote_port="$(free_port)"
  start_reverse_tunnel "$log" "$local_port" "$remote_port"
  APP_TUNNEL_PID="$LAST_TUNNEL_PID"
  APP_CLIENT_ADDR="127.0.0.1:${remote_port}"
}

stop_local_server() {
  kill_pid "${APP_TUNNEL_PID:-}"
  APP_TUNNEL_PID=""
  kill_pid "${SERVER_PID:-}"
  SERVER_PID=""
}

GROUP_ID="cccccccccccccccccccccccccccccccc"
OPERATOR_DOMAIN="11111111111111111111111111111111"
OPERATOR_PEER="12121212121212121212121212121212"
MEMBER_DOMAIN="71717171717171717171717171717171"
MEMBER_PEER="72727272727272727272727272727272"
SERVICE_DOMAIN="51515151515151515151515151515151"
SERVICE_PEER="52525252525252525252525252525252"
TENANT="a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1"
NODE_ENDPOINT_ID="9191919191919191919191919191919191919191919191919191919191919191"
OPERATOR_KEY="${OPERATOR_DOMAIN}:${OPERATOR_PEER}:${NODE_ENDPOINT_ID}"

HTTP_PORT="$(free_port)"
python3 -m http.server "$HTTP_PORT" --bind 127.0.0.1 --directory "$HTTP_DIR" \
  > "$EVIDENCE_DIR/http-server.log" 2>&1 &
HTTP_SERVER_PID=$!
sleep 0.3
if ! kill -0 "$HTTP_SERVER_PID" 2>/dev/null; then
  fail "local HTTP staging server exited: $EVIDENCE_DIR/http-server.log"
fi
start_reverse_tunnel "$EVIDENCE_DIR/http-tunnel.log" "$HTTP_PORT" "$HTTP_PORT"
HTTP_TUNNEL_PID="$LAST_TUNNEL_PID"

echo "INFO: preparing remote Windows client package in $REMOTE_RUN_DIR (SSH reverse tunnel HTTP port $HTTP_PORT)"
remote_ps "New-Item -ItemType Directory -Force -Path $(ps_quote "$REMOTE_RUN_DIR"),$(ps_quote "$REMOTE_EXTRACT_DIR"),$(ps_quote "$REMOTE_LOG_DIR") | Out-Null" \
  > "$EVIDENCE_DIR/remote-mkdir.log" 2>&1 || fail "remote directory creation failed: $EVIDENCE_DIR/remote-mkdir.log"

upload_remote_file "$PACKAGE" "$REMOTE_PACKAGE" "$EVIDENCE_DIR/remote-upload-package.log"
upload_remote_file "$ROOT/scripts/dual-machine-windows-endpoint.ps1" "$REMOTE_HELPER" \
  "$EVIDENCE_DIR/remote-upload-helper.log"

REMOTE_PACKAGE_SHA256="$(remote_file_hash "$EVIDENCE_DIR/remote-package-hash.log" "$REMOTE_PACKAGE")"
[[ "$REMOTE_PACKAGE_SHA256" == "$PACKAGE_SHA256" ]] \
  || fail "remote package SHA256 mismatch: local=$PACKAGE_SHA256 remote=$REMOTE_PACKAGE_SHA256"
echo "INFO: remote package SHA256 verified: $REMOTE_PACKAGE_SHA256"

remote_ps "Expand-Archive -Force -LiteralPath $(ps_quote "$REMOTE_PACKAGE") -DestinationPath $(ps_quote "$REMOTE_EXTRACT_DIR")" \
  > "$EVIDENCE_DIR/remote-extract.log" 2>&1 || fail "remote package extraction failed: $EVIDENCE_DIR/remote-extract.log"
if [[ -n "$EXPECTED_CLI_SHA256" ]]; then
  REMOTE_CLI_SHA256="$(remote_file_hash "$EVIDENCE_DIR/remote-cli-hash.log" "$REMOTE_BIN")"
  [[ "$REMOTE_CLI_SHA256" == "$EXPECTED_CLI_SHA256" ]] \
    || fail "remote CLI SHA256 mismatch: expected=$EXPECTED_CLI_SHA256 actual=$REMOTE_CLI_SHA256"
  echo "INFO: remote asend-cli.exe SHA256 verified: $REMOTE_CLI_SHA256"
fi

REMOTE_PLATFORM_CLIENT_DIR="${REMOTE_RUN_DIR}\\platform-client"
REMOTE_MEMBER_DIR="${REMOTE_RUN_DIR}\\member"
remote_ps "New-Item -ItemType Directory -Force -Path $(ps_quote "$REMOTE_PLATFORM_CLIENT_DIR"),$(ps_quote "$REMOTE_MEMBER_DIR") | Out-Null" \
  > "$EVIDENCE_DIR/remote-case-dirs.log" 2>&1 || fail "remote case directory creation failed"

run_case_host42() {
  CURRENT_CASE="host42"
  echo "INFO: running host42 (remote read-only platform status/events)"
  local provider="$WORK_DIR/provider42"
  mkdir -p "$provider"
  local service_ep
  service_ep="$(remote_identity_endpoint "$REMOTE_PLATFORM_CLIENT_DIR" "${REMOTE_LOG_DIR}\\identity42" "$EVIDENCE_DIR/remote-identity42.log")"
  run_local_cli "$EVIDENCE_DIR/local-group42.log" group-save \
    --data-dir "$provider" --conversation-id "$GROUP_ID" --epoch 1 \
    --member "$OPERATOR_KEY"
  local source="$provider/dual-ssh-secret-42.bin"
  printf '%s' 'remote-cli-secret-source-bytes-must-not-leak dual-ssh-host42' > "$source"
  local expires
  expires=$(( $(now_ms) + 600000 ))
  run_local_cli "$EVIDENCE_DIR/local-setup42.log" hosting-setup \
    --data-dir "$provider" --operation-id "dual-ssh-42-setup" \
    --domain "$OPERATOR_DOMAIN" --peer "$OPERATOR_PEER" \
    --group-id "$GROUP_ID" --endpoint-id "$NODE_ENDPOINT_ID" \
    --service-domain "$SERVICE_DOMAIN" --service-peer "$SERVICE_PEER" \
    --storage-bytes 4096 --retention-ms 600000 --expires-at-ms "$expires" \
    --file "$source" \
    --platform-enable true --platform-tenant "$TENANT" --platform-data-location dual-ssh
  local object_id
  object_id="$(field_from_log "$EVIDENCE_DIR/local-setup42.log" object_id)"
  [[ -n "$object_id" ]] || fail "object_id missing in local-setup42.log"
  rm -f "$source"
  start_local_server "$EVIDENCE_DIR/local-server42.log" hosting-platform-remote-serve \
    --data-dir "$provider" --listen "127.0.0.1:0" \
    --service-endpoint "$service_ep" --instance-generation 1 --limit 50 \
    --platform-enable true --platform-tenant "$TENANT" \
    --platform-service-domain "$SERVICE_DOMAIN" --platform-service-peer "$SERVICE_PEER" \
    --platform-data-location dual-ssh
  local listen_addr server_ep client_addr
  listen_addr="$(field_from_log "$EVIDENCE_DIR/local-server42.log" listen)"
  server_ep="$(field_from_log "$EVIDENCE_DIR/local-server42.log" endpoint)"
  [[ -n "$listen_addr" && -n "$server_ep" ]] || fail "server42 ready fields missing"
  start_app_tunnel "$listen_addr" "$EVIDENCE_DIR/app-tunnel42.log"
  client_addr="$APP_CLIENT_ADDR"

  local common=(--data-dir "$REMOTE_PLATFORM_CLIENT_DIR" --addr "$client_addr"
    --domain "$SERVICE_DOMAIN" --peer "$SERVICE_PEER" --tenant "$TENANT"
    --node-endpoint "$server_ep" --instance-generation 1)
  remote_cli_ok "$EVIDENCE_DIR/remote-status42.log" hosting-platform-remote-status \
    "${common[@]}" --operation-id "dual-ssh-remote-status-1"
  need_text "$EVIDENCE_DIR/remote-status42.log" "result=success"
  need_text "$EVIDENCE_DIR/remote-status42.log" "code=HOSTING_REMOTE_OK"
  need_text "$EVIDENCE_DIR/remote-status42.log" "$object_id"
  need_text "$EVIDENCE_DIR/remote-status42.log" "\"tenant_id\":\"$TENANT\""
  need_text "$EVIDENCE_DIR/remote-status42.log" '"remote_control_enabled":false'
  need_text "$EVIDENCE_DIR/remote-status42.log" '"content_bytes_accessible":false'
  forbid_text "$EVIDENCE_DIR/remote-status42.log" "remote-cli-secret-source-bytes-must-not-leak"
  forbid_text "$EVIDENCE_DIR/remote-status42.log" "storage_ref"
  forbid_text "$EVIDENCE_DIR/remote-status42.log" "dual-ssh-secret-42.bin"

  remote_cli_ok "$EVIDENCE_DIR/remote-status42-replay.log" hosting-platform-remote-status \
    "${common[@]}" --operation-id "dual-ssh-remote-status-1"
  need_text "$EVIDENCE_DIR/remote-status42-replay.log" "result=success"
  need_text "$EVIDENCE_DIR/remote-status42-replay.log" "payload=-"

  remote_cli_ok "$EVIDENCE_DIR/remote-events42.log" hosting-platform-remote-events \
    "${common[@]}" --operation-id "dual-ssh-remote-events-1"
  need_text "$EVIDENCE_DIR/remote-events42.log" "result=success"
  need_text "$EVIDENCE_DIR/remote-events42.log" "PLATFORM_STATUS_READ"
  need_text "$EVIDENCE_DIR/remote-events42.log" "PLATFORM_EVENTS_READ"
  forbid_text "$EVIDENCE_DIR/remote-events42.log" "remote-cli-secret-source-bytes-must-not-leak"

  remote_cli_fail "$EVIDENCE_DIR/remote-unauthorized42.log" hosting-platform-remote-status \
    --data-dir "$REMOTE_PLATFORM_CLIENT_DIR" --addr "$client_addr" \
    --domain "61616161616161616161616161616161" --peer "62626262626262626262626262626262" \
    --tenant "$TENANT" --node-endpoint "$server_ep" --instance-generation 1 \
    --operation-id "dual-ssh-remote-unauthorized-1"
  need_text "$EVIDENCE_DIR/remote-unauthorized42.log" "result=rejected"
  need_text "$EVIDENCE_DIR/remote-unauthorized42.log" "HOSTING_PLATFORM_SERVICE_SUBJECT_MISMATCH"
  stop_local_server
  echo "PASS host42 object_id=$object_id local_listen=$listen_addr remote_addr=$client_addr" | tee -a "$SUMMARY_FILE"
}

run_member_cases() {
  CURRENT_CASE="member-setup"
  local provider="$WORK_DIR/provider_member"
  mkdir -p "$provider"
  local member_ep
  member_ep="$(remote_identity_endpoint "$REMOTE_MEMBER_DIR" "${REMOTE_LOG_DIR}\\identity_member" "$EVIDENCE_DIR/remote-identity-member.log")"
  run_local_cli "$EVIDENCE_DIR/local-group-member.log" group-save \
    --data-dir "$provider" --conversation-id "$GROUP_ID" --epoch 7 \
    --member "$OPERATOR_KEY" \
    --member "${MEMBER_DOMAIN}:${MEMBER_PEER}:${member_ep}"
  local source="$provider/dual-ssh-secret-member.bin"
  local secret='member CLI ND45 hosted bytes after publisher shutdown dual-ssh'
  printf '%s' "$secret" > "$source"
  local source_hash
  source_hash="$(sha256_file "$source")"
  local expires
  expires=$(( $(now_ms) + 600000 ))
  run_local_cli "$EVIDENCE_DIR/local-setup-member.log" hosting-setup \
    --data-dir "$provider" --operation-id "dual-ssh-member-setup" \
    --domain "$OPERATOR_DOMAIN" --peer "$OPERATOR_PEER" \
    --group-id "$GROUP_ID" --endpoint-id "$NODE_ENDPOINT_ID" \
    --service-domain "$SERVICE_DOMAIN" --service-peer "$SERVICE_PEER" \
    --storage-bytes 4096 --retention-ms 600000 --expires-at-ms "$expires" \
    --file "$source" --allow-contribute true
  local object_id group_grant_id assignment_id
  object_id="$(field_from_log "$EVIDENCE_DIR/local-setup-member.log" object_id)"
  group_grant_id="$(field_from_log "$EVIDENCE_DIR/local-setup-member.log" group_grant_id)"
  assignment_id="$(field_from_log "$EVIDENCE_DIR/local-setup-member.log" assignment_id)"
  [[ -n "$object_id" && -n "$group_grant_id" && -n "$assignment_id" ]] \
    || fail "object/group_grant/assignment id missing in local-setup-member.log"
  rm -f "$source"
  start_local_server "$EVIDENCE_DIR/local-member-server.log" hosting-member-serve \
    --data-dir "$provider" --listen "127.0.0.1:0" --instance-generation 1
  local listen_addr provider_ep client_addr
  listen_addr="$(field_from_log "$EVIDENCE_DIR/local-member-server.log" listen)"
  provider_ep="$(field_from_log "$EVIDENCE_DIR/local-member-server.log" endpoint)"
  [[ -n "$listen_addr" && -n "$provider_ep" ]] || fail "member server ready fields missing"
  start_app_tunnel "$listen_addr" "$EVIDENCE_DIR/app-tunnel-member.log"
  client_addr="$APP_CLIENT_ADDR"

  local member_common=(--data-dir "$REMOTE_MEMBER_DIR" --addr "$client_addr"
    --domain "$MEMBER_DOMAIN" --peer "$MEMBER_PEER" --group-id "$GROUP_ID"
    --group-epoch 7 --tenant "$TENANT" --node-endpoint "$provider_ep"
    --instance-generation 1)

  if [[ $HAS_43 -eq 1 ]]; then
    CURRENT_CASE="host43"
    echo "INFO: running host43 (member retrieve + SAVED hash + replay)"
    local retrieve=(hosting-member-retrieve "${member_common[@]}"
      --object-id "$object_id" --file-name "saved-dual-ssh.bin")
    remote_cli_ok "$EVIDENCE_DIR/remote-retrieve43.log" \
      "${retrieve[@]}" --operation-id "dual-ssh-retrieve-1"
    need_text "$EVIDENCE_DIR/remote-retrieve43.log" "state=SAVED"
    need_text "$EVIDENCE_DIR/remote-retrieve43.log" "member_saved=true"
    need_text "$EVIDENCE_DIR/remote-retrieve43.log" "saved_evidence=true"
    need_text "$EVIDENCE_DIR/remote-retrieve43.log" "saved_barrier=FILE_COMMIT_BARRIER_COMPLETED"
    forbid_text "$EVIDENCE_DIR/remote-retrieve43.log" "storage_ref"
    forbid_text "$EVIDENCE_DIR/remote-retrieve43.log" "dual-ssh-secret-member.bin"
    forbid_text "$EVIDENCE_DIR/remote-retrieve43.log" "$secret"
    local transfer_id
    transfer_id="$(field_from_log "$EVIDENCE_DIR/remote-retrieve43.log" transfer_id)"
    [[ -n "$transfer_id" ]] || fail "transfer_id missing in remote-retrieve43.log"
    local saved_path="${REMOTE_MEMBER_DIR}\\files\\output\\saved-dual-ssh.bin"
    local saved_hash
    saved_hash="$(remote_file_hash "$EVIDENCE_DIR/remote-saved-hash43.log" "$saved_path")"
    [[ "$saved_hash" == "$source_hash" ]] \
      || fail "remote delivered file hash mismatch: source=$source_hash saved=$saved_hash"
    echo "INFO: remote saved hash verified: $saved_hash"
    member_bandwidth_ledger "$provider/hosting.sqlite" "$group_grant_id" \
      > "$EVIDENCE_DIR/local-member-ledger43-before-replay.log" \
      || fail "failed to read provider bandwidth ledger before replay"

    remote_cli_ok "$EVIDENCE_DIR/remote-retrieve43-replay.log" \
      "${retrieve[@]}" --operation-id "dual-ssh-retrieve-1"
    need_text "$EVIDENCE_DIR/remote-retrieve43-replay.log" "state=SAVED"
    local replay_transfer_id
    replay_transfer_id="$(field_from_log "$EVIDENCE_DIR/remote-retrieve43-replay.log" transfer_id)"
    [[ "$replay_transfer_id" == "$transfer_id" ]] || fail "retrieve replay transfer_id changed"
    member_bandwidth_ledger "$provider/hosting.sqlite" "$group_grant_id" \
      > "$EVIDENCE_DIR/local-member-ledger43-after-replay.log" \
      || fail "failed to read provider bandwidth ledger after replay"
    cmp -s "$EVIDENCE_DIR/local-member-ledger43-before-replay.log" \
      "$EVIDENCE_DIR/local-member-ledger43-after-replay.log" \
      || fail "HOST-48 replay changed provider bandwidth ledger"

    remote_cli_fail "$EVIDENCE_DIR/remote-retrieve43-conflict.log" \
      "${retrieve[@]}" --operation-id "dual-ssh-retrieve-1" \
      --replay-nonce "99999999999999999999999999999999"
    need_text "$EVIDENCE_DIR/remote-retrieve43-conflict.log" "OPERATION_CONFLICT"
    forbid_text "$EVIDENCE_DIR/remote-retrieve43-conflict.log" "member_saved=true"
    member_bandwidth_ledger "$provider/hosting.sqlite" "$group_grant_id" \
      > "$EVIDENCE_DIR/local-member-ledger43-after-conflict.log" \
      || fail "failed to read provider bandwidth ledger after conflict"
    cmp -s "$EVIDENCE_DIR/local-member-ledger43-before-replay.log" \
      "$EVIDENCE_DIR/local-member-ledger43-after-conflict.log" \
      || fail "HOST-48 conflict changed provider bandwidth ledger"

    remote_cli_fail "$EVIDENCE_DIR/remote-retrieve43-blocked.log" \
      "${retrieve[@]}" --operation-id "dual-ssh-retrieve-blocked-1"
    need_text "$EVIDENCE_DIR/remote-retrieve43-blocked.log" "HOSTING_LOCAL_SAVE_FAILED"
    forbid_text "$EVIDENCE_DIR/remote-retrieve43-blocked.log" "member_saved=true"
    local saved_hash_after
    saved_hash_after="$(remote_file_hash "$EVIDENCE_DIR/remote-saved-hash43-after.log" "$saved_path")"
    [[ "$saved_hash_after" == "$source_hash" ]] || fail "existing saved file changed"
    echo "PASS host43 object_id=$object_id transfer_id=$transfer_id hash=$saved_hash ledger_replay_unchanged=true" | tee -a "$SUMMARY_FILE"
  fi

  if [[ $HAS_44 -eq 1 ]]; then
    CURRENT_CASE="host44"
    echo "INFO: running host44 (contribution consent, bandwidth, stop)"
    local local_original="$WORK_DIR/member-original.bin"
    printf '%s' 'member local original survives dual-ssh contribution stop' > "$local_original"
    local original_hash
    original_hash="$(sha256_file "$local_original")"
    upload_remote_file "$local_original" "${REMOTE_MEMBER_DIR}\\member-original.bin" \
      "$EVIDENCE_DIR/remote-upload-original44.log"
    local remote_original="${REMOTE_MEMBER_DIR}\\member-original.bin"
    local remote_original_hash
    remote_original_hash="$(remote_file_hash "$EVIDENCE_DIR/remote-original-hash44-before.log" "$remote_original")"
    [[ "$remote_original_hash" == "$original_hash" ]] \
      || fail "remote original hash mismatch before contribution"

    remote_cli_fail "$EVIDENCE_DIR/remote-contrib44-no-consent.log" \
      hosting-member-contribute-enable "${member_common[@]}" \
      --object-id "$object_id" --consent false --max-bandwidth-bps 8000 \
      --operation-id "dual-ssh-contrib-no-consent"
    need_text "$EVIDENCE_DIR/remote-contrib44-no-consent.log" "HOSTING_CONTRIBUTION_CONSENT_REQUIRED"

    remote_cli_ok "$EVIDENCE_DIR/remote-contrib44-enable.log" \
      hosting-member-contribute-enable "${member_common[@]}" \
      --object-id "$object_id" --consent true --max-bandwidth-bps 8000 \
      --operation-id "dual-ssh-contrib-enable"
    need_text "$EVIDENCE_DIR/remote-contrib44-enable.log" "state=ACTIVE"
    local contribution_id
    contribution_id="$(tr -d '\r' < "$EVIDENCE_DIR/remote-contrib44-enable.log" \
      | sed -n 's/.*"contribution_id":"\([0-9a-f]*\)".*/\1/p' | head -1)"
    [[ -n "$contribution_id" ]] || fail "contribution_id missing"

    remote_cli_ok "$EVIDENCE_DIR/remote-contrib44-upload1.log" \
      hosting-member-contribute-upload "${member_common[@]}" \
      --contribution-id "$contribution_id" --bytes 600 \
      --operation-id "dual-ssh-contrib-upload-1"
    need_text "$EVIDENCE_DIR/remote-contrib44-upload1.log" '"uploaded_bytes":600'

    remote_cli_fail "$EVIDENCE_DIR/remote-contrib44-upload2.log" \
      hosting-member-contribute-upload "${member_common[@]}" \
      --contribution-id "$contribution_id" --bytes 5000 \
      --operation-id "dual-ssh-contrib-upload-2"
    need_text "$EVIDENCE_DIR/remote-contrib44-upload2.log" "HOSTING_BANDWIDTH_LIMIT_EXCEEDED"

    sleep 1.2
    remote_cli_ok "$EVIDENCE_DIR/remote-contrib44-upload3.log" \
      hosting-member-contribute-upload "${member_common[@]}" \
      --contribution-id "$contribution_id" --bytes 600 \
      --operation-id "dual-ssh-contrib-upload-3"
    need_text "$EVIDENCE_DIR/remote-contrib44-upload3.log" '"uploaded_bytes":1200'
    need_text "$EVIDENCE_DIR/remote-contrib44-upload3.log" '"revision":3'

    remote_cli_ok "$EVIDENCE_DIR/remote-contrib44-stop.log" \
      hosting-member-contribute-stop "${member_common[@]}" \
      --contribution-id "$contribution_id" --expected-revision 3 \
      --operation-id "dual-ssh-contrib-stop"
    need_text "$EVIDENCE_DIR/remote-contrib44-stop.log" "state=STOPPED"

    remote_cli_fail "$EVIDENCE_DIR/remote-contrib44-upload-after-stop.log" \
      hosting-member-contribute-upload "${member_common[@]}" \
      --contribution-id "$contribution_id" --bytes 50 \
      --operation-id "dual-ssh-contrib-upload-after-stop"
    need_text "$EVIDENCE_DIR/remote-contrib44-upload-after-stop.log" "HOSTING_CONTRIBUTION_STOPPED"

    local remote_original_hash_after
    remote_original_hash_after="$(remote_file_hash "$EVIDENCE_DIR/remote-original-hash44-after.log" "$remote_original")"
    [[ "$remote_original_hash_after" == "$original_hash" ]] \
      || fail "remote original changed after contribution stop"
    echo "PASS host44 object_id=$object_id contribution_id=$contribution_id original_hash=$original_hash" | tee -a "$SUMMARY_FILE"
  fi

  if [[ $HAS_43 -eq 1 ]]; then
    CURRENT_CASE="host43-revocation"
    member_bandwidth_ledger "$provider/hosting.sqlite" "$group_grant_id" \
      > "$EVIDENCE_DIR/local-member-ledger43-before-revoke.log" \
      || fail "failed to read provider bandwidth ledger before revocation"
    # The local CLI holds the provider data-dir writer lock while serving, so
    # stop it, revoke on the same persisted directory, then restart it.
    stop_local_server
    run_local_cli "$EVIDENCE_DIR/local-revoke-member.log" hosting-revoke \
      --data-dir "$provider" --domain "$OPERATOR_DOMAIN" --peer "$OPERATOR_PEER" \
      --assignment-id "$assignment_id" --expected-revision 2
    need_text "$EVIDENCE_DIR/local-revoke-member.log" "state=REVOKED"
    start_local_server "$EVIDENCE_DIR/local-member-server-revoked.log" hosting-member-serve \
      --data-dir "$provider" --listen "127.0.0.1:0" --instance-generation 1
    local revoked_listen revoked_ep revoked_addr
    revoked_listen="$(field_from_log "$EVIDENCE_DIR/local-member-server-revoked.log" listen)"
    revoked_ep="$(field_from_log "$EVIDENCE_DIR/local-member-server-revoked.log" endpoint)"
    [[ -n "$revoked_listen" && -n "$revoked_ep" ]] \
      || fail "revoked member server ready fields missing"
    start_app_tunnel "$revoked_listen" "$EVIDENCE_DIR/app-tunnel-member-revoked.log"
    revoked_addr="$APP_CLIENT_ADDR"
    remote_cli_fail "$EVIDENCE_DIR/remote-retrieve43-after-revoke.log" \
      hosting-member-retrieve --data-dir "$REMOTE_MEMBER_DIR" --addr "$revoked_addr" \
      --domain "$MEMBER_DOMAIN" --peer "$MEMBER_PEER" --group-id "$GROUP_ID" \
      --group-epoch 7 --tenant "$TENANT" --node-endpoint "$revoked_ep" \
      --instance-generation 1 --object-id "$object_id" \
      --file-name "saved-dual-ssh-revoked.bin" --operation-id "dual-ssh-retrieve-1"
    need_text "$EVIDENCE_DIR/remote-retrieve43-after-revoke.log" "HOSTING_ASSIGNMENT_REVOKED"
    forbid_text "$EVIDENCE_DIR/remote-retrieve43-after-revoke.log" "member_saved=true"
    member_bandwidth_ledger "$provider/hosting.sqlite" "$group_grant_id" \
      > "$EVIDENCE_DIR/local-member-ledger43-after-revoke.log" \
      || fail "failed to read provider bandwidth ledger after revocation"
    cmp -s "$EVIDENCE_DIR/local-member-ledger43-before-revoke.log" \
      "$EVIDENCE_DIR/local-member-ledger43-after-revoke.log" \
      || fail "HOST-48 revocation changed provider bandwidth ledger"
    echo "PASS host43-revocation replay_rejected=HOSTING_ASSIGNMENT_REVOKED ledger_unchanged=true" | tee -a "$SUMMARY_FILE"
  fi

  stop_local_server
}

if [[ $HAS_42 -eq 1 ]]; then
  run_case_host42
fi
if [[ $HAS_43 -eq 1 || $HAS_44 -eq 1 ]]; then
  run_member_cases
fi

echo "dual-machine acceptance passed cases=$CASES evidence=$EVIDENCE_DIR" | tee -a "$SUMMARY_FILE"

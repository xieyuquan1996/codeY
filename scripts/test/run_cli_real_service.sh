#!/usr/bin/env bash
set -u
set -o pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
BIN="$ROOT/target/release/codey"
LOG="$ROOT/scripts/test/last_real_service_run.log"

PASS_COUNT=0
FAIL_COUNT=0
CURRENT_TMP=""
LAST_STDOUT=""
LAST_STDERR=""
LAST_RC=0
SETUP_BODY=""
STOP_ALL=0

: > "$LOG"

log() {
  printf '%s\n' "$*" | tee -a "$LOG"
}

make_workspace() {
  mktemp -d "${TMPDIR:-/tmp}/codey-cli-real.XXXXXX"
}

cleanup_case() {
  CURRENT_TMP=""
  LAST_STDOUT=""
  LAST_STDERR=""
  LAST_RC=0
}

case_header() {
  local id="$1"
  local label="$2"
  CURRENT_TMP="$(make_workspace)"
  LAST_STDOUT="$CURRENT_TMP/stdout.txt"
  LAST_STDERR="$CURRENT_TMP/stderr.txt"
  log ""
  log "### $id: $label"
}

run_cmd() {
  local rc=0
  "$@" >"$LAST_STDOUT" 2>"$LAST_STDERR" || rc=$?
  LAST_RC=$rc
}

show_fail_diag() {
  log "exit code: $LAST_RC"
  log "stdout (last 20 lines):"
  tail -n 20 "$LAST_STDOUT" 2>/dev/null | tee -a "$LOG"
  log "stderr (last 20 lines):"
  tail -n 20 "$LAST_STDERR" 2>/dev/null | tee -a "$LOG"
  if [[ -n "${CURRENT_TMP:-}" && -d "$CURRENT_TMP" ]]; then
    log "filesystem state:"
    find "$CURRENT_TMP" -maxdepth 4 \( -type f -o -type d \) | sort | tee -a "$LOG"
  fi
}

record_result() {
  local id="$1"
  local label="$2"
  local status="$3"
  local reason="${4:-}"
  if [[ "$status" == "PASS" ]]; then
    PASS_COUNT=$((PASS_COUNT + 1))
    log "$id  $label : PASS"
  else
    FAIL_COUNT=$((FAIL_COUNT + 1))
    log "$id  $label : FAIL${reason:+ ($reason)}"
    show_fail_diag
  fi
}

setup_0() {
  SETUP_BODY="$(mktemp "${TMPDIR:-/tmp}/codey-setup0-body.XXXXXX")"
  local code=""
  code="$(
    curl -sS -o "$SETUP_BODY" -w "%{http_code}" -X POST \
      http://127.0.0.1:8000/v1/messages \
      -H "x-api-key: my-super-secret-password-123" \
      -H "anthropic-version: 2023-06-01" \
      -H "content-type: application/json" \
      -d '{"model":"claude-opus-4-5","max_tokens":16,"messages":[{"role":"user","content":"hi"}]}'
  )"
  local rc=$?

  log "### Setup-0: service reachable"
  log "status: $code"

  if [[ $rc -ne 0 || "$code" != "200" ]]; then
    log "body:"
    cat "$SETUP_BODY" 2>/dev/null | tee -a "$LOG"
    return 1
  fi
}

t1_help() {
  case_header T1 "--help"
  run_cmd "$BIN" --help
  if [[ $LAST_RC -eq 0 ]] && grep -q "Usage" "$LAST_STDOUT" && grep -q "run" "$LAST_STDOUT" && grep -q "resume" "$LAST_STDOUT"; then
    record_result T1 "--help" PASS
  else
    record_result T1 "--help" FAIL "expected help text"
    STOP_ALL=1
  fi
  cleanup_case
}

t2_version() {
  case_header T2 "--version"
  run_cmd "$BIN" --version
  if [[ $LAST_RC -eq 0 ]] && grep -q "codey" "$LAST_STDOUT" && grep -q "0.1.0" "$LAST_STDOUT"; then
    record_result T2 "--version" PASS
  else
    record_result T2 "--version" FAIL "expected version text"
    STOP_ALL=1
  fi
  cleanup_case
}

t3_missing_api_key() {
  case_header T3 "missing API key"
  run_cmd env -i HOME="$HOME" PATH="$PATH" "$BIN" run "ping"
  if [[ $LAST_RC -ne 0 ]] && grep -qi "ANTHROPIC_API_KEY" "$LAST_STDERR"; then
    record_result T3 "missing API key" PASS
  else
    record_result T3 "missing API key" FAIL "expected missing key diagnostic"
  fi
  cleanup_case
}

t4_happy_path() {
  case_header T4 "happy path"
  local workdir="$CURRENT_TMP/workspace"
  mkdir -p "$workdir"
  (
    cd "$workdir" || exit 90
    ANTHROPIC_API_KEY=my-super-secret-password-123 \
      ANTHROPIC_BASE_URL=http://127.0.0.1:8000 \
      "$BIN" run "say hi in one word" --max-iterations 3
  ) >"$LAST_STDOUT" 2>"$LAST_STDERR"
  LAST_RC=$?

  if [[ $LAST_RC -eq 0 ]] \
    && [[ -s "$workdir/.codey/cache.db" ]] \
    && compgen -G "$workdir/.codey/rollouts/rollout-*.jsonl" >/dev/null \
    && grep -q '"type":"plan_started"' "$workdir"/.codey/rollouts/rollout-*.jsonl \
    && [[ -s "$LAST_STDOUT" ]]; then
    record_result T4 "happy path" PASS
  else
    record_result T4 "happy path" FAIL "artifact or output assertion failed"
  fi
  cleanup_case
}

t5_rollout_dir_none() {
  case_header T5 "--rollout-dir none"
  local workdir="$CURRENT_TMP/workspace"
  mkdir -p "$workdir"
  (
    cd "$workdir" || exit 90
    ANTHROPIC_API_KEY=my-super-secret-password-123 \
      ANTHROPIC_BASE_URL=http://127.0.0.1:8000 \
      "$BIN" run "say hi" --rollout-dir none --max-iterations 3
  ) >"$LAST_STDOUT" 2>"$LAST_STDERR"
  LAST_RC=$?

  if [[ $LAST_RC -eq 0 ]] && [[ ! -d "$workdir/.codey/rollouts" || -z "$(find "$workdir/.codey/rollouts" -type f -print -quit 2>/dev/null)" ]]; then
    record_result T5 "--rollout-dir none" PASS
  else
    record_result T5 "--rollout-dir none" FAIL "rollout dir assertion failed"
  fi
  cleanup_case
}

t6_resume() {
  case_header T6 "resume"
  local workdir="$CURRENT_TMP/workspace"
  local step1_out="$CURRENT_TMP/step1.stdout"
  local step1_err="$CURRENT_TMP/step1.stderr"
  local step2_out="$CURRENT_TMP/step2.stdout"
  local step2_err="$CURRENT_TMP/step2.stderr"
  mkdir -p "$workdir"

  (
    cd "$workdir" || exit 90
    ANTHROPIC_API_KEY=my-super-secret-password-123 \
      ANTHROPIC_BASE_URL=http://127.0.0.1:8000 \
      "$BIN" run "say hi in one word" --max-iterations 3
  ) >"$step1_out" 2>"$step1_err"
  local rc1=$?
  local rollout=""
  rollout="$(find "$workdir/.codey/rollouts" -name 'rollout-*.jsonl' -type f 2>/dev/null | head -n 1)"

  local start_ts
  start_ts="$(date +%s)"
  if [[ -n "$rollout" ]]; then
    "$BIN" resume "$rollout" --workspace "$workdir" >"$step2_out" 2>"$step2_err"
    LAST_RC=$?
  else
    LAST_RC=91
  fi
  local end_ts
  end_ts="$(date +%s)"
  local duration=$((end_ts - start_ts))

  cat "$step2_out" >"$LAST_STDOUT" 2>/dev/null || true
  cat "$step2_err" >"$LAST_STDERR" 2>/dev/null || true

  if [[ $rc1 -eq 0 ]] && [[ $LAST_RC -eq 0 ]] && [[ -n "$rollout" ]] && [[ $duration -le 10 ]] && [[ -s "$LAST_STDOUT" ]]; then
    record_result T6 "resume" PASS
  else
    record_result T6 "resume" FAIL "resume assertions failed"
  fi
  cleanup_case
}

t7_invalid_config() {
  case_header T7 "invalid config"
  local workdir="$CURRENT_TMP/workspace"
  mkdir -p "$workdir/.codey"
  printf 'not valid = toml = \n' > "$workdir/.codey/config.toml"
  (
    cd "$workdir" || exit 90
    ANTHROPIC_API_KEY=my-super-secret-password-123 \
      ANTHROPIC_BASE_URL=http://127.0.0.1:8000 \
      "$BIN" run "ping"
  ) >"$LAST_STDOUT" 2>"$LAST_STDERR"
  LAST_RC=$?

  if [[ $LAST_RC -ne 0 ]] && grep -Eiq "config|toml|parse" "$LAST_STDERR"; then
    record_result T7 "invalid config" PASS
  else
    record_result T7 "invalid config" FAIL "expected config parse diagnostic"
  fi
  cleanup_case
}

t8_max_iterations() {
  case_header T8 "max iterations"
  local workdir="$CURRENT_TMP/workspace"
  mkdir -p "$workdir"
  (
    cd "$workdir" || exit 90
    ANTHROPIC_API_KEY=my-super-secret-password-123 \
      ANTHROPIC_BASE_URL=http://127.0.0.1:8000 \
      "$BIN" run "keep emitting plans, never stop, force me to hit the iteration cap" --max-iterations 2
  ) >"$LAST_STDOUT" 2>"$LAST_STDERR"
  LAST_RC=$?

  local plan_count=999
  if compgen -G "$workdir/.codey/rollouts/rollout-*.jsonl" >/dev/null; then
    plan_count="$(grep -h -c '"type":"plan_started"' "$workdir"/.codey/rollouts/rollout-*.jsonl | awk '{s+=$1} END{print s+0}')"
  fi

  if [[ $LAST_RC -eq 0 ]] && [[ $plan_count -le 2 ]] && [[ -s "$LAST_STDOUT" ]]; then
    record_result T8 "max iterations" PASS
  else
    record_result T8 "max iterations" FAIL "iteration cap assertions failed"
  fi
  cleanup_case
}

t9_trailing_slash() {
  case_header T9 "trailing slash"
  local workdir="$CURRENT_TMP/workspace"
  mkdir -p "$workdir"
  (
    cd "$workdir" || exit 90
    ANTHROPIC_API_KEY=my-super-secret-password-123 \
      ANTHROPIC_BASE_URL=http://127.0.0.1:8000/// \
      "$BIN" run "say hi" --max-iterations 2
  ) >"$LAST_STDOUT" 2>"$LAST_STDERR"
  LAST_RC=$?

  if [[ $LAST_RC -eq 0 ]] && [[ -s "$workdir/.codey/cache.db" ]] && compgen -G "$workdir/.codey/rollouts/rollout-*.jsonl" >/dev/null; then
    record_result T9 "trailing slash" PASS
  else
    record_result T9 "trailing slash" FAIL "base url slash handling failed"
  fi
  cleanup_case
}

t10_absolute_paths() {
  case_header T10 "absolute paths"
  local workdir="$CURRENT_TMP/workspace"
  local cache_path
  cache_path="$(mktemp -u "${TMPDIR:-/tmp}/codey-cache.XXXX.db.tmp")"
  mkdir -p "$workdir"

  ANTHROPIC_API_KEY=my-super-secret-password-123 \
    ANTHROPIC_BASE_URL=http://127.0.0.1:8000 \
    "$BIN" run "say hi" --workspace "$workdir" --cache "$cache_path" --max-iterations 2 \
    >"$LAST_STDOUT" 2>"$LAST_STDERR"
  LAST_RC=$?

  if [[ $LAST_RC -eq 0 ]] && [[ -f "$cache_path" ]] && compgen -G "$workdir/.codey/rollouts/rollout-*.jsonl" >/dev/null; then
    record_result T10 "absolute paths" PASS
  else
    record_result T10 "absolute paths" FAIL "cache/workspace assertions failed"
  fi
  cleanup_case
}

main() {
  log "## CLI E2E Report (real service, 127.0.0.1:8000)"
  log ""

  if [[ ! -x "$BIN" ]]; then
    log "binary missing: $BIN"
    exit 1
  fi

  if ! setup_0; then
    exit 2
  fi

  log ""
  log "### Test Results"

  t1_help
  if [[ $STOP_ALL -eq 1 ]]; then
    log ""
    log "Summary: $PASS_COUNT PASS / $FAIL_COUNT FAIL out of 10."
    exit 1
  fi
  t2_version
  if [[ $STOP_ALL -eq 1 ]]; then
    log ""
    log "Summary: $PASS_COUNT PASS / $FAIL_COUNT FAIL out of 10."
    exit 1
  fi

  t3_missing_api_key
  t4_happy_path
  t5_rollout_dir_none
  t6_resume
  t7_invalid_config
  t8_max_iterations
  t9_trailing_slash
  t10_absolute_paths

  log ""
  log "Summary: $PASS_COUNT PASS / $FAIL_COUNT FAIL out of 10."

  if [[ $FAIL_COUNT -ne 0 ]]; then
    exit 1
  fi
}

main "$@"

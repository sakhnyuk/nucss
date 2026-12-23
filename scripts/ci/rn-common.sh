# Sourced by the RN bench and consumer build scripts after common.sh: the React Native bench apps
# (apps/rn-full-bench for @nucss/rn, apps/rn-lite-bench for @nucss/rn-lite), their dependencies, and the runtime smoke
# their index.smoke.js runs (apps/rn-bench-shared/smokeRunner.ts). Build output and logs go to target/rn-ci/.

RN_OUT="$ROOT/target/rn-ci"
# Longest a smoke run may take, launch to result, before it fails.
RN_SMOKE_TIMEOUT="${NUC_RN_SMOKE_TIMEOUT:-120}"

rn_die() { echo "${RN_SCRIPT:-rn}: $*" >&2; exit 2; }

# Check the library delivered in the APK, including every ABI of a multi-ABI consumer.
rn_check_page_size() {
  local apk="$1" abi lib readelf aligns align
  local -a abis
  # Validate before read drops a trailing comma or stops at the first newline.
  local name='[[:alnum:]_][[:alnum:]_.-]*'
  [[ "$2" =~ ^$name(,$name)*$ ]] || rn_die "invalid Android ABI list: $2"
  IFS=',' read -r -a abis <<<"$2"
  case "$3" in
    @nucss/rn) lib=libnucss_rn_fabric.so ;;
    @nucss/rn-lite) lib=libnucss_rn_lite_fabric.so ;;
    *) rn_die "unknown RN package $3" ;;
  esac
  for readelf in "$ANDROID_NDK_HOME"/toolchains/llvm/prebuilt/*/bin/llvm-readelf; do
    [[ -x "$readelf" ]] && break
  done
  [[ -x "$readelf" ]] || rn_die "missing llvm-readelf in $ANDROID_NDK_HOME"
  for abi in "${abis[@]}"; do
    aligns="$(unzip -p "$apk" "lib/$abi/$lib" | "$readelf" -lW - | awk '$1 == "LOAD" { print $NF }')" ||
      rn_die "cannot inspect lib/$abi/$lib in $apk"
    [[ -n "$aligns" ]] || rn_die "$abi/$lib has no LOAD segments"
    for align in $aligns; do
      ((align >= 16384)) || rn_die "$abi/$lib has LOAD alignment $align, below 16 KB"
    done
  done
}

# --targets full,lite -> RN_TARGETS=(full lite)
rn_parse_targets() {
  local csv="$1" t
  IFS=',' read -r -a RN_TARGETS <<<"$csv"
  [[ ${#RN_TARGETS[@]} -gt 0 ]] || rn_die "--targets names no target"
  for t in "${RN_TARGETS[@]}"; do
    case "$t" in full|lite) ;; *) rn_die "unknown target $t (full, lite)" ;; esac
  done
}

rn_app_dir() { echo "$ROOT/apps/rn-$1-bench"; }
rn_target_id() { echo "rn-$1"; }
rn_package() { case "$1" in full) echo @nucss/rn ;; lite) echo @nucss/rn-lite ;; esac; }
rn_scheme() { case "$1" in full) echo RnFullBench ;; lite) echo RnLiteBench ;; esac; }
rn_android_package() { case "$1" in full) echo com.rnfullbench ;; lite) echo com.rnlitebench ;; esac; }

# The cases a target's smoke must report on a platform. Kept here, not read from the app, so that a case that stops
# running fails the job instead of vanishing from it. S7e–S7g require Android touch or window capture.
rn_expected_cases() { # target platform
  case "$1:$2" in
    full:*) echo S1,S2,S3,S4,S5,S6,S8,S9 ;;
    lite:android) echo S7a,S7b,S7c,S7d,S7e,S7f,S7g ;;
    lite:ios) echo S7a,S7b,S7c,S7d ;;
  esac
}

# The CSS compiler (the apps' Metro plugin runs it) and the TypeScript declarations of the packages. The engine for
# the platform is built by the caller (scripts/build-rn-{full,lite}-{ios,android}.sh).
rn_build_shared() {
  step "the CSS compiler"
  scripts/build-compiler-wasm.sh
  step "the packages' type declarations"
  bun scripts/rn-types.ts
  step "the shared native sources"
  bun scripts/sync-native-shared.ts
}

# The app's npm dependencies from its package-lock.json. --install-links copies the file: packages (@nucss/*) into
# node_modules instead of linking them, so Metro bundles real files, as an app that installs the packages does.
rn_install_app() { # target
  local dir
  dir="$(rn_app_dir "$1")"
  step "npm ci in apps/rn-$1-bench"
  (cd "$dir" && npm ci --install-links --no-audit --no-fund)
}

# CocoaPods stops under a locale that is not UTF-8 (the C locale of a bare CI shell).
rn_pod_install() { LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 pod install; }

# The run's metadata for the report.
rn_meta_args() { # platform device
  local sha pin
  sha="$(git rev-parse --short HEAD 2>/dev/null || echo unknown)"
  pin="$(grep -v '^#' "$ROOT/scripts/nitro-pin" 2>/dev/null | head -n1 | tr -d '[:space:]' || true)"
  RN_META=(--meta "title=React Native runtime smoke ($1)" --meta "commit=$sha" --meta "nitroPin=${pin:-unknown}" --meta "device=$2")
}

# The cases of a target that a run expects: all of them, or those whose id contains --only (the app's NucSmokeOnly
# filter does the same).
rn_selected_cases() { # target platform
  local ids
  ids="$(rn_expected_cases "$1" "$2")"
  [[ -z "${ONLY:-}" ]] || ids="$(tr ',' '\n' <<<"$ids" | grep -F -- "$ONLY" | paste -sd, - || true)"
  echo "$ids"
}

# --only must be part of the id of a case some target runs on this platform.
rn_check_only() { # platform
  [[ -n "${ONLY:-}" ]] || return 0
  local t
  for t in "${RN_TARGETS[@]}"; do
    [[ -z "$(rn_selected_cases "$t" "$1")" ]] || return 0
  done
  rn_die "--only $ONLY: no case of ${RN_TARGETS[*]} on $1 has it in its id"
}

# Whether the smoke runs target on platform: a target with no case that --only selects is left out of the run.
rn_target_runs() { # target platform
  [[ -n "$(rn_selected_cases "$1" "$2")" ]] && return 0
  echo "${RN_SCRIPT:-rn}: --only $ONLY selects no case of $(rn_target_id "$1"): not run" >&2
  return 1
}

# Reads the result files and fails the job unless every expected case passed. Every target run is expected.
rn_report() { # platform device result...
  local platform="$1" device="$2"
  shift 2
  local expect=() t ids
  for t in "${RN_TARGETS[@]}"; do
    ids="$(rn_selected_cases "$t" "$platform")"
    [[ -z "$ids" ]] || expect+=(--expect "$(rn_target_id "$t"):$ids")
  done
  rn_meta_args "$platform" "$device"
  step "the smoke report"
  bun scripts/ci/rn-smoke-report.ts "$@" ${expect[@]+"${expect[@]}"} "${RN_META[@]}" --markdown "$RN_OUT/$platform/smoke.md"
}

# A build leaves the work tree as it found it: everything it writes is ignored (a lockfile that npm rewrote, a
# Podfile.lock that pod install changed, a generated file that is not ignored all fail). In CI the tree starts clean.
rn_tree_state() { { git status --porcelain --untracked-files=all; git diff HEAD --binary; } | shasum | cut -d' ' -f1; }
rn_tree_begin() { RN_TREE_BEFORE="$(rn_tree_state)"; }
rn_tree_end() {
  if [[ "$(rn_tree_state)" != "$RN_TREE_BEFORE" ]]; then
    echo "${RN_SCRIPT:-rn}: the build changed the work tree:" >&2
    git status --short >&2
    exit 1
  fi
}

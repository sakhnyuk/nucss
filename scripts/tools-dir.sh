# Sourced by scripts that use `.tools` (venv with cmake/ninja, rustup, JDK, js-tools): resolves NUC_TOOLS to this
# checkout's `.tools`, or the main checkout's in a git worktree without one, and puts `$NUC_TOOLS/venv/bin` on PATH.
if [ -z "${NUC_TOOLS:-}" ]; then
  _nuc_tools_root="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")/.." && pwd)"
  NUC_TOOLS="$_nuc_tools_root/.tools"
  if [ ! -e "$NUC_TOOLS" ] || { [ ! -d "$NUC_TOOLS/venv" ] && [ ! -d "$NUC_TOOLS/rustup" ] && [ ! -d "$NUC_TOOLS/jdk-17" ]; }; then
    _nuc_tools_main="$(dirname "$(git -C "$_nuc_tools_root" rev-parse --path-format=absolute --git-common-dir)")/.tools"
    [ -e "$_nuc_tools_main" ] && NUC_TOOLS="$_nuc_tools_main"
    unset _nuc_tools_main
  fi
  unset _nuc_tools_root
fi
export NUC_TOOLS
if [ -d "$NUC_TOOLS/venv/bin" ]; then
  case ":$PATH:" in
    *":$NUC_TOOLS/venv/bin:"*) ;;
    *) export PATH="$NUC_TOOLS/venv/bin:$PATH" ;;
  esac
fi

#!/usr/bin/env sh
set -eu
# Every command and option of `qb --help` does what its help line says, and each
# one prints something of its own: a switch that is accepted but changes nothing
# is caught here. (-m: output to a file is uncoloured anyway, so only its exit
# code is checked; the colours themselves need a terminal.)
export QBNEX_NO_ERROR_DIALOG=1
unset NO_COLOR || true

ROOT="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
REPO_ROOT="$(CDPATH= cd -- "$ROOT/../.." && pwd)"
QB="$REPO_ROOT/qb"

if [ ! -x "$QB" ]; then
  echo "[FAIL] qb not found at \"$QB\""
  echo "Build QBNex first, then run this smoke test again."
  exit 2
fi

mkdir -p "$REPO_ROOT/temp"
T="$(mktemp -d "$REPO_ROOT/temp/qbnex_cli_options_XXXXXX")"
printf 'PRINT "CLEAN_OK"\n' > "$T/clean.bas"
printf 'DIM unusedVar AS INTEGER\nPRINT "WARN_OK"\n' > "$T/warn.bas"
printf 'PRINT "before"\nx = (1 + 2\nPRINT "after the error"\n' > "$T/err.bas"
printf 'total = 5\nPRINT total\n' > "$T/undecl.bas"

FAIL=0

# run name expected-exit args... -> $T/name.txt; expected exit 1 means "not 0"
run() {
  name="$1"; want="$2"; shift 2
  set +e
  "$QB" "$@" > "$T/$name.txt" 2>&1
  ec=$?
  set -e
  if [ "$want" = 0 ] && [ "$ec" != 0 ]; then
    echo "[FAIL] qb $* exited with $ec, expected 0"; FAIL=1
  fi
  if [ "$want" != 0 ] && [ "$ec" = 0 ]; then
    echo "[FAIL] qb $* exited with 0, expected a failure"; FAIL=1
  fi
}
has() {
  grep -F -q -- "$2" "$T/$1.txt" || { echo "[FAIL] $1: missing \"$2\""; FAIL=1; }
}
hasnot() {
  if grep -F -q -- "$2" "$T/$1.txt"; then echo "[FAIL] $1: should not contain \"$2\""; FAIL=1; fi
}
exists() {
  [ -f "$1" ] || { echo "[FAIL] expected file \"$1\""; FAIL=1; }
}
missing() {
  if [ -f "$1" ]; then echo "[FAIL] unexpected file \"$1\""; FAIL=1; fi
}

# ---- commands: four different screens ----
run help 0 -h
has help "Usage: qb <file> [switches]"
run version 0 --version
has version "QBNex Compiler "
hasnot version "Usage:"
hasnot version "Repository:"
run info 0 -i
has info "Settings:"
has info "Repository:"
hasnot info "Usage:"
run examples 0 -g
has examples "Examples:"
has examples "qb run hello.bas"
hasnot examples "Usage:"
# no file: a short welcome with the commands to start with, not the whole help
run welcome 1
has welcome "Start here:"
has welcome "qb run hello.bas"
hasnot welcome "Usage:"

# ---- building: <file>, -o; the QB64 switches -c -x -p -z (not in the help) still build ----
run clean 0 "$T/clean.bas" -o "$T/clean"
has clean "Build complete:"
exists "$T/clean"
for s in c x p z; do
  run "clean_$s" 0 "$T/clean.bas" "-$s" -o "$T/clean_$s"
  has "clean_$s" "Build complete:"
  exists "$T/clean_$s"
done
"$T/clean" < /dev/null > "$T/clean_run.txt" 2>&1 || true
has clean_run "CLEAN_OK"

# ---- without -o the executable goes next to the source; --run starts it ----
rm -f "$T/clean"
run beside 0 "$T/clean.bas" -q
exists "$T/clean"
run run_after 0 "$T/clean.bas" --run -q -o "$T/run_after"
has run_after "CLEAN_OK"

# ---- qb run, program arguments after --, -wq, suggestions for typos ----
printf 'PRINT "ARGS=[" + COMMAND$ + "]"\n' > "$T/args.bas"
run run_sub 0 run "$T/clean.bas" -q
has run_sub "CLEAN_OK"
run run_args 0 run "$T/args.bas" -q -- one two
has run_args "ARGS=[one two]"
# quotes, ; and & inside an argument stay in it: the shell qb starts the program with
# runs no second command (it runs in $T, the folder qb was started in)
( cd "$T" && "$QB" run "$T/args.bas" -q -- "a'\"&mkdir INJECTED;'" < /dev/null > "$T/run_quote.txt" 2>&1 ) || true
has run_quote "mkdir INJECTED"
if [ -e "$T/INJECTED" ]; then echo "[FAIL] an argument with quotes and & ran a second command"; FAIL=1; fi
# qb run: qb's own messages go to stderr, so stdout holds the program's output alone
"$QB" run "$T/clean.bas" < /dev/null > "$T/run_out.txt" 2> "$T/run_msg.txt" || { echo "[FAIL] qb run clean.bas failed"; FAIL=1; }
has run_out "CLEAN_OK"
hasnot run_out "Build complete"
hasnot run_out "Program ended"
has run_msg "Build complete"
has run_msg "Program ended, exit code 0"
hasnot run_msg "CLEAN_OK"
if "$QB" run "$T/err.bas" < /dev/null > "$T/run_err_out.txt" 2> "$T/run_err_msg.txt"; then
  echo "[FAIL] qb run of a program that does not compile exited with 0"; FAIL=1
fi
has run_err_msg "Missing )"
hasnot run_err_out "Missing )"
hasnot run_err_out "QBNex"
# a plain build keeps everything on stdout
"$QB" "$T/clean.bas" -o "$T/plain" < /dev/null > "$T/plain_out.txt" 2> "$T/plain_msg.txt" || true
has plain_out "Build complete"
hasnot plain_msg "Build complete"
run joined 0 "$T/warn.bas" -wq -o "$T/joined"
has joined "warning: unused variable"
hasnot joined "Build complete"
run typo_switch 1 "$T/clean.bas" --werrror
has typo_switch "Did you mean -Werror?"
run typo_file 1 "$T/clen.bas"
has typo_file "Did you mean"
has typo_file "clean.bas"
run hint 0 "$T/clean.bas" -m
has hint "Run it:"
# -o takes no switch for a name, and never the source file itself
run o_switch 1 "$T/clean.bas" -o -q
has o_switch "is a switch"
run o_source 1 "$T/clean.bas" -o "$T/clean.bas"
has o_source "it is the source file"

# ---- paths: a relative name is relative to the folder qb was started in, and what a
# source names ($INCLUDE) is next to it ----
mkdir -p "$T/src"
printf "'\$INCLUDEONCE\nDIM SHARED onceArr(3) AS LONG\n" > "$T/src/once.bi"
printf "'\$INCLUDE:'once.bi'\n'\$INCLUDE:'once.bi'\nPRINT \"ONCE_OK\"; UBOUND(onceArr)\n" > "$T/src/once.bas"
run include_once 0 "$T/src/once.bas" -q -o "$T/once"
"$T/once" < /dev/null > "$T/once_run.txt" 2>&1 || true
has once_run "ONCE_OK"
# not QBNex's own README.md, from the folder qb works in (started in $T)
printf "'\$INCLUDE:'README.md'\n" > "$T/src/readme.bas"
cd "$T"
run include_missing 1 "$T/src/readme.bas" -q -o "$T/readme"
cd - > /dev/null
has include_missing "File README.md not found (looked in"
hasnot include_missing "Metacommands must start with"
# a source named in another letter case is that file (case-sensitive file systems)
run case_src 0 "$T/CLEAN.bas" -q -o "$T/case_src"
exists "$T/case_src"
# a relative source path is not looked for in the QBNex folder
(cd "$T" && "$QB" compiler/qbnex.bas -q > "$T/not_in_qbnex.txt" 2>&1) && { echo "[FAIL] compiler/qbnex.bas was found outside the start folder"; FAIL=1; }
has not_in_qbnex "Cannot find the source file"
# the stale-output warning names the file -o writes
run stale_ok 0 "$T/clean.bas" -q -o "$T/app.v2"
exists "$T/app.v2"
run stale 1 "$T/err.bas" -q -o "$T/app.v2"
has stale "Existing executable may be stale"
has stale "app.v2"
# an output folder that cannot be written is said as such (root writes anyway)
if [ "$(id -u)" != 0 ]; then
  mkdir -p "$T/ro"
  chmod 555 "$T/ro"
  run ro_out 1 "$T/clean.bas" -q -o "$T/ro/app"
  has ro_out "Cannot write"
  hasnot ro_out "internal"
  chmod 755 "$T/ro"
fi
# the default output next to app.bas is a folder app/
mkdir -p "$T/folderout"
printf 'PRINT 1\n' > "$T/folderout.bas"
run folderout 1 "$T/folderout.bas" -q
has folderout "it is a folder"

# ---- -q: no banner or progress ----
run quiet 0 "$T/clean.bas" -q -o "$T/quiet"
hasnot quiet "Build complete"
hasnot quiet "QBNex Compiler"
exists "$T/quiet"

# ---- -m ----
run mono 0 "$T/clean.bas" -m -o "$T/mono"
exists "$T/mono"

# ---- QB64 switches that do nothing here: accepted, with a note ----
run qb64sw 0 "$T/clean.bas" -z -o "$T/qb64sw"
has qb64sw "have no effect in qb"
run qb64sw_q 0 "$T/clean.bas" -z -q -o "$T/qb64sw_q"
hasnot qb64sw_q "have no effect in qb"

# ---- warnings: counted, -w shows them, -Werror blocks ----
run warn 0 "$T/warn.bas" -o "$T/warn"
has warn "warning(s) not shown; add -w"
hasnot warn "warning: unused variable"
run warn_w 0 "$T/warn.bas" -w -o "$T/warn_w"
has warn_w "warning: unused variable"
has warn_w "warning(s) shown above"
run clean_w 0 "$T/clean.bas" -w -o "$T/clean_w"
has clean_w "No warnings."
# -q keeps the warning count (help: warnings are still shown); -wq says nothing on a clean build
run warn_q 0 "$T/warn.bas" -q -o "$T/warn_q"
has warn_q "warning(s) not shown; add -w"
run warn_wq 0 "$T/warn.bas" -wq -o "$T/warn_wq"
has warn_wq "warning(s) shown above"
run clean_wq 0 "$T/clean.bas" -wq -o "$T/clean_wq"
hasnot clean_wq "No warnings."
run werror 1 "$T/warn.bas" -Werror -o "$T/werror"
has werror "warning promoted to blocking diagnostic"
missing "$T/werror"
run werror_long 1 "$T/warn.bas" --warnings-as-errors -k -o "$T/werror"
hasnot werror_long "[!] cause"

# ---- diagnostics: default, -d (lines around), -k (compact) ----
run err 1 "$T/err.bas" -o "$T/err"
has err "[!] cause"
hasnot err "after the error"
run err_d 1 "$T/err.bas" -d -o "$T/err"
has err_d "[!] cause"
has err_d "after the error"
run err_k 1 "$T/err.bas" --compact-errors -o "$T/err"
has err_k "Missing )"
hasnot err_k "[!] cause"

# ---- -e: OPTION _EXPLICIT ----
run undecl 0 "$T/undecl.bas" -o "$T/undecl"
run undecl_e 1 "$T/undecl.bas" -e -o "$T/undecl_e"
has undecl_e "'total' is not defined"
missing "$T/undecl_e"

# ---- --emit-ir and -o name.qir: QIR text, no executable ----
run emit 0 "$T/clean.bas" --emit-ir -o "$T/emit.exe"
exists "$T/emit.qir"
missing "$T/emit.exe"
run qir 0 "$T/clean.bas" -o "$T/named.qir"
exists "$T/named.qir"

# ---- --native: without a native kit it says how to get one and writes nothing ----
QBNEX_NATIVE_KIT="$T" run native 1 "$T/clean.bas" --native -o "$T/native"
has native "qb update --native-kit"
missing "$T/native"

# ---- a source file whose name starts with - or has a point in it ----
printf 'PRINT "DASH_OK"\n' > "$T/-dash.bas"
printf 'PRINT "POINT_OK"\n' > "$T/v1.2.bas"
cd "$T"
run dash 0 run -dash.bas
has dash "DASH_OK"
run point 0 run v1.2
has point "POINT_OK"
cd "$ROOT"

# ---- -s: list, read one, write one (debuginfo has no effect), reject others ----
run settings 0 -s
has settings "Settings file:"
has settings "ignorewarnings"
run settings_one 0 -s:ignorewarnings
has settings_one "ignorewarnings = "
run settings_set 0 -s:debuginfo=false
has settings_set "debuginfo = false"
hasnot settings_set "Usage:"
run settings_bad 1 -s:no-such-setting
has settings_bad "Invalid settings switch"

# ---- $EXEICON: a relative name is next to the source, whatever folder qb is started in ----
if [ "$(uname -s)" = Linux ]; then
  mkdir -p "$T/src"
  cp "$REPO_ROOT/assets/icons/windows/QBNex.ico" "$T/src/smokeicon.ico"
  printf "\$EXEICON:'./smokeicon.ico'\nPRINT \"ICON_OK\"\n" > "$T/src/icon.bas"
  run icon 0 "$T/src/icon.bas" -q --desktop-file -o "$T/icon"
  exists "$T/icon.desktop"
  [ -s "$T/icon.png" ] || { echo "[FAIL] the icon was not written as $T/icon.png"; FAIL=1; }
  missing "$REPO_ROOT/smokeicon.ico"
  # one that is not there: an error only where the icon is used
  printf "\$EXEICON:'nosuchicon.ico'\nPRINT \"ICON_OK\"\n" > "$T/src/noicon.bas"
  run noicon 0 "$T/src/noicon.bas" -q -o "$T/noicon"
  run noicon_desktop 1 "$T/src/noicon.bas" -q --desktop-file -o "$T/noicon2"
  has noicon_desktop "nosuchicon.ico' not found"
  missing "$REPO_ROOT/nosuchicon.ico"
fi

if [ "$FAIL" = 0 ]; then
  echo "CLI_OPTIONS_SMOKE_OK"
  rm -rf "$T"
  exit 0
fi
echo "CLI_OPTIONS_SMOKE_FAIL"
echo "Outputs are in \"$T\""
exit 1

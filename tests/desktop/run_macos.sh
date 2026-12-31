#!/bin/bash
# On a real Mac: AstroPilot works out 12 × 3 on the real Calculator, first
# through the accessibility tree (the pointer never moves), then with the mouse.
#   tests/desktop/run_macos.sh target/debug/astropilot
# The terminal needs Accessibility and Screen Recording permissions.
set -u
BIN="$1"; TMP=$(mktemp -d); FAILED=0
export ASTROPILOT_CONFIG="$TMP/config.toml" ASTROPILOT_DATA_DIR="$TMP" ASTROPILOT_NO_UPDATE_CHECK=1
printf 'provider = "demo"\nallow_drive = true\n' > "$TMP/config.toml"
L=(); for b in "All Clear" 1 2 Multiply 3 Equals; do L+=(--line "press [button \"$b\"]"); done
"$BIN" routines add twelve --trigger "twelve times three" "${L[@]}" --line 'press cmd+c'
osascript -e 'quit app "Calculator"' 2>/dev/null; sleep 1; open -a Calculator; sleep 4
"$BIN" look --delay 0
for mode in background drive; do
  printf '' | pbcopy
  "$BIN" run --provider ollama --mode $mode "twelve times three"
  sleep 1; got=$(pbpaste)
  if [ "$got" = 36 ]; then echo "  ok   $mode: 12 × 3 = $got on the real Calculator"; else echo "  FAIL $mode: got '$got'"; FAILED=1; fi
done
[ $FAILED = 0 ] && echo "all good" || { screencapture -x "$TMP/failed.png"; echo "$TMP"; }
exit $FAILED

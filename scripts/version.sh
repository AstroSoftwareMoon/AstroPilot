#!/usr/bin/env sh
# Set the AstroPilot version everywhere: scripts/version.sh 0.2.0
set -eu
V="${1:?usage: scripts/version.sh X.Y.Z}"
cd "$(dirname "$0")/.."
sed -i.bak "0,/^version = \".*\"/s//version = \"$V\"/" Cargo.toml && rm -f Cargo.toml.bak
sed -i.bak "s/\"version\": \".*\"/\"version\": \"$V\"/" apps/desktop/package.json && rm -f apps/desktop/package.json.bak
cargo update -w -q 2>/dev/null || true
echo "AstroPilot $V — now: git commit -am \"v$V\" && git tag v$V && git push --follow-tags"

#!/bin/sh
#Rumi IME iBus wrapper install (system-wide, needs root for the last steps)
set -e
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH"
cargo build --release
PREFIX="${PREFIX:-/usr}"
install -Dm755 target/release/ibus-engine-rumiime "$PREFIX/libexec/ibus-engine-rumiime"
install -Dm644 rumiime.xml "$PREFIX/share/ibus/component/rumiime.xml"
echo "installed. restart ibus-daemon: ibus restart"

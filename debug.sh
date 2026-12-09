#!/bin/sh
#Rumi IME デバッグ用スクリプト
#Linux: core+fcitx5アドオンをデバッグビルドし、隔離環境でfcitx5を起動して
#       D-Bus経由でキー入力テスト（tools/dbus_test.py）を実行する
#環境変数:
#  FCITX5_ROOT  fcitx5一式を展開したprefix（例: ~/workspace/tools/fcitx5dev/root）
#               未指定ならシステムのfcitx5を使う
#  KEEP_RUNNING=1  テスト後もfcitx5を残す（手で触りたいとき）
set -e
cd "$(dirname "$0")"
ROOT=$(pwd)
TESTROOT=$ROOT/build/debug-test
TESTHOME=$TESTROOT/home
mkdir -p "$TESTROOT" "$TESTHOME/.config/fcitx5"

OS=$(uname -s)
if [ "$OS" != "Linux" ]; then
	echo "debug.sh の自動テストはLinux用だよ。このOSでは core のプロトコル確認だけするね"
	(cd core && cargo build)
	python3 tools/core_smoke_test.py core/target/debug/rumi-ime-core
	exit 0
fi

echo "== core (debug) =="
(cd core && cargo build)
CORE=$ROOT/core/target/debug/rumi-ime-core
python3 tools/core_smoke_test.py "$CORE"

echo "== fcitx5 addon (debug) =="
PREFIX_ARG=""
if [ -n "$FCITX5_ROOT" ]; then
	PREFIX_ARG="-DCMAKE_PREFIX_PATH=$FCITX5_ROOT/usr"
fi
cmake -S wrapper/fcitx5 -B wrapper/fcitx5/build-debug \
	-DCMAKE_BUILD_TYPE=Debug \
	-DCMAKE_INSTALL_PREFIX="$TESTROOT/prefix" $PREFIX_ARG >/dev/null
cmake --build wrapper/fcitx5/build-debug -j4 >/dev/null
cmake --install wrapper/fcitx5/build-debug >/dev/null

if [ -n "$FCITX5_ROOT" ]; then
	FCITX5_BIN=$FCITX5_ROOT/usr/bin/fcitx5
	EXTRA_LIB=$FCITX5_ROOT/usr/lib/x86_64-linux-gnu
	EXTRA_DATA=$FCITX5_ROOT/usr/share
	EXTRA_ADDON=$FCITX5_ROOT/usr/lib/x86_64-linux-gnu/fcitx5
else
	FCITX5_BIN=$(command -v fcitx5)
	EXTRA_LIB=""
	EXTRA_DATA=/usr/share
	EXTRA_ADDON=/usr/lib/x86_64-linux-gnu/fcitx5
fi
if [ -z "$FCITX5_BIN" ] || [ ! -x "$FCITX5_BIN" ]; then
	echo "fcitx5 が見つからないよ。FCITX5_ROOT を指定するか fcitx5 を入れてね"
	exit 1
fi

#fcitx5プロファイル: rumiimeを既定にする
cat > "$TESTHOME/.config/fcitx5/profile" <<'EOF'
[Groups/0]
Name=Default
Default Layout=us
DefaultIM=rumiime

[Groups/0/Items/0]
Name=keyboard-us
Layout=

[Groups/0/Items/1]
Name=rumiime
Layout=

[GroupOrder]
0=Default
EOF

cleanup() {
	if [ "$KEEP_RUNNING" != "1" ]; then
		[ -n "$FCITX5_PID" ] && kill $FCITX5_PID 2>/dev/null || true
		[ -n "$DBUS_PID" ] && kill $DBUS_PID 2>/dev/null || true
		[ -n "$XVFB_PID" ] && kill $XVFB_PID 2>/dev/null || true
	fi
}
trap cleanup EXIT INT TERM

#隔離したD-Busセッション
eval $(dbus-daemon --session --fork --print-address=1 --print-pid=1 | {
	read addr; read pid
	echo "DBUS_SESSION_BUS_ADDRESS=$addr"
	echo "DBUS_PID=$pid"
})
export DBUS_SESSION_BUS_ADDRESS

#DISPLAYが無ければXvfbを立てる
if [ -z "$DISPLAY" ]; then
	Xvfb :99 -screen 0 1024x800x24 >/dev/null 2>&1 &
	XVFB_PID=$!
	export DISPLAY=:99
	sleep 1
fi

echo "== fcitx5 起動 =="
HOME=$TESTHOME \
XDG_CONFIG_HOME=$TESTHOME/.config \
XDG_DATA_DIRS=$TESTROOT/prefix/share:$EXTRA_DATA:/usr/share \
FCITX_ADDON_DIRS=$TESTROOT/prefix/lib/fcitx5:$EXTRA_ADDON \
LD_LIBRARY_PATH=$EXTRA_LIB \
RUMI_IME_CORE=$CORE \
	"$FCITX5_BIN" > "$TESTROOT/fcitx5.log" 2>&1 &
FCITX5_PID=$!
sleep 2
if ! kill -0 $FCITX5_PID 2>/dev/null; then
	echo "fcitx5 が起動しなかったよ。ログ:"
	cat "$TESTROOT/fcitx5.log"
	exit 1
fi

echo "== D-Busキー入力テスト =="
set +e
python3 tools/dbus_test.py
RESULT=$?
set -e

echo "== fcitx5 ログ（末尾） =="
tail -20 "$TESTROOT/fcitx5.log" || true

if [ "$KEEP_RUNNING" = "1" ]; then
	echo "fcitx5 は pid $FCITX5_PID で残してあるよ（DBUS_SESSION_BUS_ADDRESS=$DBUS_SESSION_BUS_ADDRESS）"
fi
exit $RESULT

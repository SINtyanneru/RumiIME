#!/bin/sh
#Rumi IME デバッグ用スクリプト
#
#使い方:
#  ./debug.sh        開発モード: ビルドしてシステム（/usr）へインストールし、
#                    fcitx5を再起動してRumi IMEで実際に打てるようにする
#  ./debug.sh test   自動テスト: 隔離環境でfcitx5を起動し、D-Bus経由で
#                    キー入力テスト（tools/dbus_test.py）を実行する
#
#環境変数:
#  FCITX5_ROOT  fcitx5一式を展開したprefix（testモード用。既定: システムのfcitx5）
set -e
cd "$(dirname "$0")"
ROOT=$(pwd)
MODE=${1:-dev}

OS=$(uname -s)
if [ "$OS" != "Linux" ]; then
	echo "debug.sh はLinux用だよ。このOSでは core のプロトコル確認だけするね"
	(cd core && cargo build)
	python3 tools/core_smoke_test.py core/target/debug/rumi-ime-core
	exit 0
fi

echo "== core (debug) =="
(cd core && cargo build)
CORE=$ROOT/core/target/debug/rumi-ime-core
python3 tools/core_smoke_test.py "$CORE"

if [ "$MODE" = "test" ]; then
	TESTROOT=$ROOT/build/debug-test
	TESTHOME=$TESTROOT/home
	mkdir -p "$TESTROOT" "$TESTHOME/.config/fcitx5"

	echo "== fcitx5 addon (debug) =="
	FCITX5_PREFIX_VALUE=/usr
	if [ -n "$FCITX5_ROOT" ]; then
		FCITX5_PREFIX_VALUE=$FCITX5_ROOT/usr
	fi
	PREFIX=$TESTROOT/prefix FCITX5_PREFIX=$FCITX5_PREFIX_VALUE BUILD_TYPE=Debug \
		./wrapper/fcitx5/build.sh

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
		echo "fcitx5 が見つからないよ。depen_install.sh を実行してね"
		exit 1
	fi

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
		[ -n "$FCITX5_PID" ] && kill $FCITX5_PID 2>/dev/null || true
		[ -n "$DBUS_PID" ] && kill $DBUS_PID 2>/dev/null || true
		[ -n "$XVFB_PID" ] && kill $XVFB_PID 2>/dev/null || true
	}
	trap cleanup EXIT INT TERM

	eval $(dbus-daemon --session --fork --print-address=1 --print-pid=1 | {
		read addr; read pid
		echo "DBUS_SESSION_BUS_ADDRESS=$addr"
		echo "DBUS_PID=$pid"
	})
	export DBUS_SESSION_BUS_ADDRESS

	if [ -z "$DISPLAY" ]; then
		Xvfb :99 -screen 0 1024x800x24 >/dev/null 2>&1 &
		XVFB_PID=$!
		export DISPLAY=:99
		sleep 1
	fi

	echo "== fcitx5 起動（隔離環境） =="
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
	exit $RESULT
fi

#開発モード: システムへインストールして実運用と同じ形で打てるようにする
SUDO=""
if [ "$(id -u)" != "0" ]; then
	SUDO="sudo"
fi
MULTIARCH=$(gcc -print-multiarch 2>/dev/null || echo x86_64-linux-gnu)

echo "== fcitx5 addon (debug) をビルドして /usr へ入れる =="
STAGE=$ROOT/build/stage
PREFIX=$STAGE BUILD_TYPE=Debug ./wrapper/fcitx5/build.sh
$SUDO install -m 644 "$STAGE/lib/fcitx5/rumiime.so" "/usr/lib/$MULTIARCH/fcitx5/rumiime.so"
$SUDO install -m 644 "$STAGE/share/fcitx5/addon/rumiime.conf" /usr/share/fcitx5/addon/rumiime.conf
$SUDO install -m 644 "$STAGE/share/fcitx5/inputmethod/rumiime.conf" /usr/share/fcitx5/inputmethod/rumiime.conf

echo "== core を /usr/bin へ =="
$SUDO install -m 755 "$CORE" /usr/bin/rumi-ime-core

#プロファイルにrumiimeが無ければ足す
PROFILE=$HOME/.config/fcitx5/profile
mkdir -p "$HOME/.config/fcitx5"
if [ -f "$PROFILE" ] && grep -q "^Name=rumiime$" "$PROFILE"; then
	echo "プロファイルに rumiime は既にあるよ"
elif [ -f "$PROFILE" ]; then
	ITEM_COUNT=$(grep -c "^\[Groups/0/Items/" "$PROFILE" || true)
	{
		echo ""
		echo "[Groups/0/Items/$ITEM_COUNT]"
		echo "Name=rumiime"
		echo "Layout="
	} >> "$PROFILE"
	echo "プロファイルに rumiime を足したよ（Items/$ITEM_COUNT）"
else
	cat > "$PROFILE" <<'EOF'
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
	echo "プロファイルを新規作成したよ"
fi

echo "== fcitx5 再起動 =="
if command -v fcitx5-remote >/dev/null 2>&1; then
	fcitx5-remote -e 2>/dev/null || true
	sleep 1
fi
pkill -x fcitx5 2>/dev/null || true
sleep 1

mkdir -p "$ROOT/build"
nohup fcitx5 > "$ROOT/build/fcitx5-debug.log" 2>&1 &
sleep 2

if command -v fcitx5-remote >/dev/null 2>&1; then
	fcitx5-remote -s rumiime 2>/dev/null || true
	sleep 1
	echo "現在のIM: $(fcitx5-remote -n 2>/dev/null || echo 不明)"
fi

echo ""
echo "準備できたよ。テキスト欄で Ctrl+Space を押すと Rumi IME に切り替わるよ"
echo "ローマ字を打つとプリエディットに溜まって、Enterで確定するよ"
echo "fcitx5のログ: $ROOT/build/fcitx5-debug.log"
echo "止めるときは: fcitx5-remote -e （次回ログイン時は通常のfcitx5が起動するよ）"

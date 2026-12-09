#!/bin/sh
#Rumi IME 配布用ビルド
#成果物は dist/ に集める
set -e
cd "$(dirname "$0")"
ROOT=$(pwd)
DIST=$ROOT/dist
mkdir -p "$DIST"

OS=$(uname -s)

echo "== core (release) =="
(cd core && cargo build --release)
if [ "$OS" = "MINGW"* ] || [ "$OS" = "MSYS"* ]; then
	cp core/target/release/rumi-ime-core.exe "$DIST/"
else
	cp core/target/release/rumi-ime-core "$DIST/"
fi

case "$OS" in
Linux)
	echo "== fcitx5 addon =="
	PREFIX=$DIST/fcitx5 FCITX5_PREFIX=${FCITX5_PREFIX:-/usr} BUILD_TYPE=Release \
		./wrapper/fcitx5/build.sh
	echo "dist/fcitx5/ に配置したよ"

	echo "== ibus engine =="
	(cd wrapper/ibus && cargo build --release)
	mkdir -p "$DIST/ibus"
	cp wrapper/ibus/target/release/ibus-engine-rumiime "$DIST/ibus/"
	cp wrapper/ibus/rumiime.xml "$DIST/ibus/"
	;;
Darwin)
	echo "== macOS app =="
	(cd wrapper/macos && ./build.sh)
	cp -R wrapper/macos/RumiIME.app "$DIST/"
	;;
MINGW*|MSYS*)
	echo "== windows TSF DLL =="
	(cd wrapper/windows && cargo build --release --target x86_64-pc-windows-msvc)
	mkdir -p "$DIST/windows"
	cp wrapper/windows/target/x86_64-pc-windows-msvc/release/rumiime.dll "$DIST/windows/"
	;;
*)
	echo "このOS ($OS) 向けのラッパーは無いよ。core だけ用意したよ"
	;;
esac

echo "== 完了 =="
find "$DIST" -type f | sort

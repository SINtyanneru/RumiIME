#!/bin/sh
#Rumi IME 開発環境構築用スクリプト
#ビルドに必要な依存パッケージを入れる（Debian/Ubuntu想定）
set -e

OS=$(uname -s)
if [ "$OS" != "Linux" ]; then
	echo "このスクリプトはLinux用だよ"
	echo "macOS: Xcode Command Line Tools と Rust (rustup) があれば core と macOSラッパーがビルドできるよ"
	echo "Windows: Visual Studio Build Tools と Rust (rustup) が要るよ"
	exit 1
fi

SUDO=""
if [ "$(id -u)" != "0" ]; then
	SUDO="sudo"
fi

if command -v apt-get >/dev/null 2>&1; then
	echo "== aptパッケージを入れるよ =="
	$SUDO apt-get update
	$SUDO apt-get install -y \
		g++ \
		pkg-config \
		libfcitx5core-dev \
		libfcitx5utils-dev \
		libfcitx5config-dev \
		fcitx5 \
		dbus \
		xvfb
elif command -v dnf >/dev/null 2>&1; then
	echo "== dnfパッケージを入れるよ =="
	$SUDO dnf install -y gcc-c++ pkgconf-pkg-config fcitx5-devel fcitx5 dbus-daemon xorg-x11-server-Xvfb
elif command -v pacman >/dev/null 2>&1; then
	echo "== pacmanパッケージを入れるよ =="
	$SUDO pacman -S --needed gcc pkgconf fcitx5 fcitx5-qt dbus xorg-server-xvfb
else
	echo "対応パッケージマネージャが見つからないよ。手で入れてね:"
	echo "  g++ pkg-config fcitx5の開発ヘッダー(libfcitx5core-dev等) fcitx5 dbus Xvfb"
	exit 1
fi

echo "== Rust (cargo) の確認 =="
if command -v cargo >/dev/null 2>&1; then
	cargo --version
else
	echo "cargo が無いので rustup で入れるよ"
	curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
	. "$HOME/.cargo/env"
	cargo --version
fi

echo "== Pythonテスト用ライブラリ (debug.sh用) =="
if python3 -c "import dbus_next" 2>/dev/null; then
	echo "dbus-next は入ってるよ"
else
	pip3 install --user dbus-next || pip3 install --break-system-packages dbus-next
fi

echo "== 確認 =="
FAIL=0
for header in fcitx/addonfactory.h fcitx/inputmethodengine.h; do
	FOUND=""
	for dir in /usr/include/Fcitx5/Core /usr/local/include/Fcitx5/Core; do
		if [ -f "$dir/$header" ]; then
			FOUND=$dir/$header
		fi
	done
	if [ -n "$FOUND" ]; then
		echo "OK: $FOUND"
	else
		echo "NG: $header が見つからないよ"
		FAIL=1
	fi
done
if [ "$FAIL" = "1" ]; then
	echo "ヘッダーが足りないみたい。libfcitx5core-dev が入ってるか確認してね"
	exit 1
fi
echo "開発環境の準備ができたよ。./debug.sh で動作確認できるよ"

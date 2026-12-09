#!/bin/sh
#Fcitx5アドオンのビルド（CMake不使用、g++直叩き）
#環境変数:
#  PREFIX         インストール先（既定: ~/.local）
#  LIBDIR         ライブラリ配置先（既定: $PREFIX/lib。システム入れるなら /usr/lib/x86_64-linux-gnu）
#  BUILD_TYPE     Debug / Release（既定: Release）
#  FCITX5_PREFIX  fcitx5のprefix（展開した一式を使うとき。既定: /usr）
#  CXX            C++コンパイラ（既定: g++）
set -e
cd "$(dirname "$0")"

PREFIX=${PREFIX:-$HOME/.local}
LIBDIR=${LIBDIR:-$PREFIX/lib}
BUILD_TYPE=${BUILD_TYPE:-Release}
FCITX5_PREFIX=${FCITX5_PREFIX:-/usr}
CXX=${CXX:-g++}

if [ "$BUILD_TYPE" = "Debug" ]; then
	OPT="-O0 -g"
else
	OPT="-O2"
fi

#fcitx5のインクルードとライブラリを探す（pkg-config優先、無ければ手動）
if command -v pkg-config >/dev/null 2>&1 && PKG_CONFIG_PATH=$FCITX5_PREFIX/lib/x86_64-linux-gnu/pkgconfig:$PKG_CONFIG_PATH pkg-config --exists Fcitx5Core 2>/dev/null; then
	export PKG_CONFIG_PATH=$FCITX5_PREFIX/lib/x86_64-linux-gnu/pkgconfig:$PKG_CONFIG_PATH
	if [ "$FCITX5_PREFIX" != "/usr" ]; then
		export PKG_CONFIG_SYSROOT_DIR=$FCITX5_PREFIX/..
	fi
	CFLAGS=$(pkg-config --cflags Fcitx5Core Fcitx5Utils Fcitx5Config)
	LIBS=$(pkg-config --libs Fcitx5Core Fcitx5Utils Fcitx5Config)
else
	CFLAGS="-I$FCITX5_PREFIX/include/Fcitx5/Core -I$FCITX5_PREFIX/include/Fcitx5/Utils -I$FCITX5_PREFIX/include/Fcitx5/Config"
	LIBS="-L$FCITX5_PREFIX/lib/x86_64-linux-gnu -lFcitx5Core -lFcitx5Utils -lFcitx5Config"
fi

if [ ! -f "$FCITX5_PREFIX/include/Fcitx5/Core/fcitx/addonfactory.h" ]; then
	echo "fcitx5の開発ヘッダーが見つからないよ（$FCITX5_PREFIX/include/Fcitx5/Core/fcitx/addonfactory.h）"
	echo "リポジトリ直下の depen_install.sh を実行して開発環境を用意してね"
	exit 1
fi

mkdir -p build
echo "rumiime.so をビルド中 ($BUILD_TYPE)"
$CXX -std=c++20 $OPT -fPIC -shared -Wall \
	$CFLAGS \
	src/rumiime.cpp src/core_process.cpp \
	-o build/rumiime.so \
	$LIBS

echo "$PREFIX へインストール中"
mkdir -p "$LIBDIR/fcitx5" "$PREFIX/share/fcitx5/addon" "$PREFIX/share/fcitx5/inputmethod"
cp build/rumiime.so "$LIBDIR/fcitx5/"
cp data/rumiime-addon.conf "$PREFIX/share/fcitx5/addon/rumiime.conf"
cp data/rumiime.conf "$PREFIX/share/fcitx5/inputmethod/rumiime.conf"
echo "完了: $LIBDIR/fcitx5/rumiime.so"

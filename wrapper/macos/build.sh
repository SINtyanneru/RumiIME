#!/bin/sh
set -eu
cd "$(dirname "$0")"

APP=RumiIME.app
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources/en.lproj" "$APP/Contents/Resources/ja.lproj"

clang -fobjc-arc -O2 -Wall -Wextra \
	-framework Cocoa -framework InputMethodKit \
	-o "$APP/Contents/MacOS/RumiIME" \
	main.m RumiIMEInputController.m RumiIMECoreClient.m RumiIMEKeymap.m

cp Info.plist "$APP/Contents/Info.plist"
cp en.lproj/InfoPlist.strings "$APP/Contents/Resources/en.lproj/InfoPlist.strings"
cp ja.lproj/InfoPlist.strings "$APP/Contents/Resources/ja.lproj/InfoPlist.strings"

CORE=../../core/target/release/rumi-ime-core
if [ -x "$CORE" ]; then
	cp "$CORE" "$APP/Contents/Resources/rumi-ime-core"
	echo "bundled core: $CORE"
else
	echo "core not found at $CORE"
	echo "build it with: (cd ../../core && cargo build --release)"
	echo "or set RUMI_IME_CORE / put rumi-ime-core on PATH"
fi

echo "built $APP"

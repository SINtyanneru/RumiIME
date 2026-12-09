Rumi IME
========

るみの自作IME。プラットフォーム側の薄いラッパー（Fcitx5 / iBus / macOS /
Windows）がキーイベントをRust製コアへ標準入出力で渡し、コアが変換状態を
持つクライアント・サーバー構成。

構成
---

- ``PROTOCOL.rst`` — ラッパーとコアの通信仕様（4バイト長プレフィクス＋JSON）
- ``core/`` — Rust製コア。現在はローマ字入力のみ（打った文字がプリエディットに
  溜まり、Enterで確定、Backspaceで削除、Escapeで取消）。変換は後で入れる
- ``wrapper/fcitx5/`` — Fcitx5アドオン（C++）
- ``wrapper/ibus/`` — iBusエンジン（Rust、D-Bus直結）
- ``wrapper/macos/`` — InputMethodKitアプリ（Objective-C）
- ``wrapper/windows/`` — TSFテキストインプットプロセッサ（Rust、windowsクレート）

ラッパーの共通仕様
------------------

- コアはラッパーが子プロセスとして起動する。コアの場所は環境変数
  ``RUMI_IME_CORE``、無ければPATH上の ``rumi-ime-core``
- キー処理は同期。コアが100ms以内に答えなければキーは素通しする
  （入力が固まらないため）
- コアが落ちたら次のキーで再起動する

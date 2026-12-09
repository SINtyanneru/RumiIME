Rumi IME Fcitx5 wrapper
=======================

A Fcitx5 ``InputMethodEngineV2`` addon that forwards key events to the
``rumi-ime-core`` process over stdin/stdout and applies the actions it
returns (preedit, commit, candidates). The wire protocol is defined in
``../../PROTOCOL.rst``; all conversion state lives in the core.

How it works
------------

- The addon spawns the core lazily on first use and keeps one core process
  per fcitx5 process. Input contexts are distinguished by a session id
  (``fcitx5-N``) stored in an ``InputContextProperty``.
- Key handling is synchronous: the wrapper sends a ``key`` frame and waits
  at most 100 ms for ``key_result``. On timeout, EOF or a dead core the key
  passes through unconsumed, so typing never freezes. A dead core is
  respawned on a later key (throttled to one attempt per 2 s) and the
  ``hello`` handshake is repeated; a protocol version mismatch disables the
  engine into pass-through.
- Actions map onto fcitx5 as follows: ``set_preedit`` uses the client
  preedit when the context advertises the Preedit capability, otherwise
  the panel preedit (underlined, cursor converted from character index to
  byte offset); ``commit`` calls ``commitString`` and clears the panel;
  ``set_candidates`` builds a ``CommonCandidateList`` (vertical, page size
  from the action) whose words send ``candidate_select`` when clicked;
  ``clear`` empties preedit and candidates.
- Candidate paging keys are not special-cased: they are forwarded to the
  core like any other key, and the core answers with a fresh
  ``set_candidates``. Mouse paging inside the candidate window is handled
  by fcitx5 locally over the full list the core sent.
- ``activate``/``deactivate``/``reset`` are forwarded to the core (``activate``
  also sends ``focus_in``, ``deactivate`` also sends ``focus_out``).

Core binary lookup
------------------

In order: ``$RUMI_IME_CORE``, then ``~/.local/lib/rumi-ime/rumi-ime-core``
(if executable), then ``rumi-ime-core`` on ``PATH``. The core's stderr is
inherited, so core diagnostics appear in the fcitx5 log.

Build and install
-----------------

Dependencies (Debian/Ubuntu): ``cmake``, ``g++``, ``libfcitx5core-dev``,
``libfcitx5utils-dev`` (C++20 required by recent Fcitx5 headers).

.. code-block:: sh

	cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
	cmake --build build
	cmake --install build --prefix ~/.local   #or a system prefix with sudo

This installs ``lib/fcitx5/rumiime.so``, ``share/fcitx5/addon/rumiime.conf``
and ``share/fcitx5/inputmethod/rumiime.conf``. Restart fcitx5 and add
"Rumi IME" in ``fcitx5-configtool``. Put the core binary where the lookup
above finds it, e.g. build ``../../core`` and copy ``rumi-ime-core`` to
``~/.local/lib/rumi-ime/``.

Tests
-----

``tests/test_core_process.cpp`` exercises the process/protocol layer
against the real Rust core (hello, romaji preedit accumulation,
backspace, enter commit, pass-through on empty enter, shutdown, lazy
respawn):

.. code-block:: sh

	g++ -std=c++20 -o /tmp/test_core_process tests/test_core_process.cpp src/core_process.cpp
	RUMI_IME_CORE=../../core/target/debug/rumi-ime-core /tmp/test_core_process

``tests/test_timeout.cpp`` with ``tests/slow_core.sh`` verifies that a core
that never answers a key yields pass-through after ~100 ms:

.. code-block:: sh

	g++ -std=c++20 -o /tmp/test_timeout tests/test_timeout.cpp src/core_process.cpp
	RUMI_IME_CORE=$PWD/tests/slow_core.sh /tmp/test_timeout

Verification status
-------------------

Verified in the build VM (2026-12-09):

- Full CMake build of ``rumiime.so`` against real Fcitx5 5.1.25 headers
  and libraries (Ubuntu .debs extracted under
  ``~/workspace/tools/fcitx5dev/root``, since the VM has no fcitx5 dev
  packages installed). Install layout and the exported
  ``fcitx_addon_factory_instance`` symbol were checked.
- Protocol tests above pass against the real Rust core, including the
  100 ms timeout (measured 98 ms) and respawn-after-death paths.

Not verified:

- Loading the addon in a running fcitx5 daemon and typing in a real
  application. The extracted 5.1.25 libraries need a newer libstdc++
  (GLIBCXX 3.4.36) than the VM provides, so a runtime load test was not
  possible here. On a system with distro fcitx5 dev packages this does
  not apply, but the first real-desktop run should still be treated as
  the actual integration test.
- Candidate window appearance and click behavior (the plumbing compiles
  and follows the documented API, but no core emits candidates yet).

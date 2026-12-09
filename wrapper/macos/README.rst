Rumi IME macOS wrapper
======================

Objective-C InputMethodKit wrapper for Rumi IME. It spawns the Rust core
(``rumi-ime-core``) and talks to it over stdin/stdout using the protocol in
``../../PROTOCOL.rst`` (4-byte big-endian length + UTF-8 JSON). The wrapper only
forwards key events and applies the core's actions (preedit, commit,
candidates).

Verification status
-------------------

This code was written on a Linux VM. It has **not** been compiled or run.
Build and runtime verification must happen on a Mac. Expect to fix small
compile errors on first build.

Build (on a Mac)
----------------

Requires Xcode Command Line Tools (``xcode-select --install``).

.. code-block:: sh

	#build the core first (optional but recommended; it gets bundled)
	(cd ../../core && cargo build --release)

	./build.sh

This produces ``RumiIME.app``. If ``../../core/target/release/rumi-ime-core``
exists, it is copied into ``RumiIME.app/Contents/Resources/``.

Install
-------

.. code-block:: sh

	cp -R RumiIME.app ~/Library/Input\ Methods/

Then log out and back in (or restart), open
System Settings > Keyboard > Input Sources, click ``+``, choose
Japanese > RumiIME, and add it. Switch to it from the input menu.

Core lookup order
-----------------

At runtime the wrapper looks for the core executable in this order:

#. ``$RUMI_IME_CORE`` environment variable
#. ``RumiIME.app/Contents/Resources/rumi-ime-core``
#. ``rumi-ime-core`` on ``PATH``
#. ``/usr/local/bin/rumi-ime-core``, ``/opt/homebrew/bin/rumi-ime-core``

The core is spawned lazily on the first key event. If it dies, the next
key respawns it and re-sends ``hello``. If the core does not answer a key
within 100 ms, the key passes through untouched so typing never freezes.

Core stderr is inherited, so core logs appear in Console.app under the
RumiIME process.

Files
-----

- ``main.m`` — IMKServer setup (``RumiIME_Connection``)
- ``RumiIMEInputController.{h,m}`` — IMKInputController: key forwarding,
  preedit/commit application, IMKCandidates plumbing,
  activate/deactivate/commitComposition forwarding
- ``RumiIMECoreClient.{h,m}`` — core process management (NSTask/NSPipe),
  framing, 100 ms synchronous key round-trip via ``poll()``
- ``RumiIMEKeymap.{h,m}`` — macOS keyCode → X11 keysym mapping, modifier
  and text extraction
- ``Info.plist`` — input method registration (controller class, connection
  name, Japanese input mode)
- ``build.sh`` — clang build producing ``RumiIME.app``

Current limitations
-------------------

- KeyUp forwarding is best-effort: ``recognizedEvents:`` requests keyUp,
  but some clients do not deliver it.
- Surrounding text is not sent to the core yet (protocol supports it).
- Candidate window is the single-column scrolling panel; candidate
  paging keys are left to the core via normal key events.
- No menu, preferences, or icon yet.

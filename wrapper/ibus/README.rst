Rumi IME iBus wrapper
=====================

iBus engine for Rumi IME, written in Rust speaking D-Bus directly via zbus
(no libibus C dependency). It spawns the IME core (``rumi-ime-core``) and
forwards key events over the stdio protocol in ``../../PROTOCOL.rst``.

Current state: romaji input plumbing only. Typed text accumulates as preedit
(underlined), Enter commits, Backspace deletes, Escape clears. Candidate
window plumbing (UpdateLookupTable / CandidateClicked / PageUp / PageDown)
is wired through to the core protocol, but the core does not produce
candidates yet.

How it works
------------

- The process connects to ibus-daemon's private bus. The address comes from
  the ``IBUS_ADDRESS`` environment variable, or the newest file under
  ``~/.config/ibus/bus/`` (``IBUS_ADDRESS=`` line).
- It requests the bus name ``org.freedesktop.IBus.RumiIME`` and serves
  ``org.freedesktop.IBus.Factory`` at ``/org/freedesktop/IBus/Factory``.
  ``CreateEngine`` creates one engine object per input context at
  ``/org/freedesktop/IBus/Engine/<n>``.
- Each engine object implements ``org.freedesktop.IBus.Engine``:
  ProcessKeyEvent, FocusIn/Out, Reset, Enable/Disable, SetCursorLocation,
  PageUp/Down, CursorUp/Down, CandidateClicked, PropertyActivate,
  SetCapabilities, SetSurroundingText, SetContentType. It emits CommitText,
  UpdatePreeditText, Show/HidePreeditText, UpdateLookupTable,
  Show/HideLookupTable, RegisterProperties (empty property list).
- IBusText / IBusAttrList / IBusLookupTable / IBusPropList are encoded as
  IBus serializable variants ``(s a{sv} ...)`` matching ibus's own serialize
  implementations. Preedit text carries a single underline attribute.
- Key handling is synchronous with a 100 ms timeout: on timeout, EOF, or
  core spawn failure, ProcessKeyEvent returns false and the key passes
  through. The core is respawned lazily on the next key.
- One core process serves all engine instances; sessions are keyed by
  ``<engine-name>-<n>``.
- The core binary is taken from the ``RUMI_IME_CORE`` environment variable,
  falling back to ``rumi-ime-core`` on PATH.

Build
-----

.. code-block:: text

	cargo build --release

Install
-------

.. code-block:: text

	./install.sh        # installs to /usr (override with PREFIX=...)
	ibus restart

This installs ``ibus-engine-rumiime`` to ``$PREFIX/libexec/`` and ``rumiime.xml``
to ``$PREFIX/share/ibus/component/``. Make sure ``rumi-ime-core`` is on PATH
(or set ``RUMI_IME_CORE`` in the environment ibus-daemon inherits), then add
"Rumi IME" in ibus-setup.

For a user-local test without installing system-wide, put the component XML
in ``~/.local/share/ibus/component/`` with ``<exec>`` pointing at the built
binary, then run ``ibus restart``. ibus-daemon must be running
(``ibus-daemon --xim --daemonize`` or your desktop's autostart).

Verification status
-------------------

``cargo build`` (debug and release) passes in the development VM. A smoke
test against a private dbus-daemon also passed: Factory.CreateEngine,
FocusIn (RegisterProperties), ProcessKeyEvent for "k"/"a"/Return returning
true with UpdatePreeditText (underline attribute) and CommitText signals in
the expected serializable shapes, pass-through (false) when the core binary
is missing, and Service.Destroy removing the engine object.

A runtime test against a real ibus-daemon was not possible in that VM (no
ibus-daemon / desktop session), so the conversation with ibus-daemon itself
— daemon-side name handling and panel rendering of the lookup table — is
implemented from the iBus protocol as documented in ibus's own sources but
not yet exercised against a live daemon. First thing to check on a real
machine: select the engine and type; if the daemon rejects a signal
argument, compare the variant signature against ``ibus_text.rs``.

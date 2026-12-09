Rumi IME stdio protocol
=======================

Wrappers (Fcitx5 / iBus / macOS IMK / Windows TSF) spawn the IME core as a
child process and talk to it over stdin/stdout. The core holds all conversion
state; wrappers only forward events and apply actions.

Framing
-------

Each message is one frame: a 4-byte big-endian unsigned length N, followed by
N bytes of UTF-8 JSON. No newlines are required; writers must flush after
every frame.

Session model
-------------

One core process serves one wrapper process. Inside it, input contexts are
keyed by ``session`` (an opaque string chosen by the wrapper, e.g. a UUID per
input context). State such as the current preedit belongs to the session.

Wrapper -> Core messages
------------------------

Every message is a JSON object with a ``type`` field.

- ``hello``: ``{type:"hello", protocol:1, platform:"fcitx5"|"ibus"|"macos"|"windows", wrapper:"<name> <version>"}``
  Sent once after spawn. The core replies with ``hello_ack``.
- ``key``: ``{type:"key", id:<int>, session:"<id>", keysym:<int>, keycode:<int>, text:"<char or empty>", modifiers:["shift","ctrl","alt","super"], state:"press"|"release"}``
  ``keysym`` uses X11 keysym numbers where the platform has them; otherwise the
  wrapper maps its native code to the closest X11 keysym. ``text`` is the
  character the key would produce without IME involvement ("" if none).
  The core MUST reply to every ``key`` with a ``key_result`` carrying the same
  ``id``.
- ``activate`` / ``deactivate``: ``{type, session}`` — input method turned on/off
  for this context.
- ``focus_in`` / ``focus_out``: ``{type, session}``.
- ``reset``: ``{type, session}`` — discard composition state (e.g. focus moved).
- ``candidate_select``: ``{type, session, index:<int>}`` — user clicked a
  candidate. The core replies with ``actions`` (see below) or ``key_result``
  with id 0.
- ``candidate_page``: ``{type, session, direction:"next"|"prev"}``.
- ``surrounding``: ``{type, session, text:"...", cursor:<int>, anchor:<int>}`` —
  optional; sent when the platform provides surrounding text.
- ``shutdown``: ``{type}`` — core should exit cleanly.

Core -> Wrapper messages
------------------------

- ``hello_ack``: ``{type:"hello_ack", protocol:1, name:"<core name>", version:"<x.y.z>"}``
- ``key_result``: ``{type:"key_result", id:<int>, consumed:<bool>, actions:[...]}``
  ``consumed:false`` means the wrapper must pass the key through to the
  application untouched. Actions are applied in order.
- ``actions``: ``{type:"actions", session:"<id>", actions:[...]}`` — unsolicited
  action list (e.g. after ``candidate_select``).

Actions
~~~~~~~

- ``{type:"set_preedit", text:"...", cursor:<int>}`` — show composition text;
  ``cursor`` is a character index into ``text``. Empty text clears the preedit.
- ``{type:"commit", text:"..."}`` — insert text into the application and clear
  the preedit.
- ``{type:"set_candidates", list:["...", ...], selected:<int>, page_size:<int>}``
  — show the candidate window. Empty list hides it.
- ``{type:"clear"}`` — clear preedit and candidates without committing.

Timing rules
------------

Key handling is synchronous. The wrapper waits at most 100 ms for
``key_result``; on timeout or EOF it treats the key as not consumed
(pass-through) so typing never freezes. If the core process dies, the
wrapper respawns it lazily on the next key and re-sends ``hello``.

Versioning
----------

``protocol`` is an integer. Incompatible changes bump it; wrappers and cores
must refuse a major mismatch by falling back to pass-through.

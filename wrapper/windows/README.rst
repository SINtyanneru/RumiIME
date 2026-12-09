Rumi IME Windows wrapper (TSF)
==============================

A TSF (Text Services Framework) text input processor DLL written in Rust with
the ``windows`` crate. It spawns the Rumi IME core (``rumi-ime-core.exe``) and
talks to it over stdin/stdout using the protocol in ``../../PROTOCOL.rst``
(4-byte big-endian length + UTF-8 JSON, synchronous key handling with a
100 ms timeout and pass-through fallback).

Layout
------

- ``src/lib.rs`` — COM exports: ``DllMain``, ``DllGetClassObject``,
  ``DllCanUnloadNow``, ``DllRegisterServer``, ``DllUnregisterServer``, class factory
- ``src/text_service.rs`` — ``ITfTextInputProcessor``, ``ITfKeyEventSink``,
  ``ITfCompositionSink``, ``ITfDisplayAttributeProvider``, ``ITfUIElement``,
  ``ITfCandidateListUIElement``; composition (preedit/commit/clear) through
  synchronous edit sessions
- ``src/candidate_window.rs`` — minimal candidate window (own HWND, click and
  number-key selection send ``candidate_select`` to the core)
- ``src/core_client.rs`` — core process spawn, framed stdio, 100 ms key
  timeout, lazy respawn
- ``src/key_map.rs`` — VK to X11 keysym translation, ``ToUnicodeEx`` text
- ``src/edit_session.rs``, ``src/display_attribute.rs``, ``src/register.rs``,
  ``src/globals.rs``

Build
-----

On Windows with the MSVC toolchain:

.. code-block:: text

	cargo build --release --target x86_64-pc-windows-msvc

This produces ``target\x86_64-pc-windows-msvc\release\rumi_ime_windows.dll``.
``cargo check --target x86_64-pc-windows-gnu`` also works for type checking
from Linux.

Place ``rumi-ime-core.exe`` next to the DLL, or point the ``RUMI_IME_CORE``
environment variable at it; otherwise the wrapper looks it up on ``PATH``.

Register
--------

Run from an elevated prompt:

.. code-block:: text

	regsvr32 rumi_ime_windows.dll

``DllRegisterServer`` writes the COM class under
``HKCR\CLSID\{a8ca094f-a5da-40ba-8903-ccd4f50e9446}\InProcServer32``
(ThreadingModel ``Apartment``), registers the language profile through
``ITfInputProcessorProfileMgr::RegisterProfile`` (ja-JP), and registers the
TSF categories (keyboard TIP, display attribute provider, UI element
enabled, COM-less, input mode compartment, immersive support, systray
support). Unregister with ``regsvr32 /u rumi_ime_windows.dll``.

After registration, "Rumi IME" appears under Japanese keyboards in
Settings > Time & language > Language & region > Japanese > Options.

GUIDs
-----

- Text service CLSID: ``a8ca094f-a5da-40ba-8903-ccd4f50e9446``
- Language profile: ``49e4a28b-433b-4c96-a296-3b292900fd9a``
- Display attribute (composition underline):
  ``71cc7214-0ec4-483f-ade3-45f6bc851900``
- Candidate UI element: ``c00b58e4-223d-4807-a2f4-5ae3a74d04f2``

Notes and limits
----------------

- Key flow: ``OnTestKeyDown`` asks the core synchronously and caches the
  result; ``OnKeyDown`` applies the cached actions. On timeout or core EOF
  the key passes through untouched.
- ``OnTestKeyUp`` returns TRUE so ``OnKeyUp`` can forward the release event;
  ``OnKeyUp`` itself never eats the key.
- Candidate selection (click or digit 1-9 while the list is visible) sends
  ``candidate_select`` and applies whatever actions the core replies with.
  The current romaji-only core never sends candidates, so the candidate
  plumbing is dormant until conversion lands.
- ``ToUnicodeEx`` may consume dead-key state; acceptable for a first pass.
- Edit sessions use ``TF_ES_READWRITE | TF_ES_SYNC`` so composition updates
  complete before the key handler returns.
- Needs verification on a real Windows machine: registration, composition
  in Notepad/Office/browsers, candidate window placement in immersive
  (UWP) apps, and behavior when the core is missing.

#!/usr/bin/env python3
#Fcitx5 D-Bus APIでキー入力を送り、プリエディットと確定を確認するテスト
#debug.sh から呼ばれる。単体でも動く（要 DBUS_SESSION_BUS_ADDRESS と稼働中のfcitx5）
import asyncio
import sys
import time

from dbus_next import Message, MessageType, Variant
from dbus_next.aio import MessageBus

BUS_NAME = "org.fcitx.Fcitx5"
IM_PATH = "/org/freedesktop/portal/inputmethod"
CONTROLLER_PATH = "/controller"

#CapabilityFlag: Preedit(1<<1) | FormattedPreedit(1<<4)
CAPABILITY = (1 << 1) | (1 << 4)

#keysym, keycode(xkb), label
KEY_SEQUENCE = [
	(0x6B, 45, "k"),
	(0x61, 38, "a"),
	(0x6E, 57, "n"),
	(0x69, 31, "i"),
	(0xFF08, 22, "BackSpace"),
	(0xFF0D, 36, "Return"),
]


async def call(bus, path, interface, member, signature, body):
	msg = Message(
		destination=BUS_NAME,
		path=path,
		interface=interface,
		member=member,
		signature=signature,
		body=body,
	)
	reply = await bus.call(msg)
	if reply.message_type == MessageType.ERROR:
		raise RuntimeError(f"{member} failed: {reply.body}")
	return reply.body


async def main():
	bus = await MessageBus().connect()
	events = []

	def on_message(msg):
		if msg.message_type == MessageType.SIGNAL and msg.sender is not None:
			if msg.member in ("CommitString", "UpdatePreedit", "UpdateFormattedPreedit", "UpdateClientSideUI", "ForwardKey"):
				events.append((msg.member, msg.body))
				print(f"signal: {msg.member} {msg.body}", flush=True)
			elif msg.interface and "InputContext" in msg.interface:
				print(f"signal(other): {msg.interface}.{msg.member} {msg.body}", flush=True)

	bus.add_message_handler(on_message)
	await bus.call(Message(
		destination="org.freedesktop.DBus",
		path="/org/freedesktop/DBus",
		interface="org.freedesktop.DBus",
		member="AddMatch",
		signature="s",
		body=[f"type='signal',sender='{BUS_NAME}'"],
	))

	body = await call(bus, IM_PATH, "org.fcitx.Fcitx.InputMethod1",
		"CreateInputContext", "a(ss)", [[["program", "rumiime-test"], ["display", ""]]])
	ic_path = body[0]
	print(f"input context: {ic_path}", flush=True)

	await call(bus, ic_path, "org.fcitx.Fcitx.InputContext1",
		"SetCapability", "t", [CAPABILITY])
	await call(bus, ic_path, "org.fcitx.Fcitx.InputContext1", "FocusIn", "", [])
	await asyncio.sleep(0.5)

	await call(bus, CONTROLLER_PATH, "org.fcitx.Fcitx.Controller1",
		"SetCurrentIM", "s", ["rumiime"])
	current = await call(bus, CONTROLLER_PATH, "org.fcitx.Fcitx.Controller1",
		"CurrentInputMethod", "", [])
	print(f"current IM: {current}", flush=True)

	for keysym, keycode, label in KEY_SEQUENCE:
		now = int(time.time() * 1000) & 0xFFFFFFFF
		result = await call(bus, ic_path, "org.fcitx.Fcitx.InputContext1",
			"ProcessKeyEvent", "uuubu", [keysym, keycode, 0, False, now])
		print(f"key {label}: handled={result}", flush=True)
		await asyncio.sleep(0.3)

	await asyncio.sleep(0.5)
	committed = [b[0] for name, b in events if name == "CommitString"]
	preedit_seen = any(name in ("UpdatePreedit", "UpdateFormattedPreedit") for name, _ in events)
	print(f"preedit signal seen: {preedit_seen}")
	print(f"committed: {committed}")
	if committed == ["か"]:
		print("PASS: kani -> かに -> BackSpace -> か を確定できたよ")
		return 0
	print("FAIL: 期待した確定文字列にならなかったよ")
	return 1


if __name__ == "__main__":
	sys.exit(asyncio.run(main()))

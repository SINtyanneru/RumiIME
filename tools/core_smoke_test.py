#!/usr/bin/env python3
#core単体のプロトコル確認: hello -> rumi入力 -> Backspace -> Enter確定
import json
import struct
import subprocess
import sys


def main():
	core_path = sys.argv[1] if len(sys.argv) > 1 else "core/target/debug/rumi-ime-core"
	p = subprocess.Popen([core_path], stdin=subprocess.PIPE, stdout=subprocess.PIPE)

	def send(obj):
		body = json.dumps(obj).encode()
		p.stdin.write(struct.pack(">I", len(body)) + body)
		p.stdin.flush()

	def recv():
		n = struct.unpack(">I", p.stdout.read(4))[0]
		return json.loads(p.stdout.read(n))

	send({"type": "hello", "protocol": 1, "platform": "test", "wrapper": "core_smoke_test"})
	ack = recv()
	assert ack["type"] == "hello_ack", ack

	i = 0
	for ch in "rumi":
		i += 1
		send({"type": "key", "id": i, "session": "s1", "keysym": ord(ch),
			"keycode": 0, "text": ch, "modifiers": [], "state": "press"})
		result = recv()
		assert result["consumed"] is True, result
	assert result["actions"][0]["text"] == "rumi", result

	i += 1
	send({"type": "key", "id": i, "session": "s1", "keysym": 0xFF08,
		"keycode": 0, "text": "", "modifiers": [], "state": "press"})
	result = recv()
	assert result["actions"][0]["text"] == "rum", result

	i += 1
	send({"type": "key", "id": i, "session": "s1", "keysym": 0xFF0D,
		"keycode": 0, "text": "", "modifiers": [], "state": "press"})
	result = recv()
	assert result["actions"][0] == {"type": "commit", "text": "rum"}, result

	send({"type": "shutdown"})
	p.wait(timeout=5)
	print("core smoke test: PASS")
	return 0


if __name__ == "__main__":
	sys.exit(main())

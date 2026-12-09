#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>

#include "../src/core_process.h"

using namespace rumiime;

static int failures = 0;

static void check(bool condition, const char *label) {
	std::printf("%s: %s\n", condition ? "ok" : "FAIL", label);
	if (condition == false) {
		failures++;
	}
}

static std::string keyFrame(long long id, unsigned long long keysym,
							const char *text) {
	std::string frame = "{\"type\":\"key\",\"id\":";
	frame += std::to_string(id);
	frame += ",\"session\":\"test-1\",\"keysym\":";
	frame += std::to_string(keysym);
	frame += ",\"keycode\":0,\"text\":\"";
	frame += text;
	frame += "\",\"modifiers\":[],\"state\":\"press\"}";
	return frame;
}

static std::string actionText(const Json &result, const char *actionType) {
	const Json *actions = result.find("actions");
	if (actions == nullptr || actions->type != Json::Type::Array) {
		return "";
	}
	for (const Json &action : actions->array) {
		const Json *type = action.find("type");
		if (type != nullptr && type->asString() == actionType) {
			const Json *text = action.find("text");
			return text != nullptr ? text->asString() : "";
		}
	}
	return "";
}

static bool consumedOf(const Json &result) {
	const Json *consumed = result.find("consumed");
	return consumed != nullptr && consumed->asBool();
}

int main() {
	CoreProcess core;
	check(core.ensureStarted(), "core starts and hello_ack accepted");

	Json result;
	std::vector<Json> unsolicited;
	check(core.sendKey(keyFrame(1, 'k', "k"), 1, result, unsolicited),
		  "key k answered");
	check(consumedOf(result), "key k consumed");
	check(actionText(result, "set_preedit") == "k", "preedit is k");

	check(core.sendKey(keyFrame(2, 'a', "a"), 2, result, unsolicited),
		  "key a answered");
	check(actionText(result, "set_preedit") == "ka", "preedit is ka");

	check(core.sendKey(keyFrame(3, 0xff08, ""), 3, result, unsolicited),
		  "backspace answered");
	check(actionText(result, "set_preedit") == "k", "preedit back to k");

	check(core.sendKey(keyFrame(4, 0xff0d, ""), 4, result, unsolicited),
		  "enter answered");
	check(actionText(result, "commit") == "k", "enter commits k");

	//Enter with empty preedit must pass through.
	check(core.sendKey(keyFrame(5, 0xff0d, ""), 5, result, unsolicited),
		  "empty enter answered");
	check(consumedOf(result) == false, "empty enter not consumed");

	//Kill the core through the protocol and confirm lazy respawn.
	check(core.sendMessage("{\"type\":\"shutdown\"}"), "shutdown sent");
	check(core.sendKey(keyFrame(6, 'x', "x"), 6, result, unsolicited) == false,
		  "key after shutdown fails (dead core)");
	//Respawn cooldown is 2s; wait it out, then the next key must revive.
	struct timespec ts = {2, 200 * 1000 * 1000};
	nanosleep(&ts, nullptr);
	check(core.ensureStarted(), "core respawns after death");
	check(core.sendKey(keyFrame(7, 'x', "x"), 7, result, unsolicited),
		  "key answered after respawn");
	check(actionText(result, "set_preedit") == "x", "fresh session preedit x");

	core.shutdown();
	std::printf(failures == 0 ? "ALL OK\n" : "%d FAILURES\n", failures);
	return failures == 0 ? 0 : 1;
}

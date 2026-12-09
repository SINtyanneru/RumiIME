#include <cstdio>
#include <chrono>
#include "../src/core_process.h"
using namespace rumiime;
int main() {
	CoreProcess core;
	if (core.ensureStarted() == false) { std::printf("FAIL start\n"); return 1; }
	Json result; std::vector<Json> unsol;
	auto t0 = std::chrono::steady_clock::now();
	bool ok = core.sendKey("{\"type\":\"key\",\"id\":1,\"session\":\"s\",\"keysym\":97,\"keycode\":0,\"text\":\"a\",\"modifiers\":[],\"state\":\"press\"}", 1, result, unsol);
	auto ms = std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::steady_clock::now() - t0).count();
	std::printf("ok=%d elapsed=%lldms\n", ok ? 1 : 0, (long long)ms);
	bool pass = (ok == false && ms >= 90 && ms < 1000);
	std::printf(pass ? "TIMEOUT OK\n" : "TIMEOUT FAIL\n");
	core.shutdown();
	return pass ? 0 : 1;
}

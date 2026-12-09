#pragma once

#include <chrono>
#include <string>
#include <sys/types.h>
#include <vector>

#include "json_min.h"

//Owns the rumi-ime-core child process and speaks the framed JSON stdio
//protocol described in ../../PROTOCOL.rst. All calls are synchronous and
//bounded by a timeout; on timeout or EOF the core is treated as dead and
//the caller falls back to pass-through.
namespace rumiime {

class CoreProcess {
public:
	CoreProcess();
	~CoreProcess();

	CoreProcess(const CoreProcess &) = delete;
	CoreProcess &operator=(const CoreProcess &) = delete;

	//Spawn the core if needed and complete the hello handshake.
	//Returns false when the core is unavailable (caller passes keys through).
	bool ensureStarted();

	//Send a key frame and wait up to timeoutMs for the matching key_result.
	//Unsolicited "actions" frames received meanwhile are appended to
	//unsolicited. Returns false on timeout, EOF or write failure.
	bool sendKey(const std::string &frameJson, long long id, Json &result,
				 std::vector<Json> &unsolicited, int timeoutMs = 100);

	//Send a frame and read a single response frame (candidate_select).
	bool sendAndRead(const std::string &frameJson, Json &response,
					 int timeoutMs = 100);

	//Fire-and-forget frame (activate, reset, ...). Starts the core first.
	bool sendMessage(const std::string &frameJson);

	//Send shutdown and reap the child.
	void shutdown();

private:
	bool spawn();
	bool writeFrame(const std::string &payload);
	bool readFrame(std::string &payload, int timeoutMs);
	bool tryExtractFrame(std::string &payload);
	void markDead();
	std::string corePath() const;

	pid_t pid_ = -1;
	int toCore_ = -1;
	int fromCore_ = -1;
	std::string rxBuffer_;
	std::chrono::steady_clock::time_point lastFail_{};
	bool everFailed_ = false;
};

} //namespace rumiime

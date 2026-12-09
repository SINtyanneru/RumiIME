#include "core_process.h"

#include <fcitx-utils/log.h>

#include <cerrno>
#include <csignal>
#include <cstring>
#include <fcntl.h>
#include <poll.h>
#include <sys/wait.h>
#include <unistd.h>

namespace rumiime {

namespace {

//Respawn attempts are throttled so a broken core binary does not turn
//every keystroke into a fork.
constexpr int kRespawnCooldownMs = 2000;
constexpr int kHelloTimeoutMs = 1000;
constexpr size_t kMaxFrameSize = 16 * 1024 * 1024;

bool writeAll(int fd, const char *data, size_t size) {
	size_t done = 0;
	while (done < size) {
		ssize_t n = ::write(fd, data + done, size - done);
		if (n < 0) {
			if (errno == EINTR) {
				continue;
			}
			return false;
		}
		done += static_cast<size_t>(n);
	}
	return true;
}

} //namespace

CoreProcess::CoreProcess() {
	//Writes to a dead core must fail with EPIPE, not kill fcitx5.
	std::signal(SIGPIPE, SIG_IGN);
}

CoreProcess::~CoreProcess() {
	shutdown();
}

std::string CoreProcess::corePath() const {
	const char *env = std::getenv("RUMI_IME_CORE");
	if (env != nullptr && env[0] != '\0') {
		return env;
	}
	const char *home = std::getenv("HOME");
	if (home != nullptr) {
		std::string candidate = std::string(home) + "/.local/lib/rumi-ime/rumi-ime-core";
		if (::access(candidate.c_str(), X_OK) == 0) {
			return candidate;
		}
	}
	return "rumi-ime-core";
}

bool CoreProcess::spawn() {
	int toChild[2];
	int fromChild[2];
	if (::pipe(toChild) != 0) {
		return false;
	}
	if (::pipe(fromChild) != 0) {
		::close(toChild[0]);
		::close(toChild[1]);
		return false;
	}
	pid_t pid = ::fork();
	if (pid < 0) {
		::close(toChild[0]);
		::close(toChild[1]);
		::close(fromChild[0]);
		::close(fromChild[1]);
		return false;
	}
	if (pid == 0) {
		//Child: stdin/stdout become the pipes, stderr stays inherited so
		//core diagnostics land in the fcitx5 log.
		::dup2(toChild[0], STDIN_FILENO);
		::dup2(fromChild[1], STDOUT_FILENO);
		::close(toChild[0]);
		::close(toChild[1]);
		::close(fromChild[0]);
		::close(fromChild[1]);
		std::string path = corePath();
		::execlp(path.c_str(), path.c_str(), static_cast<char *>(nullptr));
		::_exit(127);
	}
	::close(toChild[0]);
	::close(fromChild[1]);
	pid_ = pid;
	toCore_ = toChild[1];
	fromCore_ = fromChild[0];
	rxBuffer_.clear();
	return true;
}

void CoreProcess::markDead() {
	if (toCore_ >= 0) {
		::close(toCore_);
		toCore_ = -1;
	}
	if (fromCore_ >= 0) {
		::close(fromCore_);
		fromCore_ = -1;
	}
	if (pid_ > 0) {
		//Closing stdin makes a well-behaved core exit on EOF. Reap it,
		//escalating to SIGKILL if it lingers.
		int status = 0;
		pid_t waited = ::waitpid(pid_, &status, WNOHANG);
		if (waited == 0) {
			::usleep(50 * 1000);
			waited = ::waitpid(pid_, &status, WNOHANG);
			if (waited == 0) {
				::kill(pid_, SIGKILL);
				::waitpid(pid_, &status, 0);
			}
		}
		pid_ = -1;
	}
	rxBuffer_.clear();
	everFailed_ = true;
	lastFail_ = std::chrono::steady_clock::now();
}

bool CoreProcess::ensureStarted() {
	if (pid_ > 0 && toCore_ >= 0 && fromCore_ >= 0) {
		return true;
	}
	if (everFailed_) {
		auto elapsed = std::chrono::duration_cast<std::chrono::milliseconds>(
						   std::chrono::steady_clock::now() - lastFail_)
						   .count();
		if (elapsed < kRespawnCooldownMs) {
			return false;
		}
	}
	if (spawn() == false) {
		FCITX_WARN() << "rumiime: failed to spawn core: " << corePath();
		markDead();
		return false;
	}
	const std::string hello =
		"{\"type\":\"hello\",\"protocol\":1,\"platform\":\"fcitx5\","
		"\"wrapper\":\"rumiime-fcitx5 0.1.0\"}";
	if (writeFrame(hello) == false) {
		FCITX_WARN() << "rumiime: failed to write hello to core";
		markDead();
		return false;
	}
	std::string payload;
	if (readFrame(payload, kHelloTimeoutMs) == false) {
		FCITX_WARN() << "rumiime: no hello_ack from core (died or timed out)";
		markDead();
		return false;
	}
	Json ack;
	if (parseJson(payload, ack) == false) {
		markDead();
		return false;
	}
	const Json *type = ack.find("type");
	const Json *protocol = ack.find("protocol");
	if (type == nullptr || type->asString() != "hello_ack" ||
		protocol == nullptr || protocol->asInt() != 1) {
		//Protocol mismatch: refuse and fall back to pass-through.
		FCITX_WARN() << "rumiime: protocol mismatch in hello_ack: " << payload;
		markDead();
		return false;
	}
	everFailed_ = false;
	FCITX_INFO() << "rumiime: core started: " << corePath();
	return true;
}

bool CoreProcess::writeFrame(const std::string &payload) {
	if (toCore_ < 0 || payload.size() > kMaxFrameSize) {
		return false;
	}
	uint32_t len = static_cast<uint32_t>(payload.size());
	unsigned char header[4] = {
		static_cast<unsigned char>((len >> 24) & 0xFF),
		static_cast<unsigned char>((len >> 16) & 0xFF),
		static_cast<unsigned char>((len >> 8) & 0xFF),
		static_cast<unsigned char>(len & 0xFF),
	};
	if (writeAll(toCore_, reinterpret_cast<const char *>(header), 4) == false) {
		return false;
	}
	return writeAll(toCore_, payload.data(), payload.size());
}

bool CoreProcess::tryExtractFrame(std::string &payload) {
	if (rxBuffer_.size() < 4) {
		return false;
	}
	const unsigned char *p =
		reinterpret_cast<const unsigned char *>(rxBuffer_.data());
	uint32_t len = (static_cast<uint32_t>(p[0]) << 24) |
				   (static_cast<uint32_t>(p[1]) << 16) |
				   (static_cast<uint32_t>(p[2]) << 8) |
				   static_cast<uint32_t>(p[3]);
	if (len > kMaxFrameSize) {
		return false;
	}
	if (rxBuffer_.size() < 4 + len) {
		return false;
	}
	payload.assign(rxBuffer_, 4, len);
	rxBuffer_.erase(0, 4 + len);
	return true;
}

bool CoreProcess::readFrame(std::string &payload, int timeoutMs) {
	auto deadline = std::chrono::steady_clock::now() +
					std::chrono::milliseconds(timeoutMs);
	while (true) {
		if (tryExtractFrame(payload)) {
			return true;
		}
		//A complete header with an oversized length means the stream is
		//desynchronized; give up on this core.
		if (rxBuffer_.size() >= 4) {
			const unsigned char *p =
				reinterpret_cast<const unsigned char *>(rxBuffer_.data());
			uint32_t len = (static_cast<uint32_t>(p[0]) << 24) |
						   (static_cast<uint32_t>(p[1]) << 16) |
						   (static_cast<uint32_t>(p[2]) << 8) |
						   static_cast<uint32_t>(p[3]);
			if (len > kMaxFrameSize) {
				return false;
			}
		}
		auto now = std::chrono::steady_clock::now();
		if (now >= deadline) {
			return false;
		}
		int remainMs = static_cast<int>(
			std::chrono::duration_cast<std::chrono::milliseconds>(deadline - now)
				.count());
		pollfd pfd{};
		pfd.fd = fromCore_;
		pfd.events = POLLIN;
		int ready = ::poll(&pfd, 1, remainMs);
		if (ready < 0) {
			if (errno == EINTR) {
				continue;
			}
			return false;
		}
		if (ready == 0) {
			return false;
		}
		char buf[8192];
		ssize_t n = ::read(fromCore_, buf, sizeof(buf));
		if (n <= 0) {
			return false;
		}
		rxBuffer_.append(buf, static_cast<size_t>(n));
	}
}

bool CoreProcess::sendKey(const std::string &frameJson, long long id,
						  Json &result, std::vector<Json> &unsolicited,
						  int timeoutMs) {
	if (writeFrame(frameJson) == false) {
		markDead();
		return false;
	}
	auto deadline = std::chrono::steady_clock::now() +
					std::chrono::milliseconds(timeoutMs);
	while (true) {
		auto now = std::chrono::steady_clock::now();
		if (now >= deadline) {
			return false;
		}
		int remainMs = static_cast<int>(
			std::chrono::duration_cast<std::chrono::milliseconds>(deadline - now)
				.count());
		std::string payload;
		if (readFrame(payload, remainMs) == false) {
			//Distinguish a dead core from a slow one only by EOF; a plain
			//timeout keeps the core alive for the next key.
			if (fromCore_ >= 0) {
				pollfd pfd{};
				pfd.fd = fromCore_;
				pfd.events = POLLIN;
				if (::poll(&pfd, 1, 0) > 0 && (pfd.revents & (POLLHUP | POLLERR))) {
					markDead();
				}
			}
			return false;
		}
		Json frame;
		if (parseJson(payload, frame) == false) {
			markDead();
			return false;
		}
		const Json *type = frame.find("type");
		std::string typeStr = type != nullptr ? type->asString() : "";
		if (typeStr == "key_result") {
			const Json *rid = frame.find("id");
			if (rid != nullptr && rid->asInt(-1) == id) {
				result = std::move(frame);
				return true;
			}
			//Stale result for an earlier key: drop it and keep waiting.
			continue;
		}
		if (typeStr == "actions") {
			unsolicited.push_back(std::move(frame));
			continue;
		}
		//Unknown frame type: ignore.
	}
}

bool CoreProcess::sendAndRead(const std::string &frameJson, Json &response,
							  int timeoutMs) {
	if (writeFrame(frameJson) == false) {
		markDead();
		return false;
	}
	std::string payload;
	if (readFrame(payload, timeoutMs) == false) {
		return false;
	}
	if (parseJson(payload, response) == false) {
		markDead();
		return false;
	}
	return true;
}

bool CoreProcess::sendMessage(const std::string &frameJson) {
	if (ensureStarted() == false) {
		return false;
	}
	if (writeFrame(frameJson) == false) {
		markDead();
		return false;
	}
	return true;
}

void CoreProcess::shutdown() {
	if (pid_ > 0 && toCore_ >= 0) {
		writeFrame("{\"type\":\"shutdown\"}");
	}
	markDead();
	everFailed_ = false;
}

} //namespace rumiime

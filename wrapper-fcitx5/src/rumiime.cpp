#include "rumiime.h"

#include <fcitx/inputpanel.h>
#include <fcitx/text.h>
#include <fcitx-utils/key.h>
#include <fcitx-utils/log.h>

namespace rumiime {

namespace {

using fcitx::CapabilityFlag;
using fcitx::CandidateLayoutHint;
using fcitx::CommonCandidateList;
using fcitx::InputContext;
using fcitx::KeyState;
using fcitx::Text;
using fcitx::TextFormatFlag;
using fcitx::UserInterfaceComponent;

//Character index (protocol) -> byte offset (fcitx Text cursor).
int charIndexToByteOffset(const std::string &text, long long charIndex) {
	if (charIndex <= 0) {
		return 0;
	}
	size_t pos = 0;
	long long count = 0;
	while (pos < text.size() && count < charIndex) {
		unsigned char c = static_cast<unsigned char>(text[pos]);
		size_t step = 1;
		if ((c & 0xE0) == 0xC0) {
			step = 2;
		} else if ((c & 0xF0) == 0xE0) {
			step = 3;
		} else if ((c & 0xF8) == 0xF0) {
			step = 4;
		}
		pos += step;
		count++;
	}
	if (pos > text.size()) {
		pos = text.size();
	}
	return static_cast<int>(pos);
}

std::string modifiersJson(fcitx::KeyStates states) {
	std::string out = "[";
	bool first = true;
	auto add = [&out, &first](const char *name) {
		if (first == false) {
			out += ",";
		}
		first = false;
		out += "\"";
		out += name;
		out += "\"";
	};
	if (states.test(KeyState::Shift)) {
		add("shift");
	}
	if (states.test(KeyState::Ctrl)) {
		add("ctrl");
	}
	if (states.test(KeyState::Alt) || states.test(KeyState::Meta)) {
		add("alt");
	}
	if (states.test(KeyState::Super) || states.test(KeyState::Super2) ||
		states.test(KeyState::Hyper)) {
		add("super");
	}
	out += "]";
	return out;
}

//The character the key would produce without IME involvement. Control
//characters (Return, Tab, ...) are reported as empty; the core decides
//what to do with them from the keysym.
std::string keyText(const fcitx::Key &key) {
	std::string text = fcitx::Key::keySymToUTF8(key.sym());
	if (text.size() == 1) {
		unsigned char c = static_cast<unsigned char>(text[0]);
		if (c < 0x20 || c == 0x7F) {
			return "";
		}
	}
	return text;
}

class RumiCandidateWord : public fcitx::CandidateWord {
public:
	RumiCandidateWord(RumiIMEEngine *engine, std::string session, int index,
					  std::string text)
		: fcitx::CandidateWord(Text(std::move(text))), engine_(engine),
		  session_(std::move(session)), index_(index) {}

	void select(InputContext *inputContext) const override {
		engine_->selectCandidate(inputContext, session_, index_);
	}

private:
	RumiIMEEngine *engine_;
	std::string session_;
	int index_;
};

} //namespace

RumiIMEEngine::RumiIMEEngine(fcitx::Instance *instance)
	: instance_(instance) {
	instance_->inputContextManager().registerProperty("rumiimeState",
													  &factory_);
}

RumiIMEEngine::~RumiIMEEngine() {
	core_.shutdown();
}

std::string RumiIMEEngine::sessionFor(InputContext *inputContext) {
	auto *state = inputContext->propertyFor(&factory_);
	if (state->session.empty()) {
		state->session = "fcitx5-" + std::to_string(nextSessionId_++);
	}
	return state->session;
}

void RumiIMEEngine::sendSimple(const char *type, const std::string &session) {
	std::string frame = "{\"type\":\"";
	frame += type;
	frame += "\",\"session\":\"";
	frame += jsonEscape(session);
	frame += "\"}";
	core_.sendMessage(frame);
}

void RumiIMEEngine::activate(const fcitx::InputMethodEntry &,
							  fcitx::InputContextEvent &event) {
	auto *ic = event.inputContext();
	std::string session = sessionFor(ic);
	core_.ensureStarted();
	sendSimple("activate", session);
	sendSimple("focus_in", session);
}

void RumiIMEEngine::deactivate(const fcitx::InputMethodEntry &,
								fcitx::InputContextEvent &event) {
	auto *ic = event.inputContext();
	std::string session = sessionFor(ic);
	sendSimple("focus_out", session);
	sendSimple("deactivate", session);
	clearPanel(ic);
}

void RumiIMEEngine::reset(const fcitx::InputMethodEntry &,
						  fcitx::InputContextEvent &event) {
	auto *ic = event.inputContext();
	sendSimple("reset", sessionFor(ic));
	clearPanel(ic);
}

void RumiIMEEngine::keyEvent(const fcitx::InputMethodEntry &,
							 fcitx::KeyEvent &keyEvent) {
	auto *ic = keyEvent.inputContext();
	if (core_.ensureStarted() == false) {
		//Core unavailable: pass the key through untouched.
		return;
	}
	std::string session = sessionFor(ic);
	const fcitx::Key &key = keyEvent.key();
	long long id = nextKeyId_++;

	std::string frame = "{\"type\":\"key\",\"id\":";
	frame += std::to_string(id);
	frame += ",\"session\":\"";
	frame += jsonEscape(session);
	frame += "\",\"keysym\":";
	frame += std::to_string(static_cast<unsigned long long>(key.sym()));
	frame += ",\"keycode\":";
	frame += std::to_string(key.code());
	frame += ",\"text\":\"";
	frame += jsonEscape(keyText(key));
	frame += "\",\"modifiers\":";
	frame += modifiersJson(key.states());
	frame += ",\"state\":\"";
	frame += keyEvent.isRelease() ? "release" : "press";
	frame += "\"}";

	Json result;
	std::vector<Json> unsolicited;
	if (core_.sendKey(frame, id, result, unsolicited) == false) {
		//Timeout or dead core: pass through so typing never freezes.
		return;
	}
	for (const Json &frameJson : unsolicited) {
		const Json *actions = frameJson.find("actions");
		if (actions != nullptr) {
			applyActions(ic, *actions);
		}
	}
	const Json *actions = result.find("actions");
	if (actions != nullptr) {
		applyActions(ic, *actions);
	}
	const Json *consumed = result.find("consumed");
	if (consumed != nullptr && consumed->asBool()) {
		keyEvent.filterAndAccept();
	}
}

void RumiIMEEngine::selectCandidate(InputContext *inputContext,
									const std::string &session, int index) {
	std::string frame = "{\"type\":\"candidate_select\",\"session\":\"";
	frame += jsonEscape(session);
	frame += "\",\"index\":";
	frame += std::to_string(index);
	frame += "}";
	Json response;
	if (core_.sendAndRead(frame, response) == false) {
		return;
	}
	const Json *actions = response.find("actions");
	if (actions != nullptr) {
		applyActions(inputContext, *actions);
	}
}

void RumiIMEEngine::applyActions(InputContext *inputContext,
								 const Json &actions) {
	if (actions.type != Json::Type::Array) {
		return;
	}
	for (const Json &action : actions.array) {
		applyAction(inputContext, action);
	}
}

void RumiIMEEngine::applyAction(InputContext *inputContext,
								const Json &action) {
	const Json *type = action.find("type");
	if (type == nullptr) {
		return;
	}
	std::string typeStr = type->asString();
	if (typeStr == "set_preedit") {
		const Json *text = action.find("text");
		const Json *cursor = action.find("cursor");
		setPreedit(inputContext,
				   text != nullptr ? text->asString() : "",
				   cursor != nullptr ? cursor->asInt() : 0);
	} else if (typeStr == "commit") {
		const Json *text = action.find("text");
		std::string commitText = text != nullptr ? text->asString() : "";
		if (commitText.empty() == false) {
			inputContext->commitString(commitText);
		}
		//Protocol: commit also clears the preedit and candidates.
		setPreedit(inputContext, "", 0);
		inputContext->inputPanel().setCandidateList(nullptr);
		inputContext->updateUserInterface(UserInterfaceComponent::InputPanel);
	} else if (typeStr == "set_candidates") {
		setCandidates(inputContext, action);
	} else if (typeStr == "clear") {
		clearPanel(inputContext);
	}
}

void RumiIMEEngine::setPreedit(InputContext *inputContext,
							   const std::string &text,
							   long long cursorChars) {
	Text preedit;
	if (text.empty() == false) {
		preedit.append(text, TextFormatFlag::Underline);
		preedit.setCursor(charIndexToByteOffset(text, cursorChars));
	}
	if (inputContext->capabilityFlags().test(CapabilityFlag::Preedit)) {
		inputContext->inputPanel().setClientPreedit(preedit);
	} else {
		inputContext->inputPanel().setPreedit(preedit);
	}
	inputContext->updatePreedit();
}

void RumiIMEEngine::setCandidates(InputContext *inputContext,
								  const Json &action) {
	const Json *list = action.find("list");
	if (list == nullptr || list->type != Json::Type::Array ||
		list->array.empty()) {
		inputContext->inputPanel().setCandidateList(nullptr);
		inputContext->updateUserInterface(UserInterfaceComponent::InputPanel);
		return;
	}
	const Json *pageSizeJson = action.find("page_size");
	long long pageSize = pageSizeJson != nullptr ? pageSizeJson->asInt(5) : 5;
	if (pageSize <= 0) {
		pageSize = 5;
	}
	auto candidateList = std::make_unique<CommonCandidateList>();
	candidateList->setPageSize(static_cast<int>(pageSize));
	candidateList->setLayoutHint(CandidateLayoutHint::Vertical);
	std::string session = sessionFor(inputContext);
	int index = 0;
	for (const Json &item : list->array) {
		candidateList->append<RumiCandidateWord>(this, session, index,
												 item.asString());
		index++;
	}
	const Json *selectedJson = action.find("selected");
	long long selected = selectedJson != nullptr ? selectedJson->asInt(0) : 0;
	if (selected < 0) {
		selected = 0;
	}
	if (selected >= index) {
		selected = index - 1;
	}
	candidateList->setGlobalCursorIndex(static_cast<int>(selected));
	inputContext->inputPanel().setCandidateList(std::move(candidateList));
	inputContext->updateUserInterface(UserInterfaceComponent::InputPanel);
}

void RumiIMEEngine::clearPanel(InputContext *inputContext) {
	setPreedit(inputContext, "", 0);
	inputContext->inputPanel().setCandidateList(nullptr);
	inputContext->updateUserInterface(UserInterfaceComponent::InputPanel);
}

} //namespace rumiime

FCITX_ADDON_FACTORY(rumiime::RumiIMEFactory);

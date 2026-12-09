#pragma once

#include <fcitx/addonfactory.h>
#include <fcitx/addonmanager.h>
#include <fcitx/candidatelist.h>
#include <fcitx/inputcontext.h>
#include <fcitx/inputcontextproperty.h>
#include <fcitx/inputmethodengine.h>
#include <fcitx/instance.h>
#include <string>

#include "core_process.h"

namespace rumiime {

//Per-input-context state: the protocol session id for this context.
class RumiIMEState : public fcitx::InputContextProperty {
public:
	std::string session;
};

class RumiIMEEngine : public fcitx::InputMethodEngineV2 {
public:
	explicit RumiIMEEngine(fcitx::Instance *instance);
	~RumiIMEEngine() override;

	void keyEvent(const fcitx::InputMethodEntry &entry,
				  fcitx::KeyEvent &keyEvent) override;
	void activate(const fcitx::InputMethodEntry &entry,
				  fcitx::InputContextEvent &event) override;
	void deactivate(const fcitx::InputMethodEntry &entry,
					fcitx::InputContextEvent &event) override;
	void reset(const fcitx::InputMethodEntry &entry,
			   fcitx::InputContextEvent &event) override;

	//Called by candidate words when the user clicks a candidate.
	void selectCandidate(fcitx::InputContext *inputContext,
						 const std::string &session, int index);

private:
	std::string sessionFor(fcitx::InputContext *inputContext);
	void applyActions(fcitx::InputContext *inputContext,
					  const Json &actions);
	void applyAction(fcitx::InputContext *inputContext, const Json &action);
	void setPreedit(fcitx::InputContext *inputContext, const std::string &text,
					long long cursorChars);
	void setCandidates(fcitx::InputContext *inputContext, const Json &action);
	void clearPanel(fcitx::InputContext *inputContext);
	void sendSimple(const char *type, const std::string &session);

	fcitx::Instance *instance_;
	CoreProcess core_;
	fcitx::SimpleInputContextPropertyFactory<RumiIMEState> factory_;
	long long nextKeyId_ = 1;
	long long nextSessionId_ = 1;
};

class RumiIMEFactory : public fcitx::AddonFactory {
public:
	fcitx::AddonInstance *create(fcitx::AddonManager *manager) override {
		return new RumiIMEEngine(manager->instance());
	}
};

} //namespace rumiime

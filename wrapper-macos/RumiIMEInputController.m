#import "RumiIMEInputController.h"
#import "RumiIMECoreClient.h"
#import "RumiIMEKeymap.h"

static const int kRumiIMEKeyTimeoutMs = 100;

@interface RumiIMEInputController ()
@property (nonatomic, strong) NSString *session;
@property (nonatomic, strong) IMKCandidates *candidates;
@property (nonatomic, strong) NSArray<NSString *> *candidateList;
@property (nonatomic, strong) NSString *currentPreedit;
@property (nonatomic, weak) id client;
@property (nonatomic) long nextKeyId;
@end

@implementation RumiIMEInputController

- (instancetype)initWithServer:(IMKServer *)server delegate:(id)delegate client:(id)inputClient {
	self = [super initWithServer:server delegate:delegate client:inputClient];
	if (self) {
		_session = [[NSUUID UUID] UUIDString];
		_candidateList = @[];
		_currentPreedit = @"";
		_nextKeyId = 1;
		_candidates = [[IMKCandidates alloc] initWithServer:server panelType:kIMKSingleColumnScrollingCandidatePanel];
		__weak RumiIMEInputController *weakSelf = self;
		[[RumiIMECoreClient sharedClient] registerSession:_session handler:^(NSArray *actions) {
			[weakSelf applyActions:actions client:weakSelf.client];
		}];
	}
	return self;
}

- (void)dealloc {
	[[RumiIMECoreClient sharedClient] unregisterSession:_session];
}

#pragma mark - IMKInputController overrides

//keyUpも受け取る（releaseイベントをコアへ転送するため）
- (NSUInteger)recognizedEvents:(id)sender {
	return NSEventMaskKeyDown | NSEventMaskKeyUp;
}

- (BOOL)handleEvent:(NSEvent *)event client:(id)sender {
	NSEventType type = [event type];
	if (type != NSEventTypeKeyDown && type != NSEventTypeKeyUp) {
		return NO;
	}
	self.client = sender;
	NSDictionary *message = @{
		@"type": @"key",
		@"id": @(self.nextKeyId),
		@"session": self.session,
		@"keysym": @(RumiIMEKeysymForEvent(event)),
		@"keycode": @([event keyCode]),
		@"text": RumiIMETextForEvent(event),
		@"modifiers": RumiIMEModifiersForEvent(event),
		@"state": (type == NSEventTypeKeyDown) ? @"press" : @"release"
	};
	self.nextKeyId++;
	NSDictionary *result = [[RumiIMECoreClient sharedClient] sendKeyAndWait:message timeoutMs:kRumiIMEKeyTimeoutMs];
	if (result == nil) {
		//タイムアウト・コア不在: 素通しして入力を止めない
		return NO;
	}
	if ([result[@"consumed"] boolValue] == NO) {
		return NO;
	}
	NSArray *actions = result[@"actions"];
	if ([actions isKindOfClass:[NSArray class]]) {
		[self applyActions:actions client:sender];
	}
	return YES;
}

- (void)activateServer:(id)sender {
	self.client = sender;
	RumiIMECoreClient *core = [RumiIMECoreClient sharedClient];
	[core sendMessage:@{@"type": @"focus_in", @"session": self.session}];
	[core sendMessage:@{@"type": @"activate", @"session": self.session}];
}

- (void)deactivateServer:(id)sender {
	RumiIMECoreClient *core = [RumiIMECoreClient sharedClient];
	[core sendMessage:@{@"type": @"deactivate", @"session": self.session}];
	[core sendMessage:@{@"type": @"focus_out", @"session": self.session}];
	[self.candidates hide];
}

//クライアントが確定を求めたとき: 現在のpreeditをそのまま確定してコアをリセットする
- (void)commitComposition:(id)sender {
	if (self.currentPreedit.length > 0) {
		[sender insertText:self.currentPreedit replacementRange:NSMakeRange(NSNotFound, 0)];
		self.currentPreedit = @"";
	}
	[[RumiIMECoreClient sharedClient] sendMessage:@{@"type": @"reset", @"session": self.session}];
	[self.candidates hide];
}

#pragma mark - candidates

- (NSArray *)candidates:(id)sender {
	return self.candidateList;
}

- (void)candidateSelected:(NSAttributedString *)candidateString {
	NSUInteger index = [self.candidateList indexOfObject:[candidateString string]];
	if (index == NSNotFound) return;
	NSDictionary *message = @{
		@"type": @"candidate_select",
		@"session": self.session,
		@"index": @(index)
	};
	NSArray *actions = [[RumiIMECoreClient sharedClient] sendCandidateSelectAndWait:message timeoutMs:kRumiIMEKeyTimeoutMs];
	if (actions != nil && self.client != nil) {
		[self applyActions:actions client:self.client];
	}
}

#pragma mark - actions

- (void)applyActions:(NSArray *)actions client:(id)sender {
	if (sender == nil) return;
	for (NSDictionary *action in actions) {
		if ([action isKindOfClass:[NSDictionary class]] == NO) continue;
		NSString *type = action[@"type"];
		if ([type isEqualToString:@"set_preedit"]) {
			[self applySetPreedit:action client:sender];
		} else if ([type isEqualToString:@"commit"]) {
			NSString *text = action[@"text"];
			if ([text isKindOfClass:[NSString class]] == NO) text = @"";
			self.currentPreedit = @"";
			//insertTextは現在のmarked textを置き換える
			[sender insertText:text replacementRange:NSMakeRange(NSNotFound, 0)];
		} else if ([type isEqualToString:@"set_candidates"]) {
			[self applySetCandidates:action];
		} else if ([type isEqualToString:@"clear"]) {
			self.currentPreedit = @"";
			[sender setMarkedText:@"" selectionRange:NSMakeRange(0, 0) replacementRange:NSMakeRange(NSNotFound, 0)];
			[self.candidates hide];
		}
	}
}

- (void)applySetPreedit:(NSDictionary *)action client:(id)sender {
	NSString *text = action[@"text"];
	if ([text isKindOfClass:[NSString class]] == NO) text = @"";
	long cursor = [action[@"cursor"] longValue];
	if (cursor < 0) cursor = 0;
	if (cursor > (long)[text length]) cursor = (long)[text length];
	self.currentPreedit = text;
	NSAttributedString *marked = [[NSAttributedString alloc] initWithString:text attributes:@{
		NSUnderlineStyleAttributeName: @(NSUnderlineStyleSingle)
	}];
	[sender setMarkedText:marked selectionRange:NSMakeRange((NSUInteger)cursor, 0) replacementRange:NSMakeRange(NSNotFound, 0)];
}

- (void)applySetCandidates:(NSDictionary *)action {
	NSArray *list = action[@"list"];
	if ([list isKindOfClass:[NSArray class]] == NO) list = @[];
	NSMutableArray<NSString *> *strings = [NSMutableArray array];
	for (id item in list) {
		if ([item isKindOfClass:[NSString class]]) {
			[strings addObject:item];
		}
	}
	self.candidateList = strings;
	if (strings.count > 0) {
		[self.candidates updateCandidates];
		[self.candidates show:kIMKLocateCandidatesBelowHint];
	} else {
		[self.candidates hide];
	}
}

@end

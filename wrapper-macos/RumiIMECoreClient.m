#import "RumiIMECoreClient.h"
#import <poll.h>
#import <unistd.h>
#import <errno.h>

static const int kRumiIMEProtocolVersion = 1;
static const uint32_t kRumiIMEMaxFrameSize = 16 * 1024 * 1024;

@interface RumiIMECoreClient ()
@property (nonatomic, strong) NSTask *task;
@property (nonatomic, strong) NSPipe *stdinPipe;
@property (nonatomic, strong) NSPipe *stdoutPipe;
@property (nonatomic, strong) NSMutableData *readBuffer;
@property (nonatomic, strong) NSMutableDictionary<NSString *, void (^)(NSArray *)> *sessionHandlers;
@property (nonatomic) BOOL protocolOk;
@end

@implementation RumiIMECoreClient

+ (instancetype)sharedClient {
	static RumiIMECoreClient *shared = nil;
	static dispatch_once_t onceToken;
	dispatch_once(&onceToken, ^{
		shared = [[RumiIMECoreClient alloc] init];
	});
	return shared;
}

- (instancetype)init {
	self = [super init];
	if (self) {
		_readBuffer = [[NSMutableData alloc] init];
		_sessionHandlers = [[NSMutableDictionary alloc] init];
		_protocolOk = NO;
	}
	return self;
}

#pragma mark - core path resolution

- (NSString *)coreExecutablePath {
	//1. 環境変数 RUMI_IME_CORE
	NSString *envPath = [[[NSProcessInfo processInfo] environment] objectForKey:@"RUMI_IME_CORE"];
	if (envPath.length > 0 && [[NSFileManager defaultManager] isExecutableFileAtPath:envPath]) {
		return envPath;
	}
	//2. バンドル内 Resources/rumi-ime-core
	NSString *bundled = [[NSBundle mainBundle] pathForResource:@"rumi-ime-core" ofType:nil];
	if (bundled != nil && [[NSFileManager defaultManager] isExecutableFileAtPath:bundled]) {
		return bundled;
	}
	//3. PATHを探索
	NSString *pathEnv = [[[NSProcessInfo processInfo] environment] objectForKey:@"PATH"];
	for (NSString *dir in [pathEnv componentsSeparatedByString:@":"]) {
		if (dir.length == 0) continue;
		NSString *candidate = [dir stringByAppendingPathComponent:@"rumi-ime-core"];
		if ([[NSFileManager defaultManager] isExecutableFileAtPath:candidate]) {
			return candidate;
		}
	}
	//4. よくある配置先
	for (NSString *candidate in @[@"/usr/local/bin/rumi-ime-core", @"/opt/homebrew/bin/rumi-ime-core"]) {
		if ([[NSFileManager defaultManager] isExecutableFileAtPath:candidate]) {
			return candidate;
		}
	}
	return nil;
}

#pragma mark - process lifecycle

- (BOOL)ensureRunning {
	if (self.task != nil && [self.task isRunning] && self.protocolOk) {
		return YES;
	}
	[self stopTask];
	NSString *path = [self coreExecutablePath];
	if (path == nil) {
		NSLog(@"RumiIME: core executable not found");
		return NO;
	}
	self.stdinPipe = [NSPipe pipe];
	self.stdoutPipe = [NSPipe pipe];
	self.task = [[NSTask alloc] init];
	self.task.executableURL = [NSURL fileURLWithPath:path];
	self.task.arguments = @[];
	self.task.standardInput = self.stdinPipe;
	self.task.standardOutput = self.stdoutPipe;
	//コアのstderrはラッパーのstderrへ流す（Console.appで確認できる）
	self.task.standardError = [NSFileHandle fileHandleWithStandardError];
	@try {
		[self.task launch];
	} @catch (NSException *ex) {
		NSLog(@"RumiIME: failed to launch core: %@", ex);
		[self stopTask];
		return NO;
	}
	[self.readBuffer setLength:0];
	//helloハンドシェイク
	NSDictionary *hello = @{
		@"type": @"hello",
		@"protocol": @(kRumiIMEProtocolVersion),
		@"platform": @"macos",
		@"wrapper": @"RumiIME macOS 0.1.0"
	};
	if ([self writeFrame:hello] == NO) {
		[self stopTask];
		return NO;
	}
	NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:0.5];
	while ([deadline timeIntervalSinceNow] > 0) {
		NSDictionary *msg = [self readFrameWithDeadline:deadline];
		if (msg == nil) break;
		if ([msg[@"type"] isEqualToString:@"hello_ack"]) {
			if ([msg[@"protocol"] intValue] != kRumiIMEProtocolVersion) {
				NSLog(@"RumiIME: protocol mismatch (core=%@)", msg[@"protocol"]);
				[self stopTask];
				return NO;
			}
			self.protocolOk = YES;
			return YES;
		}
	}
	NSLog(@"RumiIME: core did not answer hello");
	[self stopTask];
	return NO;
}

- (void)stopTask {
	self.protocolOk = NO;
	if (self.task != nil) {
		if ([self.task isRunning]) {
			[self.task terminate];
		}
		self.task = nil;
	}
	self.stdinPipe = nil;
	self.stdoutPipe = nil;
	[self.readBuffer setLength:0];
}

- (void)shutdown {
	if (self.task != nil && [self.task isRunning]) {
		[self writeFrame:@{@"type": @"shutdown"}];
	}
	[self stopTask];
}

#pragma mark - framing

- (BOOL)writeFrame:(NSDictionary *)message {
	if (self.stdinPipe == nil) return NO;
	NSError *error = nil;
	NSData *json = [NSJSONSerialization dataWithJSONObject:message options:0 error:&error];
	if (json == nil) {
		NSLog(@"RumiIME: JSON encode failed: %@", error);
		return NO;
	}
	uint32_t len = (uint32_t)[json length];
	uint8_t header[4];
	header[0] = (uint8_t)(len >> 24);
	header[1] = (uint8_t)(len >> 16);
	header[2] = (uint8_t)(len >> 8);
	header[3] = (uint8_t)(len);
	NSMutableData *frame = [NSMutableData dataWithBytes:header length:4];
	[frame appendData:json];
	int fd = [[self.stdinPipe fileHandleForWriting] fileDescriptor];
	const uint8_t *bytes = [frame bytes];
	NSUInteger remaining = [frame length];
	while (remaining > 0) {
		ssize_t written = write(fd, bytes, remaining);
		if (written < 0) {
			if (errno == EINTR) continue;
			NSLog(@"RumiIME: write to core failed: %s", strerror(errno));
			[self stopTask];
			return NO;
		}
		bytes += written;
		remaining -= (NSUInteger)written;
	}
	return YES;
}

//バッファに完全なフレームがあれば取り出して返す。無ければnil
- (NSDictionary *)extractFrame {
	if ([self.readBuffer length] < 4) return nil;
	const uint8_t *bytes = [self.readBuffer bytes];
	uint32_t len = ((uint32_t)bytes[0] << 24) | ((uint32_t)bytes[1] << 16) | ((uint32_t)bytes[2] << 8) | (uint32_t)bytes[3];
	if (len > kRumiIMEMaxFrameSize) {
		NSLog(@"RumiIME: frame too large (%u), killing core", len);
		[self stopTask];
		return nil;
	}
	if ([self.readBuffer length] < 4 + len) return nil;
	NSData *json = [self.readBuffer subdataWithRange:NSMakeRange(4, len)];
	[self.readBuffer replaceBytesInRange:NSMakeRange(0, 4 + len) withBytes:NULL length:0];
	NSError *error = nil;
	id obj = [NSJSONSerialization JSONObjectWithData:json options:0 error:&error];
	if ([obj isKindOfClass:[NSDictionary class]] == NO) {
		NSLog(@"RumiIME: bad frame from core: %@", error);
		return nil;
	}
	return obj;
}

- (NSDictionary *)readFrameWithDeadline:(NSDate *)deadline {
	NSDictionary *frame = [self extractFrame];
	if (frame != nil) return frame;
	if (self.stdoutPipe == nil) return nil;
	int fd = [[self.stdoutPipe fileHandleForReading] fileDescriptor];
	while (YES) {
		NSTimeInterval remain = [deadline timeIntervalSinceNow];
		if (remain <= 0) return nil;
		struct pollfd pfd;
		pfd.fd = fd;
		pfd.events = POLLIN;
		pfd.revents = 0;
		int timeoutMs = (int)(remain * 1000.0);
		int ready = poll(&pfd, 1, timeoutMs);
		if (ready < 0) {
			if (errno == EINTR) continue;
			return nil;
		}
		if (ready == 0) return nil;
		uint8_t buf[65536];
		ssize_t n = read(fd, buf, sizeof(buf));
		if (n == 0) {
			//EOF: コアが死んだ
			[self stopTask];
			return nil;
		}
		if (n < 0) {
			if (errno == EINTR) continue;
			[self stopTask];
			return nil;
		}
		[self.readBuffer appendBytes:buf length:(NSUInteger)n];
		frame = [self extractFrame];
		if (frame != nil) return frame;
	}
}

#pragma mark - session handlers

- (void)registerSession:(NSString *)session handler:(void (^)(NSArray *actions))handler {
	if (session == nil || handler == nil) return;
	self.sessionHandlers[session] = handler;
}

- (void)unregisterSession:(NSString *)session {
	if (session == nil) return;
	[self.sessionHandlers removeObjectForKey:session];
}

- (void)dispatchActionsMessage:(NSDictionary *)message {
	NSString *session = message[@"session"];
	NSArray *actions = message[@"actions"];
	if ([actions isKindOfClass:[NSArray class]] == NO) return;
	void (^handler)(NSArray *) = session != nil ? self.sessionHandlers[session] : nil;
	if (handler != nil) {
		handler(actions);
	}
}

#pragma mark - public send API

- (void)sendMessage:(NSDictionary *)message {
	if ([self ensureRunning] == NO) return;
	[self writeFrame:message];
}

- (NSDictionary *)sendKeyAndWait:(NSDictionary *)message timeoutMs:(int)timeoutMs {
	if ([self ensureRunning] == NO) return nil;
	if ([self writeFrame:message] == NO) return nil;
	long wantId = [message[@"id"] longValue];
	NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:timeoutMs / 1000.0];
	while ([deadline timeIntervalSinceNow] > 0) {
		NSDictionary *msg = [self readFrameWithDeadline:deadline];
		if (msg == nil) return nil;
		NSString *type = msg[@"type"];
		if ([type isEqualToString:@"key_result"]) {
			if ([msg[@"id"] longValue] == wantId) {
				return msg;
			}
			//古い応答は捨てる
			continue;
		}
		if ([type isEqualToString:@"actions"]) {
			[self dispatchActionsMessage:msg];
			continue;
		}
		//hello_ack等は無視
	}
	return nil;
}

- (NSArray *)sendCandidateSelectAndWait:(NSDictionary *)message timeoutMs:(int)timeoutMs {
	if ([self ensureRunning] == NO) return nil;
	if ([self writeFrame:message] == NO) return nil;
	NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:timeoutMs / 1000.0];
	while ([deadline timeIntervalSinceNow] > 0) {
		NSDictionary *msg = [self readFrameWithDeadline:deadline];
		if (msg == nil) return nil;
		NSString *type = msg[@"type"];
		if ([type isEqualToString:@"actions"]) {
			NSArray *actions = msg[@"actions"];
			return [actions isKindOfClass:[NSArray class]] ? actions : nil;
		}
		if ([type isEqualToString:@"key_result"] && [msg[@"id"] longValue] == 0) {
			NSArray *actions = msg[@"actions"];
			return [actions isKindOfClass:[NSArray class]] ? actions : nil;
		}
	}
	return nil;
}

@end

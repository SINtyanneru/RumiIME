#import <Cocoa/Cocoa.h>
#import <InputMethodKit/InputMethodKit.h>
#import "RumiIMECoreClient.h"

//Info.plistのInputMethodConnectionNameと一致させること
static NSString *const kRumiIMEConnectionName = @"RumiIME_Connection";

int main(int argc, const char *argv[]) {
	@autoreleasepool {
		NSString *bundleId = [[NSBundle mainBundle] bundleIdentifier];
		IMKServer *server = [[IMKServer alloc] initWithName:kRumiIMEConnectionName bundleIdentifier:bundleId];
		if (server == nil) {
			NSLog(@"RumiIME: failed to create IMKServer");
			return 1;
		}
		//コアは最初のキー入力で遅延起動する。ここでは起動しない
		[[NSApplication sharedApplication] run];
		[[RumiIMECoreClient sharedClient] shutdown];
	}
	return 0;
}

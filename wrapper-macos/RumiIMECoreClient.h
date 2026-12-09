#import <Foundation/Foundation.h>

//Coreプロセスとのstdio通信を担うクライアント。
//1つのラッパープロセスにつきコアは1つだけ起動し、
//セッションIDで入力コンテキストを区別する。
@interface RumiIMECoreClient : NSObject

+ (instancetype)sharedClient;

//セッション宛の非同期actionsを受け取るハンドラを登録する
- (void)registerSession:(NSString *)session handler:(void (^)(NSArray *actions))handler;
- (void)unregisterSession:(NSString *)session;

//応答を待たないメッセージ送信（activate等）
- (void)sendMessage:(NSDictionary *)message;

//keyメッセージを送り、対応するkey_resultをtimeoutMs以内に待つ。
//タイムアウト・EOF・コア不在のときはnil（呼び出し側は素通しする）
- (NSDictionary *)sendKeyAndWait:(NSDictionary *)message timeoutMs:(int)timeoutMs;

//candidate_selectを送り、返ってきたactionsを待つ。無ければnil
- (NSArray *)sendCandidateSelectAndWait:(NSDictionary *)message timeoutMs:(int)timeoutMs;

- (void)shutdown;

@end

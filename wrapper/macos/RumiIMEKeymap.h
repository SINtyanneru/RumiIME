#import <Cocoa/Cocoa.h>

//macOSのキーイベントをX11 keysymへ変換する
long RumiIMEKeysymForEvent(NSEvent *event);

//修飾キーをプロトコルの文字列配列（shift/ctrl/alt/super）へ変換する
NSArray<NSString *> *RumiIMEModifiersForEvent(NSEvent *event);

//キーイベントが生成する文字列（制御文字・機能キーは空文字）
NSString *RumiIMETextForEvent(NSEvent *event);

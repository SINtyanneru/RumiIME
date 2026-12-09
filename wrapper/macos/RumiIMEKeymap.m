#import "RumiIMEKeymap.h"

//X11 keysym定数（keysymdef.hより必要な分だけ）
enum {
	RumiKeysymBackSpace = 0xff08,
	RumiKeysymTab = 0xff09,
	RumiKeysymReturn = 0xff0d,
	RumiKeysymEscape = 0xff1b,
	RumiKeysymHome = 0xff50,
	RumiKeysymLeft = 0xff51,
	RumiKeysymUp = 0xff52,
	RumiKeysymRight = 0xff53,
	RumiKeysymDown = 0xff54,
	RumiKeysymPrior = 0xff55,
	RumiKeysymNext = 0xff56,
	RumiKeysymEnd = 0xff57,
	RumiKeysymDelete = 0xffff,
	RumiKeysymKPEnter = 0xff8d,
	RumiKeysymF1 = 0xffbe
};

//keyCodeが特殊キーならkeysymを返し、そうでなければ-1を返す
static long RumiIMESpecialKeysym(unsigned short keyCode) {
	switch (keyCode) {
		case 36: return RumiKeysymReturn;
		case 76: return RumiKeysymKPEnter;
		case 48: return RumiKeysymTab;
		case 49: return 0x20; //space
		case 51: return RumiKeysymBackSpace;
		case 53: return RumiKeysymEscape;
		case 117: return RumiKeysymDelete;
		case 123: return RumiKeysymLeft;
		case 124: return RumiKeysymRight;
		case 125: return RumiKeysymDown;
		case 126: return RumiKeysymUp;
		case 115: return RumiKeysymHome;
		case 119: return RumiKeysymEnd;
		case 116: return RumiKeysymPrior;
		case 121: return RumiKeysymNext;
		case 122: return RumiKeysymF1 + 0;
		case 120: return RumiKeysymF1 + 1;
		case 99: return RumiKeysymF1 + 2;
		case 118: return RumiKeysymF1 + 3;
		case 96: return RumiKeysymF1 + 4;
		case 97: return RumiKeysymF1 + 5;
		case 98: return RumiKeysymF1 + 6;
		case 100: return RumiKeysymF1 + 7;
		case 101: return RumiKeysymF1 + 8;
		case 109: return RumiKeysymF1 + 9;
		case 103: return RumiKeysymF1 + 10;
		case 111: return RumiKeysymF1 + 11;
		default: return -1;
	}
}

//keyCodeからUS配列位置の文字を引く（charactersが取れないときの保険）
static long RumiIMEKeysymFromKeyCode(unsigned short keyCode) {
	switch (keyCode) {
		case 0: return 'a';
		case 11: return 'b';
		case 8: return 'c';
		case 2: return 'd';
		case 14: return 'e';
		case 3: return 'f';
		case 5: return 'g';
		case 4: return 'h';
		case 34: return 'i';
		case 38: return 'j';
		case 40: return 'k';
		case 37: return 'l';
		case 46: return 'm';
		case 45: return 'n';
		case 31: return 'o';
		case 35: return 'p';
		case 12: return 'q';
		case 15: return 'r';
		case 1: return 's';
		case 17: return 't';
		case 32: return 'u';
		case 9: return 'v';
		case 13: return 'w';
		case 7: return 'x';
		case 16: return 'y';
		case 6: return 'z';
		case 18: return '1';
		case 19: return '2';
		case 20: return '3';
		case 21: return '4';
		case 23: return '5';
		case 22: return '6';
		case 26: return '7';
		case 28: return '8';
		case 25: return '9';
		case 29: return '0';
		case 27: return '-';
		case 24: return '=';
		case 33: return '[';
		case 30: return ']';
		case 41: return ';';
		case 39: return '\'';
		case 50: return '`';
		case 42: return '\\';
		case 43: return ',';
		case 47: return '.';
		case 44: return '/';
		default: return 0;
	}
}

long RumiIMEKeysymForEvent(NSEvent *event) {
	long special = RumiIMESpecialKeysym([event keyCode]);
	if (special >= 0) return special;
	//charactersIgnoringModifiersはShiftを反映するので、印字可能ASCIIならそのままkeysymになる
	NSString *chars = [event charactersIgnoringModifiers];
	if (chars.length == 1) {
		unichar c = [chars characterAtIndex:0];
		if (c >= 0x20 && c < 0x7f) {
			return (long)c;
		}
	}
	return RumiIMEKeysymFromKeyCode([event keyCode]);
}

NSArray<NSString *> *RumiIMEModifiersForEvent(NSEvent *event) {
	NSMutableArray<NSString *> *mods = [NSMutableArray array];
	NSEventModifierFlags flags = [event modifierFlags];
	if (flags & NSEventModifierFlagShift) [mods addObject:@"shift"];
	if (flags & NSEventModifierFlagControl) [mods addObject:@"ctrl"];
	if (flags & NSEventModifierFlagOption) [mods addObject:@"alt"];
	if (flags & NSEventModifierFlagCommand) [mods addObject:@"super"];
	return mods;
}

NSString *RumiIMETextForEvent(NSEvent *event) {
	NSString *text = [event characters];
	if (text == nil || text.length == 0) return @"";
	if (text.length == 1) {
		unichar c = [text characterAtIndex:0];
		//制御文字・私用領域（矢印等の機能キー）は空にする
		if (c < 0x20 || c == 0x7f || (c >= 0xF700 && c <= 0xF8FF)) {
			return @"";
		}
	}
	return text;
}

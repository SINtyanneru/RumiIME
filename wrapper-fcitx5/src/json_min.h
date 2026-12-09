#pragma once

#include <cstdint>
#include <cstdlib>
#include <string>
#include <utility>
#include <vector>

//Minimal JSON value + parser + string escaper for the Rumi IME stdio
//protocol. Only what the wrapper needs: objects, arrays, strings, numbers,
//booleans and null. Not a general purpose JSON library.
namespace rumiime {

struct Json {
	enum class Type { Null, Bool, Number, String, Array, Object };

	Type type = Type::Null;
	bool boolean = false;
	double number = 0;
	std::string str;
	std::vector<Json> array;
	std::vector<std::pair<std::string, Json>> object;

	const Json *find(const char *key) const {
		if (type != Type::Object) {
			return nullptr;
		}
		for (const auto &pair : object) {
			if (pair.first == key) {
				return &pair.second;
			}
		}
		return nullptr;
	}

	std::string asString(const std::string &fallback = "") const {
		return type == Type::String ? str : fallback;
	}

	long long asInt(long long fallback = 0) const {
		return type == Type::Number ? static_cast<long long>(number) : fallback;
	}

	bool asBool(bool fallback = false) const {
		return type == Type::Bool ? boolean : fallback;
	}
};

inline void appendUtf8(std::string &out, uint32_t cp) {
	if (cp < 0x80) {
		out += static_cast<char>(cp);
	} else if (cp < 0x800) {
		out += static_cast<char>(0xC0 | (cp >> 6));
		out += static_cast<char>(0x80 | (cp & 0x3F));
	} else if (cp < 0x10000) {
		out += static_cast<char>(0xE0 | (cp >> 12));
		out += static_cast<char>(0x80 | ((cp >> 6) & 0x3F));
		out += static_cast<char>(0x80 | (cp & 0x3F));
	} else {
		out += static_cast<char>(0xF0 | (cp >> 18));
		out += static_cast<char>(0x80 | ((cp >> 12) & 0x3F));
		out += static_cast<char>(0x80 | ((cp >> 6) & 0x3F));
		out += static_cast<char>(0x80 | (cp & 0x3F));
	}
}

inline std::string jsonEscape(const std::string &s) {
	std::string out;
	out.reserve(s.size() + 2);
	for (unsigned char c : s) {
		switch (c) {
		case '"':
			out += "\\\"";
			break;
		case '\\':
			out += "\\\\";
			break;
		case '\n':
			out += "\\n";
			break;
		case '\r':
			out += "\\r";
			break;
		case '\t':
			out += "\\t";
			break;
		default:
			if (c < 0x20) {
				char buf[8];
				snprintf(buf, sizeof(buf), "\\u%04x", c);
				out += buf;
			} else {
				out += static_cast<char>(c);
			}
			break;
		}
	}
	return out;
}

class JsonParser {
public:
	explicit JsonParser(const std::string &input) : input_(input) {}

	bool parse(Json &out) {
		pos_ = 0;
		if (parseValue(out) == false) {
			return false;
		}
		skipSpace();
		return pos_ == input_.size();
	}

private:
	void skipSpace() {
		while (pos_ < input_.size()) {
			char c = input_[pos_];
			if (c == ' ' || c == '\t' || c == '\n' || c == '\r') {
				pos_++;
			} else {
				break;
			}
		}
	}

	bool consume(char expected) {
		skipSpace();
		if (pos_ < input_.size() && input_[pos_] == expected) {
			pos_++;
			return true;
		}
		return false;
	}

	bool parseValue(Json &out) {
		skipSpace();
		if (pos_ >= input_.size()) {
			return false;
		}
		char c = input_[pos_];
		if (c == '{') {
			return parseObject(out);
		}
		if (c == '[') {
			return parseArray(out);
		}
		if (c == '"') {
			out.type = Json::Type::String;
			return parseString(out.str);
		}
		if (c == 't') {
			if (input_.compare(pos_, 4, "true") == 0) {
				pos_ += 4;
				out.type = Json::Type::Bool;
				out.boolean = true;
				return true;
			}
			return false;
		}
		if (c == 'f') {
			if (input_.compare(pos_, 5, "false") == 0) {
				pos_ += 5;
				out.type = Json::Type::Bool;
				out.boolean = false;
				return true;
			}
			return false;
		}
		if (c == 'n') {
			if (input_.compare(pos_, 4, "null") == 0) {
				pos_ += 4;
				out.type = Json::Type::Null;
				return true;
			}
			return false;
		}
		return parseNumber(out);
	}

	bool parseObject(Json &out) {
		out.type = Json::Type::Object;
		pos_++;
		if (consume('}')) {
			return true;
		}
		while (true) {
			std::string key;
			skipSpace();
			if (parseString(key) == false) {
				return false;
			}
			if (consume(':') == false) {
				return false;
			}
			Json value;
			if (parseValue(value) == false) {
				return false;
			}
			out.object.emplace_back(std::move(key), std::move(value));
			if (consume('}')) {
				return true;
			}
			if (consume(',') == false) {
				return false;
			}
		}
	}

	bool parseArray(Json &out) {
		out.type = Json::Type::Array;
		pos_++;
		if (consume(']')) {
			return true;
		}
		while (true) {
			Json value;
			if (parseValue(value) == false) {
				return false;
			}
			out.array.push_back(std::move(value));
			if (consume(']')) {
				return true;
			}
			if (consume(',') == false) {
				return false;
			}
		}
	}

	bool parseHex4(uint32_t &value) {
		if (pos_ + 4 > input_.size()) {
			return false;
		}
		value = 0;
		for (int i = 0; i < 4; i++) {
			char c = input_[pos_++];
			value <<= 4;
			if (c >= '0' && c <= '9') {
				value |= static_cast<uint32_t>(c - '0');
			} else if (c >= 'a' && c <= 'f') {
				value |= static_cast<uint32_t>(c - 'a' + 10);
			} else if (c >= 'A' && c <= 'F') {
				value |= static_cast<uint32_t>(c - 'A' + 10);
			} else {
				return false;
			}
		}
		return true;
	}

	bool parseString(std::string &out) {
		skipSpace();
		if (pos_ >= input_.size() || input_[pos_] != '"') {
			return false;
		}
		pos_++;
		out.clear();
		while (pos_ < input_.size()) {
			char c = input_[pos_++];
			if (c == '"') {
				return true;
			}
			if (c != '\\') {
				out += c;
				continue;
			}
			if (pos_ >= input_.size()) {
				return false;
			}
			char esc = input_[pos_++];
			switch (esc) {
			case '"':
				out += '"';
				break;
			case '\\':
				out += '\\';
				break;
			case '/':
				out += '/';
				break;
			case 'b':
				out += '\b';
				break;
			case 'f':
				out += '\f';
				break;
			case 'n':
				out += '\n';
				break;
			case 'r':
				out += '\r';
				break;
			case 't':
				out += '\t';
				break;
			case 'u': {
				uint32_t cp = 0;
				if (parseHex4(cp) == false) {
					return false;
				}
				if (cp >= 0xD800 && cp <= 0xDBFF && pos_ + 1 < input_.size() &&
					input_[pos_] == '\\' && input_[pos_ + 1] == 'u') {
					pos_ += 2;
					uint32_t low = 0;
					if (parseHex4(low) == false) {
						return false;
					}
					if (low >= 0xDC00 && low <= 0xDFFF) {
						cp = 0x10000 + ((cp - 0xD800) << 10) + (low - 0xDC00);
					} else {
						appendUtf8(out, cp);
						cp = low;
					}
				}
				appendUtf8(out, cp);
				break;
			}
			default:
				return false;
			}
		}
		return false;
	}

	bool parseNumber(Json &out) {
		const char *begin = input_.c_str() + pos_;
		char *end = nullptr;
		double value = std::strtod(begin, &end);
		if (end == begin) {
			return false;
		}
		pos_ += static_cast<size_t>(end - begin);
		out.type = Json::Type::Number;
		out.number = value;
		return true;
	}

	const std::string &input_;
	size_t pos_ = 0;
};

inline bool parseJson(const std::string &input, Json &out) {
	JsonParser parser(input);
	return parser.parse(out);
}

} //namespace rumiime

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::sync::OnceLock;

use serde_json::{json, Value};

//X11 keysyms used by the protocol
const KEYSYM_BACKSPACE: u64 = 0xff08;
const KEYSYM_RETURN: u64 = 0xff0d;
const KEYSYM_ESCAPE: u64 = 0xff1b;
const KEYSYM_SPACE: u64 = 0x20;

#[derive(Default)]
struct Session {
	kana: String,
	pending: String,
	candidate_list: Vec<String>,
	candidate_selected: usize,
}

fn romaji_table() -> &'static HashMap<&'static str, &'static str> {
	static TABLE: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
	TABLE.get_or_init(|| {
		let mut table = HashMap::new();
		let entry_list: &[(&str, &str)] = &[
			("a", "あ"), ("i", "い"), ("u", "う"), ("e", "え"), ("o", "お"),
			("ka", "か"), ("ki", "き"), ("ku", "く"), ("ke", "け"), ("ko", "こ"),
			("ga", "が"), ("gi", "ぎ"), ("gu", "ぐ"), ("ge", "げ"), ("go", "ご"),
			("sa", "さ"), ("si", "し"), ("shi", "し"), ("su", "す"), ("se", "せ"), ("so", "そ"),
			("za", "ざ"), ("zi", "じ"), ("ji", "じ"), ("zu", "ず"), ("ze", "ぜ"), ("zo", "ぞ"),
			("ta", "た"), ("ti", "ち"), ("chi", "ち"), ("tu", "つ"), ("tsu", "つ"), ("te", "て"), ("to", "と"),
			("da", "だ"), ("di", "ぢ"), ("du", "づ"), ("de", "で"), ("do", "ど"),
			("na", "な"), ("ni", "に"), ("nu", "ぬ"), ("ne", "ね"), ("no", "の"),
			("ha", "は"), ("hi", "ひ"), ("hu", "ふ"), ("fu", "ふ"), ("he", "へ"), ("ho", "ほ"),
			("ba", "ば"), ("bi", "び"), ("bu", "ぶ"), ("be", "べ"), ("bo", "ぼ"),
			("pa", "ぱ"), ("pi", "ぴ"), ("pu", "ぷ"), ("pe", "ぺ"), ("po", "ぽ"),
			("ma", "ま"), ("mi", "み"), ("mu", "む"), ("me", "め"), ("mo", "も"),
			("ya", "や"), ("yu", "ゆ"), ("yo", "よ"),
			("ra", "ら"), ("ri", "り"), ("ru", "る"), ("re", "れ"), ("ro", "ろ"),
			("wa", "わ"), ("wi", "ゐ"), ("we", "ゑ"), ("wo", "を"),
			("nn", "ん"), ("n'", "ん"),
			("kya", "きゃ"), ("kyu", "きゅ"), ("kyo", "きょ"),
			("gya", "ぎゃ"), ("gyu", "ぎゅ"), ("gyo", "ぎょ"),
			("sha", "しゃ"), ("shu", "しゅ"), ("sho", "しょ"),
			("sya", "しゃ"), ("syu", "しゅ"), ("syo", "しょ"),
			("ja", "じゃ"), ("ju", "じゅ"), ("jo", "じょ"),
			("jya", "じゃ"), ("jyu", "じゅ"), ("jyo", "じょ"),
			("zya", "じゃ"), ("zyu", "じゅ"), ("zyo", "じょ"),
			("cha", "ちゃ"), ("chu", "ちゅ"), ("cho", "ちょ"),
			("tya", "ちゃ"), ("tyu", "ちゅ"), ("tyo", "ちょ"),
			("cya", "ちゃ"), ("cyu", "ちゅ"), ("cyo", "ちょ"),
			("nya", "にゃ"), ("nyu", "にゅ"), ("nyo", "にょ"),
			("hya", "ひゃ"), ("hyu", "ひゅ"), ("hyo", "ひょ"),
			("bya", "びゃ"), ("byu", "びゅ"), ("byo", "びょ"),
			("pya", "ぴゃ"), ("pyu", "ぴゅ"), ("pyo", "ぴょ"),
			("mya", "みゃ"), ("myu", "みゅ"), ("myo", "みょ"),
			("rya", "りゃ"), ("ryu", "りゅ"), ("ryo", "りょ"),
			("fa", "ふぁ"), ("fi", "ふぃ"), ("fe", "ふぇ"), ("fo", "ふぉ"),
			("xa", "ぁ"), ("xi", "ぃ"), ("xu", "ぅ"), ("xe", "ぇ"), ("xo", "ぉ"),
			("la", "ぁ"), ("li", "ぃ"), ("lu", "ぅ"), ("le", "ぇ"), ("lo", "ぉ"),
			("xtu", "っ"), ("xtsu", "っ"), ("ltu", "っ"), ("ltsu", "っ"),
			("xya", "ゃ"), ("xyu", "ゅ"), ("xyo", "ょ"),
			("lya", "ゃ"), ("lyu", "ゅ"), ("lyo", "ょ"),
			("xwa", "ゎ"), ("lwa", "ゎ"),
			("-", "ー"), (",", "、"), (".", "。"), ("?", "？"), ("!", "！"),
		];
		for (romaji, kana) in entry_list {
			table.insert(*romaji, *kana);
		}
		table
	})
}

fn is_vowel(c: char) -> bool {
	matches!(c, 'a' | 'i' | 'u' | 'e' | 'o')
}

fn is_consonant(c: char) -> bool {
	c.is_ascii_alphabetic() && is_vowel(c) == false
}

//pendingの先頭から変換できる分をkanaへ移す
fn convert_pending(session: &mut Session) {
	let table = romaji_table();
	loop {
		if session.pending.is_empty() {
			return;
		}
		let pending = session.pending.clone();
		//「nn」+母音/y は ん + な行（kanni -> かんに）
		if pending.starts_with("nn") && pending.len() >= 3 {
			let third = pending.chars().nth(2).unwrap();
			if is_vowel(third) || third == 'y' {
				session.kana.push_str("ん");
				session.pending = pending[1..].to_string();
				continue;
			}
		}
		//「tch」は っ + ち行（matcha -> まっちゃ）
		if pending.starts_with("tch") {
			session.kana.push_str("っ");
			session.pending = pending[1..].to_string();
			continue;
		}
		//表にある最長の接頭辞を探す
		let mut matched: Option<(&str, &str)> = None;
		for len in (1..=pending.len().min(4)).rev() {
			if pending.is_char_boundary(len) == false {
				continue;
			}
			if let Some(kana) = table.get(&pending[..len]) {
				matched = Some((&pending[..len], kana));
				break;
			}
		}
		if let Some((romaji, kana)) = matched {
			//「nn」だけでは確定しない。次の文字で ん+な行 か ん かが決まる
			if pending == "nn" {
				return;
			}
			//pending全体が表の接頭辞でもある間は、もっと長い音節を待つ
			//（例: "n" は "na" になるかもしれないので待つ）
			let is_prefix_of_longer = table.keys().any(|key| {
				key.len() > pending.len() && key.starts_with(pending.as_str())
			});
			if romaji.len() == pending.len() && is_prefix_of_longer {
				return;
			}
			session.kana.push_str(kana);
			session.pending = pending[romaji.len()..].to_string();
			continue;
		}
		//表に無い: pendingが何かの接頭辞なら待つ（tchの途中も待つ）
		let is_prefix = table.keys().any(|key| key.starts_with(pending.as_str()))
			|| "tch".starts_with(pending.as_str());
		if is_prefix {
			return;
		}
		let first = pending.chars().next().unwrap();
		let second = pending.chars().nth(1);
		//n + 子音（y以外）は ん
		if first == 'n' {
			if let Some(second) = second {
				if is_consonant(second) && second != 'y' {
					session.kana.push_str("ん");
					session.pending = pending[1..].to_string();
					continue;
				}
			}
		}
		//同じ子音が続いたら っ
		if let Some(second) = second {
			if first == second && is_consonant(first) && first != 'n' {
				session.kana.push_str("っ");
				session.pending = pending[1..].to_string();
				continue;
			}
		}
		//変換できない文字はそのまま出す
		session.kana.push(first);
		session.pending = pending[first.len_utf8()..].to_string();
	}
}

//確定時にpendingを清算する（末尾の n は ん、他はそのまま）
fn flush_pending(session: &mut Session) {
	if session.pending == "n" || session.pending == "nn" {
		session.kana.push_str("ん");
	} else {
		let pending = std::mem::take(&mut session.pending);
		session.kana.push_str(&pending);
	}
	session.pending.clear();
}

fn to_katakana(text: &str) -> String {
	text.chars()
		.map(|c| {
			if ('ぁ'..='ゖ').contains(&c) {
				char::from_u32(c as u32 + 0x60).unwrap_or(c)
			} else {
				c
			}
		})
		.collect()
}

fn read_frame(reader: &mut impl Read) -> io::Result<Option<Value>> {
	let mut len_buf = [0u8; 4];
	match reader.read_exact(&mut len_buf) {
		Ok(()) => {}
		Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
		Err(e) => return Err(e),
	}
	let len = u32::from_be_bytes(len_buf) as usize;
	if len > 16 * 1024 * 1024 {
		return Err(io::Error::new(io::ErrorKind::InvalidData, "frame too large"));
	}
	let mut buf = vec![0u8; len];
	reader.read_exact(&mut buf)?;
	let value: Value = serde_json::from_slice(&buf)
		.map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
	Ok(Some(value))
}

fn write_frame(writer: &mut impl Write, value: &Value) -> io::Result<()> {
	let body = serde_json::to_vec(value)?;
	writer.write_all(&(body.len() as u32).to_be_bytes())?;
	writer.write_all(&body)?;
	writer.flush()
}

fn preedit_text(session: &Session) -> String {
	if session.candidate_list.is_empty() == false {
		return session.candidate_list[session.candidate_selected].clone();
	}
	format!("{}{}", session.kana, session.pending)
}

fn preedit_action(session: &Session) -> Value {
	let text = preedit_text(session);
	json!({
		"type": "set_preedit",
		"text": text,
		"cursor": text.chars().count(),
	})
}

fn candidate_action(session: &Session) -> Value {
	json!({
		"type": "set_candidates",
		"list": session.candidate_list,
		"selected": session.candidate_selected,
		"page_size": 9,
	})
}

fn commit_session(session: &mut Session) -> Vec<Value> {
	let text = if session.candidate_list.is_empty() == false {
		session.candidate_list[session.candidate_selected].clone()
	} else {
		flush_pending(session);
		std::mem::take(&mut session.kana)
	};
	session.kana.clear();
	session.pending.clear();
	session.candidate_list.clear();
	session.candidate_selected = 0;
	vec![json!({"type": "commit", "text": text})]
}

fn handle_key(session: &mut Session, msg: &Value) -> (bool, Vec<Value>) {
	let keysym = msg.get("keysym").and_then(|v| v.as_u64()).unwrap_or(0);
	let text = msg.get("text").and_then(|v| v.as_str()).unwrap_or("");
	let modifiers: Vec<&str> = msg
		.get("modifiers")
		.and_then(|v| v.as_array())
		.map(|a| a.iter().filter_map(|v| v.as_str()).collect())
		.unwrap_or_default();
	let has_ctrl_alt = modifiers.iter().any(|m| *m == "ctrl" || *m == "alt" || *m == "super");
	let has_preedit = session.kana.is_empty() == false
		|| session.pending.is_empty() == false
		|| session.candidate_list.is_empty() == false;

	if keysym == KEYSYM_RETURN {
		if has_preedit == false {
			return (false, vec![]);
		}
		return (true, commit_session(session));
	}
	if keysym == KEYSYM_SPACE {
		if has_preedit == false {
			return (false, vec![]);
		}
		if session.candidate_list.is_empty() {
			flush_pending(session);
			let kana = session.kana.clone();
			session.candidate_list = vec![kana.clone(), to_katakana(&kana)];
			session.candidate_selected = 0;
		} else {
			session.candidate_selected =
				(session.candidate_selected + 1) % session.candidate_list.len();
		}
		return (true, vec![preedit_action(session), candidate_action(session)]);
	}
	if keysym == KEYSYM_BACKSPACE {
		if has_preedit == false {
			return (false, vec![]);
		}
		if session.candidate_list.is_empty() == false {
			session.candidate_list.clear();
			session.candidate_selected = 0;
			return (true, vec![preedit_action(session), candidate_action(session)]);
		}
		if session.pending.is_empty() == false {
			session.pending.pop();
		} else {
			session.kana.pop();
		}
		return (true, vec![preedit_action(session)]);
	}
	if keysym == KEYSYM_ESCAPE {
		if has_preedit == false {
			return (false, vec![]);
		}
		if session.candidate_list.is_empty() == false {
			session.candidate_list.clear();
			session.candidate_selected = 0;
			return (true, vec![preedit_action(session), candidate_action(session)]);
		}
		session.kana.clear();
		session.pending.clear();
		return (true, vec![json!({"type": "clear"})]);
	}
	//候補表示中の数字キーで候補選択
	if session.candidate_list.is_empty() == false && has_ctrl_alt == false {
		if let Some(digit) = text.chars().next().and_then(|c| c.to_digit(10)) {
			let index = (digit as usize).saturating_sub(1);
			if digit >= 1 && index < session.candidate_list.len() {
				session.candidate_selected = index;
				return (true, commit_session(session));
			}
		}
	}
	//通常の文字入力（ローマ字など）。ショートカットは素通し
	if has_ctrl_alt == false && text.is_empty() == false {
		if session.candidate_list.is_empty() == false {
			//候補表示中に文字が来たら確定してから新しい入力を始める
			let mut actions = commit_session(session);
			for c in text.chars() {
				session.pending.push(c.to_ascii_lowercase());
			}
			convert_pending(session);
			actions.push(preedit_action(session));
			return (true, actions);
		}
		for c in text.chars() {
			session.pending.push(c.to_ascii_lowercase());
		}
		convert_pending(session);
		return (true, vec![preedit_action(session)]);
	}
	(false, vec![])
}

fn main() -> io::Result<()> {
	let stdin = io::stdin();
	let stdout = io::stdout();
	let mut reader = stdin.lock();
	let mut writer = stdout.lock();
	let mut session_table: HashMap<String, Session> = HashMap::new();

	while let Some(msg) = read_frame(&mut reader)? {
		let msg_type = msg.get("type").and_then(|v| v.as_str()).unwrap_or("");
		match msg_type {
			"hello" => {
				write_frame(&mut writer, &json!({
					"type": "hello_ack",
					"protocol": 1,
					"name": "rumi-ime-core",
					"version": env!("CARGO_PKG_VERSION"),
				}))?;
			}
			"key" => {
				let id = msg.get("id").cloned().unwrap_or(json!(0));
				let session_id = msg.get("session").and_then(|v| v.as_str()).unwrap_or("default").to_string();
				let state = msg.get("state").and_then(|v| v.as_str()).unwrap_or("press");
				let session = session_table.entry(session_id).or_default();
				let (consumed, actions) = if state == "press" {
					handle_key(session, &msg)
				} else {
					(false, vec![])
				};
				write_frame(&mut writer, &json!({
					"type": "key_result",
					"id": id,
					"consumed": consumed,
					"actions": actions,
				}))?;
			}
			"candidate_select" => {
				let session_id = msg.get("session").and_then(|v| v.as_str()).unwrap_or("default").to_string();
				let index = msg.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
				let session = session_table.entry(session_id.clone()).or_default();
				let actions = if index < session.candidate_list.len() {
					session.candidate_selected = index;
					commit_session(session)
				} else {
					vec![]
				};
				write_frame(&mut writer, &json!({
					"type": "actions",
					"session": session_id,
					"actions": actions,
				}))?;
			}
			"candidate_page" => {
				let session_id = msg.get("session").and_then(|v| v.as_str()).unwrap_or("default").to_string();
				let session = session_table.entry(session_id.clone()).or_default();
				let actions = if session.candidate_list.is_empty() == false {
					session.candidate_selected =
						(session.candidate_selected + 1) % session.candidate_list.len();
					vec![preedit_action(session), candidate_action(session)]
				} else {
					vec![]
				};
				write_frame(&mut writer, &json!({
					"type": "actions",
					"session": session_id,
					"actions": actions,
				}))?;
			}
			"reset" | "deactivate" | "focus_out" => {
				if let Some(session_id) = msg.get("session").and_then(|v| v.as_str()) {
					session_table.remove(session_id);
				}
			}
			"shutdown" => break,
			_ => {}
		}
	}
	Ok(())
}

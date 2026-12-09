use std::collections::HashMap;
use std::io::{self, Read, Write};

use serde_json::{json, Value};

//X11 keysyms used by the protocol
const KEYSYM_BACKSPACE: u64 = 0xff08;
const KEYSYM_RETURN: u64 = 0xff0d;
const KEYSYM_ESCAPE: u64 = 0xff1b;

#[derive(Default)]
struct Session {
	preedit: String,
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

fn preedit_action(session: &Session) -> Value {
	json!({
		"type": "set_preedit",
		"text": session.preedit,
		"cursor": session.preedit.chars().count(),
	})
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

	if keysym == KEYSYM_RETURN {
		if session.preedit.is_empty() {
			return (false, vec![]);
		}
		let committed = std::mem::take(&mut session.preedit);
		return (true, vec![json!({"type": "commit", "text": committed})]);
	}
	if keysym == KEYSYM_BACKSPACE {
		if session.preedit.is_empty() {
			return (false, vec![]);
		}
		session.preedit.pop();
		return (true, vec![preedit_action(session)]);
	}
	if keysym == KEYSYM_ESCAPE {
		if session.preedit.is_empty() {
			return (false, vec![]);
		}
		session.preedit.clear();
		return (true, vec![json!({"type": "clear"})]);
	}
	//plain text input (romaji letters etc.); shortcuts pass through
	if has_ctrl_alt == false && text.is_empty() == false {
		session.preedit.push_str(text);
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

use std::collections::HashMap;
use std::io::{Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

const KEY_TIMEOUT_MS: u64 = 100;
const FRAME_MAX: usize = 16 * 1024 * 1024;

//core子プロセスとのstdio通信。読み取りは専用スレッドがフレームを
//チャネルへ流し、呼び出し側はid一致の応答を100msだけ待つ。
pub struct CoreClient {
	child: Option<Child>,
	stdin: Option<ChildStdin>,
	rx: Option<Receiver<Value>>,
	next_id: u64,
	stash_table: HashMap<String, Vec<Value>>,
}

fn read_frame(reader: &mut impl Read) -> Option<Value> {
	let mut len_buf = [0u8; 4];
	reader.read_exact(&mut len_buf).ok()?;
	let len = u32::from_be_bytes(len_buf) as usize;
	if len > FRAME_MAX {
		return None;
	}
	let mut buf = vec![0u8; len];
	reader.read_exact(&mut buf).ok()?;
	serde_json::from_slice(&buf).ok()
}

fn reader_loop(mut stdout: std::process::ChildStdout, tx: Sender<Value>) {
	while let Some(frame) = read_frame(&mut stdout) {
		if tx.send(frame).is_err() {
			break;
		}
	}
}

impl CoreClient {
	pub fn new() -> Self {
		CoreClient {
			child: None,
			stdin: None,
			rx: None,
			next_id: 1,
			stash_table: HashMap::new(),
		}
	}

	fn core_command() -> String {
		std::env::var("RUMI_IME_CORE").unwrap_or_else(|_| "rumi-ime-core".to_string())
	}

	fn spawn(&mut self) -> bool {
		let mut child = match Command::new(Self::core_command())
			.stdin(Stdio::piped())
			.stdout(Stdio::piped())
			.stderr(Stdio::inherit())
			.spawn()
		{
			Ok(c) => c,
			Err(e) => {
				eprintln!("rumi-ime-ibus: core spawn failed: {}", e);
				return false;
			}
		};
		let stdin = child.stdin.take();
		let stdout = child.stdout.take();
		let (tx, rx) = std::sync::mpsc::channel::<Value>();
		if let Some(out) = stdout {
			std::thread::spawn(move || reader_loop(out, tx));
		}
		self.child = Some(child);
		self.stdin = stdin;
		self.rx = Some(rx);
		self.write_frame(&json!({
			"type": "hello",
			"protocol": 1,
			"platform": "ibus",
			"wrapper": concat!("rumi-ime-ibus ", env!("CARGO_PKG_VERSION")),
		}))
	}

	fn ensure_alive(&mut self) -> bool {
		let alive = match self.child.as_mut() {
			Some(child) => matches!(child.try_wait(), Ok(None)),
			None => false,
		};
		if alive {
			return true;
		}
		self.child = None;
		self.stdin = None;
		self.rx = None;
		self.spawn()
	}

	fn write_frame(&mut self, value: &Value) -> bool {
		let body = match serde_json::to_vec(value) {
			Ok(b) => b,
			Err(_) => return false,
		};
		let stdin = match self.stdin.as_mut() {
			Some(s) => s,
			None => return false,
		};
		if stdin.write_all(&(body.len() as u32).to_be_bytes()).is_err() {
			return false;
		}
		if stdin.write_all(&body).is_err() {
			return false;
		}
		stdin.flush().is_ok()
	}

	fn stash_frame(&mut self, frame: &Value, fallback_session: &str) {
		let frame_type = frame.get("type").and_then(|v| v.as_str()).unwrap_or("");
		if frame_type == "actions" {
			let session = frame.get("session").and_then(|v| v.as_str()).unwrap_or(fallback_session);
			if let Some(action_list) = frame.get("actions").and_then(|v| v.as_array()) {
				self.stash_table.entry(session.to_string()).or_default().extend(action_list.iter().cloned());
			}
		}
		if frame_type == "key_result" {
			//id 0 のkey_resultはcandidate_select等への応答。session欄が無いので
			//待っていたsessionのものとして扱う
			if let Some(action_list) = frame.get("actions").and_then(|v| v.as_array()) {
				self.stash_table.entry(fallback_session.to_string()).or_default().extend(action_list.iter().cloned());
			}
		}
	}

	//待っている応答が来るまでフレームを読む。関係ないフレームはstashへ。
	//matcherがtrueを返したフレームを返す。timeout/EOFでNone。
	fn wait_frame(&mut self, session: &str, matcher: impl Fn(&Value) -> bool) -> Option<Value> {
		let deadline = Instant::now() + Duration::from_millis(KEY_TIMEOUT_MS);
		loop {
			let remain = deadline.saturating_duration_since(Instant::now());
			if remain.is_zero() {
				return None;
			}
			let rx = self.rx.as_ref()?;
			match rx.recv_timeout(remain) {
				Ok(frame) => {
					if matcher(&frame) {
						return Some(frame);
					}
					self.stash_frame(&frame, session);
				}
				Err(RecvTimeoutError::Timeout) => return None,
				Err(RecvTimeoutError::Disconnected) => {
					self.child = None;
					self.stdin = None;
					self.rx = None;
					return None;
				}
			}
		}
	}

	pub fn drain_stash(&mut self, session: &str) -> Vec<Value> {
		//溜まっているフレームを非ブロッキングで回収してから返す
		let mut pending_list: Vec<Value> = Vec::new();
		if let Some(rx) = self.rx.as_ref() {
			while let Ok(frame) = rx.try_recv() {
				pending_list.push(frame);
			}
		}
		for frame in &pending_list {
			self.stash_frame(frame, session);
		}
		self.stash_table.remove(session).unwrap_or_default()
	}

	//キー1回分の同期往復。失敗(timeout/EOF/spawn失敗)はNone。
	pub fn call_key(
		&mut self,
		session: &str,
		keysym: u32,
		keycode: u32,
		text: &str,
		modifier_list: &[&str],
		is_press: bool,
	) -> Option<(bool, Vec<Value>)> {
		if self.ensure_alive() == false {
			return None;
		}
		let id = self.next_id;
		self.next_id += 1;
		let sent = self.write_frame(&json!({
			"type": "key",
			"id": id,
			"session": session,
			"keysym": keysym,
			"keycode": keycode,
			"text": text,
			"modifiers": modifier_list,
			"state": if is_press { "press" } else { "release" },
		}));
		if sent == false {
			return None;
		}
		let frame = self.wait_frame(session, |f| {
			f.get("type").and_then(|v| v.as_str()) == Some("key_result")
				&& f.get("id").and_then(|v| v.as_u64()) == Some(id)
		})?;
		let consumed = frame.get("consumed").and_then(|v| v.as_bool()).unwrap_or(false);
		let action_list = frame.get("actions").and_then(|v| v.as_array()).cloned().unwrap_or_default();
		Some((consumed, action_list))
	}

	//応答としてactionsが返る可能性のある通知(candidate_select等)。
	//100ms待って、来たaction一覧を返す。来なければ空。
	pub fn call_expect_actions(&mut self, session: &str, msg: Value) -> Vec<Value> {
		if self.ensure_alive() == false {
			return Vec::new();
		}
		if self.write_frame(&msg) == false {
			return Vec::new();
		}
		let frame = self.wait_frame(session, |f| {
			let t = f.get("type").and_then(|v| v.as_str()).unwrap_or("");
			if t == "actions" {
				return f.get("session").and_then(|v| v.as_str()) == Some(session);
			}
			if t == "key_result" {
				return f.get("id").and_then(|v| v.as_u64()) == Some(0);
			}
			false
		});
		match frame {
			Some(f) => f.get("actions").and_then(|v| v.as_array()).cloned().unwrap_or_default(),
			None => Vec::new(),
		}
	}

	//応答を待たない通知(focus/reset等)。
	pub fn send_simple(&mut self, msg: Value) {
		if self.ensure_alive() == false {
			return;
		}
		self.write_frame(&msg);
	}
}

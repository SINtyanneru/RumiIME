use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::globals::WRAPPER_NAME;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const KEY_TIMEOUT: Duration = Duration::from_millis(100);
const HELLO_TIMEOUT: Duration = Duration::from_millis(500);
const RESPAWN_BACKOFF: Duration = Duration::from_millis(1000);
const MAX_FRAME_LEN: usize = 16 * 1024 * 1024;

pub struct CoreClient {
	child: Option<Child>,
	writer: Option<ChildStdin>,
	receiver: Option<Receiver<Option<Value>>>,
	pending_action_list: Vec<Value>,
	last_spawn_fail: Option<Instant>,
}

impl Default for CoreClient {
	fn default() -> Self {
		Self {
			child: None,
			writer: None,
			receiver: None,
			pending_action_list: Vec::new(),
			last_spawn_fail: None,
		}
	}
}

fn core_exe_path() -> PathBuf {
	if let Ok(path) = std::env::var("RUMI_IME_CORE") {
		if path.is_empty() == false {
			return PathBuf::from(path);
		}
	}
	if let Some(dll_path) = crate::globals::dll_path() {
		let mut path = PathBuf::from(dll_path);
		path.set_file_name("rumi-ime-core.exe");
		if path.exists() {
			return path;
		}
	}
	PathBuf::from("rumi-ime-core.exe")
}

fn read_frame(reader: &mut impl Read) -> Option<Value> {
	let mut len_buf = [0u8; 4];
	reader.read_exact(&mut len_buf).ok()?;
	let len = u32::from_be_bytes(len_buf) as usize;
	if len > MAX_FRAME_LEN {
		return None;
	}
	let mut buf = vec![0u8; len];
	reader.read_exact(&mut buf).ok()?;
	serde_json::from_slice(&buf).ok()
}

fn write_frame(writer: &mut impl Write, value: &Value) -> bool {
	let body = match serde_json::to_vec(value) {
		Ok(body) => body,
		Err(_) => return false,
	};
	if writer.write_all(&(body.len() as u32).to_be_bytes()).is_err() {
		return false;
	}
	if writer.write_all(&body).is_err() {
		return false;
	}
	writer.flush().is_ok()
}

impl CoreClient {
	fn is_alive(&mut self) -> bool {
		match self.child.as_mut() {
			Some(child) => match child.try_wait() {
				Ok(None) => true,
				_ => false,
			},
			None => false,
		}
	}

	fn mark_dead(&mut self) {
		if let Some(mut child) = self.child.take() {
			let _ = child.kill();
			let _ = child.wait();
		}
		self.writer = None;
		self.receiver = None;
		self.last_spawn_fail = Some(Instant::now());
	}

	pub fn ensure_started(&mut self) -> bool {
		if self.is_alive() {
			return true;
		}
		self.mark_dead();
		if let Some(fail_at) = self.last_spawn_fail {
			if fail_at.elapsed() < RESPAWN_BACKOFF {
				return false;
			}
		}
		let mut child = match Command::new(core_exe_path())
			.stdin(Stdio::piped())
			.stdout(Stdio::piped())
			.stderr(Stdio::null())
			.creation_flags(CREATE_NO_WINDOW)
			.spawn()
		{
			Ok(child) => child,
			Err(_) => {
				self.last_spawn_fail = Some(Instant::now());
				return false;
			}
		};
		let mut writer = match child.stdin.take() {
			Some(writer) => writer,
			None => {
				self.last_spawn_fail = Some(Instant::now());
				return false;
			}
		};
		let mut reader = match child.stdout.take() {
			Some(reader) => reader,
			None => {
				self.last_spawn_fail = Some(Instant::now());
				return false;
			}
		};
		let (sender, receiver) = channel::<Option<Value>>();
		thread::spawn(move || loop {
			match read_frame(&mut reader) {
				Some(value) => {
					if sender.send(Some(value)).is_err() {
						break;
					}
				}
				None => {
					let _ = sender.send(None);
					break;
				}
			}
		});
		let hello = json!({
			"type": "hello",
			"protocol": 1,
			"platform": "windows",
			"wrapper": WRAPPER_NAME,
		});
		if write_frame(&mut writer, &hello) == false {
			self.child = Some(child);
			self.mark_dead();
			return false;
		}
		self.child = Some(child);
		self.writer = Some(writer);
		self.receiver = Some(receiver);
		//wait for hello_ack and check the protocol version
		let deadline = Instant::now() + HELLO_TIMEOUT;
		loop {
			let remaining = deadline.saturating_duration_since(Instant::now());
			if remaining.is_zero() {
				self.mark_dead();
				return false;
			}
			match self.recv_value(remaining) {
				Recv::Value(value) => {
					if value.get("type").and_then(|v| v.as_str()) == Some("hello_ack") {
						let protocol = value.get("protocol").and_then(|v| v.as_u64()).unwrap_or(0);
						if protocol == 1 {
							self.last_spawn_fail = None;
							return true;
						}
						self.mark_dead();
						return false;
					}
					self.collect_action_list(&value);
				}
				Recv::Timeout => {
					self.mark_dead();
					return false;
				}
				Recv::Dead => return false,
			}
		}
	}

	fn recv_value(&mut self, timeout: Duration) -> Recv {
		let receiver = match self.receiver.as_ref() {
			Some(receiver) => receiver,
			None => return Recv::Dead,
		};
		match receiver.recv_timeout(timeout) {
			Ok(Some(value)) => Recv::Value(value),
			Ok(None) => {
				self.mark_dead();
				Recv::Dead
			}
			Err(RecvTimeoutError::Timeout) => Recv::Timeout,
			Err(RecvTimeoutError::Disconnected) => {
				self.mark_dead();
				Recv::Dead
			}
		}
	}

	fn collect_action_list(&mut self, value: &Value) {
		match value.get("type").and_then(|v| v.as_str()) {
			Some("actions") => {
				if let Some(action_list) = value.get("actions").and_then(|v| v.as_array()) {
					self.pending_action_list.extend(action_list.iter().cloned());
				}
			}
			Some("key_result") => {
				if let Some(action_list) = value.get("actions").and_then(|v| v.as_array()) {
					self.pending_action_list.extend(action_list.iter().cloned());
				}
			}
			_ => {}
		}
	}

	pub fn take_pending_action_list(&mut self) -> Vec<Value> {
		std::mem::take(&mut self.pending_action_list)
	}

	pub fn send_simple(&mut self, value: &Value) {
		if self.ensure_started() == false {
			return;
		}
		let ok = match self.writer.as_mut() {
			Some(writer) => write_frame(writer, value),
			None => false,
		};
		if ok == false {
			self.mark_dead();
		}
	}

	//sends a key event and waits for its key_result; None means pass-through
	pub fn request_key(&mut self, value: &Value, id: u64) -> Option<(bool, Vec<Value>)> {
		if self.ensure_started() == false {
			return None;
		}
		let ok = match self.writer.as_mut() {
			Some(writer) => write_frame(writer, value),
			None => false,
		};
		if ok == false {
			self.mark_dead();
			return None;
		}
		let deadline = Instant::now() + KEY_TIMEOUT;
		loop {
			let remaining = deadline.saturating_duration_since(Instant::now());
			if remaining.is_zero() {
				return None;
			}
			match self.recv_value(remaining) {
				Recv::Value(msg) => {
					let msg_type = msg.get("type").and_then(|v| v.as_str()).unwrap_or("");
					if msg_type == "key_result" {
						let msg_id = msg.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
						if msg_id == id {
							let consumed = msg.get("consumed").and_then(|v| v.as_bool()).unwrap_or(false);
							let mut action_list = self.take_pending_action_list();
							if let Some(list) = msg.get("actions").and_then(|v| v.as_array()) {
								action_list.extend(list.iter().cloned());
							}
							return Some((consumed, action_list));
						}
					}
					self.collect_action_list(&msg);
				}
				Recv::Timeout => return None,
				Recv::Dead => return None,
			}
		}
	}

	//sends candidate_select and collects the action list the core replies with
	pub fn request_candidate_select(&mut self, session_id: &str, index: usize) -> Vec<Value> {
		let value = json!({
			"type": "candidate_select",
			"session": session_id,
			"index": index,
		});
		if self.ensure_started() == false {
			return Vec::new();
		}
		let ok = match self.writer.as_mut() {
			Some(writer) => write_frame(writer, &value),
			None => false,
		};
		if ok == false {
			self.mark_dead();
			return Vec::new();
		}
		let deadline = Instant::now() + KEY_TIMEOUT;
		loop {
			let remaining = deadline.saturating_duration_since(Instant::now());
			if remaining.is_zero() {
				return self.take_pending_action_list();
			}
			match self.recv_value(remaining) {
				Recv::Value(msg) => {
					self.collect_action_list(&msg);
					if self.pending_action_list.is_empty() == false {
						return self.take_pending_action_list();
					}
				}
				Recv::Timeout => return self.take_pending_action_list(),
				Recv::Dead => return Vec::new(),
			}
		}
	}

	pub fn shutdown(&mut self) {
		if self.child.is_some() {
			if let Some(writer) = self.writer.as_mut() {
				let _ = write_frame(writer, &json!({ "type": "shutdown" }));
			}
		}
		self.mark_dead();
		self.last_spawn_fail = None;
	}
}

enum Recv {
	Value(Value),
	Timeout,
	Dead,
}

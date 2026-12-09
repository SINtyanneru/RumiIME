use std::sync::{Arc, Mutex};

use serde_json::{json, Value as JsonValue};
use zbus::zvariant::{OwnedObjectPath, Value};
use zbus::object_server::SignalEmitter;
use zbus::{interface, ObjectServer};

use crate::core_client::CoreClient;
use crate::ibus_text;

//IBusModifierType
const IBUS_SHIFT_MASK: u32 = 1 << 0;
const IBUS_CONTROL_MASK: u32 = 1 << 2;
const IBUS_MOD1_MASK: u32 = 1 << 3;
const IBUS_MOD4_MASK: u32 = 1 << 6;
const IBUS_RELEASE_MASK: u32 = 1 << 30;

pub struct Engine {
	session: String,
	core: Arc<Mutex<CoreClient>>,
	preedit_visible: Mutex<bool>,
	lookup_visible: Mutex<bool>,
	caps: Mutex<u32>,
}

impl Engine {
	pub fn new(session: String, core: Arc<Mutex<CoreClient>>) -> Self {
		Engine {
			session,
			core,
			preedit_visible: Mutex::new(false),
			lookup_visible: Mutex::new(false),
			caps: Mutex::new(0),
		}
	}

	fn send_simple(&self, msg: JsonValue) {
		let core = self.core.clone();
		//通知系は応答を待たないので、詰まらないよう別スレッドで送る
		std::thread::spawn(move || {
			if let Ok(mut guard) = core.lock() {
				guard.send_simple(msg);
			}
		});
	}

	async fn hide_preedit(&self, emitter: &SignalEmitter<'_>) {
		let was_visible = {
			let mut flag = self.preedit_visible.lock().unwrap();
			let was = *flag;
			*flag = false;
			was
		};
		let _ = Self::update_preedit_text(emitter, ibus_text::make_text(""), 0, false).await;
		if was_visible {
			let _ = Self::hide_preedit_text(emitter).await;
		}
	}

	async fn hide_lookup(&self, emitter: &SignalEmitter<'_>) {
		let was_visible = {
			let mut flag = self.lookup_visible.lock().unwrap();
			let was = *flag;
			*flag = false;
			was
		};
		if was_visible {
			let _ = Self::hide_lookup_table(emitter).await;
		}
	}

	async fn apply_action_list(&self, emitter: &SignalEmitter<'_>, action_list: &[JsonValue]) {
		for action in action_list {
			let action_type = action.get("type").and_then(|v| v.as_str()).unwrap_or("");
			match action_type {
				"set_preedit" => {
					let text = action.get("text").and_then(|v| v.as_str()).unwrap_or("");
					let cursor = action.get("cursor").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
					if text.is_empty() {
						self.hide_preedit(emitter).await;
					} else {
						{
							let mut flag = self.preedit_visible.lock().unwrap();
							*flag = true;
						}
						let _ = Self::update_preedit_text(emitter, ibus_text::make_preedit_text(text), cursor, true).await;
						let _ = Self::show_preedit_text(emitter).await;
					}
				}
				"commit" => {
					let text = action.get("text").and_then(|v| v.as_str()).unwrap_or("");
					if text.is_empty() == false {
						let _ = Self::commit_text(emitter, ibus_text::make_text(text)).await;
					}
					self.hide_preedit(emitter).await;
					self.hide_lookup(emitter).await;
				}
				"set_candidates" => {
					let candidate_list: Vec<String> = action
						.get("list")
						.and_then(|v| v.as_array())
						.map(|a| a.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
						.unwrap_or_default();
					if candidate_list.is_empty() {
						self.hide_lookup(emitter).await;
					} else {
						let selected = action.get("selected").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
						let page_size = action.get("page_size").and_then(|v| v.as_u64()).unwrap_or(9) as u32;
						{
							let mut flag = self.lookup_visible.lock().unwrap();
							*flag = true;
						}
						let table = ibus_text::make_lookup_table(&candidate_list, selected, page_size);
						let _ = Self::update_lookup_table(emitter, table, true).await;
						let _ = Self::show_lookup_table(emitter).await;
					}
				}
				"clear" => {
					self.hide_preedit(emitter).await;
					self.hide_lookup(emitter).await;
				}
				_ => {}
			}
		}
	}

	//coreへ通知してaction応答を待つ系(PageUp/Down、CandidateClicked)
	async fn call_expect_actions(&self, emitter: &SignalEmitter<'_>, msg: JsonValue) {
		let session = self.session.clone();
		let core = self.core.clone();
		let result = tokio::task::spawn_blocking(move || {
			let mut guard = core.lock().unwrap();
			let mut all_action_list = guard.drain_stash(&session);
			let action_list = guard.call_expect_actions(&session, msg);
			all_action_list.extend(action_list);
			all_action_list
		})
		.await;
		if let Ok(action_list) = result {
			self.apply_action_list(emitter, &action_list).await;
		}
	}
}

fn modifier_list_of(state: u32) -> Vec<&'static str> {
	let mut modifier_list: Vec<&'static str> = Vec::new();
	if state & IBUS_SHIFT_MASK > 0 {
		modifier_list.push("shift");
	}
	if state & IBUS_CONTROL_MASK > 0 {
		modifier_list.push("ctrl");
	}
	if state & IBUS_MOD1_MASK > 0 {
		modifier_list.push("alt");
	}
	if state & IBUS_MOD4_MASK > 0 {
		modifier_list.push("super");
	}
	modifier_list
}

//X11 keysymから、そのキーが単独で出す文字を取り出す(ローマ字入力用)
fn keysym_to_text(keyval: u32) -> String {
	if keyval >= 0x0100_0000 && keyval < 0x0200_0000 {
		//unicode keysym
		if let Some(c) = char::from_u32(keyval & 0x00ff_ffff) {
			return c.to_string();
		}
		return String::new();
	}
	if (0x20..=0x7e).contains(&keyval) || (0xa0..=0xff).contains(&keyval) {
		if let Some(c) = char::from_u32(keyval) {
			return c.to_string();
		}
		return String::new();
	}
	if (0x04a1..=0x04df).contains(&keyval) {
		//半角カナkeysym -> U+FF61..
		if let Some(c) = char::from_u32(keyval + 0xfb60) {
			return c.to_string();
		}
		return String::new();
	}
	String::new()
}

#[interface(name = "org.freedesktop.IBus.Engine")]
impl Engine {
	async fn process_key_event(
		&self,
		keyval: u32,
		keycode: u32,
		state: u32,
		#[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
	) -> bool {
		let is_press = (state & IBUS_RELEASE_MASK) == 0;
		let text = keysym_to_text(keyval);
		let modifier_list = modifier_list_of(state);
		let session = self.session.clone();
		let core = self.core.clone();
		//coreとの同期往復はブロッキングなのでspawn_blockingへ逃がす
		let result = tokio::task::spawn_blocking(move || {
			let mut guard = core.lock().unwrap();
			let mut all_action_list = guard.drain_stash(&session);
			let consumed = match guard.call_key(&session, keyval, keycode, &text, &modifier_list, is_press) {
				Some((consumed, action_list)) => {
					all_action_list.extend(action_list);
					consumed
				}
				//timeout/EOFは素通し
				None => false,
			};
			(consumed, all_action_list)
		})
		.await;
		match result {
			Ok((consumed, action_list)) => {
				self.apply_action_list(&emitter, &action_list).await;
				consumed
			}
			Err(_) => false,
		}
	}

	async fn set_cursor_location(&self, _x: i32, _y: i32, _w: i32, _h: i32) {}

	async fn set_cursor_location_relative(&self, _x: i32, _y: i32, _w: i32, _h: i32) {}

	async fn focus_in(&self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
		self.send_simple(json!({"type": "focus_in", "session": self.session}));
		let _ = Self::register_properties(&emitter, ibus_text::make_empty_prop_list()).await;
	}

	async fn focus_out(&self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
		self.send_simple(json!({"type": "focus_out", "session": self.session}));
		self.hide_preedit(&emitter).await;
		self.hide_lookup(&emitter).await;
	}

	async fn reset(&self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
		self.send_simple(json!({"type": "reset", "session": self.session}));
		self.hide_preedit(&emitter).await;
		self.hide_lookup(&emitter).await;
	}

	async fn enable(&self) {
		self.send_simple(json!({"type": "activate", "session": self.session}));
	}

	async fn disable(&self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
		self.send_simple(json!({"type": "deactivate", "session": self.session}));
		self.hide_preedit(&emitter).await;
		self.hide_lookup(&emitter).await;
	}

	async fn page_up(&self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
		self.call_expect_actions(&emitter, json!({"type": "candidate_page", "session": self.session, "direction": "prev"})).await;
	}

	async fn page_down(&self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
		self.call_expect_actions(&emitter, json!({"type": "candidate_page", "session": self.session, "direction": "next"})).await;
	}

	async fn cursor_up(&self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
		self.call_expect_actions(&emitter, json!({"type": "candidate_page", "session": self.session, "direction": "prev"})).await;
	}

	async fn cursor_down(&self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
		self.call_expect_actions(&emitter, json!({"type": "candidate_page", "session": self.session, "direction": "next"})).await;
	}

	async fn candidate_clicked(&self, index: u32, _button: u32, _state: u32, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
		self.call_expect_actions(&emitter, json!({"type": "candidate_select", "session": self.session, "index": index})).await;
	}

	async fn property_activate(&self, _prop_name: &str, _prop_state: u32) {}

	async fn property_show(&self, _prop_name: &str) {}

	async fn property_hide(&self, _prop_name: &str) {}

	async fn set_capabilities(&self, caps: u32) {
		let mut guard = self.caps.lock().unwrap();
		*guard = caps;
	}

	async fn set_surrounding_text(&self, text: Value<'_>, cursor_pos: u32, anchor_pos: u32) {
		if let Some(s) = ibus_text::extract_text(&text) {
			self.send_simple(json!({
				"type": "surrounding",
				"session": self.session,
				"text": s,
				"cursor": cursor_pos,
				"anchor": anchor_pos,
			}));
		}
	}

	async fn set_content_type(&self, _purpose: u32, _hints: u32) {}

	#[zbus(signal)]
	async fn commit_text(emitter: &SignalEmitter<'_>, text: Value<'_>) -> zbus::Result<()>;

	#[zbus(signal)]
	async fn forward_key_event(emitter: &SignalEmitter<'_>, keyval: u32, keycode: u32, state: u32) -> zbus::Result<()>;

	#[zbus(signal)]
	async fn delete_surrounding_text(emitter: &SignalEmitter<'_>, offset: i32, nchars: u32) -> zbus::Result<()>;

	#[zbus(signal)]
	async fn update_preedit_text(emitter: &SignalEmitter<'_>, text: Value<'_>, cursor_pos: u32, visible: bool) -> zbus::Result<()>;

	#[zbus(signal)]
	async fn show_preedit_text(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

	#[zbus(signal)]
	async fn hide_preedit_text(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

	#[zbus(signal)]
	async fn update_lookup_table(emitter: &SignalEmitter<'_>, table: Value<'_>, visible: bool) -> zbus::Result<()>;

	#[zbus(signal)]
	async fn show_lookup_table(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

	#[zbus(signal)]
	async fn hide_lookup_table(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

	#[zbus(signal)]
	async fn register_properties(emitter: &SignalEmitter<'_>, prop_list: Value<'_>) -> zbus::Result<()>;

	#[zbus(signal)]
	async fn update_property(emitter: &SignalEmitter<'_>, prop: Value<'_>) -> zbus::Result<()>;
}

//org.freedesktop.IBus.Serviceは別structで同じパスに登録する
//(zbusは1つの型に複数interfaceを付けられない)
pub struct EngineService {
	session: String,
	path: OwnedObjectPath,
	core: Arc<Mutex<CoreClient>>,
}

impl EngineService {
	pub fn new(session: String, path: OwnedObjectPath, core: Arc<Mutex<CoreClient>>) -> Self {
		EngineService { session, path, core }
	}
}

#[interface(name = "org.freedesktop.IBus.Service")]
impl EngineService {
	async fn destroy(&self, #[zbus(object_server)] server: &ObjectServer) {
		let core = self.core.clone();
		let session = self.session.clone();
		std::thread::spawn(move || {
			if let Ok(mut guard) = core.lock() {
				guard.send_simple(json!({"type": "reset", "session": session}));
			}
		});
		let _ = server.remove::<Engine, _>(&self.path).await;
		let _ = server.remove::<EngineService, _>(&self.path).await;
	}
}

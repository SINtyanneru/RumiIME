use std::cell::RefCell;
use std::mem::ManuallyDrop;
use std::rc::Rc;

use serde_json::{json, Value};
use windows::core::{implement, AsImpl, Interface, Result, BSTR, GUID, VARIANT};
use windows::Win32::Foundation::{BOOL, E_FAIL, LPARAM, RECT, WPARAM};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::TextServices::{
	CLSID_TF_CategoryMgr, ITfCandidateListUIElement, ITfCandidateListUIElement_Impl, ITfCategoryMgr,
	ITfComposition, ITfCompositionSink, ITfCompositionSink_Impl, ITfContext, ITfContextComposition,
	ITfDisplayAttributeProvider, ITfDisplayAttributeProvider_Impl, ITfDocumentMgr,
	INSERT_TEXT_AT_SELECTION_FLAGS, ITfInsertAtSelection,
	ITfKeyEventSink, ITfKeyEventSink_Impl, ITfKeystrokeMgr, ITfTextInputProcessor,
	ITfTextInputProcessor_Impl, ITfThreadMgr, ITfUIElement, ITfUIElementMgr, ITfUIElement_Impl,
	GUID_PROP_ATTRIBUTE, TF_AE_NONE, TF_ANCHOR_END, TF_ANCHOR_START, TF_CLUIE_COUNT,
	TF_CLUIE_PAGEINDEX, TF_CLUIE_SELECTION, TF_CLUIE_STRING, TF_IAS_QUERYONLY, TF_SELECTION,
	TF_SELECTIONSTYLE, TF_ST_CORRECTION,
};

use crate::candidate_window::CandidateWindow;
use crate::core_client::CoreClient;
use crate::display_attribute::{DisplayAttributeInfo, EnumDisplayAttributeInfo};
use crate::edit_session::edit_session;
use crate::globals::{
	dll_add_ref, dll_release, next_session_id, to_wide_unpadded, GUID_CANDIDATE_UI,
	GUID_DISPLAY_ATTRIBUTE,
};
use crate::key_map;

struct PendingKey {
	vk: u32,
	lparam: isize,
	consumed: bool,
	action_list: Vec<Value>,
}

struct State {
	tid: u32,
	thread_mgr: Option<ITfThreadMgr>,
	context: Option<ITfContext>,
	composition: Option<ITfComposition>,
	preedit_text: String,
	candidate_list: Vec<String>,
	candidate_selected: usize,
	candidate_page_size: usize,
	candidate_ui_id: Option<u32>,
	candidate_shown: bool,
	candidate_window: CandidateWindow,
	display_atom: u32,
	core: CoreClient,
	session_id: String,
	next_key_id: u64,
	pending_key: Option<PendingKey>,
	this: Option<ITfTextInputProcessor>,
	active: bool,
}

impl Default for State {
	fn default() -> Self {
		Self {
			tid: 0,
			thread_mgr: None,
			context: None,
			composition: None,
			preedit_text: String::new(),
			candidate_list: Vec::new(),
			candidate_selected: 0,
			candidate_page_size: 9,
			candidate_ui_id: None,
			candidate_shown: false,
			candidate_window: CandidateWindow::default(),
			display_atom: 0,
			core: CoreClient::default(),
			session_id: String::new(),
			next_key_id: 0,
			pending_key: None,
			this: None,
			active: false,
		}
	}
}

#[implement(
	ITfTextInputProcessor,
	ITfKeyEventSink,
	ITfCompositionSink,
	ITfDisplayAttributeProvider,
	ITfUIElement,
	ITfCandidateListUIElement
)]
pub struct TextService {
	state: RefCell<State>,
}

impl TextService {
	pub fn create() -> Result<ITfTextInputProcessor> {
		let service = TextService {
			state: RefCell::new(State::default()),
		};
		let tip: ITfTextInputProcessor = service.into();
		let service_impl = unsafe { tip.as_impl() };
		service_impl.state.borrow_mut().this = Some(tip.clone());
		Ok(tip)
	}

	fn this_as<I: Interface>(&self) -> Result<I> {
		let state = self.state.borrow();
		match state.this.as_ref() {
			Some(tip) => tip.cast::<I>(),
			None => Err(E_FAIL.into()),
		}
	}

	fn context(&self) -> Result<ITfContext> {
		let state = self.state.borrow();
		match state.context.as_ref() {
			Some(context) => Ok(context.clone()),
			None => Err(E_FAIL.into()),
		}
	}

	fn send_session_message(&self, msg_type: &str) {
		let mut state = self.state.borrow_mut();
		let session_id = state.session_id.clone();
		state.core.send_simple(&json!({
			"type": msg_type,
			"session": session_id,
		}));
	}

	//asks the core about one key press; returns consumed flag and action list
	fn query_key(&self, wparam: WPARAM, lparam: LPARAM) -> (bool, Vec<Value>) {
		//candidate selection by number key while the list is visible
		{
			let state = self.state.borrow();
			if state.candidate_list.is_empty() == false {
				if let Some(digit) = key_map::candidate_digit(wparam) {
					let page_start = (state.candidate_selected / state.candidate_page_size.max(1))
						* state.candidate_page_size.max(1);
					let index = page_start + digit;
					if index < state.candidate_list.len() {
						drop(state);
						let action_list = {
							let mut state = self.state.borrow_mut();
							let session_id = state.session_id.clone();
							state.core.request_candidate_select(&session_id, index)
						};
						return (true, action_list);
					}
				}
			}
		}
		let info = key_map::translate(wparam, lparam);
		let mut state = self.state.borrow_mut();
		state.next_key_id += 1;
		let id = state.next_key_id;
		let session_id = state.session_id.clone();
		let msg = json!({
			"type": "key",
			"id": id,
			"session": session_id,
			"keysym": info.keysym,
			"keycode": info.keycode,
			"text": info.text,
			"modifiers": info.modifier_list,
			"state": "press",
		});
		match state.core.request_key(&msg, id) {
			Some(result) => result,
			None => (false, Vec::new()),
		}
	}

	fn send_key_release(&self, wparam: WPARAM, lparam: LPARAM) {
		let info = key_map::translate(wparam, lparam);
		let mut state = self.state.borrow_mut();
		state.next_key_id += 1;
		let id = state.next_key_id;
		let session_id = state.session_id.clone();
		let msg = json!({
			"type": "key",
			"id": id,
			"session": session_id,
			"keysym": info.keysym,
			"keycode": info.keycode,
			"text": info.text,
			"modifiers": info.modifier_list,
			"state": "release",
		});
		//the reply is not needed for pass-through, but actions still apply
		if let Some((_, action_list)) = state.core.request_key(&msg, id) {
			drop(state);
			self.apply_action_list(action_list);
		}
	}

	pub fn select_candidate(&self, index: usize) {
		let action_list = {
			let mut state = self.state.borrow_mut();
			let session_id = state.session_id.clone();
			state.core.request_candidate_select(&session_id, index)
		};
		self.apply_action_list(action_list);
	}

	fn apply_action_list(&self, action_list: Vec<Value>) {
		for action in action_list.iter() {
			let action_type = action.get("type").and_then(|v| v.as_str()).unwrap_or("");
			match action_type {
				"set_preedit" => {
					let text = action.get("text").and_then(|v| v.as_str()).unwrap_or("").to_string();
					let cursor = action.get("cursor").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
					let _ = self.set_preedit(&text, cursor);
				}
				"commit" => {
					let text = action.get("text").and_then(|v| v.as_str()).unwrap_or("").to_string();
					let _ = self.commit_text(&text);
				}
				"set_candidates" => {
					let list: Vec<String> = action
						.get("list")
						.and_then(|v| v.as_array())
						.map(|a| a.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
						.unwrap_or_default();
					let selected = action.get("selected").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
					let page_size = action.get("page_size").and_then(|v| v.as_u64()).unwrap_or(9) as usize;
					let _ = self.set_candidate_list(list, selected, page_size);
				}
				"clear" => {
					let _ = self.clear_composition();
				}
				_ => {}
			}
		}
	}

	fn ensure_composition(&self) -> Result<()> {
		{
			let state = self.state.borrow();
			if state.composition.is_some() {
				return Ok(());
			}
		}
		let context = self.context()?;
		let tid = self.state.borrow().tid;
		let sink = self.this_as::<ITfCompositionSink>()?;
		let context_for_edit = context.clone();
		let composition = edit_session::<ITfComposition>(
			tid,
			&context,
			Rc::new(move |cookie| unsafe {
				let insert = context_for_edit.cast::<ITfInsertAtSelection>()?;
				let range = insert.InsertTextAtSelection(cookie, TF_IAS_QUERYONLY, &[])?;
				let context_composition = context_for_edit.cast::<ITfContextComposition>()?;
				context_composition.StartComposition(cookie, &range, &sink)
			}),
		)?;
		let mut state = self.state.borrow_mut();
		state.composition = composition;
		Ok(())
	}

	fn set_preedit(&self, text: &str, cursor: usize) -> Result<()> {
		if text.is_empty() {
			return self.clear_composition();
		}
		self.ensure_composition()?;
		let context = self.context()?;
		let (tid, composition, display_atom) = {
			let state = self.state.borrow();
			(state.tid, state.composition.clone(), state.display_atom)
		};
		let composition = match composition {
			Some(composition) => composition,
			None => return Err(E_FAIL.into()),
		};
		let wide = to_wide_unpadded(text);
		let utf16_offset: i32 = text.chars().take(cursor).map(|c| c.len_utf16() as i32).sum();
		let context_for_edit = context.clone();
		edit_session::<()>(
			tid,
			&context,
			Rc::new(move |cookie| unsafe {
				let range = composition.GetRange()?;
				range.SetText(cookie, TF_ST_CORRECTION, &wide)?;
				if display_atom != 0 {
					let prop = context_for_edit.GetProperty(&GUID_PROP_ATTRIBUTE)?;
					let pvar = VARIANT::from(display_atom as i32);
					prop.SetValue(cookie, &range, &pvar)?;
				}
				Ok(())
			}),
		)?;
		//selection is set in a second session so the range is final
		let composition = {
			let state = self.state.borrow();
			state.composition.clone()
		};
		if let Some(composition) = composition {
			let context_for_edit = context.clone();
			let service_range = composition.clone();
			edit_session::<()>(
				tid,
				&context,
				Rc::new(move |cookie| unsafe {
					let range = service_range.GetRange()?;
					let sel_range = range.Clone()?;
					sel_range.Collapse(cookie, TF_ANCHOR_START)?;
					if utf16_offset > 0 {
						let mut shifted: i32 = 0;
						sel_range.ShiftStart(cookie, utf16_offset, &mut shifted, std::ptr::null())?;
						sel_range.Collapse(cookie, TF_ANCHOR_START)?;
					}
					let selection = TF_SELECTION {
						range: ManuallyDrop::new(Some(sel_range)),
						style: TF_SELECTIONSTYLE {
							ase: TF_AE_NONE,
							fInterimChar: false.into(),
						},
					};
					context_for_edit.SetSelection(cookie, &[selection])
				}),
			)?;
		}
		let mut state = self.state.borrow_mut();
		state.preedit_text = text.to_string();
		Ok(())
	}

	fn commit_text(&self, text: &str) -> Result<()> {
		self.hide_candidate();
		let context = self.context()?;
		let (tid, composition) = {
			let state = self.state.borrow();
			(state.tid, state.composition.clone())
		};
		let wide = to_wide_unpadded(text);
		let context_for_edit = context.clone();
		edit_session::<()>(
			tid,
			&context,
			Rc::new(move |cookie| unsafe {
				match composition.as_ref() {
					Some(composition) => {
						let range = composition.GetRange()?;
						range.SetText(cookie, TF_ST_CORRECTION, &wide)?;
						let prop = context_for_edit.GetProperty(&GUID_PROP_ATTRIBUTE)?;
						prop.Clear(cookie, &range)?;
						range.Collapse(cookie, TF_ANCHOR_END)?;
						let selection = TF_SELECTION {
							range: ManuallyDrop::new(Some(range)),
							style: TF_SELECTIONSTYLE {
								ase: TF_AE_NONE,
								fInterimChar: false.into(),
							},
						};
						context_for_edit.SetSelection(cookie, &[selection])?;
						composition.EndComposition(cookie)
					}
					None => {
						let insert = context_for_edit.cast::<ITfInsertAtSelection>()?;
						let range = insert.InsertTextAtSelection(cookie, INSERT_TEXT_AT_SELECTION_FLAGS(0), &wide)?;
						range.Collapse(cookie, TF_ANCHOR_END)?;
						let selection = TF_SELECTION {
							range: ManuallyDrop::new(Some(range)),
							style: TF_SELECTIONSTYLE {
								ase: TF_AE_NONE,
								fInterimChar: false.into(),
							},
						};
						context_for_edit.SetSelection(cookie, &[selection])
					}
				}
			}),
		)?;
		let mut state = self.state.borrow_mut();
		state.composition = None;
		state.preedit_text.clear();
		Ok(())
	}

	fn clear_composition(&self) -> Result<()> {
		self.hide_candidate();
		let (tid, composition) = {
			let state = self.state.borrow();
			(state.tid, state.composition.clone())
		};
		if let Some(composition) = composition {
			let context = self.context()?;
			let context_for_edit = context.clone();
			edit_session::<()>(
				tid,
				&context,
				Rc::new(move |cookie| unsafe {
					let range = composition.GetRange()?;
					range.SetText(cookie, TF_ST_CORRECTION, &[])?;
					let prop = context_for_edit.GetProperty(&GUID_PROP_ATTRIBUTE)?;
					prop.Clear(cookie, &range)?;
					composition.EndComposition(cookie)
				}),
			)?;
		}
		let mut state = self.state.borrow_mut();
		state.composition = None;
		state.preedit_text.clear();
		Ok(())
	}

	fn caret_rect(&self) -> Option<RECT> {
		let context = self.context().ok()?;
		let (tid, composition) = {
			let state = self.state.borrow();
			(state.tid, state.composition.clone())
		};
		let composition = composition?;
		let context_for_edit = context.clone();
		let rect = edit_session::<RECT>(
			tid,
			&context,
			Rc::new(move |cookie| unsafe {
				let range = composition.GetRange()?;
				let view = context_for_edit.GetActiveView()?;
				let mut rect = RECT::default();
				let mut clipped = BOOL::default();
				view.GetTextExt(cookie, &range, &mut rect, &mut clipped)?;
				Ok(rect)
			}),
		)
		.ok()?;
		rect
	}

	fn set_candidate_list(&self, list: Vec<String>, selected: usize, page_size: usize) -> Result<()> {
		if list.is_empty() {
			self.hide_candidate();
			let mut state = self.state.borrow_mut();
			state.candidate_list.clear();
			state.candidate_selected = 0;
			return Ok(());
		}
		let selected = selected.min(list.len() - 1);
		let page_size = page_size.max(1);
		let (thread_mgr, ui_id) = {
			let state = self.state.borrow();
			(state.thread_mgr.clone(), state.candidate_ui_id)
		};
		let thread_mgr = match thread_mgr {
			Some(thread_mgr) => thread_mgr,
			None => return Err(E_FAIL.into()),
		};
		let ui_mgr = thread_mgr.cast::<ITfUIElementMgr>()?;
		let element = self.this_as::<ITfCandidateListUIElement>()?;
		let ui_id = match ui_id {
			Some(ui_id) => {
				unsafe { ui_mgr.UpdateUIElement(ui_id)? };
				ui_id
			}
			None => {
				let mut show = BOOL::from(true);
				let mut ui_id: u32 = 0;
				unsafe { ui_mgr.BeginUIElement(&element, &mut show, &mut ui_id)? };
				let mut state = self.state.borrow_mut();
				state.candidate_ui_id = Some(ui_id);
				state.candidate_shown = show.as_bool();
				ui_id
			}
		};
		let _ = ui_id;
		let anchor = self.caret_rect();
		let mut state = self.state.borrow_mut();
		state.candidate_list = list.clone();
		state.candidate_selected = selected;
		state.candidate_page_size = page_size;
		if state.candidate_shown {
			state.candidate_window.show(list, selected, page_size, anchor, element);
		} else {
			state.candidate_window.update(list, selected, page_size);
		}
		Ok(())
	}

	fn hide_candidate(&self) {
		let (thread_mgr, ui_id) = {
			let state = self.state.borrow();
			(state.thread_mgr.clone(), state.candidate_ui_id)
		};
		if let (Some(thread_mgr), Some(ui_id)) = (thread_mgr, ui_id) {
			if let Ok(ui_mgr) = thread_mgr.cast::<ITfUIElementMgr>() {
				unsafe {
					let _ = ui_mgr.EndUIElement(ui_id);
				}
			}
		}
		let mut state = self.state.borrow_mut();
		state.candidate_ui_id = None;
		state.candidate_shown = false;
		state.candidate_window.hide();
	}

	fn on_composition_terminated(&self) {
		{
			let mut state = self.state.borrow_mut();
			state.composition = None;
			state.preedit_text.clear();
		}
		self.hide_candidate();
		self.send_session_message("reset");
	}
}

impl ITfTextInputProcessor_Impl for TextService_Impl {
	fn Activate(&self, ptim: Option<&ITfThreadMgr>, tid: u32) -> Result<()> {
		dll_add_ref();
		let thread_mgr = match ptim {
			Some(thread_mgr) => thread_mgr.clone(),
			None => return Err(E_FAIL.into()),
		};
		let session_id = next_session_id(tid);
		{
			let mut state = self.state.borrow_mut();
			state.tid = tid;
			state.thread_mgr = Some(thread_mgr.clone());
			state.session_id = session_id;
			state.active = true;
		}
		//display attribute atom
		unsafe {
			if let Ok(category_mgr) =
				CoCreateInstance::<_, ITfCategoryMgr>(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)
			{
				if let Ok(atom) = category_mgr.RegisterGUID(&GUID_DISPLAY_ATTRIBUTE) {
					self.state.borrow_mut().display_atom = atom;
				}
			}
		}
		let key_sink = self.this_as::<ITfKeyEventSink>()?;
		unsafe {
			thread_mgr
				.cast::<ITfKeystrokeMgr>()?
				.AdviseKeyEventSink(tid, &key_sink, BOOL::from(true))?;
		}
		self.send_session_message("activate");
		Ok(())
	}

	fn Deactivate(&self) -> Result<()> {
		let (thread_mgr, tid) = {
			let state = self.state.borrow();
			(state.thread_mgr.clone(), state.tid)
		};
		let _ = self.clear_composition();
		if let Some(thread_mgr) = thread_mgr {
			unsafe {
				let _ = thread_mgr.cast::<ITfKeystrokeMgr>().map(|mgr| mgr.UnadviseKeyEventSink(tid));
			}
		}
		self.send_session_message("deactivate");
		{
			let mut state = self.state.borrow_mut();
			state.candidate_window.destroy();
			state.core.shutdown();
			state.thread_mgr = None;
			state.context = None;
			state.active = false;
		}
		dll_release();
		Ok(())
	}
}

impl ITfKeyEventSink_Impl for TextService_Impl {
	fn OnSetFocus(&self, fforeground: BOOL) -> Result<()> {
		if fforeground.as_bool() {
			self.send_session_message("focus_in");
		} else {
			self.send_session_message("focus_out");
		}
		Ok(())
	}

	fn OnTestKeyDown(&self, pic: Option<&ITfContext>, wparam: WPARAM, lparam: LPARAM) -> Result<BOOL> {
		if let Some(context) = pic {
			self.state.borrow_mut().context = Some(context.clone());
		}
		let (consumed, action_list) = self.query_key(wparam, lparam);
		let mut state = self.state.borrow_mut();
		state.pending_key = Some(PendingKey {
			vk: wparam.0 as u32,
			lparam: lparam.0,
			consumed,
			action_list,
		});
		Ok(BOOL::from(consumed))
	}

	fn OnKeyDown(&self, pic: Option<&ITfContext>, wparam: WPARAM, lparam: LPARAM) -> Result<BOOL> {
		if let Some(context) = pic {
			self.state.borrow_mut().context = Some(context.clone());
		}
		let pending = self.state.borrow_mut().pending_key.take();
		let (consumed, action_list) = match pending {
			Some(pending) if pending.vk == wparam.0 as u32 && pending.lparam == lparam.0 => {
				(pending.consumed, pending.action_list)
			}
			_ => self.query_key(wparam, lparam),
		};
		if consumed {
			self.apply_action_list(action_list);
		}
		Ok(BOOL::from(consumed))
	}

	fn OnTestKeyUp(&self, _pic: Option<&ITfContext>, _wparam: WPARAM, _lparam: LPARAM) -> Result<BOOL> {
		Ok(BOOL::from(true))
	}

	fn OnKeyUp(&self, pic: Option<&ITfContext>, wparam: WPARAM, lparam: LPARAM) -> Result<BOOL> {
		if let Some(context) = pic {
			self.state.borrow_mut().context = Some(context.clone());
		}
		self.send_key_release(wparam, lparam);
		Ok(BOOL::from(false))
	}

	fn OnPreservedKey(&self, _pic: Option<&ITfContext>, _rguid: *const GUID) -> Result<BOOL> {
		Ok(BOOL::from(false))
	}
}

impl ITfCompositionSink_Impl for TextService_Impl {
	fn OnCompositionTerminated(&self, _ecwrite: u32, _pcomposition: Option<&ITfComposition>) -> Result<()> {
		self.on_composition_terminated();
		Ok(())
	}
}

impl ITfDisplayAttributeProvider_Impl for TextService_Impl {
	fn EnumDisplayAttributeInfo(
		&self,
	) -> Result<windows::Win32::UI::TextServices::IEnumTfDisplayAttributeInfo> {
		Ok(EnumDisplayAttributeInfo::new().into())
	}

	fn GetDisplayAttributeInfo(
		&self,
		guid: *const GUID,
	) -> Result<windows::Win32::UI::TextServices::ITfDisplayAttributeInfo> {
		let guid = unsafe { *guid };
		if guid == GUID_DISPLAY_ATTRIBUTE {
			Ok(DisplayAttributeInfo::new().into())
		} else {
			Err(E_FAIL.into())
		}
	}
}

impl ITfUIElement_Impl for TextService_Impl {
	fn GetDescription(&self) -> Result<BSTR> {
		Ok(BSTR::from("Rumi IME candidate list"))
	}

	fn GetGUID(&self) -> Result<GUID> {
		Ok(GUID_CANDIDATE_UI)
	}

	fn Show(&self, bshow: BOOL) -> Result<()> {
		let mut state = self.state.borrow_mut();
		state.candidate_shown = bshow.as_bool();
		if bshow.as_bool() {
			let list = state.candidate_list.clone();
			let selected = state.candidate_selected;
			let page_size = state.candidate_page_size;
			drop(state);
			let anchor = self.caret_rect();
			let element = self.this_as::<ITfCandidateListUIElement>()?;
			let mut state = self.state.borrow_mut();
			state.candidate_window.show(list, selected, page_size, anchor, element);
		} else {
			state.candidate_window.hide();
		}
		Ok(())
	}

	fn IsShown(&self) -> Result<BOOL> {
		Ok(BOOL::from(self.state.borrow().candidate_shown))
	}
}

impl ITfCandidateListUIElement_Impl for TextService_Impl {
	fn GetUpdatedFlags(&self) -> Result<u32> {
		Ok(TF_CLUIE_COUNT | TF_CLUIE_SELECTION | TF_CLUIE_STRING | TF_CLUIE_PAGEINDEX)
	}

	fn GetDocumentMgr(&self) -> Result<ITfDocumentMgr> {
		let state = self.state.borrow();
		match state.thread_mgr.as_ref() {
			Some(thread_mgr) => unsafe { thread_mgr.GetFocus() },
			None => Err(E_FAIL.into()),
		}
	}

	fn GetCount(&self) -> Result<u32> {
		Ok(self.state.borrow().candidate_list.len() as u32)
	}

	fn GetSelection(&self) -> Result<u32> {
		Ok(self.state.borrow().candidate_selected as u32)
	}

	fn GetString(&self, uindex: u32) -> Result<BSTR> {
		let state = self.state.borrow();
		match state.candidate_list.get(uindex as usize) {
			Some(text) => Ok(BSTR::from(text.as_str())),
			None => Err(E_FAIL.into()),
		}
	}

	fn GetPageIndex(&self, pindex: *mut u32, usize: u32, pupagecnt: *mut u32) -> Result<()> {
		let state = self.state.borrow();
		let page_size = state.candidate_page_size.max(1);
		let page_count = (state.candidate_list.len() + page_size - 1) / page_size;
		unsafe {
			if pupagecnt.is_null() == false {
				*pupagecnt = page_count as u32;
			}
			if pindex.is_null() == false {
				for i in 0..page_count.min(usize as usize) {
					*pindex.add(i) = (i * page_size) as u32;
				}
			}
		}
		Ok(())
	}

	fn SetPageIndex(&self, pindex: *const u32, upagecnt: u32) -> Result<()> {
		if pindex.is_null() || upagecnt == 0 {
			return Ok(());
		}
		let page_start = unsafe { *pindex } as usize;
		let mut state = self.state.borrow_mut();
		if state.candidate_list.is_empty() == false {
			state.candidate_selected = page_start.min(state.candidate_list.len() - 1);
			let list = state.candidate_list.clone();
			let selected = state.candidate_selected;
			let page_size = state.candidate_page_size;
			state.candidate_window.update(list, selected, page_size);
		}
		Ok(())
	}

	fn GetCurrentPage(&self) -> Result<u32> {
		let state = self.state.borrow();
		let page_size = state.candidate_page_size.max(1);
		Ok((state.candidate_selected / page_size) as u32)
	}
}

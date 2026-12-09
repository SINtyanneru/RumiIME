use std::sync::Once;

use windows::core::{w, AsImpl, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
	BeginPaint, EndPaint, FillRect, GetStockObject, GetSysColor, GetSysColorBrush, InvalidateRect,
	SelectObject, SetBkMode, SetTextColor, TextOutW, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT,
	COLOR_WINDOW, COLOR_WINDOWTEXT, DEFAULT_GUI_FONT, HBRUSH, PAINTSTRUCT, TRANSPARENT,
};
use windows::Win32::UI::TextServices::ITfCandidateListUIElement;
use windows::Win32::UI::WindowsAndMessaging::{
	CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW,
	RegisterClassW, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWLP_USERDATA, HMENU,
	MA_NOACTIVATE, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, WM_ERASEBKGND, WM_LBUTTONDOWN,
	WM_MOUSEACTIVATE, WM_PAINT, WNDCLASSW, WS_BORDER, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
	WS_EX_TOPMOST, WS_POPUP,
};

use crate::globals::dll_instance;

const ROW_HEIGHT: i32 = 28;
const WINDOW_WIDTH: i32 = 360;
const CLASS_NAME: PCWSTR = w!("RumiImeCandidateWindow");

pub struct CandidateWindowContext {
	pub candidate_list: Vec<String>,
	pub selected: usize,
	pub page_size: usize,
	pub element: Option<ITfCandidateListUIElement>,
}

impl Default for CandidateWindowContext {
	fn default() -> Self {
		Self {
			candidate_list: Vec::new(),
			selected: 0,
			page_size: 9,
			element: None,
		}
	}
}

impl CandidateWindowContext {
	fn page_start(&self) -> usize {
		if self.page_size == 0 {
			return 0;
		}
		(self.selected / self.page_size) * self.page_size
	}

	fn page_count(&self) -> usize {
		let rest = self.candidate_list.len().saturating_sub(self.page_start());
		rest.min(self.page_size.max(1))
	}
}

pub struct CandidateWindow {
	hwnd: HWND,
	context: Box<CandidateWindowContext>,
}

impl Default for CandidateWindow {
	fn default() -> Self {
		Self {
			hwnd: HWND::default(),
			context: Box::new(CandidateWindowContext::default()),
		}
	}
}

fn register_class() {
	static REGISTER: Once = Once::new();
	REGISTER.call_once(|| unsafe {
		let class = WNDCLASSW {
			lpfnWndProc: Some(wnd_proc),
			hInstance: dll_instance().into(),
			lpszClassName: CLASS_NAME,
			hbrBackground: HBRUSH::default(),
			..Default::default()
		};
		RegisterClassW(&class);
	});
}

impl CandidateWindow {
	fn ensure_window(&mut self) -> bool {
		if self.hwnd.0.is_null() == false {
			return true;
		}
		register_class();
		let hwnd = unsafe {
			CreateWindowExW(
				WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
				CLASS_NAME,
				w!(""),
				WS_POPUP | WS_BORDER,
				0,
				0,
				WINDOW_WIDTH,
				ROW_HEIGHT,
				None,
				HMENU::default(),
				dll_instance(),
				None,
			)
		};
		match hwnd {
			Ok(hwnd) => {
				self.hwnd = hwnd;
				unsafe {
					SetWindowLongPtrW(hwnd, GWLP_USERDATA, &mut *self.context as *mut _ as isize);
				}
				true
			}
			Err(_) => false,
		}
	}

	pub fn show(
		&mut self,
		candidate_list: Vec<String>,
		selected: usize,
		page_size: usize,
		anchor: Option<RECT>,
		element: ITfCandidateListUIElement,
	) {
		self.context.candidate_list = candidate_list;
		self.context.selected = selected;
		self.context.page_size = page_size.max(1);
		self.context.element = Some(element);
		if self.ensure_window() == false {
			return;
		}
		let row_count = self.context.page_count().max(1) as i32;
		let height = row_count * ROW_HEIGHT + 4;
		let (x, y) = match anchor {
			Some(rect) => (rect.left, rect.bottom + 2),
			None => (100, 100),
		};
		unsafe {
			let _ = SetWindowPos(
				self.hwnd,
				None,
				x,
				y,
				WINDOW_WIDTH,
				height,
				SWP_NOACTIVATE | SWP_SHOWWINDOW,
			);
			let _ = InvalidateRect(self.hwnd, None, true);
		}
	}

	pub fn update(&mut self, candidate_list: Vec<String>, selected: usize, page_size: usize) {
		self.context.candidate_list = candidate_list;
		self.context.selected = selected;
		self.context.page_size = page_size.max(1);
		if self.hwnd.0.is_null() == false {
			let row_count = self.context.page_count().max(1) as i32;
			unsafe {
				let _ = SetWindowPos(
					self.hwnd,
					None,
					0,
					0,
					WINDOW_WIDTH,
					row_count * ROW_HEIGHT + 4,
					SWP_NOACTIVATE | windows::Win32::UI::WindowsAndMessaging::SWP_NOMOVE,
				);
				let _ = InvalidateRect(self.hwnd, None, true);
			}
		}
	}

	pub fn hide(&mut self) {
		if self.hwnd.0.is_null() == false {
			unsafe {
				let _ = ShowWindow(self.hwnd, SW_HIDE);
			}
		}
	}

	pub fn destroy(&mut self) {
		if self.hwnd.0.is_null() == false {
			unsafe {
				let _ = DestroyWindow(self.hwnd);
			}
			self.hwnd = HWND::default();
		}
		self.context.element = None;
		self.context.candidate_list.clear();
	}
}

fn context_from_hwnd(hwnd: HWND) -> Option<&'static mut CandidateWindowContext> {
	let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
	if ptr == 0 {
		return None;
	}
	Some(unsafe { &mut *(ptr as *mut CandidateWindowContext) })
}

fn paint(hwnd: HWND, context: &CandidateWindowContext) {
	unsafe {
		let mut paint_struct = PAINTSTRUCT::default();
		let hdc = BeginPaint(hwnd, &mut paint_struct);
		if hdc.0.is_null() {
			return;
		}
		let mut client_rect = RECT::default();
		let _ = GetClientRect(hwnd, &mut client_rect);
		let bg_brush = GetSysColorBrush(COLOR_WINDOW);
		FillRect(hdc, &client_rect, bg_brush);
		let font = GetStockObject(DEFAULT_GUI_FONT);
		SelectObject(hdc, font);
		SetBkMode(hdc, TRANSPARENT);
		let page_start = context.page_start();
		let page_count = context.page_count();
		for row in 0..page_count {
			let index = page_start + row;
			let text = match context.candidate_list.get(index) {
				Some(text) => text,
				None => break,
			};
			let top = row as i32 * ROW_HEIGHT + 2;
			let row_rect = RECT {
				left: 2,
				top,
				right: client_rect.right - 2,
				bottom: top + ROW_HEIGHT,
			};
			if index == context.selected {
				let brush = GetSysColorBrush(COLOR_HIGHLIGHT);
				FillRect(hdc, &row_rect, brush);
				SetTextColor(hdc, COLORREF(GetSysColor(COLOR_HIGHLIGHTTEXT)));
			} else {
				SetTextColor(hdc, COLORREF(GetSysColor(COLOR_WINDOWTEXT)));
			}
			let label = format!("{}. {}", row + 1, text);
			let wide: Vec<u16> = label.encode_utf16().collect();
			let _ = TextOutW(hdc, 10, top + 5, &wide);
		}
		let _ = EndPaint(hwnd, &paint_struct);
	}
}

extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
	match msg {
		WM_PAINT => {
			if let Some(context) = context_from_hwnd(hwnd) {
				paint(hwnd, context);
			}
			LRESULT(0)
		}
		WM_ERASEBKGND => LRESULT(1),
		WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
		WM_LBUTTONDOWN => {
			if let Some(context) = context_from_hwnd(hwnd) {
				let y = ((lparam.0 >> 16) & 0xffff) as i32;
				let row = ((y - 2) / ROW_HEIGHT).max(0) as usize;
				let index = context.page_start() + row;
				if index < context.candidate_list.len() {
					if let Some(element) = context.element.clone() {
						let service = unsafe { element.as_impl() };
						service.select_candidate(index);
					}
				}
			}
			LRESULT(0)
		}
		_ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
	}
}

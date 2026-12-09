use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
	GetKeyboardLayout, GetKeyboardState, GetKeyState, ToUnicodeEx, VIRTUAL_KEY, VK_0, VK_9, VK_A,
	VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_F12, VK_HOME,
	VK_INSERT, VK_LEFT, VK_LWIN, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_RWIN,
	VK_SHIFT, VK_SPACE, VK_TAB, VK_UP, VK_Z, VK_1,
};

pub struct KeyInfo {
	pub keysym: u32,
	pub keycode: u32,
	pub text: String,
	pub modifier_list: Vec<&'static str>,
}

fn is_pressed(vk: VIRTUAL_KEY) -> bool {
	unsafe { GetKeyState(vk.0 as i32) < 0 }
}

fn modifier_list() -> Vec<&'static str> {
	let mut list = Vec::new();
	if is_pressed(VK_SHIFT) {
		list.push("shift");
	}
	if is_pressed(VK_CONTROL) {
		list.push("ctrl");
	}
	if is_pressed(VK_MENU) {
		list.push("alt");
	}
	if is_pressed(VK_LWIN) || is_pressed(VK_RWIN) {
		list.push("super");
	}
	list
}

fn key_text(vk: u32, scan_code: u32) -> String {
	let mut key_state = [0u8; 256];
	if unsafe { GetKeyboardState(&mut key_state) }.is_err() {
		return String::new();
	}
	let layout = unsafe { GetKeyboardLayout(0) };
	let mut buffer = [0u16; 8];
	//note: ToUnicodeEx may consume dead-key state; acceptable for a first pass
	let count = unsafe { ToUnicodeEx(vk, scan_code, &key_state, &mut buffer, 0, layout) };
	if count <= 0 {
		return String::new();
	}
	let text = String::from_utf16_lossy(&buffer[..count as usize]);
	//drop control characters (ctrl combos and the like)
	text.chars().filter(|c| c.is_control() == false).collect()
}

fn special_keysym(vk: u32) -> Option<u32> {
	let keysym = match VIRTUAL_KEY(vk as u16) {
		VK_BACK => 0xff08,
		VK_TAB => 0xff09,
		VK_RETURN => 0xff0d,
		VK_ESCAPE => 0xff1b,
		VK_SPACE => 0x20,
		VK_PRIOR => 0xff55,
		VK_NEXT => 0xff56,
		VK_END => 0xff57,
		VK_HOME => 0xff50,
		VK_LEFT => 0xff51,
		VK_UP => 0xff52,
		VK_RIGHT => 0xff53,
		VK_DOWN => 0xff54,
		VK_INSERT => 0xff63,
		VK_DELETE => 0xffff,
		_ => return None,
	};
	Some(keysym)
}

fn text_keysym(text: &str) -> Option<u32> {
	let mut char_iter = text.chars();
	let c = char_iter.next()?;
	if char_iter.next().is_some() {
		return None;
	}
	let code = c as u32;
	if code < 0x100 {
		Some(code)
	} else {
		Some(0x0100_0000 + code)
	}
}

pub fn translate(wparam: WPARAM, lparam: LPARAM) -> KeyInfo {
	let vk = wparam.0 as u32;
	let scan_code = ((lparam.0 >> 16) & 0xff) as u32;
	let modifier_list = modifier_list();
	let has_ctrl_alt = modifier_list.iter().any(|m| *m == "ctrl" || *m == "alt" || *m == "super");
	let text = if has_ctrl_alt {
		String::new()
	} else {
		key_text(vk, scan_code)
	};
	let keysym = match special_keysym(vk) {
		Some(keysym) => keysym,
		None => {
			if (VK_F1.0 as u32..=VK_F12.0 as u32).contains(&vk) {
				0xffbe + (vk - VK_F1.0 as u32)
			} else if let Some(keysym) = text_keysym(&text) {
				keysym
			} else if (VK_A.0 as u32..=VK_Z.0 as u32).contains(&vk) {
				0x61 + (vk - VK_A.0 as u32)
			} else if (VK_0.0 as u32..=VK_9.0 as u32).contains(&vk) {
				0x30 + (vk - VK_0.0 as u32)
			} else {
				0
			}
		}
	};
	KeyInfo {
		keysym,
		keycode: scan_code,
		text,
		modifier_list,
	}
}

//digit 1-9 for candidate selection, when the key is a plain digit press
pub fn candidate_digit(wparam: WPARAM) -> Option<usize> {
	let vk = wparam.0 as u32;
	if (VK_1.0 as u32..=VK_9.0 as u32).contains(&vk) {
		Some((vk - VK_1.0 as u32) as usize)
	} else {
		None
	}
}



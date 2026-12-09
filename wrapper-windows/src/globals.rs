use std::sync::atomic::{AtomicIsize, AtomicUsize, Ordering};

use windows::core::GUID;
use windows::Win32::Foundation::{FALSE, HMODULE};
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::UI::TextServices::{
	TF_ATTR_TARGET_CONVERTED, TF_CT_NONE, TF_DA_COLOR, TF_DA_COLOR_0, TF_DISPLAYATTRIBUTE,
	TF_LS_SOLID,
};

pub const SERVICE_NAME: &str = "Rumi IME";
pub const WRAPPER_NAME: &str = "rumi-ime-windows 0.1.0";

//a8ca094f-a5da-40ba-8903-ccd4f50e9446
pub const CLSID_TEXT_SERVICE: GUID = GUID::from_u128(0xa8ca094f_a5da_40ba_8903_ccd4f50e9446);
//49e4a28b-433b-4c96-a296-3b292900fd9a
pub const GUID_PROFILE: GUID = GUID::from_u128(0x49e4a28b_433b_4c96_a296_3b292900fd9a);
//71cc7214-0ec4-483f-ade3-45f6bc851900
pub const GUID_DISPLAY_ATTRIBUTE: GUID = GUID::from_u128(0x71cc7214_0ec4_483f_ade3_45f6bc851900);
//c00b58e4-223d-4807-a2f4-5ae3a74d04f2
pub const GUID_CANDIDATE_UI: GUID = GUID::from_u128(0xc00b58e4_223d_4807_a2f4_5ae3a74d04f2);

pub const DISPLAY_ATTRIBUTE: TF_DISPLAYATTRIBUTE = TF_DISPLAYATTRIBUTE {
	crText: TF_DA_COLOR {
		r#type: TF_CT_NONE,
		Anonymous: TF_DA_COLOR_0 { nIndex: 0 },
	},
	crBk: TF_DA_COLOR {
		r#type: TF_CT_NONE,
		Anonymous: TF_DA_COLOR_0 { nIndex: 0 },
	},
	lsStyle: TF_LS_SOLID,
	fBoldLine: FALSE,
	crLine: TF_DA_COLOR {
		r#type: TF_CT_NONE,
		Anonymous: TF_DA_COLOR_0 { nIndex: 0 },
	},
	bAttr: TF_ATTR_TARGET_CONVERTED,
};

static DLL_REF_COUNT: AtomicUsize = AtomicUsize::new(0);
static DLL_INSTANCE: AtomicIsize = AtomicIsize::new(0);
static SESSION_COUNTER: AtomicUsize = AtomicUsize::new(0);

pub fn dll_add_ref() {
	DLL_REF_COUNT.fetch_add(1, Ordering::SeqCst);
}

pub fn dll_release() {
	DLL_REF_COUNT.fetch_sub(1, Ordering::SeqCst);
}

pub fn dll_can_unload() -> bool {
	DLL_REF_COUNT.load(Ordering::SeqCst) == 0
}

pub fn set_dll_instance(hinst: HMODULE) {
	DLL_INSTANCE.store(hinst.0 as isize, Ordering::SeqCst);
}

pub fn dll_instance() -> HMODULE {
	HMODULE(DLL_INSTANCE.load(Ordering::SeqCst) as *mut core::ffi::c_void)
}

pub fn dll_path() -> Option<String> {
	let mut buffer = [0u16; 1024];
	let length = unsafe { GetModuleFileNameW(dll_instance(), &mut buffer) };
	if length == 0 {
		return None;
	}
	Some(String::from_utf16_lossy(&buffer[..length as usize]))
}

pub fn next_session_id(tid: u32) -> String {
	let n = SESSION_COUNTER.fetch_add(1, Ordering::SeqCst) + 1;
	format!("windows-{}-{}", tid, n)
}

pub fn guid_string(guid: &GUID) -> String {
	format!(
		"{{{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}}}",
		guid.data1,
		guid.data2,
		guid.data3,
		guid.data4[0],
		guid.data4[1],
		guid.data4[2],
		guid.data4[3],
		guid.data4[4],
		guid.data4[5],
		guid.data4[6],
		guid.data4[7]
	)
}

pub fn to_wide(text: &str) -> Vec<u16> {
	text.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn to_wide_unpadded(text: &str) -> Vec<u16> {
	text.encode_utf16().collect()
}

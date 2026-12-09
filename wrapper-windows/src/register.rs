use windows::core::{w, Result, GUID, PCWSTR};
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::Globalization::LocaleNameToLCID;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Registry::{
	RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW, HKEY, HKEY_CLASSES_ROOT,
	KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ,
};
use windows::Win32::UI::Input::KeyboardAndMouse::HKL;
use windows::Win32::UI::TextServices::{
	CLSID_TF_CategoryMgr, CLSID_TF_InputProcessorProfiles, ITfCategoryMgr,
	ITfInputProcessorProfileMgr, GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER, GUID_TFCAT_TIPCAP_COMLESS,
	GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT, GUID_TFCAT_TIPCAP_INPUTMODECOMPARTMENT,
	GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT, GUID_TFCAT_TIPCAP_UIELEMENTENABLED, GUID_TFCAT_TIP_KEYBOARD,
};

use crate::globals::{
	dll_path, guid_string, to_wide, CLSID_TEXT_SERVICE, GUID_PROFILE, SERVICE_NAME,
};

const CATEGORY_LIST: [GUID; 7] = [
	GUID_TFCAT_TIP_KEYBOARD,
	GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER,
	GUID_TFCAT_TIPCAP_UIELEMENTENABLED,
	GUID_TFCAT_TIPCAP_COMLESS,
	GUID_TFCAT_TIPCAP_INPUTMODECOMPARTMENT,
	GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
	GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
];

fn create_subkey(path: &str) -> Result<HKEY> {
	let wide = to_wide(path);
	let mut hkey = HKEY::default();
	unsafe {
		RegCreateKeyExW(
			HKEY_CLASSES_ROOT,
			PCWSTR(wide.as_ptr()),
			0,
			None,
			REG_OPTION_NON_VOLATILE,
			KEY_WRITE,
			None,
			&mut hkey,
			None,
		)
		.ok()?;
	}
	Ok(hkey)
}

fn set_string(hkey: HKEY, name: Option<&str>, value: &str) -> Result<()> {
	let value_wide = to_wide(value);
	let name_wide = name.map(to_wide);
	let name_ptr = match name_wide.as_ref() {
		Some(wide) => PCWSTR(wide.as_ptr()),
		None => PCWSTR::null(),
	};
	unsafe {
		RegSetValueExW(
			hkey,
			name_ptr,
			0,
			REG_SZ,
			Some(std::slice::from_raw_parts(
				value_wide.as_ptr() as *const u8,
				value_wide.len() * 2,
			)),
		)
		.ok()
	}
}

fn register_clsid(dll_path: &str) -> Result<()> {
	let clsid_key = format!("CLSID\\{}", guid_string(&CLSID_TEXT_SERVICE));
	let inproc_key = format!("{}\\InProcServer32", clsid_key);
	let hkey = create_subkey(&clsid_key)?;
	set_string(hkey, None, SERVICE_NAME)?;
	unsafe {
		let _ = RegCloseKey(hkey);
	}
	let hkey = create_subkey(&inproc_key)?;
	set_string(hkey, None, dll_path)?;
	set_string(hkey, Some("ThreadingModel"), "Apartment")?;
	unsafe {
		let _ = RegCloseKey(hkey);
	}
	Ok(())
}

fn unregister_clsid() -> Result<()> {
	let clsid_key = format!("CLSID\\{}", guid_string(&CLSID_TEXT_SERVICE));
	let wide = to_wide(&clsid_key);
	unsafe { RegDeleteTreeW(HKEY_CLASSES_ROOT, PCWSTR(wide.as_ptr())).ok() }
}

fn lang_id() -> Result<u16> {
	let lcid = unsafe { LocaleNameToLCID(w!("ja-JP"), 0) };
	u16::try_from(lcid).map_err(|_| E_FAIL.into())
}

fn register_profile(dll_path: &str) -> Result<()> {
	unsafe {
		let profiles: ITfInputProcessorProfileMgr =
			CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
		let desc_wide = to_wide(SERVICE_NAME);
		let icon_wide = to_wide(dll_path);
		profiles.RegisterProfile(
			&CLSID_TEXT_SERVICE,
			lang_id()?,
			&GUID_PROFILE,
			&desc_wide[..desc_wide.len() - 1],
			&icon_wide[..icon_wide.len() - 1],
			0,
			HKL::default(),
			0,
			true,
			0,
		)
	}
}

fn unregister_profile() -> Result<()> {
	unsafe {
		let profiles: ITfInputProcessorProfileMgr =
			CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
		profiles.UnregisterProfile(&CLSID_TEXT_SERVICE, lang_id()?, &GUID_PROFILE, 0)
	}
}

fn register_category() -> Result<()> {
	unsafe {
		let category_mgr: ITfCategoryMgr =
			CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)?;
		for category in CATEGORY_LIST.iter() {
			category_mgr.RegisterCategory(&CLSID_TEXT_SERVICE, category, &CLSID_TEXT_SERVICE)?;
		}
	}
	Ok(())
}

fn unregister_category() -> Result<()> {
	unsafe {
		let category_mgr: ITfCategoryMgr =
			CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)?;
		for category in CATEGORY_LIST.iter() {
			category_mgr.UnregisterCategory(&CLSID_TEXT_SERVICE, category, &CLSID_TEXT_SERVICE)?;
		}
	}
	Ok(())
}

pub fn register_server() -> Result<()> {
	let path = dll_path().ok_or_else(|| windows::core::Error::from(E_FAIL))?;
	register_clsid(&path)?;
	register_profile(&path)?;
	register_category()
}

pub fn unregister_server() -> Result<()> {
	unregister_category()?;
	unregister_profile()?;
	unregister_clsid()
}

mod candidate_window;
mod core_client;
mod display_attribute;
mod edit_session;
mod globals;
mod key_map;
mod register;
mod text_service;

use std::ffi::c_void;

use windows::core::{implement, Interface, Result, GUID, HRESULT};
use windows::Win32::Foundation::{
	BOOL, CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_NOINTERFACE, HMODULE, S_FALSE, S_OK,
};
use windows::Win32::System::Com::{CoInitializeEx, IClassFactory, IClassFactory_Impl, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Ole::SELFREG_E_CLASS;
use windows::Win32::System::SystemServices::{DLL_PROCESS_ATTACH, DLL_PROCESS_DETACH};
use windows::Win32::UI::TextServices::ITfTextInputProcessor;

use globals::{dll_add_ref, dll_can_unload, dll_release, set_dll_instance, CLSID_TEXT_SERVICE};
use text_service::TextService;

#[implement(IClassFactory)]
struct ClassFactory;

impl IClassFactory_Impl for ClassFactory_Impl {
	fn CreateInstance(
		&self,
		punkouter: Option<&windows::core::IUnknown>,
		riid: *const GUID,
		ppvobject: *mut *mut c_void,
	) -> Result<()> {
		unsafe {
			*ppvobject = std::ptr::null_mut();
		}
		if punkouter.is_some() {
			return Err(CLASS_E_NOAGGREGATION.into());
		}
		let riid = unsafe { *riid };
		let tip = TextService::create()?;
		unsafe {
			*ppvobject = match riid {
				windows::core::IUnknown::IID => {
					std::mem::transmute::<windows::core::IUnknown, *mut c_void>(tip.cast()?)
				}
				ITfTextInputProcessor::IID => {
					std::mem::transmute::<ITfTextInputProcessor, *mut c_void>(tip)
				}
				_ => return Err(E_NOINTERFACE.into()),
			};
		}
		Ok(())
	}

	fn LockServer(&self, flock: BOOL) -> Result<()> {
		if flock.as_bool() {
			dll_add_ref();
		} else {
			dll_release();
		}
		Ok(())
	}
}

#[no_mangle]
pub extern "system" fn DllMain(hinst: HMODULE, fdw_reason: u32, _lpv_reserved: *mut c_void) -> bool {
	if fdw_reason == DLL_PROCESS_ATTACH {
		set_dll_instance(hinst);
		true
	} else if fdw_reason == DLL_PROCESS_DETACH {
		true
	} else {
		true
	}
}

#[no_mangle]
pub unsafe extern "system" fn DllGetClassObject(
	rclsid: *const GUID,
	riid: *const GUID,
	ppv: *mut *mut c_void,
) -> HRESULT {
	if rclsid.is_null() || riid.is_null() || ppv.is_null() {
		return windows::Win32::Foundation::E_POINTER;
	}
	unsafe {
		*ppv = std::ptr::null_mut();
		if *rclsid != CLSID_TEXT_SERVICE {
			return CLASS_E_CLASSNOTAVAILABLE;
		}
		let factory: IClassFactory = ClassFactory.into();
		match *riid {
			windows::core::IUnknown::IID => {
				*ppv = std::mem::transmute::<windows::core::IUnknown, *mut c_void>(
					match factory.cast::<windows::core::IUnknown>() {
						Ok(unknown) => unknown,
						Err(e) => return e.code(),
					},
				);
				S_OK
			}
			IClassFactory::IID => {
				*ppv = std::mem::transmute::<IClassFactory, *mut c_void>(factory);
				S_OK
			}
			_ => E_NOINTERFACE,
		}
	}
}

#[no_mangle]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
	if dll_can_unload() {
		S_OK
	} else {
		S_FALSE
	}
}

#[no_mangle]
pub extern "system" fn DllRegisterServer() -> HRESULT {
	unsafe {
		let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
	}
	match register::register_server() {
		Ok(()) => S_OK,
		Err(_) => SELFREG_E_CLASS,
	}
}

#[no_mangle]
pub extern "system" fn DllUnregisterServer() -> HRESULT {
	unsafe {
		let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
	}
	match register::unregister_server() {
		Ok(()) => S_OK,
		Err(_) => SELFREG_E_CLASS,
	}
}

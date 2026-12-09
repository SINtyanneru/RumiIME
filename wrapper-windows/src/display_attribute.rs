use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};

use windows::core::{implement, Result, BSTR, GUID};
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::UI::TextServices::{
	IEnumTfDisplayAttributeInfo, IEnumTfDisplayAttributeInfo_Impl, ITfDisplayAttributeInfo,
	ITfDisplayAttributeInfo_Impl, TF_DISPLAYATTRIBUTE,
};

use crate::globals::{DISPLAY_ATTRIBUTE, GUID_DISPLAY_ATTRIBUTE};

#[derive(Clone)]
#[implement(ITfDisplayAttributeInfo)]
pub struct DisplayAttributeInfo {
	attribute: Cell<TF_DISPLAYATTRIBUTE>,
}

impl DisplayAttributeInfo {
	pub fn new() -> Self {
		Self {
			attribute: Cell::new(DISPLAY_ATTRIBUTE),
		}
	}
}

impl ITfDisplayAttributeInfo_Impl for DisplayAttributeInfo_Impl {
	fn GetGUID(&self) -> Result<GUID> {
		Ok(GUID_DISPLAY_ATTRIBUTE)
	}

	fn GetDescription(&self) -> Result<BSTR> {
		Ok(BSTR::from("Rumi IME composition"))
	}

	fn GetAttributeInfo(&self, pda: *mut TF_DISPLAYATTRIBUTE) -> Result<()> {
		unsafe {
			*pda = self.attribute.get();
		}
		Ok(())
	}

	fn SetAttributeInfo(&self, pda: *const TF_DISPLAYATTRIBUTE) -> Result<()> {
		unsafe {
			self.attribute.set(*pda);
		}
		Ok(())
	}

	fn Reset(&self) -> Result<()> {
		self.attribute.set(DISPLAY_ATTRIBUTE);
		Ok(())
	}
}

#[implement(IEnumTfDisplayAttributeInfo)]
pub struct EnumDisplayAttributeInfo {
	index: AtomicUsize,
}

impl EnumDisplayAttributeInfo {
	pub fn new() -> Self {
		Self {
			index: AtomicUsize::new(0),
		}
	}
}

impl IEnumTfDisplayAttributeInfo_Impl for EnumDisplayAttributeInfo_Impl {
	fn Clone(&self) -> Result<IEnumTfDisplayAttributeInfo> {
		let clone = EnumDisplayAttributeInfo::new();
		clone.index.store(self.index.load(Ordering::Relaxed), Ordering::Relaxed);
		Ok(clone.into())
	}

	fn Next(
		&self,
		ulcount: u32,
		rginfo: *mut Option<ITfDisplayAttributeInfo>,
		pcfetched: *mut u32,
	) -> Result<()> {
		unsafe {
			if pcfetched.is_null() == false {
				*pcfetched = 0;
			}
			if ulcount == 0 || self.index.load(Ordering::Relaxed) > 0 {
				return Ok(());
			}
			if rginfo.is_null() {
				return Err(E_FAIL.into());
			}
			*rginfo = Some(DisplayAttributeInfo::new().into());
			self.index.store(1, Ordering::Relaxed);
			if pcfetched.is_null() == false {
				*pcfetched = 1;
			}
		}
		Ok(())
	}

	fn Reset(&self) -> Result<()> {
		self.index.store(0, Ordering::Relaxed);
		Ok(())
	}

	fn Skip(&self, ulcount: u32) -> Result<()> {
		let index = self.index.load(Ordering::Relaxed) + ulcount as usize;
		self.index.store(index, Ordering::Relaxed);
		Ok(())
	}
}

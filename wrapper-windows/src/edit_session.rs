use std::cell::Cell;
use std::rc::Rc;

use windows::core::{implement, AsImpl, Result};
use windows::Win32::UI::TextServices::{
	ITfContext, ITfEditSession, ITfEditSession_Impl, TF_ES_READWRITE, TF_ES_SYNC,
};

#[implement(ITfEditSession)]
struct EditSession<'a, T> {
	callback: Rc<dyn Fn(u32) -> Result<T>>,
	result: Cell<Option<T>>,
	phantom: std::marker::PhantomData<&'a T>,
}

//runs one synchronous read/write edit session and returns the callback result
pub fn edit_session<T>(
	client_id: u32,
	context: &ITfContext,
	callback: Rc<dyn Fn(u32) -> Result<T>>,
) -> Result<Option<T>> {
	let session: ITfEditSession = EditSession {
		callback,
		result: Cell::new(None),
		phantom: std::marker::PhantomData,
	}
	.into();
	unsafe {
		let _hr = context.RequestEditSession(client_id, &session, TF_ES_READWRITE | TF_ES_SYNC)?;
	}
	let session_impl = unsafe { session.as_impl() };
	Ok(session_impl.result.take())
}

impl<'a, T> ITfEditSession_Impl for EditSession_Impl<'a, T> {
	fn DoEditSession(&self, cookie: u32) -> Result<()> {
		let result = (self.callback)(cookie)?;
		self.result.set(Some(result));
		Ok(())
	}
}

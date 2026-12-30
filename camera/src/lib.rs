//! Pulse media source. Adapted from Patina (MIT), see LICENSE-MIT.
//! This DLL cannot capture from a webcam and does not register itself.
#![cfg(windows)]
mod activator;
mod attributes;
mod source;
mod stream;
use std::ffi::c_void;
use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_POINTER, S_FALSE,
};
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl};
use windows_core::{implement, ComObject, IUnknown, Interface, Ref, Result, BOOL, GUID, HRESULT};

use crate::activator::Activator;

/// CLSID of the media source activator. The host app passes this to `MFCreateVirtualCamera`.
pub const CLSID_PULSE: GUID = GUID::from_u128(pulse_wire::CLSID);
#[implement(IClassFactory)]
struct ClassFactory;

impl IClassFactory_Impl for ClassFactory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        riid: *const GUID,
        ppv: *mut *mut c_void,
    ) -> Result<()> {
        if riid.is_null() || ppv.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe { *ppv = std::ptr::null_mut() };
        if outer.as_ref().is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let activator: IUnknown = ComObject::new(Activator::new()?).into_interface();

        unsafe { activator.query(riid, ppv).ok() }
    }

    fn LockServer(&self, _lock: BOOL) -> Result<()> {
        Ok(())
    }
}

#[no_mangle]
unsafe extern "system" fn DllGetClassObject(
    clsid: *const GUID,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    if riid.is_null() || ppv.is_null() || clsid.is_null() {
        return E_POINTER;
    }
    *ppv = std::ptr::null_mut();
    if *clsid != CLSID_PULSE {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    let factory: IUnknown = ComObject::new(ClassFactory).into_interface();
    factory.query(riid, ppv)
}

#[no_mangle]
extern "system" fn DllCanUnloadNow() -> HRESULT {
    // The Frame Server may keep objects alive across sessions; stay loaded.
    S_FALSE
}

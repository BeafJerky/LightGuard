#![cfg(windows)]

use std::ffi::c_void;

use windows::core::{implement, GUID, HRESULT, Interface, Ref, PCWSTR};
use windows::Win32::Foundation::{CLASS_E_NOAGGREGATION, E_FAIL, HWND, S_FALSE, S_OK};
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl};
use windows::Win32::UI::Shell::{ICopyHookW, ICopyHookW_Impl};
use windows::Win32::UI::WindowsAndMessaging::{IDCANCEL, IDYES};

use crate::filter::should_handle;
use crate::protocol::HandoffRequest;

pub mod filter;
pub mod identity;
pub mod pipe;
pub mod protocol;
pub mod registration;

const CLSID: GUID = GUID::from_u128(0x2f3b7c8e_6d2a_4a4b_9c8e_1f0d2a7b6c31);

#[implement(ICopyHookW)]
struct LightGuardCopyHook;

#[allow(non_snake_case)]
impl ICopyHookW_Impl for LightGuardCopyHook_Impl {
    fn CopyCallback(
        &self,
        _hwnd: HWND,
        wfunc: u32,
        _wflags: u32,
        source: &PCWSTR,
        _src_attribs: u32,
        destination: &PCWSTR,
        _dest_attribs: u32,
    ) -> u32 {
        let source = unsafe { source.to_string().unwrap_or_default() };
        let Some(token) = should_handle(wfunc, &source) else {
            return IDYES.0 as u32;
        };
        let destination = unsafe { destination.to_string().unwrap_or_default() };
        let _ = pipe::send_handoff(&HandoffRequest {
            token: token.to_string(),
            source,
            destination,
        });
        IDCANCEL.0 as u32
    }
}

#[implement(IClassFactory)]
struct CopyHookFactory;

#[allow(non_snake_case)]
impl IClassFactory_Impl for CopyHookFactory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<'_, windows::core::IUnknown>,
        riid: *const GUID,
        object: *mut *mut c_void,
    ) -> windows::core::Result<()> {
        unsafe {
            if !object.is_null() {
                *object = std::ptr::null_mut();
            }
            if !outer.is_null() {
                return Err(CLASS_E_NOAGGREGATION.into());
            }
            let hook: windows::core::IUnknown = LightGuardCopyHook.into();
            hook.query(riid, object).ok()
        }
    }

    fn LockServer(&self, _lock: windows::core::BOOL) -> windows::core::Result<()> {
        Ok(())
    }
}

#[no_mangle]
pub unsafe extern "system" fn DllGetClassObject(
    rclsid: *const GUID,
    riid: *const GUID,
    object: *mut *mut c_void,
) -> HRESULT {
    if rclsid.is_null() || *rclsid != CLSID {
        return E_FAIL;
    }
    let factory: windows::core::IUnknown = CopyHookFactory.into();
    let hr = unsafe { factory.query(riid, object) };
    if hr.is_ok() {
        S_OK
    } else {
        hr
    }
}

#[no_mangle]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}

#[no_mangle]
pub extern "system" fn DllRegisterServer() -> HRESULT {
    match registration::register() {
        Ok(()) => S_OK,
        Err(_) => E_FAIL,
    }
}

#[no_mangle]
pub extern "system" fn DllUnregisterServer() -> HRESULT {
    match registration::unregister() {
        Ok(()) => S_OK,
        Err(_) => E_FAIL,
    }
}
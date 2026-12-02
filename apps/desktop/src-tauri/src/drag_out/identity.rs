use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

pub fn current_user_sid() -> String {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return "unknown".into();
        }
        let mut len = 0u32;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut len);
        if len == 0 {
            let _ = CloseHandle(token);
            return "unknown".into();
        }
        let mut buf = vec![0u8; len as usize];
        if GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr() as *mut _),
            len,
            &mut len,
        )
        .is_err()
        {
            let _ = CloseHandle(token);
            return "unknown".into();
        }
        let user = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut raw = PWSTR::null();
        let sid = if ConvertSidToStringSidW(user.User.Sid, &mut raw).is_ok() {
            let text = raw.to_string().unwrap_or_else(|_| "unknown".into());
            let _ = LocalFree(Some(HLOCAL(raw.0 as _)));
            text
        } else {
            "unknown".into()
        };
        let _ = CloseHandle(token);
        sid
    }
}

pub fn pipe_name() -> String {
    format!(r"\\.\pipe\lightguard-drag-v1-{}", current_user_sid())
}
use windows::core::PCWSTR;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_READ,
    FILE_GENERIC_WRITE, FILE_SHARE_NONE, OPEN_EXISTING,
};
use windows::Win32::System::Pipes::WaitNamedPipeW;

use crate::identity::pipe_name;
use crate::protocol::{encode_frame, HandoffRequest};

pub fn send_handoff(request: &HandoffRequest) -> bool {
    let Ok(frame) = encode_frame(request) else {
        return false;
    };
    let name_text = pipe_name();
    let name: Vec<u16> = name_text
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        if !WaitNamedPipeW(PCWSTR(name.as_ptr()), 1500).as_bool() {
            return false;
        }
        let handle = match CreateFileW(
            PCWSTR(name.as_ptr()),
            FILE_GENERIC_READ.0 | FILE_GENERIC_WRITE.0,
            FILE_SHARE_NONE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        ) {
            Ok(handle) => handle,
            Err(_) => return false,
        };
        let mut written = 0u32;
        let wrote = WriteFile(handle, Some(&frame), Some(&mut written), None).is_ok()
            && written as usize == frame.len();
        let mut ack = [0u8; 1];
        let mut read = 0u32;
        if wrote {
            let _ = ReadFile(handle, Some(&mut ack), Some(&mut read), None);
        }
        let _ = CloseHandle(handle);
        wrote && read == 1 && ack[0] == 1
    }
}
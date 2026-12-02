use std::sync::Arc;
use std::time::Duration;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{ReadFile, WriteFile, PIPE_ACCESS_DUPLEX};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE,
    PIPE_WAIT,
};

use super::handoff::HandoffRegistry;
use super::identity::pipe_name;

const MAX_FRAME: usize = 32 * 1024;

#[derive(Debug, serde::Deserialize)]
struct WireRequest {
    token: String,
    source: String,
    destination: String,
}

fn read_exact(handle: HANDLE, buffer: &mut [u8]) -> std::io::Result<()> {
    let mut offset = 0;
    while offset < buffer.len() {
        let mut read = 0u32;
        let chunk = &mut buffer[offset..];
        unsafe { ReadFile(handle, Some(chunk), Some(&mut read), None)? };
        if read == 0 {
            return Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof));
        }
        offset += read as usize;
    }
    Ok(())
}

fn handle_client(handle: HANDLE, registry: &HandoffRegistry) -> std::io::Result<()> {
    let mut magic = [0u8; 4];
    read_exact(handle, &mut magic)?;
    if &magic != b"LGH1" {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "bad handoff magic",
        ));
    }
    let mut len = [0u8; 4];
    read_exact(handle, &mut len)?;
    let len = u32::from_le_bytes(len) as usize;
    if len == 0 || len > MAX_FRAME {
        return Ok(());
    }
    let mut body = vec![0u8; len];
    read_exact(handle, &mut body)?;
    let request = serde_json::from_slice::<WireRequest>(&body).ok();
    let accepted = request
        .as_ref()
        .map(|request| {
            registry.accept(&request.token, &request.source, &request.destination)
        })
        .unwrap_or(false);
    let mut written = 0u32;
    unsafe { WriteFile(handle, Some(&[u8::from(accepted)]), Some(&mut written), None)? };
    Ok(())
}

fn serve_blocking(name: String, registry: Arc<HandoffRegistry>) {
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    loop {
        let handle = unsafe {
            CreateNamedPipeW(
                PCWSTR(wide.as_ptr()),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                1,
                4096,
                4096,
                0,
                None,
            )
        };
        if handle.is_invalid() {
            std::thread::sleep(Duration::from_millis(250));
            continue;
        }
        let connected = unsafe { ConnectNamedPipe(handle, None) };
        if connected.is_err() {
            let error = std::io::Error::last_os_error();
            // ERROR_PIPE_CONNECTED: 客户端在 ConnectNamedPipe 前已连上，管道仍然可用。
            if error.raw_os_error() != Some(535) {
                unsafe {
                    let _ = CloseHandle(handle);
                }
                std::thread::sleep(Duration::from_millis(250));
                continue;
            }
        }
        let _ = handle_client(handle, &registry);
        unsafe {
            let _ = DisconnectNamedPipe(handle);
            let _ = CloseHandle(handle);
        }
    }
}

pub fn spawn(registry: Arc<HandoffRegistry>) {
    let name = pipe_name();
    let _ = std::thread::Builder::new()
        .name("lightguard-drag-pipe".into())
        .spawn(move || serve_blocking(name, registry));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    #[test]
    fn accepts_and_acknowledges_registered_request() {
        let registry = HandoffRegistry::new();
        let dest = tempfile::tempdir().unwrap();
        let token = "0123456789abcdef0123456789abcdef";
        let root = tempfile::tempdir().unwrap();
        let placeholder = root.path().join(token);
        registry.register(token, placeholder.clone());
        let name = format!(r"\\.\pipe\lightguard-drag-test-{}", std::process::id());
        let registry_for_thread = registry.clone();
        let name_for_thread = name.clone();
        std::thread::spawn(move || serve_blocking(name_for_thread, registry_for_thread));

        let destination = dest.path().join(token).to_string_lossy().to_string();
        let body = serde_json::json!({
            "token": token,
            "source": placeholder.to_string_lossy(),
            "destination": destination,
        })
        .to_string()
        .into_bytes();
        let mut frame = Vec::with_capacity(8 + body.len());
        frame.extend_from_slice(b"LGH1");
        frame.extend_from_slice(&(body.len() as u32).to_le_bytes());
        frame.extend_from_slice(&body);

        let mut connected = None;
        for _ in 0..150 {
            if let Ok(stream) = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(&name)
            {
                connected = Some(stream);
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let mut stream = connected.expect("pipe server did not start");
        stream.write_all(&frame).unwrap();
        let mut ack = [0u8; 1];
        stream.read_exact(&mut ack).unwrap();
        assert_eq!(ack[0], 1);
        assert_eq!(
            registry.take_destination(token),
            Some(dest.path().to_path_buf())
        );
    }
}
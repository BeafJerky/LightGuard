use serde::{Deserialize, Serialize};

pub const MAX_FRAME: usize = 32 * 1024;
const MAGIC: &[u8; 4] = b"LGH1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffRequest {
    pub token: String,
    pub source: String,
    pub destination: String,
}

pub fn encode_frame(request: &HandoffRequest) -> Result<Vec<u8>, String> {
    let body = serde_json::to_vec(request).map_err(|e| e.to_string())?;
    if body.len() > MAX_FRAME {
        return Err("handoff frame too large".into());
    }
    let mut frame = Vec::with_capacity(8 + body.len());
    frame.extend_from_slice(MAGIC);
    frame.extend_from_slice(&(body.len() as u32).to_le_bytes());
    frame.extend_from_slice(&body);
    Ok(frame)
}

pub fn decode_frame(frame: &[u8]) -> Result<HandoffRequest, String> {
    if frame.len() < 8 || &frame[..4] != MAGIC {
        return Err("bad handoff header".into());
    }
    let len = u32::from_le_bytes(frame[4..8].try_into().unwrap()) as usize;
    if len > MAX_FRAME || frame.len() != 8 + len {
        return Err("bad handoff length".into());
    }
    serde_json::from_slice(&frame[8..]).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_request() {
        let request = HandoffRequest {
            token: "0123456789abcdef0123456789abcdef".into(),
            source: r"C:\Users\me\AppData\Local\com.lightguard.desktop\drag-handoff\0123456789abcdef0123456789abcdef".into(),
            destination: r"D:\Backup".into(),
        };
        let frame = encode_frame(&request).unwrap();
        assert_eq!(decode_frame(&frame).unwrap(), request);
    }

    #[test]
    fn rejects_oversized_frame() {
        let request = HandoffRequest {
            token: "0123456789abcdef0123456789abcdef".into(),
            source: "x".repeat(MAX_FRAME),
            destination: r"D:\Backup".into(),
        };
        assert!(encode_frame(&request).is_err());
    }

    #[test]
    fn rejects_truncated_frame() {
        assert!(decode_frame(b"LGH1\x01").is_err());
    }
}
pub const HANDOFF_ROOT: &str = "drag-handoff";
const FO_COPY_VALUE: u32 = 0x0002;

pub fn handoff_token(source: &str) -> Option<&str> {
    let trimmed = source.trim_end_matches(['\\', '/']);
    let name = trimmed.rsplit(['\\', '/']).next()?;
    if name.len() != 32 || !name.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let prefix = &trimmed[..trimmed.len().saturating_sub(name.len())];
    let parent = prefix
        .trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()?;
    parent.eq_ignore_ascii_case(HANDOFF_ROOT).then_some(name)
}

pub fn should_handle(operation: u32, source: &str) -> Option<&str> {
    (operation == FO_COPY_VALUE).then(|| handoff_token(source)).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_token_from_handoff_root() {
        let source = r"C:\Users\me\AppData\Local\com.lightguard.desktop\drag-handoff\0123456789abcdef0123456789abcdef";
        assert_eq!(handoff_token(source), Some("0123456789abcdef0123456789abcdef"));
    }

    #[test]
    fn ignores_regular_folders() {
        assert_eq!(handoff_token(r"C:\Users\me\Documents\report"), None);
        assert_eq!(
            handoff_token(r"C:\Users\me\AppData\Local\com.lightguard.desktop\drag\abc"),
            None
        );
    }

    #[test]
    fn ignores_invalid_tokens() {
        assert_eq!(
            handoff_token(r"C:\x\com.lightguard.desktop\drag-handoff\short"),
            None
        );
        assert_eq!(
            should_handle(
                0x0002,
                r"C:\x\com.lightguard.desktop\drag-handoff\zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz"
            ),
            None
        );
    }

    #[test]
    fn handles_copy_only() {
        let source = r"C:\x\com.lightguard.desktop\drag-handoff\0123456789abcdef0123456789abcdef";
        assert_eq!(
            should_handle(0x0002, source),
            Some("0123456789abcdef0123456789abcdef")
        );
        assert_eq!(should_handle(0x0001, source), None);
        assert_eq!(should_handle(0x0003, source), None);
    }
}
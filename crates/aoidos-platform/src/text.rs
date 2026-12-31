//! 跨平台文本换行符规范化。

use std::borrow::Cow;

/// 将文本中的 `\r\n` 与孤立 `\r` 统一规范化为 `\n`。
///
/// 不包含 `\r` 时零分配直接借用原字符串；包含 `\r` 时按切片批量拷贝，避免逐字符 UTF-8 解码。
pub fn normalize_line_endings(input: &str) -> Cow<'_, str> {
    let bytes = input.as_bytes();
    let Some(first_cr) = input.find('\r') else {
        return Cow::Borrowed(input);
    };
    let mut output = String::with_capacity(input.len());
    let mut start = 0;
    let mut cr = first_cr;
    loop {
        output.push_str(&input[start..cr]);
        output.push('\n');
        start = if cr + 1 < bytes.len() && bytes[cr + 1] == b'\n' {
            cr + 2
        } else {
            cr + 1
        };
        if bytes.get(start) == Some(&b'\r') {
            cr = start;
        } else if let Some(offset) = input[start..].find('\r') {
            cr = start + offset;
        } else {
            break;
        }
    }
    output.push_str(&input[start..]);
    Cow::Owned(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn borrows_lf_only_text_and_normalizes_crlf_and_cr() {
        let empty = "";
        assert!(matches!(normalize_line_endings(empty), Cow::Borrowed("")));

        let lf = "line1\n中文🚀\n";
        assert!(matches!(normalize_line_endings(lf), Cow::Borrowed(text) if text == lf));

        assert_eq!(
            normalize_line_endings("a\r\nb\rc\r\n\r\n").as_ref(),
            "a\nb\nc\n\n"
        );
        assert_eq!(
            normalize_line_endings("\r\n开头\r\r\n结尾\r").as_ref(),
            "\n开头\n\n结尾\n"
        );
    }
}

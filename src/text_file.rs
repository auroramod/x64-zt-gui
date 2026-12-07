use crate::platform;
use std::path::{Path, PathBuf};

const LARGEST: u64 = 16 * 1024 * 1024;
const SNIFFED: usize = 8192;
const BYTE_ORDER_MARK: &[u8] = b"\xef\xbb\xbf";
const TEMPORARY_SUFFIX: &str = ".x64-zt-gui.tmp";

pub struct TextFile {
    pub text: String,
    pub crlf: bool,
    pub byte_order_mark: bool,
}

pub fn load(path: &Path) -> Result<TextFile, String> {
    let size = std::fs::metadata(path)
        .map_err(|error| error.to_string())?
        .len();
    if size > LARGEST {
        return Err("Too large to edit".into());
    }
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    if bytes[..bytes.len().min(SNIFFED)].contains(&0) {
        return Err("Not a text file".into());
    }
    let byte_order_mark = bytes.starts_with(BYTE_ORDER_MARK);
    let body = if byte_order_mark {
        &bytes[BYTE_ORDER_MARK.len()..]
    } else {
        &bytes[..]
    };
    let decoded = platform::decode(body);
    let crlf = decoded.contains("\r\n");
    Ok(TextFile {
        text: decoded.replace("\r\n", "\n").replace('\r', "\n"),
        crlf,
        byte_order_mark,
    })
}

pub fn save(path: &Path, file: &TextFile) -> Result<(), String> {
    let mut bytes = Vec::with_capacity(file.text.len() + BYTE_ORDER_MARK.len());
    if file.byte_order_mark {
        bytes.extend_from_slice(BYTE_ORDER_MARK);
    }
    if file.crlf {
        bytes.extend_from_slice(file.text.replace('\n', "\r\n").as_bytes());
    } else {
        bytes.extend_from_slice(file.text.as_bytes());
    }
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(TEMPORARY_SUFFIX);
    let temporary = PathBuf::from(temporary);
    std::fs::write(&temporary, &bytes).map_err(|error| error.to_string())?;
    std::fs::rename(&temporary, path).map_err(|error| {
        let _ = std::fs::remove_file(&temporary);
        error.to_string()
    })
}

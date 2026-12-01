use std::path::Path;

/// Headless Chrome truncates file URLs at '#'/'?' and misreads '%', so a checkout path
/// containing those bytes would silently fail to load the harness page.
pub fn file_url(path: &Path) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut url = String::from("file://");
    for &byte in path.to_string_lossy().as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'/') {
            url.push(byte as char);
        } else {
            url.push('%');
            url.push(HEX[(byte >> 4) as usize] as char);
            url.push(HEX[(byte & 0xf) as usize] as char);
        }
    }
    url
}

#[test]
fn encodes_reserved_bytes() {
    assert_eq!(
        file_url(Path::new("/tmp/gate#pct%test/a b.html")),
        "file:///tmp/gate%23pct%25test/a%20b.html"
    );
}

use base64::{engine::general_purpose::STANDARD, Engine};

pub fn data_url(path: &str, bytes: &[u8]) -> String {
    let mut url = format!("data:{};base64,", mime_for(path));
    STANDARD.encode_string(bytes, &mut url);
    url
}

fn mime_for(path: &str) -> &'static str {
    match path
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "gif" => "image/gif",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "svg" => "image/svg+xml",
        "css" => "text/css",
        "js" => "text/javascript",
        "json" => "application/json",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn data_url_includes_type_and_padding() {
        assert_eq!(
            super::data_url("icon.PNG", b"hi"),
            "data:image/png;base64,aGk="
        );
        assert_eq!(
            super::data_url("file", b""),
            "data:application/octet-stream;base64,"
        );
    }
}

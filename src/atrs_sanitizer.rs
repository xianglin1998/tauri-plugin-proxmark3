//! Build-time cleanup of the Proxmark3 smartcard ATR lookup table.
//!
//! The upstream `client/src/atrs.h` is generated from pcsc-tools' smartcard
//! database and four records contain links to services in a U.S.-embargoed
//! territory. App Store review rejects binaries that carry those links.
//! `build.rs` runs [`sanitize_atrs`] on that header only, compiles the client,
//! and then restores the original submodule file.

/// Hosts whose URLs must not reach the compiled client.
pub const RESTRICTED_HOSTS: &[&str] = &["ezpay.ir", "mci.ir", "irancell.ir"];

fn is_url_delimiter(byte: u8) -> bool {
    byte.is_ascii_whitespace() || matches!(byte, b'"' | b'\'' | b'\\')
}

/// Removes restricted URLs from ATR descriptions while keeping every record.
///
/// `atrs.h` stores one `{ "bytes", "description" }` record per line. Only the
/// `http://` / `https://` token linked to a restricted host is dropped from
/// each line; card identifiers, labels and the rest of the description remain
/// intact, so the lookup table stays well-formed and still recognizes the
/// cards. Returns the sanitized text and the number of removed URLs. Text
/// without restricted URLs is returned unchanged.
pub fn sanitize_atrs(source: &str) -> (String, usize) {
    let mut sanitized = String::with_capacity(source.len());
    let mut removed = 0;

    for line in source.split_inclusive('\n') {
        let bytes = line.as_bytes();
        let mut copied = 0;
        let mut index = 0;

        while index < bytes.len() {
            let scheme_len = if bytes[index..].starts_with(b"https://") {
                8
            } else if bytes[index..].starts_with(b"http://") {
                7
            } else {
                0
            };
            if scheme_len == 0 {
                // Advance by a whole UTF-8 character; descriptions may contain
                // non-ASCII text before a URL.
                let Some(character) = line[index..].chars().next() else {
                    break;
                };
                index += character.len_utf8();
                continue;
            }

            let start = index;
            index += scheme_len;
            while index < bytes.len() && !is_url_delimiter(bytes[index]) {
                index += 1;
            }
            let url = &line[start..index];
            let lower = url.to_ascii_lowercase();
            if RESTRICTED_HOSTS.iter().any(|host| lower.contains(host)) {
                // Omit only this URL token, not the record line or any other
                // text in its description.
                sanitized.push_str(&line[copied..start]);
                copied = index;
                removed += 1;
            }
        }

        sanitized.push_str(&line[copied..]);
    }

    (sanitized, removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = concat!(
        "// Smartcard lookup table\n",
        "const static atr_t AtrTable[] = {\n",
        "    { \"3B0001\", \"Example transit card\\nhttps://example.com/\" },\n",
        "    { \"3B0002\", \"EzPay card (Transport)\\nhttps://ezpay.ir/\" },\n",
        "    { \"3B0003\", \"HamrahAval SIMcard (Telecommunication)\\nhttps://mci.ir/\" },\n",
        "    { \"3B0004\", \"IR MCI simcard (Telecommunication)\\nhttps://mci.ir/\" },\n",
        "    { \"3B0005\", \"MTN IRANCELL Sim Card (Telecommunication)\\nhttp://www.irancell.ir/Portal/home/?21744/About%20Irancell\" },\n",
        "    { \"3B0006\", \"Another safe card\" },\n",
        "    {NULL, \"n/a\"}\n",
        "};\n",
    );

    #[test]
    fn removes_only_restricted_urls_and_keeps_every_record() {
        let (sanitized, removed) = sanitize_atrs(SAMPLE);
        assert_eq!(removed, 4);
        for host in RESTRICTED_HOSTS {
            assert!(!sanitized.to_ascii_lowercase().contains(host), "{host} must be gone");
        }

        // Every record, including the four affected ones, is still present.
        for id in ["3B0001", "3B0002", "3B0003", "3B0004", "3B0005", "3B0006"] {
            assert!(sanitized.contains(id), "record {id} must be kept");
        }
        for label in ["EzPay card (Transport)", "HamrahAval SIMcard", "IR MCI simcard", "MTN IRANCELL Sim Card"] {
            assert!(sanitized.contains(label), "description {label} must be kept");
        }
        assert_eq!(sanitized.lines().count(), SAMPLE.lines().count());
        assert!(sanitized.contains("Example transit card\\nhttps://example.com/"));
        assert!(sanitized.contains("Another safe card"));
        assert!(sanitized.contains("{NULL, \"n/a\"}"));
        // The line now ends with an escaped newline before the closing quote.
        assert!(sanitized.contains("\"EzPay card (Transport)\\n\""));
    }

    #[test]
    fn removes_multiple_links_without_touching_safe_ones() {
        let source = "    { \"3B01\", \"Card\\nhttps://example.com/a\\nhttps://MCI.IR/path\\nhttps://irancell.ir/Portal/home/?21744/About%20Irancell\\nMore text\" },\n";
        let (sanitized, removed) = sanitize_atrs(source);
        assert_eq!(removed, 2);
        assert!(sanitized.contains("https://example.com/a"));
        assert!(!sanitized.to_ascii_lowercase().contains("mci.ir"));
        assert!(!sanitized.to_ascii_lowercase().contains("irancell.ir"));
        assert!(sanitized.contains("\"3B01\""));
        assert!(sanitized.contains("More text"));
        assert_eq!(sanitized.lines().count(), 1);
    }

    #[test]
    fn matching_is_case_insensitive_and_idempotent() {
        let source = "    { \"3B01\", \"Card\\nhttps://EZPAY.IR/\" },\n";
        let (sanitized, removed) = sanitize_atrs(source);
        assert_eq!(removed, 1);
        assert!(sanitized.contains("\"3B01\""));
        assert!(sanitized.contains("Card\\n"));
        assert!(!sanitized.to_ascii_lowercase().contains("ezpay.ir"));

        let (again, removed_again) = sanitize_atrs(&sanitized);
        assert_eq!(removed_again, 0);
        assert_eq!(again, sanitized);
    }

    #[test]
    fn leaves_clean_tables_byte_for_byte_unchanged() {
        let source = "// header\r\n    { \"3B01\", \"Safe card\\nhttps://example.com/\" },\r\n    {NULL, \"n/a\"}\r\n";
        let (sanitized, removed) = sanitize_atrs(source);
        assert_eq!(removed, 0);
        assert_eq!(sanitized, source);
    }
}

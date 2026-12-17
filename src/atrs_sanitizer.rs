//! Build-time cleanup of the Proxmark3 smartcard ATR lookup table.
//!
//! The upstream `client/src/atrs.h` is generated from pcsc-tools' smartcard
//! database and four records contain links to services in a U.S.-embargoed
//! territory. App Store review rejects binaries that carry those links.
//! `build.rs` runs [`sanitize_atrs`] on that header only, compiles the client,
//! and then restores the original submodule file.

/// Hosts whose ATR records must not reach the compiled client.
pub const RESTRICTED_HOSTS: &[&str] = &["ezpay.ir", "mci.ir", "irancell.ir"];

/// Removes every ATR record whose line links to a restricted host.
///
/// `atrs.h` stores one `{ "bytes", "description" }` record per line and is
/// terminated by a `{NULL, "n/a"}` sentinel, so dropping whole lines keeps
/// the table valid C. Returns the sanitized text and the number of removed
/// records. Text without restricted hosts is returned unchanged.
pub fn sanitize_atrs(source: &str) -> (String, usize) {
    let mut sanitized = String::with_capacity(source.len());
    let mut removed = 0;
    for line in source.split_inclusive('\n') {
        let lower = line.to_ascii_lowercase();
        if RESTRICTED_HOSTS.iter().any(|host| lower.contains(host)) {
            removed += 1;
        } else {
            sanitized.push_str(line);
        }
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
    fn removes_only_records_with_restricted_hosts() {
        let (sanitized, removed) = sanitize_atrs(SAMPLE);
        assert_eq!(removed, 4);
        for host in RESTRICTED_HOSTS {
            assert!(!sanitized.to_ascii_lowercase().contains(host), "{host} must be gone");
        }
        assert!(sanitized.contains("Example transit card"));
        assert!(sanitized.contains("Another safe card"));
        assert!(sanitized.contains("{NULL, \"n/a\"}"));
        assert_eq!(sanitized.lines().count(), SAMPLE.lines().count() - 4);
    }

    #[test]
    fn matching_is_case_insensitive_and_idempotent() {
        let source = "    { \"3B01\", \"Card\\nhttps://EZPAY.IR/\" },\n";
        let (sanitized, removed) = sanitize_atrs(source);
        assert_eq!(removed, 1);
        assert!(sanitized.is_empty());

        let (again, removed_again) = sanitize_atrs(&sanitized);
        assert_eq!(removed_again, 0);
        assert_eq!(again, sanitized);
    }

    #[test]
    fn leaves_clean_tables_byte_for_byte_unchanged() {
        let source = "// header\r\n    { \"3B01\", \"Safe card\" },\r\n    {NULL, \"n/a\"}\r\n";
        let (sanitized, removed) = sanitize_atrs(source);
        assert_eq!(removed, 0);
        assert_eq!(sanitized, source);
    }
}

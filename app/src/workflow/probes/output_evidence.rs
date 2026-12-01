pub(crate) fn version_evidence(bytes: &[u8]) -> String {
    // Only digits and periods from a bounded numeric version are surfaced.
    let text = String::from_utf8_lossy(bytes);
    let version = text.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        while let Some(word) = words.next() {
            if word
                .trim_matches([':', '=', ',', '(', ')'])
                .eq_ignore_ascii_case("version")
            {
                return words.find(|word| {
                    word.len() <= 32
                        && word.contains('.')
                        && word.bytes().all(|b| b.is_ascii_digit() || b == b'.')
                });
            }
        }
        None
    });
    match version {
        Some(v) => format!("Read-only probe exited 0; version {v}"),
        None => "Read-only help/version probe exited 0; solver execution was not tested".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn output_redacts_arbitrary_strings() {
        let evidence =
            version_evidence(b"secret_key=do-not-display model-private-name version 1.2.3");
        assert!(evidence.contains("1.2.3"));
        assert!(!evidence.contains("secret") && !evidence.contains("model-private"));
    }
    #[test]
    fn numeric_help_defaults_are_not_reported_as_versions() {
        let evidence = version_evidence(b"Help: tolerance default 0.25");
        assert!(!evidence.contains("version 0.25"));
        assert!(evidence.contains("exited 0"));
    }
}

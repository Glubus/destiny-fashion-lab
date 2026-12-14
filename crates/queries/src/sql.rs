//! Loading of the `.sql` files.

/// `source` of a `.sql` file without its leading `--` comment lines (the
/// documentation of the file), for the database to read.
pub(crate) const fn body(source: &'static str) -> &'static str {
    let bytes = source.as_bytes();
    let mut start = 0;
    while start + 1 < bytes.len() && bytes[start] == b'-' && bytes[start + 1] == b'-' {
        while start < bytes.len() && bytes[start] != b'\n' {
            start += 1;
        }
        start += 1;
    }
    if start > bytes.len() {
        start = bytes.len();
    }
    source.split_at(start).1
}

#[cfg(test)]
mod tests {
    use super::body;

    #[test]
    fn drops_the_leading_comments_only() {
        assert_eq!(
            body("-- one\n--\n-- two\nSELECT 1 -- kept\n"),
            "SELECT 1 -- kept\n"
        );
    }

    #[test]
    fn a_file_without_comments_is_unchanged() {
        assert_eq!(body("SELECT 1"), "SELECT 1");
    }

    #[test]
    fn a_file_of_comments_is_empty() {
        assert_eq!(body("-- only"), "");
    }
}

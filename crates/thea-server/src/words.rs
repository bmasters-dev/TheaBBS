//! Small helpers for the words the board writes.

/// "1 credit", "5 credits", "0 credits".
pub fn count(n: impl std::fmt::Display, one: &str, many: &str) -> String {
    let n = n.to_string();
    if n == "1" || n == "-1" {
        format!("{n} {one}")
    } else {
        format!("{n} {many}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_is_singular() {
        assert_eq!(count(1u64, "file", "files"), "1 file");
        assert_eq!(count(0i64, "file", "files"), "0 files");
        assert_eq!(count(-1i64, "credit", "credits"), "-1 credit");
        assert_eq!(count(7usize, "post", "posts"), "7 posts");
        assert_eq!(count(10u32, "post", "posts"), "10 posts");
    }
}

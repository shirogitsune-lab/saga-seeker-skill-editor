pub const SAMPLE: &str = "日本語・かな・ｶﾅ・か\u{3099}・𠮷・🙂";
pub const NAME: &str = "日本語.txt";

pub fn check(value: &str) -> &'static str {
    match value {
        "" => "入力してください",
        SAMPLE => "全文一致",
        "日本語" => "日本語のみ一致",
        _ => "不一致",
    }
}

pub fn selected(path: Option<&std::path::Path>, expected: &std::path::Path) -> &'static str {
    match path {
        None => "取消",
        Some(value) if value == expected => "選択",
        Some(_) => "対象外",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_exact_sequence_without_normalization() {
        assert_eq!(check(SAMPLE), "全文一致");
        assert_ne!(check(&SAMPLE[.."日本語".len()]), check(SAMPLE));
        assert_eq!(check(""), "入力してください");
        assert_eq!(check(&SAMPLE.replace("か\u{3099}", "が")), "不一致");
        assert_eq!(check("日本語日本語"), "不一致");
        assert_eq!(check("日本語"), "日本語のみ一致");
    }

    #[test]
    fn distinguishes_cancel_and_unexpected_location_without_reading_files() {
        let expected = std::path::Path::new("test").join(NAME);
        assert_eq!(selected(None, &expected), "取消");
        assert_eq!(selected(Some(&expected), &expected), "選択");
        assert_eq!(
            selected(Some(std::path::Path::new(NAME)), &expected),
            "対象外"
        );
    }
}

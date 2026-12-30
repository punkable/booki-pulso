//! Ids exposed to the preferences page are opaque local selections, never MMDevice paths.
#[derive(Debug, PartialEq)]
pub enum Input<'a> {
    Console,
    Communications,
    Fixed(&'a str),
}
pub fn selection(value: &str) -> Option<Input<'_>> {
    match value {
        "" => Some(Input::Console),
        "communications" => Some(Input::Communications),
        s if s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()) => Some(Input::Fixed(s)),
        _ => None,
    }
}
pub fn label(value: &str) -> String {
    value
        .chars()
        .filter(|c| !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .take(90)
        .collect::<String>()
        .trim()
        .into()
}
pub fn intensity(value: &str) -> Option<f32> {
    match value {
        "light" => Some(0.45),
        "" | "balanced" => Some(0.75),
        "strong" => Some(1.),
        _ => None,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_or_lost_selection_is_never_an_implicit_default() {
        assert_eq!(selection(""), Some(Input::Console));
        assert_eq!(selection("communications"), Some(Input::Communications));
        assert!(matches!(selection(&"f".repeat(64)), Some(Input::Fixed(_))));
        for bad in ["default", " ", "abc", "mic\tidentifier", "--install"] {
            assert_eq!(selection(bad), None);
        }
    }
    #[test]
    fn names_and_controls_are_bounded() {
        assert_eq!(label("USB\tMic\n\u{202e} "), "USBMic");
        assert_eq!(label(&"á".repeat(150)).chars().count(), 90);
        assert_eq!(intensity(""), Some(0.75));
        assert_eq!(intensity("NaN"), None);
    }
}

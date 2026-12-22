/// Languages the user can pick, most common first.
pub const LANGUAGES: [&str; 40] = [
    "English",
    "Spanish",
    "Portuguese",
    "French",
    "German",
    "Italian",
    "Russian",
    "Ukrainian",
    "Polish",
    "Turkish",
    "Arabic",
    "Hebrew",
    "Persian",
    "Hindi",
    "Urdu",
    "Bengali",
    "Tamil",
    "Telugu",
    "Marathi",
    "Chinese (Simplified)",
    "Chinese (Traditional)",
    "Cantonese",
    "Japanese",
    "Korean",
    "Vietnamese",
    "Thai",
    "Indonesian",
    "Malay",
    "Filipino",
    "Dutch",
    "Swedish",
    "Danish",
    "Norwegian",
    "Finnish",
    "Greek",
    "Czech",
    "Romanian",
    "Hungarian",
    "Bulgarian",
    "Croatian",
];

/// The list's name for a language as a model writes it: "spanish", "Mexican Spanish", "Chinese".
pub fn find(name: &str) -> Option<&'static str> {
    let name = name.trim().trim_end_matches(['.', ':']).to_lowercase();
    let known =
        |test: &dyn Fn(&str) -> bool| LANGUAGES.iter().find(|l| test(&l.to_lowercase())).copied();
    known(&|l| l == name)
        .or_else(|| known(&|l| name.split_whitespace().next_back() == Some(l)))
        .or_else(|| known(&|l| name.split_whitespace().next() == Some(l)))
        .or(match name.as_str() {
            "chinese" | "mandarin" | "mandarin chinese" => Some("Chinese (Simplified)"),
            "tagalog" => Some("Filipino"),
            "farsi" => Some("Persian"),
            _ => None,
        })
}

/// A guess from the text alone, for engines that don't name the language. None if it isn't sure,
/// which is common for short messages.
pub fn guess(text: &str) -> Option<&'static str> {
    let info = whatlang::detect(text)?;
    info.is_reliable()
        .then(|| find(info.lang().eng_name()))
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_name_a_model_gives() {
        assert_eq!(find("spanish"), Some("Spanish"));
        assert_eq!(find("Mexican Spanish"), Some("Spanish"));
        assert_eq!(find("Portuguese (Brazil)"), Some("Portuguese"));
        assert_eq!(find("Mandarin"), Some("Chinese (Simplified)"));
        assert_eq!(find("Hola amigo, how are you"), None);
    }

    #[test]
    fn guesses_only_when_sure() {
        assert_eq!(guess("草 それはやばいw"), Some("Japanese"));
        assert_eq!(guess("ok"), None);
    }
}

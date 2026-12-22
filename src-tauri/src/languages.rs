use whatlang::{Detector, Lang};
use windows::{
    Win32::Globalization::{
        GetLocaleInfoEx, GetLocaleInfoW, GetUserDefaultUILanguage, LOCALE_SENGLISHLANGUAGENAME,
        MAPPING_ENUM_OPTIONS, MAPPING_PROPERTY_BAG, MappingFreePropertyBag, MappingFreeServices,
        MappingGetServices, MappingRecognizeText,
    },
    core::{GUID, HSTRING},
};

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

/// The language Windows shows its own menus in, if it is on the list.
pub fn of_windows() -> Option<&'static str> {
    named(unsafe { GetUserDefaultUILanguage() })
}

fn named(id: u16) -> Option<&'static str> {
    // Windows calls both kinds "Chinese".
    if id & 0x3ff == 0x04 {
        let traditional = matches!(id, 0x0404 | 0x0c04 | 0x1404 | 0x7c04);
        return find(if traditional {
            "chinese (traditional)"
        } else {
            "chinese (simplified)"
        });
    }
    let mut name = [0; 80];
    let length = unsafe { GetLocaleInfoW(id.into(), LOCALE_SENGLISHLANGUAGENAME, Some(&mut name)) };
    find(&english(&name, length)?)
}

/// The name that Windows wrote there.
fn english(name: &[u16], length: i32) -> Option<String> {
    let end = usize::try_from(length - 1).ok()?; // it ends in a zero
    Some(String::from_utf16_lossy(&name[..end]))
}

/// A guess from the text alone, for engines that don't name the language. `to` is what it was
/// translated into. The list is there if it isn't sure: all that it can be, or nothing if there is no
/// way to tell.
pub fn guess(
    text: &str,
    translation: &str,
    to: &str,
) -> (Option<&'static str>, Option<Vec<&'static str>>) {
    let sure = sure(text);
    let mut ranked = ranked(text);
    let maybe_to = ranked.is_empty() || ranked.contains(&to);
    if same_words(text, translation) && (sure.is_some() || maybe_to) {
        return (sure, None); // "ok" can be anything, and needs no translation
    }
    let first = ranked.first().copied();
    // It was translated, so it was hardly in that language.
    ranked.retain(|l| *l != to);
    let is_chinese = |l: Option<&str>| l.is_some_and(|l| l.starts_with("Chinese"));
    match sure {
        // Only Windows tells the two kinds of Chinese apart.
        Some(_) if is_chinese(sure) && is_chinese(first) => (first.filter(|l| *l != to), None),
        Some(_) => (sure.filter(|l| *l != to), None),
        None => (ranked.first().copied(), Some(ranked)),
    }
}

/// Where the text leaves a doubt, the language that is usual in the chat is a better guess, if it can
/// be that at all.
pub fn settled(
    from: Option<&'static str>,
    doubt: Option<&[&'static str]>,
    usual: Option<&str>,
) -> Option<&'static str> {
    let fits = |l: &&'static str| doubt.is_some_and(|all| all.is_empty() || all.contains(l));
    usual.and_then(find).filter(fits).or(from)
}

/// Whether only the capitals and the punctuation differ.
pub fn same_words(one: &str, other: &str) -> bool {
    let words = |text: &str| -> String {
        let letters = text.chars().filter(|c| c.is_alphanumeric());
        letters.flat_map(char::to_lowercase).collect()
    };
    words(one) == words(other)
}

/// None for most short messages.
fn sure(text: &str) -> Option<&'static str> {
    let on_the_list = |l: &Lang| find(l.eng_name()).is_some();
    let all = Lang::all().iter().copied().filter(on_the_list).collect();
    let info = Detector::with_allowlist(all).detect(text)?;
    info.is_reliable()
        .then(|| find(info.lang().eng_name()))
        .flatten()
}

/// What Windows takes it for, most likely first. For a few words that can be a similar language, or
/// nothing.
fn ranked(text: &str) -> Vec<&'static str> {
    const DETECTION: GUID = GUID::from_u128(0xcf7e00b1_909b_4d95_a8f4_611f7c377702);
    let text: Vec<u16> = text.encode_utf16().collect();
    let mut id = DETECTION;
    let options = MAPPING_ENUM_OPTIONS {
        Size: size_of::<MAPPING_ENUM_OPTIONS>(),
        pGuid: &mut id,
        ..Default::default()
    };
    let mut found = MAPPING_PROPERTY_BAG {
        Size: size_of::<MAPPING_PROPERTY_BAG>(),
        ..Default::default()
    };
    let (mut service, mut count) = (std::ptr::null_mut(), 0);
    let mut codes = Vec::new();
    unsafe {
        if MappingGetServices(Some(&options), &mut service, &mut count).is_err() || count == 0 {
            return codes;
        }
        if MappingRecognizeText(service, &text, 0, None, &mut found).is_ok() {
            let range = found.prgResultRanges.as_ref();
            if let Some(range) = range.filter(|r| found.dwRangesCount > 0 && !r.pData.is_null()) {
                // "sv", "da", each ends in a zero, and so does the list.
                let length = range.dwDataSize as usize / 2;
                let data = std::slice::from_raw_parts(range.pData.cast::<u16>(), length);
                codes = data
                    .split(|u| *u == 0)
                    .filter_map(|code| coded(&String::from_utf16_lossy(code)))
                    .collect();
            }
            let _ = MappingFreePropertyBag(&found);
        }
        let _ = MappingFreeServices(service);
    }
    codes
}

/// The list's name for a code like "sv".
fn coded(code: &str) -> Option<&'static str> {
    if code.is_empty() {
        return None;
    }
    if code.starts_with("zh") {
        let traditional = code.starts_with("zh-Hant");
        return find(if traditional {
            "chinese (traditional)"
        } else {
            "chinese (simplified)"
        });
    }
    let mut name = [0; 80];
    let code = HSTRING::from(code);
    let length = unsafe { GetLocaleInfoEx(&code, LOCALE_SENGLISHLANGUAGENAME, Some(&mut name)) };
    find(&english(&name, length)?)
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
    fn knows_the_languages_of_windows() {
        let ids = [
            (0x0409, "English"),
            (0x080a, "Spanish"),
            (0x040d, "Hebrew"),
            (0x0414, "Norwegian"),
            (0x0416, "Portuguese"),
            (0x0464, "Filipino"),
            (0x0429, "Persian"),
            (0x0804, "Chinese (Simplified)"),
            (0x0404, "Chinese (Traditional)"),
        ];
        for (id, name) in ids {
            assert_eq!(named(id), Some(name), "{id:#x}");
        }
        assert_eq!(named(0x0436), None, "Afrikaans is not on the list");
    }

    #[test]
    fn knows_the_language_of_a_message() {
        for (text, language) in [
            (
                "okej men då kan jag skriva till på svenska utan problem?",
                "Swedish",
            ),
            ("草 それはやばいw", "Japanese"),
            ("jaja no mames wey, vamos mañana", "Spanish"),
            ("ich komme gleich nach Hause", "German"),
            ("ты где сейчас?", "Russian"),
            ("이따가 봐", "Korean"),
            ("我們明天見面吧，這個週末", "Chinese (Traditional)"),
            ("我们明天见面吧，这个周末", "Chinese (Simplified)"),
        ] {
            let (from, _) = guess(text, "something in English", "English");
            assert_eq!(from, Some(language), "{text}");
        }
    }

    #[test]
    fn the_language_of_the_chat_settles_a_doubt() {
        let in_chat = |text, usual| {
            let (from, doubt) = guess(text, "something in English", "English");
            settled(from, doubt.as_deref(), Some(usual))
        };
        // Windows takes this for Danish, and can't tell for the other.
        assert_eq!(in_chat("tack så mycket", "Swedish"), Some("Swedish"));
        assert_eq!(in_chat("hej hej", "Swedish"), Some("Swedish"));
        assert_eq!(in_chat("hej hej", ""), None);
        // This can't be Swedish, wherever it was written.
        assert_eq!(in_chat("ты где?", "Swedish"), Some("Russian"));
        let long = "ich komme gleich nach Hause, dann können wir zusammen essen";
        assert_eq!(in_chat(long, "Dutch"), Some("German"));
    }

    #[test]
    fn what_needed_no_translation_is_not_guessed() {
        let guess = |text, translation| guess(text, translation, "English");
        assert_eq!(guess("ok", "OK!"), (None, None));
        assert_eq!(guess("", ""), (None, None));
        assert_eq!(guess("😂😂", "😂😂"), (None, None));
        let english = "see you tomorrow at the station, I will bring the tickets";
        assert_eq!(guess(english, english), (Some("English"), None));
        assert_eq!(guess(english, "See you there"), (None, None));
        // Not everything that comes back as it was is English.
        let (from, others) = guess("tack så mycket", "Tack så mycket");
        assert!(from.is_some() && others.unwrap().contains(&"Swedish"));
        let (from, others) = guess("good nite m8", "Good night, mate");
        assert!(from != Some("English") && !others.unwrap().contains(&"English"));
    }
}

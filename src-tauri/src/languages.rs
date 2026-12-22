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

/// The language Windows shows its own menus in, or English if it isn't on the list.
pub fn of_windows() -> &'static str {
    named(unsafe { GetUserDefaultUILanguage() }).unwrap_or("English")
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

/// A guess for engines that don't name the language. `to` is what it was translated into. The list is
/// there if it isn't sure: all that it can be, or nothing if there is no way to tell.
pub fn guess(
    text: &str,
    translation: &str,
    to: &str,
) -> (Option<&'static str>, Option<Vec<&'static str>>) {
    let mut ranked = ranked(text);
    let first = ranked.first().copied();
    let is_chinese = |l: &str| l.starts_with("Chinese");
    let best = best(text).map(|best| match first {
        // Only Windows tells the two kinds of Chinese apart.
        Some(first) if is_chinese(best.language) && is_chinese(first) => Best {
            language: first,
            ..best
        },
        _ => best,
    });

    // The engine also rewords what is in `to` already, but then most of the words stay.
    let is_best = best.as_ref().is_some_and(|b| b.language == to);
    let is_sure = best.as_ref().is_some_and(|b| b.is_sure);
    let is_possible = is_best || ranked.contains(&to) || (first.is_none() && !is_sure);
    let enough = if is_best { 0.5 } else { 0.7 };
    if is_best && first.is_none_or(|l| l == to)
        || is_possible && words_kept(text, translation) >= enough
    {
        return (find(to), None);
    }

    ranked.retain(|l| *l != to);
    let best = best.filter(|b| b.language != to);
    if let Some(best) = best.as_ref().filter(|b| b.is_sure) {
        return (Some(best.language), None);
    }
    let best = best
        .filter(|b| ranked.contains(&b.language) || (first.is_none() && b.confidence >= 0.1))
        .map(|b| b.language)
        .or(ranked.first().copied())
        .or(first.filter(|l| *l == to));
    (best, Some(ranked))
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

/// How much of the text is still there in the translation, from 0 to 1. Without names and numbers,
/// because those stay in any language.
fn words_kept(text: &str, translation: &str) -> f64 {
    let words = |text: &str| -> Vec<String> {
        let text = text.replace(['\'', '’'], "");
        let words = text.split(|c: char| !c.is_alphanumeric());
        words.filter(|w| !w.is_empty()).map(String::from).collect()
    };
    let lower =
        |all: Vec<String>| -> Vec<String> { all.iter().map(|w| w.to_lowercase()).collect() };
    let has_small = text.contains(char::is_lowercase);
    let mut all = words(text);
    let mut place = 0;
    all.retain(|word| {
        place += 1;
        let is_name = has_small && place > 1 && word.starts_with(char::is_uppercase);
        !is_name && !word.contains(char::is_numeric)
    });
    let (all, mut there) = (lower(all), lower(words(translation)));
    let kept = all.iter().filter(|word| {
        let place = there.iter().position(|w| w == *word);
        place.map(|i| there.swap_remove(i)).is_some()
    });
    kept.count() as f64 / all.len().max(1) as f64
}

struct Best {
    language: &'static str,
    confidence: f64,
    /// Not for most short messages.
    is_sure: bool,
}

/// What the letters and their order look like most.
fn best(text: &str) -> Option<Best> {
    let on_the_list = |l: &Lang| find(l.eng_name()).is_some();
    let all = Lang::all().iter().copied().filter(on_the_list).collect();
    let info = Detector::with_allowlist(all).detect(text)?;
    Some(Best {
        language: find(info.lang().eng_name())?,
        confidence: info.confidence(),
        is_sure: info.is_reliable(),
    })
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
        assert_eq!(guess("ok", "OK!"), (Some("English"), None));
        assert_eq!(guess("", "").0, None);
        assert_eq!(guess("😂😂", "😂😂").0, None);
        let english = "see you tomorrow at the station, I will bring the tickets";
        assert_eq!(guess(english, english), (Some("English"), None));
        assert_eq!(guess(english, "See you there"), (Some("English"), None));
        // Not everything that comes back as it was is English.
        let (from, others) = guess("tack så mycket", "Tack så mycket");
        assert!(from.is_some() && others.unwrap().contains(&"Swedish"));
    }

    /// As the local model did with these. It rewords about four of ten messages that need no
    /// translation.
    #[test]
    fn what_was_only_reworded_was_in_that_language() {
        for (text, new, to) in [
            (
                "cool thing is Windows has translations for free",
                "Cool thing: Windows has translations for free.",
                "English",
            ),
            (
                "The rooms in this hotel are pretty basic.",
                "The rooms at this hotel are pretty basic.",
                "English",
            ),
            (
                "i just came by to say i'm sorry",
                "I just stopped by to say I'm sorry.",
                "English",
            ),
            ("hello there", "Hello there!", "English"),
            (
                "ich glaube das reicht jetzt langsam",
                "Ich glaube, das reicht jetzt.",
                "German",
            ),
        ] {
            assert_eq!(guess(text, new, to).0, find(to), "{text}");
        }
        // Similar languages share words too.
        for (text, new, to, from) in [
            (
                "hvorfor tog det så lang tid?",
                "Varför tog det så lång tid?",
                "Swedish",
                "Danish",
            ),
            (
                "nunca ouvi você reclamar de nada",
                "Nunca te he oído quejarte de nada.",
                "Spanish",
                "Portuguese",
            ),
        ] {
            assert_eq!(guess(text, new, to).0, Some(from), "{text}");
        }
    }

    #[test]
    fn counts_the_words_that_stay() {
        assert_eq!(words_kept("I'm so tired", "im SO tired!"), 1.0);
        assert_eq!(words_kept("no no no yes", "no, yes"), 0.5);
        assert_eq!(words_kept("hola", "hello"), 0.0);
        assert_eq!(words_kept("", "hello"), 0.0);
        // Names and numbers are the same in any language.
        let (text, new) = ("Gracias Pedro y Ana 12", "Thanks Pedro and Ana 12");
        assert_eq!(words_kept(text, new), 0.0);
        assert_eq!(words_kept("OK THAT IS FINE", "OK, that is fine"), 1.0);
    }
}

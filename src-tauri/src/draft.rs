//! Rules for what may be typed into someone's text box.

use unicode_segmentation::UnicodeSegmentation;

/// Text that a chat app turns into something else while it is typed: a mention, a channel, an emoji
/// or code. Typing it again would lose it, or open a menu that takes the next Enter.
pub fn is_plain(text: &str) -> bool {
    if text.starts_with('/') || text.contains(['`', '\u{fffc}']) {
        return false;
    }
    let mut before = ' ';
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let opens = matches!(c, '@' | '#' | ':') && !before.is_alphanumeric() && before != '/';
        if opens
            && chars
                .peek()
                .is_some_and(|n| n.is_alphanumeric() || *n == '_')
        {
            // ":D" and ":3" are faces. Discord's emoji menu needs two characters after the colon.
            let word = chars
                .clone()
                .take_while(|n| n.is_alphanumeric() || *n == '_')
                .count();
            if c != ':' || word > 1 {
                return false;
            }
        }
        before = c;
    }
    true
}

/// How much of the text can stay when it becomes `new`: all of it if a translation is added below,
/// or else the first lines that are the same.
pub fn kept(now: &str, new: &str) -> usize {
    let (now, new) = (now.as_bytes(), new.as_bytes());
    let same = now.iter().zip(new).take_while(|(a, b)| a == b).count();
    let ends_line = |text: &[u8]| text.get(same).is_none_or(|c| *c == b'\n');
    if ends_line(now) && ends_line(new) {
        return same;
    }
    now[..same].iter().rposition(|c| *c == b'\n').unwrap_or(0)
}

/// Whether the translation has the same links as the original, and still has all of its emoji.
pub fn keeps_all(original: &str, translation: &str) -> bool {
    let links = |text: &str| {
        // The words of "[a link](https://a.b)" are for translating.
        let text = text.replace("](", "] (");
        let words = text.split_whitespace().map(|w| w.trim_matches(PUNCTUATION));
        let mut found: Vec<_> = words.filter(|w| is_link(w)).map(String::from).collect();
        found.sort();
        found
    };
    // Whole emoji: a flag is two characters, a family up to seven.
    let emoji = |text: &str| -> Vec<String> {
        let all = text.graphemes(true).filter(|g| g.chars().any(is_emoji));
        all.map(|g| g.replace('\u{fe0f}', "")).collect()
    };
    let mut left = emoji(translation);
    links(original) == links(translation)
        && emoji(original).iter().all(|e| {
            let place = left.iter().position(|l| l == e);
            place.map(|i| left.swap_remove(i)).is_some()
        })
}

/// "https://a.b", and also "discord.gg/abc" and "example.com", but not "node.js" or "ok.thanks".
fn is_link(word: &str) -> bool {
    if word.contains("://") {
        return true;
    }
    let (host, path) = word
        .split_once('/')
        .map_or((word, false), |(host, _)| (host, true));
    let Some((name, end)) = host.rsplit_once('.') else {
        return false;
    };
    let is_host = !name.is_empty() && end.len() > 1 && end.chars().all(|c| c.is_ascii_alphabetic());
    let of_a_country = end.len() == 2 && name.contains('.'); // "example.co.uk"
    is_host && (path || of_a_country || COMMON_ENDINGS.contains(&end.to_lowercase().as_str()))
}

const COMMON_ENDINGS: [&str; 8] = ["com", "net", "org", "gg", "io", "tv", "dev", "app"];

/// What may stand around a link in a sentence.
const PUNCTUATION: [char; 16] = [
    '.', ',', ';', ':', '!', '?', '(', ')', '"', '\'', '¿', '¡', '。', '、', '！', '？',
];

fn is_emoji(c: char) -> bool {
    // U+20E3 is the key around "1️⃣".
    matches!(c, '\u{20e3}' | '\u{1f000}'..='\u{1faff}' | '\u{2600}'..='\u{27bf}' | '\u{2b00}'..='\u{2bff}')
}

/// The text box's content as the user sees it. Editors add invisible marks and a final line break.
pub fn visible(raw: &str) -> String {
    lines(raw).trim_end_matches('\n').to_string()
}

/// The same with the line breaks at the end.
pub fn lines(raw: &str) -> String {
    raw.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace(['\u{feff}', '\u{200b}'], "")
        .replace('\u{a0}', " ")
}

/// How often the right arrow has to be pressed to pass this.
pub fn steps(text: &str) -> i32 {
    text.graphemes(true).count() as i32
}

/// The part of a window title that names the chat: "(3) Discord | @Mateo" → "@Mateo".
pub fn chat_name(title: &str) -> String {
    let mut rest = title.trim();
    // The unread count and dot come and go while the chat stays the same.
    while let Some(next) = rest.strip_prefix(['•', '●', '*', '!']).or_else(|| {
        let (count, after) = rest.strip_prefix('(')?.split_once(')')?;
        count
            .chars()
            .all(|c| c.is_ascii_digit() || c == '+')
            .then_some(after)
    }) {
        rest = next.trim_start();
    }
    let even = rest.replace(['–', '—', '|'], "-");
    let parts: Vec<_> = even
        .split(" - ")
        .map(str::trim)
        .filter(|p| !p.is_empty() && !p.eq_ignore_ascii_case("discord") && !is_count(p))
        .collect();
    if parts.is_empty() {
        rest.to_string()
    } else {
        parts.join(" · ")
    }
}

/// "(3)" or "3 new items", which other apps have in the middle or at the end.
fn is_count(part: &str) -> bool {
    let part = part.trim_matches(['(', ')']);
    let words = part.trim_start_matches(|c: char| c.is_ascii_digit() || c == '+');
    words.len() < part.len() && matches!(words.trim(), "" | "new item" | "new items" | "unread")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_may_be_typed() {
        for text in [
            "yeah tomorrow works, same time?",
            "gg :D see you at 10:30 :)",
            "look https://example.com/a#b lol",
            "mail me at a@b.com",
            "草 それはやばいw",
            "we won 3:0 :3",
        ] {
            assert!(is_plain(text), "{text}");
        }
    }

    #[test]
    fn anything_the_chat_app_would_convert_is_left_alone() {
        for text in [
            "hey @Mateo",
            "see #general",
            "nice :joy:",
            "ok :sm",
            "run `ls`",
            "/shrug",
            "a \u{fffc} b",
        ] {
            assert!(!is_plain(text), "{text}");
        }
    }

    #[test]
    fn only_what_changes_is_typed() {
        for (now, new, stays) in [
            ("Hello.", "Hello.\nHallo.", "Hello."),
            ("Hello.\nHallo.", "Hello.", "Hello."),
            ("Hello.\nHallo.", "Hello.\nHola.", "Hello."),
            ("a\n\nb", "a\n\nb\nc\n\nd", "a\n\nb"),
            ("ok\nsee you", "ok\nbis dann", "ok"),
            ("Hello.", "Hallo.", ""),
            ("ok", "okay", ""),
            ("é", "è", ""), // the same first byte
            ("a\né", "a\nè", "a"),
            ("same", "same", "same"),
        ] {
            assert_eq!(&now[..kept(now, new)], stays, "{now:?} {new:?}");
        }
    }

    #[test]
    fn links_must_stay_exactly_as_they_were() {
        let original = "see https://a.com/x ok";
        assert!(keeps_all(original, "mira https://a.com/x vale"));
        assert!(keeps_all(original, "mira esto: https://a.com/x."));
        assert!(!keeps_all(original, "mira a.com vale"));
        assert!(!keeps_all(original, "mira https://a.com/x.evil vale"));
        assert!(!keeps_all(original, "mira https://a.com/xを"));
        assert!(!keeps_all("hello", "hola https://evil.example"));
        assert!(!keeps_all("see example.com", "mira ejemplo.com"));
        let named = "[click here](https://a.com/x)!";
        assert!(keeps_all(named, "¡[haz clic aquí](https://a.com/x)!"));
        assert!(!keeps_all(named, "[haz clic aquí](https://a.com/y)"));
        assert!(!keeps_all("see example.co.uk", "mira eso"));
        assert!(!keeps_all("join discord.gg/abc", "únete a discord.gg/abd"));
        assert!(keeps_all(
            "join (discord.gg/abc)!",
            "¡únete a discord.gg/abc!"
        ));
        assert!(keeps_all(
            "ok.thanks, 3.5 is fine e.g. now",
            "vale, gracias, 3,5 va bien"
        ));
    }

    #[test]
    fn emoji_must_not_get_lost() {
        assert!(keeps_all("lol 😂😂 ok", "jaja 😂😂 vale 👍"));
        assert!(!keeps_all("lol 😂😂 ok", "jaja 😂 vale"));
        assert!(!keeps_all("go 🇺🇸", "vamos 🇸🇺"));
        assert!(keeps_all("love ❤️", "amor ❤"));
        assert!(!keeps_all("1️⃣ first", "1 primero"));
    }

    #[test]
    fn editor_marks_are_not_part_of_the_draft() {
        assert_eq!(visible("\u{feff}hola\r\nqué tal\n"), "hola\nqué tal");
        assert_eq!(visible("\u{feff}\n"), "");
    }

    #[test]
    fn the_chat_name_ignores_unread_marks() {
        assert_eq!(chat_name("(3) Discord | @Mateo"), "@Mateo");
        assert_eq!(
            chat_name("● Discord | #general | Friends"),
            "#general · Friends"
        );
        assert_eq!(chat_name("• (9+) Discord | @Mateo"), "@Mateo");
        assert_eq!(
            chat_name("#general | Friends - Discord"),
            "#general · Friends"
        );
        assert_eq!(
            chat_name("! general (Channel) - Acme - 3 new items - Slack"),
            "general (Channel) · Acme · Slack"
        );
        assert_eq!(chat_name("Mateo – (12)"), "Mateo");
        assert_eq!(chat_name("Room 12 – 7 friends"), "Room 12 · 7 friends");
        assert_eq!(chat_name("Discord"), "Discord");
        assert_eq!(chat_name("(hi) there"), "(hi) there");
    }
}

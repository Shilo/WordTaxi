//! Finds the message under the pointer among words that were read off the screen.

#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub text: String,
    pub area: Area,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// Words side by side, with nothing but spaces between them.
#[derive(Debug, Clone)]
struct Line {
    words: Vec<Word>,
    area: Area,
    /// A time stood apart at its end: "Mateo   10:05 PM".
    clock: bool,
}

/// The text of the paragraph at this spot, and where it is. Lines of one paragraph start (or end) at
/// the same place and follow closely.
pub fn message_at(lines: &[Vec<Word>], x: f32, y: f32) -> Option<(String, Area)> {
    let areas = lines.iter().filter_map(|l| around(l));
    let mut heights: Vec<f32> = areas.map(|a| a.bottom - a.top).collect();
    heights.sort_by(f32::total_cmp);
    // Lines without tall letters look smaller than they are, so not the middle one.
    let size = *heights.get(heights.len() * 3 / 4)?;

    let mut groups: Vec<Vec<Line>> = Vec::new();
    for line in split(lines, size) {
        let above = |g: &&mut Vec<Line>| g.last().is_some_and(|last| follows(last, &line, size));
        match groups.iter_mut().find(above) {
            Some(group) => group.push(line),
            None => groups.push(vec![line]),
        }
    }
    let margin = size / 2.0;
    let all: Vec<Area> = groups.iter().flatten().map(|l| l.area).collect();
    let mut group = groups.into_iter().find(|g| {
        join(g.iter().map(|l| l.area)).is_some_and(|a| {
            (a.left - margin..=a.right + margin).contains(&x)
                && (a.top - margin..=a.bottom + margin).contains(&y)
        })
    })?;
    // The author's name and the time, right above the message.
    if group.len() > 1 && group[0].clock {
        group.remove(0);
    }
    let area = join(group.iter().map(|l| l.area))?;
    // How far lines reach here before they are wrapped, going by the longest one.
    let column = all
        .iter()
        .filter(|a| (a.left - area.left).abs() < size * 1.5);
    let edge = column.map(|a| a.right).fold(area.right, f32::max);
    let text = text_of(&group, edge, size);
    let says_something = text.chars().any(char::is_alphanumeric);
    says_something.then_some((text, area))
}

/// Puts what is on one row together, then cuts it where a wide gap shows another column. From the
/// top down.
fn split(lines: &[Vec<Word>], size: f32) -> Vec<Line> {
    let mut rows: Vec<Vec<(Area, &Vec<Word>)>> = Vec::new();
    for line in lines {
        let Some(area) = around(line) else {
            continue;
        };
        match rows.iter_mut().find(|row| same_row(row[0].0, area)) {
            Some(row) => row.push((area, line)),
            None => rows.push(vec![(area, line)]),
        }
    }
    let mut found = Vec::new();
    for mut row in rows {
        row.sort_by(|a, b| a.0.left.total_cmp(&b.0.left));
        let mut words: Vec<Word> = Vec::new();
        for word in row.into_iter().flat_map(|(_, line)| line) {
            if words.last().is_some_and(|l| gap(l, word) > size * 1.5) {
                found.extend(line_of(std::mem::take(&mut words), size));
            }
            words.push(word.clone());
        }
        found.extend(line_of(words, size));
    }
    found.sort_by(|a, b| a.area.top.total_cmp(&b.area.top));
    found
}

fn same_row(a: Area, b: Area) -> bool {
    let shared = a.bottom.min(b.bottom) - a.top.max(b.top);
    shared * 2.0 > (a.bottom - a.top).min(b.bottom - b.top)
}

fn line_of(mut words: Vec<Word>, size: f32) -> Option<Line> {
    let mut clock = false;
    // "10:05 PM" can be read as up to five words.
    for count in (1..=words.len().min(5)).rev() {
        let at = words.len() - count;
        let last: String = words[at..].iter().map(|w| w.text.as_str()).collect();
        if is_clock(&last) && (at == 0 || gap(&words[at - 1], &words[at]) > size * 0.55) {
            words.truncate(at);
            clock = true;
            break;
        }
    }
    let area = around(&words)?;
    Some(Line { words, area, clock })
}

/// "10:05", "10:05PM", "9.41". The minutes are often misread.
pub fn is_clock(text: &str) -> bool {
    let text = text.to_lowercase();
    let half = text.strip_suffix("am").or_else(|| text.strip_suffix("pm"));
    let time = half.unwrap_or(&text).split_once([':', '.']);
    time.is_some_and(|(hour, minute)| {
        matches!(hour.len(), 1 | 2)
            && hour.bytes().all(|b| b.is_ascii_digit())
            && match half {
                Some(_) => matches!(minute.chars().count(), 1..=3),
                None => minute.len() == 2 && minute.bytes().all(|b| b.is_ascii_digit()),
            }
    })
}

fn follows(above: &Line, below: &Line, size: f32) -> bool {
    let (a, b) = (above.area, below.area);
    let step = ((b.top + b.bottom) - (a.top + a.bottom)) / 2.0;
    let aligned = (a.left - b.left).abs() < size * 1.5 || (a.right - b.right).abs() < size * 0.5;
    aligned && step > size * 0.6 && step < size * 1.75
}

fn text_of(lines: &[Line], edge: f32, size: f32) -> String {
    let mut text = String::new();
    let mut end = None;
    for line in lines {
        for (i, word) in line.words.iter().enumerate() {
            let width = word.area.right - word.area.left;
            // If the first word had fitted on the line above, the author broke the line.
            let broken = end.is_some_and(|end| end + size * 0.4 + width < edge);
            if i == 0 && broken {
                text.push('\n');
            } else if !text.is_empty() && !(ends_dense(&text) && word.text.starts_with(is_dense)) {
                text.push(' ');
            }
            text.push_str(&word.text);
        }
        end = Some(line.area.right);
    }
    text
}

fn ends_dense(text: &str) -> bool {
    text.ends_with(is_dense)
}

/// Chinese and Japanese are read one character at a time and have no spaces.
fn is_dense(c: char) -> bool {
    matches!(c, '\u{3000}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ffef}')
}

/// How much a reading looks like this language, from 0 to 1. Of several readings of one picture, the
/// wrong ones are full of odd signs, or of letters from another script.
pub fn fits(text: &str, language: &str) -> f32 {
    let is_own: fn(char) -> bool = match language.split('-').next().unwrap_or_default() {
        "ja" | "zh" => is_dense,
        "ko" => {
            |c| matches!(c, '\u{1100}'..='\u{11ff}' | '\u{3130}'..='\u{318f}' | '\u{ac00}'..='\u{d7af}')
        }
        "ru" | "uk" | "bg" | "be" | "mk" | "kk" => is_cyrillic,
        "sr" if language.contains("Cyrl") => is_cyrillic,
        "ar" | "fa" | "ur" => |c| matches!(c, '\u{600}'..='\u{6ff}' | '\u{750}'..='\u{77f}'),
        "he" => |c| matches!(c, '\u{590}'..='\u{5ff}'),
        "el" => |c| matches!(c, '\u{370}'..='\u{3ff}'),
        "th" => |c| matches!(c, '\u{e00}'..='\u{e7f}'),
        "hi" => |c| matches!(c, '\u{900}'..='\u{97f}'),
        _ => return latin_words(text),
    };
    let letters: Vec<char> = text.chars().filter(|c| c.is_alphabetic()).collect();
    let own = letters.iter().filter(|c| is_own(**c)).count();
    own as f32 / letters.len().max(1) as f32
}

/// The part of the text that is in words like "brutal" or "OK", and not like "bltliw3" or "npuBeT".
fn latin_words(text: &str) -> f32 {
    let is_word = |word: &&str| {
        let word = word.trim_matches(|c: char| !c.is_alphanumeric());
        let small = word.chars().skip(1).any(char::is_lowercase);
        let large = word.chars().skip(1).any(char::is_uppercase);
        let letters =
            |c: char| (c.is_alphabetic() && !is_dense(c)) || matches!(c, '\'' | '’' | '-');
        !(small && large) && (word.chars().all(letters) || word.bytes().all(|b| b.is_ascii_digit()))
    };
    let length = |words: Vec<&str>| words.iter().map(|w| w.chars().count()).sum::<usize>();
    let words = length(text.split_whitespace().filter(is_word).collect());
    words as f32 / length(text.split_whitespace().collect()).max(1) as f32
}

fn is_cyrillic(c: char) -> bool {
    matches!(c, '\u{400}'..='\u{52f}')
}

fn gap(a: &Word, b: &Word) -> f32 {
    // Arabic and Hebrew run the other way.
    (b.area.left - a.area.right).max(a.area.left - b.area.right)
}

fn around(words: &[Word]) -> Option<Area> {
    join(words.iter().map(|w| w.area))
}

fn join(areas: impl Iterator<Item = Area>) -> Option<Area> {
    areas.reduce(|a, b| Area {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every letter 7 wide, every space 4, like the text of a chat app.
    fn line(left: f32, top: f32, text: &str) -> Vec<Word> {
        let mut x = left;
        let mut words = Vec::new();
        for part in text.split(' ') {
            let right = x + part.chars().count() as f32 * 7.0;
            if !part.is_empty() {
                words.push(Word {
                    text: part.into(),
                    area: Area {
                        left: x,
                        top,
                        right,
                        bottom: top + 12.0,
                    },
                });
            }
            x = right + 4.0;
        }
        words
    }

    fn at(lines: &[Vec<Word>], x: f32, y: f32) -> Option<String> {
        message_at(lines, x, y).map(|(text, _)| text)
    }

    /// Two people's messages the way Gajim draws them, beside its list of chats.
    fn chat() -> Vec<Vec<Word>> {
        vec![
            line(5.0, 62.0, "Mateo"),
            line(200.0, 45.0, "Mateo   10:01 PM"),
            line(200.0, 62.0, "no mames wey"),
            line(200.0, 89.0, "oye la repetimos porque nos quedamos"),
            line(200.0, 106.0, "con hambre toda la noche"),
            line(200.0, 133.0, "Yuki   10 : 国 PM"),
            line(200.0, 150.0, "nos vemos a las 10:30"),
            line(200.0, 167.0, "vale"),
        ]
    }

    #[test]
    fn takes_the_message_under_the_pointer_without_name_and_time() {
        assert_eq!(at(&chat(), 230.0, 68.0).as_deref(), Some("no mames wey"));
        assert_eq!(
            at(&chat(), 230.0, 95.0).as_deref(),
            Some("oye la repetimos porque nos quedamos con hambre toda la noche")
        );
        assert_eq!(at(&chat(), 10.0, 68.0).as_deref(), Some("Mateo"));
    }

    #[test]
    fn keeps_the_line_breaks_of_the_author_and_a_time_in_the_text() {
        assert_eq!(
            at(&chat(), 230.0, 156.0).as_deref(),
            Some("nos vemos a las 10:30\nvale")
        );
    }

    #[test]
    fn a_time_at_the_end_of_a_bubble_is_not_the_message() {
        let bubble = [line(300.0, 10.0, "hola amigo    10:05")];
        assert_eq!(at(&bubble, 320.0, 15.0).as_deref(), Some("hola amigo"));
    }

    #[test]
    fn nothing_between_messages_or_on_a_time() {
        assert_eq!(at(&chat(), 600.0, 95.0), None);
        assert_eq!(at(&chat(), 230.0, 300.0), None);
        assert_eq!(at(&[line(10.0, 10.0, "10:05 PM")], 20.0, 15.0), None);
        assert_eq!(at(&[], 0.0, 0.0), None);
    }

    #[test]
    fn japanese_has_no_spaces() {
        let lines = [line(10.0, 10.0, "そ れ は や ば い w 明 日")];
        assert_eq!(
            at(&lines, 20.0, 15.0).as_deref(),
            Some("それはやばい w 明日")
        );
    }

    #[test]
    fn the_script_tells_a_good_reading_from_a_bad_one() {
        // The same picture, read as two languages each time.
        for (good, language, bad, other) in [
            (
                "それはやばいw",
                "ja",
                "et\"lli\\bltliw BhEi*ttnt3X",
                "en-US",
            ),
            (
                "esa pelea estuvo brutal",
                "en-US",
                "狗可ヨ no m ョ n16 w . ョにヨ ⅳ brutal",
                "ja",
            ),
            ("привет как дела", "ru-RU", "npuBeT KaK qeJ1a", "en-US"),
            ("OK, it's 10 am!", "en-GB", "OK, it s ー〇 am!", "ja"),
        ] {
            let (good, bad) = (fits(good, language), fits(bad, other));
            assert!(
                good > 0.8 && bad < 0.5,
                "{language}: {good}, {other}: {bad}"
            );
        }
    }
}

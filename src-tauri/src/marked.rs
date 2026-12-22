//! Text with the look that its author gave it: bold, headings, quotes, code and line breaks. The
//! translators get it as Markdown, and what comes back never has more marks than the original.

use serde::Serialize;
use std::ops::Range;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Text,
    H1,
    H2,
    H3,
    Quote,
    Small,
    /// A line of a block of code.
    Code,
    /// Who says what is below it. Never translated.
    Name,
}

/// The page uses these names as elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Mark {
    #[serde(rename = "b")]
    Bold,
    #[serde(rename = "u")]
    Underline,
    #[serde(rename = "s")]
    Strike,
    #[serde(rename = "i")]
    Italic,
    #[serde(rename = "code")]
    Code,
}

/// A piece of a line that looks the same from its start to its end.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Run {
    pub text: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<Mark>,
    /// The address, which can differ from what the author made it say.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// How many characters this counts for in the app's own text, if not each of its letters. A
    /// picture there is one, and something hidden has some although it isn't shown here.
    #[serde(skip)]
    pub counts: Option<usize>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Line {
    pub kind: Kind,
    pub runs: Vec<Run>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Marked {
    pub lines: Vec<Line>,
}

/// How a piece of the text looks in the app.
pub struct Look {
    pub text: String,
    pub marks: Vec<Mark>,
    pub kind: Option<Kind>,
}

impl From<&str> for Marked {
    fn from(text: &str) -> Self {
        let line = |text: &str| Line {
            runs: vec![Run::new(text)],
            ..Line::default()
        };
        Self {
            lines: text.split('\n').map(line).collect(),
        }
    }
}

impl Mark {
    const ALL: [Self; 5] = [
        Self::Bold,
        Self::Underline,
        Self::Strike,
        Self::Code,
        Self::Italic, // after the bold, which starts with the same sign
    ];

    fn sign(self) -> &'static str {
        match self {
            Self::Bold => "**",
            Self::Underline => "__",
            Self::Strike => "~~",
            Self::Italic => "*",
            Self::Code => "`",
        }
    }

    /// Whether the text has this sign without meaning the mark.
    fn is_in(self, text: &str) -> bool {
        if self != Self::Italic {
            return text.contains(self.sign());
        }
        text.match_indices('*').any(|(at, _)| {
            let (before, after) = (
                text[..at].chars().next_back(),
                text[at + 1..].chars().next(),
            );
            before != Some('*') && after != Some('*') && !in_word(before, after)
        })
    }
}

/// "2*3" is no mark. Not every script puts spaces between its words, so this only knows some.
fn in_word(before: Option<char>, after: Option<char>) -> bool {
    let letter = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() && c < '\u{600}');
    letter(before) && letter(after)
}

impl Kind {
    fn sign(self) -> &'static str {
        match self {
            Self::H1 => "# ",
            Self::H2 => "## ",
            Self::H3 => "### ",
            Self::Quote => "> ",
            Self::Small => "-# ",
            Self::Text | Self::Code | Self::Name => "",
        }
    }
}

impl Run {
    pub fn new(text: &str) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    fn count(&self) -> usize {
        self.counts.unwrap_or_else(|| letters(&self.text).count())
    }

    fn looks_like(&self, other: &Self) -> bool {
        self.marks == other.marks && self.link == other.link
    }

    fn is_blank(&self) -> bool {
        self.text.trim().is_empty()
    }
}

/// Apps and their own accessibility disagree about spaces and line breaks, so those don't count.
pub fn letters(text: &str) -> impl Iterator<Item = char> {
    text.chars().filter(|c| !c.is_whitespace())
}

impl Line {
    fn plain(&self) -> String {
        self.runs.iter().map(|r| r.text.as_str()).collect()
    }

    /// The marks around all of it.
    fn marks_everywhere(&self) -> Vec<Mark> {
        let words = || self.runs.iter().filter(|r| !r.is_blank());
        let all = |m: &Mark| words().next().is_some() && words().all(|r| r.marks.contains(m));
        Mark::ALL.into_iter().filter(all).collect()
    }

    fn add(&mut self, run: Run) {
        match self.runs.last_mut() {
            Some(last) if last.looks_like(&run) => last.text.push_str(&run.text),
            _ => self.runs.push(run),
        }
    }
}

impl Marked {
    pub fn plain(&self) -> String {
        let lines: Vec<_> = self.lines.iter().map(Line::plain).collect();
        lines.join("\n")
    }

    /// Only what says something about the language.
    pub fn words(&self) -> String {
        let mut lines = self.lines.clone();
        lines.retain(|l| !matches!(l.kind, Kind::Code | Kind::Name));
        let words = lines.iter().map(|l| {
            let runs = l.runs.iter();
            let said = runs.filter(|r| r.link.is_none() && !r.marks.contains(&Mark::Code));
            said.map(|r| r.text.as_str()).collect::<String>()
        });
        words.collect::<Vec<_>>().join("\n")
    }

    /// Without what the app only counts, and without empty lines and spaces around it. None if
    /// nothing is left.
    pub fn tidy(self) -> Option<Self> {
        let mut lines: Vec<Line> = Vec::new();
        for line in self.lines {
            let mut tidy = Line {
                kind: line.kind,
                runs: Vec::new(),
            };
            for mut run in line.runs {
                run.counts = None;
                run.text.retain(|c| c != '\u{fffc}');
                if !run.text.is_empty() {
                    tidy.add(run);
                }
            }
            while let Some(last) = tidy.runs.last_mut() {
                last.text.truncate(last.text.trim_end().len());
                if !last.text.is_empty() {
                    break;
                }
                tidy.runs.pop();
            }
            if !tidy.runs.is_empty() || !lines.is_empty() {
                lines.push(tidy);
            }
        }
        let end = lines.iter().rposition(|l| !l.runs.is_empty())?;
        lines.truncate(end + 1);
        // Empty lines inside a quote belong to it.
        for i in 1..lines.len() {
            let next = lines[i..].iter().find(|l| !l.runs.is_empty());
            let goes_on = next.is_some_and(|l| l.kind == Kind::Quote);
            if lines[i].runs.is_empty() && lines[i - 1].kind == Kind::Quote && goes_on {
                lines[i].kind = Kind::Quote;
            }
        }
        Some(Self { lines })
    }

    /// Without the message that it answers. Some apps, such as Element, show that above it as a quote
    /// that is all one link.
    pub fn without_answered(mut self) -> Self {
        let quote = self.lines.iter().position(|l| l.kind != Kind::Quote);
        let (quote, rest) = self.lines.split_at(quote.unwrap_or(0));
        let runs = || quote.iter().flat_map(|l| &l.runs).filter(|r| !r.is_blank());
        let link = runs().next().and_then(|r| r.link.as_ref());
        let is_answered =
            link.is_some() && runs().all(|r| r.link.as_ref() == link && !r.text.contains("://"));
        if is_answered {
            let empty = rest.iter().take_while(|l| l.runs.is_empty()).count();
            self.lines.drain(..quote.len() + empty);
        }
        self
    }

    /// Cuts the run at this letter, so that something can start there. With `ends`, so that something
    /// can end there: the spaces before the letter come after the cut then.
    fn cut_at(&mut self, at: usize, ends: bool) {
        let mut start = 0;
        for line in &mut self.lines {
            for i in 0..line.runs.len() {
                let run = &mut line.runs[i];
                let end = start + run.count();
                let here = if ends {
                    start < at && at <= end
                } else {
                    start <= at && at < end
                };
                if here && run.counts.is_none() {
                    let letters = run.text.char_indices().filter(|(_, c)| !c.is_whitespace());
                    let place = match ends {
                        true => letters.map(|(i, c)| i + c.len_utf8()).nth(at - start - 1),
                        false => letters.map(|(i, _)| i).nth(at - start),
                    };
                    let rest = Run {
                        text: run.text.split_off(place.unwrap_or(run.text.len())),
                        ..run.clone()
                    };
                    line.runs.insert(i + 1, rest);
                    line.runs
                        .retain(|r| !r.text.is_empty() || r.counts.is_some());
                    return;
                }
                start = end;
            }
        }
    }

    /// How many letters at the start are the same in the app's own text.
    fn agrees(&self, letters_there: &[char], from: usize) -> usize {
        let mut here = Vec::new();
        for run in self.lines.iter().flat_map(|l| &l.runs) {
            match run.counts {
                Some(count) => here.extend(std::iter::repeat_n(None, count)),
                None => here.extend(letters(&run.text).map(Some)),
            }
        }
        let both = here.iter().skip(from).zip(letters_there);
        both.take_while(|(a, b)| a.is_none_or(|a| a == **b)).count()
    }

    /// Adds how the app says that its text looks, as far as that is the same text.
    pub fn add_looks(&mut self, looks: &[Look]) {
        let all: Vec<char> = looks.iter().flat_map(|l| letters(&l.text)).collect();
        let known = self.agrees(&all, 0);
        // A line is one thing only if all of it looks like that. The app says it of the space for a
        // picture too, but not always the right thing.
        let mut line_start = 0;
        for line in &mut self.lines {
            let line_end = line_start + line.runs.iter().map(Run::count).sum::<usize>();
            let mut start = 0;
            let mut kinds = Vec::new();
            for look in looks {
                let end = start + letters(&look.text).count();
                let picture = letters(&look.text).all(|c| c == '\u{fffc}');
                if start < line_end && line_start < end && !picture {
                    kinds.push(look.kind);
                }
                start = end;
            }
            kinds.dedup();
            let is_code = line.marks_everywhere().contains(&Mark::Code); // smaller anyway
            if let ([Some(kind)], Kind::Text) = (&kinds[..], line.kind)
                && line_end <= known
                && !is_code
            {
                line.kind = *kind;
            }
            line_start = line_end;
        }
        let mut start = 0;
        for look in looks {
            let end = start + letters(&look.text).count();
            if end > known {
                break;
            }
            if end > start && !look.marks.is_empty() {
                self.cut_at(start, false);
                self.cut_at(end, true);
                self.mark(start..end, &look.marks);
            }
            start = end;
        }
    }

    fn mark(&mut self, range: Range<usize>, marks: &[Mark]) {
        let mut start = 0;
        for line in &mut self.lines {
            let kind = line.kind;
            for run in &mut line.runs {
                let end = start + run.count();
                if end > start && range.start <= start && end <= range.end {
                    // Every link is underlined, and every heading bold.
                    let known = |m: Mark| match m {
                        Mark::Underline => run.link.is_some(),
                        Mark::Bold => matches!(kind, Kind::H1 | Kind::H2 | Kind::H3),
                        _ => false,
                    };
                    let new = marks.iter().filter(|m| kind != Kind::Code && !known(**m));
                    let new: Vec<Mark> = new.copied().collect();
                    run.marks.extend(new);
                    run.marks.sort_unstable();
                    run.marks.dedup();
                }
                start = end;
            }
        }
    }

    /// The part that starts after this many letters, if that is what it says.
    pub fn part(&self, from: usize, text: &str) -> Option<Self> {
        let wanted: Vec<char> = letters(text).collect();
        let to = from + wanted.len();
        if wanted.is_empty() || self.agrees(&wanted, from) < wanted.len() {
            return None;
        }
        let mut part = self.clone();
        part.cut_at(from, false);
        part.cut_at(to, true);
        let mut start = 0;
        for run in part.lines.iter_mut().flat_map(|l| &mut l.runs) {
            let end = start + run.count();
            if end <= from || start >= to {
                run.text.clear();
            }
            start = end;
        }
        part.tidy()
    }

    /// The way that Discord's own text box wants it.
    pub fn markdown(&self) -> String {
        self.write(&Mark::ALL, &|_| true, false).0
    }

    /// What a translator gets.
    pub fn sent(&self) -> String {
        self.write(&self.signs(), &|k| self.sends(k), true).0
    }

    /// The marks that can be sent. Not those whose sign is in the text itself, because then nobody
    /// could tell what comes back.
    fn signs(&self) -> Vec<Mark> {
        // A block of code is only sent as its number, and nothing in code is a mark.
        let lines = self
            .lines
            .iter()
            .filter(|l| l.kind != Kind::Code || !self.sends(Kind::Code));
        let runs: Vec<&Run> = lines.flat_map(|l| &l.runs).collect();
        let text = |keeps_code: bool| -> String {
            let runs = runs
                .iter()
                .map(|r| match r.marks.contains(&Mark::Code) && !keeps_code {
                    true => "\u{fffc}",
                    false => r.text.as_str(),
                });
            runs.collect()
        };
        let has_code = !Mark::Code.is_in(&text(true));
        let plain = text(!has_code);
        let mut all = Mark::ALL.to_vec();
        all.retain(|m| {
            if *m == Mark::Code {
                has_code
            } else {
                !m.is_in(&plain)
            }
        });
        all
    }

    /// The same for what a whole line is. Small lines are left to `read_back`: hardly any other
    /// program knows them.
    fn sends(&self, kind: Kind) -> bool {
        let is_text = |l: &Line| l.kind == Kind::Text;
        let literal = || {
            let mut lines = self.lines.iter().filter(|l| is_text(l)).map(Line::plain);
            match kind {
                Kind::Code => lines.any(|l| l.contains("```")),
                _ => lines.any(|l| l.starts_with(kind.sign())),
            }
        };
        let only_code = || {
            self.lines
                .iter()
                .all(|l| l.kind == Kind::Code || l.plain().trim().is_empty())
        };
        !matches!(kind, Kind::Text | Kind::Small | Kind::Name)
            && !literal()
            && !(kind == Kind::Code && only_code())
    }

    /// The text, and how often it has each mark. A block of code is only its number for a
    /// translator, which would translate it.
    fn write(
        &self,
        marks: &[Mark],
        sends: &dyn Fn(Kind) -> bool,
        translates: bool,
    ) -> (String, Vec<Mark>) {
        let mut all = Vec::new();
        let mut used = Vec::new();
        let mut block = 0;
        for (i, line) in self.lines.iter().enumerate() {
            let is_code = |at: Option<usize>| {
                let line = at.and_then(|at| self.lines.get(at));
                line.is_some_and(|l| l.kind == Kind::Code)
            };
            if line.kind == Kind::Code && sends(Kind::Code) {
                if !is_code(i.checked_sub(1)) {
                    all.push("```".into());
                    block += 1;
                    if translates {
                        all.push(block.to_string());
                    }
                }
                if !translates {
                    all.push(line.plain());
                }
                if !is_code(Some(i + 1)) {
                    all.push("```".into());
                }
                continue;
            }
            let sign = if sends(line.kind) {
                line.kind.sign()
            } else {
                ""
            };
            if line.kind == Kind::Name && !translates {
                all.push(format!("**{}**", line.plain()));
                continue;
            }
            let text = line.write(marks, !translates, &mut used);
            all.push(match text.as_str() {
                "" => sign.trim_end().into(),
                text => format!("{sign}{text}"),
            });
        }
        (all.join("\n"), used)
    }

    /// Understands what a translator made of `sent`. It loses none of the words, and shows no marks
    /// that the original doesn't have.
    pub fn read_back(&self, answer: &str) -> Self {
        let (_, mut left) = self.write(&self.signs(), &|k| self.sends(k), true);
        let marks = left.clone();
        let has_stars = self.plain().contains('*');
        let is_code = |l: &Line| l.kind == Kind::Code;
        let blocks: Vec<&[Line]> = self
            .lines
            .chunk_by(|a, b| is_code(a) == is_code(b))
            .filter(|lines| is_code(&lines[0]) && self.sends(Kind::Code))
            .collect();
        let mut missing: Vec<usize> = (0..blocks.len()).collect();
        let kinds = [Kind::H1, Kind::H2, Kind::H3, Kind::Quote].into_iter();
        let kinds: Vec<Kind> = kinds
            .filter(|k| self.sends(*k) && self.lines.iter().any(|l| l.kind == *k))
            .collect();

        let mut lines: Vec<Line> = Vec::new();
        let mut fenced = false;
        for line in answer.lines() {
            if !blocks.is_empty() {
                let bare = line.trim().trim_matches('`').trim();
                let is_fence = line.trim().starts_with("```");
                let own = |l: &Line| l.kind != Kind::Code && l.plain().trim() == bare;
                let number = bare.parse::<usize>().ok();
                let block = number.and_then(|n| missing.iter().position(|m| m + 1 == n));
                if let Some(i) = block.filter(|_| fenced || is_fence || !self.lines.iter().any(own))
                {
                    lines.extend_from_slice(blocks[missing.remove(i)]);
                    continue;
                }
                if is_fence && !bare.contains(char::is_whitespace) {
                    fenced = !fenced;
                    continue;
                }
            }
            let kind = kinds.iter().find(|k| {
                line.starts_with(k.sign()) || (**k == Kind::Quote && line.trim_end() == ">")
            });
            let kind = kind.copied().unwrap_or_default();
            let text = line.get(kind.sign().len()..).unwrap_or_default();
            lines.push(Line {
                kind,
                runs: read_marks(text, &marks, &mut left, has_stars),
            });
        }
        for i in missing {
            lines.extend_from_slice(blocks[i]);
        }
        let mut back = Self { lines };
        back.restore(self);
        back
    }

    /// Puts back what can be told from the original.
    fn restore(&mut self, original: &Self) {
        let names = original.lines.iter().filter(|l| l.kind == Kind::Name);
        for line in &mut self.lines {
            if let Some(name) = names.clone().find(|n| n.plain() == line.plain().trim()) {
                line.clone_from(name);
            }
        }
        if self.lines.len() == original.lines.len() {
            for (line, old) in self.lines.iter_mut().zip(&original.lines) {
                if old.kind == Kind::Name {
                    line.clone_from(old);
                    continue;
                }
                let text = old.plain();
                let indent = &text[..text.len() - text.trim_start().len()];
                if !indent.is_empty() && !line.plain().starts_with(char::is_whitespace) {
                    line.runs.insert(0, Run::new(indent));
                }
                if line.kind == Kind::Text
                    && (old.kind != Kind::Code || !original.sends(Kind::Code))
                {
                    line.kind = old.kind;
                }
                for mark in old
                    .marks_everywhere()
                    .into_iter()
                    .filter(|_| line.kind != Kind::Code)
                {
                    let runs = line.runs.iter_mut();
                    runs.filter(|r| !r.is_blank() && !r.marks.contains(&mark))
                        .for_each(|r| r.marks.push(mark));
                }
            }
        }
        let is_code = |r: &&Run| r.marks.contains(&Mark::Code);
        let old = original.lines.iter().flat_map(|l| &l.runs).filter(is_code);
        let codes: Vec<&str> = old.map(|r| r.text.as_str()).collect();
        let new = self.lines.iter_mut().flat_map(|l| &mut l.runs);
        let new: Vec<&mut Run> = new.filter(|r| is_code(&&**r)).collect();
        let mut codes = codes;
        let mut changed = new;
        changed.retain(|run| match codes.iter().position(|c| *c == run.text) {
            Some(i) => {
                codes.remove(i);
                false
            }
            None => true,
        });
        if changed.len() == codes.len() {
            for (run, code) in changed.into_iter().zip(codes) {
                run.text = code.into();
            }
        }
        for run in original.lines.iter().flat_map(|l| &l.runs) {
            if let Some(address) = &run.link {
                self.link(run.text.trim(), address);
            }
        }
    }

    /// Makes a link of the first place that says this.
    fn link(&mut self, text: &str, address: &str) {
        if text.is_empty() {
            return;
        }
        for line in &mut self.lines {
            let place = |r: &Run| {
                let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
                let (first, last) = (word(text.chars().next()), word(text.chars().next_back()));
                r.text.match_indices(text).map(|(at, _)| at).find(|at| {
                    let (b, a) = (
                        r.text[..*at].chars().next_back(),
                        r.text[at + text.len()..].chars().next(),
                    );
                    !(first && word(b)) && !(last && word(a))
                })
            };
            let open = |r: &Run| r.link.is_none() && !r.marks.contains(&Mark::Code);
            let found = line.runs.iter().position(|r| open(r) && place(r).is_some());
            let Some(i) = found.filter(|_| line.kind != Kind::Code) else {
                continue;
            };
            let run = line.runs.remove(i);
            let at = place(&run).unwrap_or_default();
            let (before, after) = (&run.text[..at], &run.text[at + text.len()..]);
            let part = |text: &str, link: Option<String>| Run {
                text: text.into(),
                marks: run.marks.clone(),
                link,
                counts: None,
            };
            let parts = [
                part(before, None),
                part(text, Some(address.into())),
                part(after, None),
            ];
            let parts = parts.into_iter().filter(|r| !r.text.is_empty());
            line.runs.splice(i..i, parts);
            return;
        }
    }
}

impl Line {
    /// With these marks as Markdown. A mark has to touch the words that it is around.
    fn write(&self, marks: &[Mark], addresses: bool, used: &mut Vec<Mark>) -> String {
        let mut text = String::new();
        let mut open: Vec<Mark> = Vec::new();
        let close = |text: &mut String, open: &mut Vec<Mark>, wanted: &[Mark]| {
            let words = text.trim_end().len();
            let space = text.split_off(words);
            while open.iter().any(|m| !wanted.contains(m)) {
                text.push_str(open.pop().map_or("", Mark::sign));
            }
            text.push_str(&space);
        };
        for run in &self.runs {
            if run.is_blank() {
                text.push_str(&run.text);
                continue;
            }
            let wanted: Vec<Mark> = marks
                .iter()
                .filter(|m| run.marks.contains(m))
                .copied()
                .collect();
            close(&mut text, &mut open, &wanted);
            let words = run.text.trim_start();
            text.push_str(&run.text[..run.text.len() - words.len()]);
            // Code is the innermost: nothing inside of it is a mark.
            let code = |m: &Mark| *m == Mark::Code;
            for mark in wanted
                .iter()
                .filter(|m| !code(m))
                .chain(wanted.iter().filter(|m| code(m)))
            {
                if !open.contains(mark) {
                    text.push_str(mark.sign());
                    open.push(*mark);
                    used.push(*mark);
                }
            }
            let is_own = words.contains("://");
            match run
                .link
                .as_ref()
                .filter(|l| addresses && !is_own && *l != words)
            {
                Some(address) => text.push_str(&format!("[{words}]({address})")),
                None => text.push_str(words),
            }
        }
        close(&mut text, &mut open, &[]);
        text
    }
}

/// Splits a line at its marks. `left` has those that the original has and that weren't used yet, and
/// with `has_stars` it also has stars that are no marks.
fn read_marks(line: &str, marks: &[Mark], left: &mut Vec<Mark>, has_stars: bool) -> Vec<Run> {
    // Each piece with the marks around it, by number. Only those that end somewhere count.
    let mut pieces: Vec<(String, Vec<usize>)> = vec![Default::default()];
    let mut found: Vec<(Mark, bool)> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let mut at = 0;
    while let Some(next) = line[at..].chars().next() {
        let (before, rest) = line.split_at(at);
        let is_open = |m: Mark, open: &[usize], found: &[(Mark, bool)]| {
            open.iter().rposition(|i| found[*i].0 == m)
        };
        let in_code = is_open(Mark::Code, &open, &found).is_some();
        let mut sign = Mark::ALL.into_iter().find(|m| rest.starts_with(m.sign()));
        // "***" ends the mark that started last.
        if rest.starts_with("***") && open.last().is_some_and(|i| found[*i].0 == Mark::Italic) {
            sign = Some(Mark::Italic);
        }
        let mut literal = next.len_utf8();
        if let Some(mark) = sign.filter(|m| !in_code || *m == Mark::Code) {
            let after = &rest[mark.sign().len()..];
            literal = mark.sign().len();
            let inside = has_stars
                && mark == Mark::Italic
                && in_word(before.chars().next_back(), after.chars().next());
            let budget = left.iter().position(|m| *m == mark);
            if !marks.contains(&mark) || inside {
                // Part of the text.
            } else if let Some(i) = is_open(mark, &open, &found) {
                found[open[i]].1 = true;
                open.truncate(i);
                pieces.push((String::new(), open.clone()));
                at += literal;
                continue;
            } else if let Some(i) = budget.filter(|_| !after.starts_with(char::is_whitespace)) {
                left.remove(i);
                open.push(found.len());
                found.push((mark, false));
                pieces.push((String::new(), open.clone()));
                at += literal;
                continue;
            } else {
                at += literal; // half of a pair, or more than the author had
                continue;
            }
        }
        if let Some((text, _)) = pieces.last_mut() {
            text.push_str(&rest[..literal]);
        }
        at += literal;
    }
    let mut line = Line::default();
    for (text, around) in pieces.into_iter().filter(|(text, _)| !text.is_empty()) {
        let ended = around
            .into_iter()
            .map(|i| found[i])
            .filter(|(_, ends)| *ends);
        line.add(Run {
            text,
            marks: ended.map(|(mark, _)| mark).collect(),
            ..Run::default()
        });
    }
    line.runs
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Text in which `[b x]` is bold, and so on, and a line can start with its kind, as in "h1:".
    pub fn marked(text: &str) -> Marked {
        let line = |line: &str| {
            let kinds = [
                ("h1:", Kind::H1),
                ("h2:", Kind::H2),
                (">:", Kind::Quote),
                ("small:", Kind::Small),
                ("code:", Kind::Code),
                ("name:", Kind::Name),
            ];
            let kind = kinds.iter().find(|(name, _)| line.starts_with(name));
            let mut rest = kind.map_or(line, |(name, _)| &line[name.len()..]);
            let mut runs = Vec::new();
            while let Some((before, after)) = rest.split_once('[') {
                let (inside, after) = after.split_once(']').unwrap();
                let (names, text) = inside.split_once(' ').unwrap();
                let mark = |c| match c {
                    'b' => Mark::Bold,
                    'u' => Mark::Underline,
                    's' => Mark::Strike,
                    'i' => Mark::Italic,
                    'c' => Mark::Code,
                    _ => panic!("{c}"),
                };
                runs.push(Run::new(before));
                let (text, link) = match text.split_once('|') {
                    Some((text, link)) => (text, Some(link.to_string())),
                    None => (text, None),
                };
                runs.push(Run {
                    text: text.into(),
                    marks: names.chars().filter(|c| *c != 'a').map(mark).collect(),
                    link,
                    counts: None,
                });
                rest = after;
            }
            runs.push(Run::new(rest));
            runs.retain(|r| !r.text.is_empty());
            Line {
                kind: kind.map_or(Kind::Text, |(_, kind)| *kind),
                runs,
            }
        };
        Marked {
            lines: text.split('\n').map(line).collect(),
        }
    }

    /// The other way around.
    pub fn show(text: &Marked) -> String {
        let line = |line: &Line| {
            let kind = match line.kind {
                Kind::Text => "",
                Kind::H1 => "h1:",
                Kind::H2 => "h2:",
                Kind::H3 => "h3:",
                Kind::Quote => ">:",
                Kind::Small => "small:",
                Kind::Code => "code:",
                Kind::Name => "name:",
            };
            let runs = line.runs.iter().map(|r| {
                let mut names: Vec<&str> = r
                    .marks
                    .iter()
                    .map(|m| match m {
                        Mark::Bold => "b",
                        Mark::Underline => "u",
                        Mark::Strike => "s",
                        Mark::Italic => "i",
                        Mark::Code => "c",
                    })
                    .collect();
                names.sort_unstable();
                let mut names = names.concat();
                let mut text = r.text.clone();
                if let Some(link) = &r.link {
                    names.push('a');
                    text = format!("{text}|{link}");
                }
                if names.is_empty() {
                    text
                } else {
                    format!("[{names} {text}]")
                }
            });
            format!("{kind}{}", runs.collect::<String>())
        };
        text.lines.iter().map(line).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn text_without_marks_stays_as_it_is() {
        let text = "hola *2*3 mi_nombre **\n\n   - uno\n# no\n```\nx";
        let plain = Marked::from(text);
        assert_eq!(plain.plain(), text);
        assert_eq!(plain.sent(), text);
        assert_eq!(plain.read_back(text).plain(), text);
        // A translator that adds marks to plain text only adds letters.
        assert_eq!(
            show(&Marked::from("hola").read_back("**hi** *there*")),
            "**hi** *there*"
        );
    }

    #[test]
    fn a_translator_gets_markdown() {
        let sent = |text| marked(text).sent();
        assert_eq!(
            sent("hola [b muy ][bi importante] y [u esto] o [s eso]"),
            "hola **muy *importante*** y __esto__ o ~~eso~~"
        );
        assert_eq!(sent("[i a][bi b]"), "*a**b***");
        assert_eq!(sent("[b  sí ]o [b no] [b nunca]"), " **sí** o **no nunca**");
        assert_eq!(
            sent("h1:Reglas [b nuevas]\n>:uno\n>:\n>:dos\nsmall:nota [a aquí|https://a.b]"),
            "# Reglas **nuevas**\n> uno\n>\n> dos\nnota aquí"
        );
        // Code isn't for translating.
        assert_eq!(
            sent("mira:\ncode:let x = 1;\ncode:\ncode:x\nusa [c /ayuda]\ncode:y"),
            "mira:\n```\n1\n```\nusa `/ayuda`\n```\n2\n```"
        );
        // What the text has itself is no mark.
        assert_eq!(sent("a ** b [b c] [i d]"), "a ** b c *d*");
        assert_eq!(sent("2*3*4 [i ya]"), "2*3*4 *ya*");
        assert_eq!(sent("# no\nh1:sí"), "# no\nsí");
    }

    #[track_caller]
    fn back(original: &str, answer: &str, expected: &str) {
        assert_eq!(show(&marked(original).read_back(answer)), expected);
    }

    #[test]
    fn the_answer_gets_the_same_marks() {
        back(
            "hola [b muy ][bi bien]",
            "**very *well***",
            "[b very ][bi well]",
        );
        back("[i a][bi b]", "*x**y***", "[i x][bi y]");
        back("[b sí] o [b no]", "**yes** or **no**", "[b yes] or [b no]");
        back("これは[i 大事]です", "这*很重要*的", "这[i 很重要]的");
        back(
            "2*3*4 mi_nombre [i ya]",
            "2*3*4 mi_nombre *now*",
            "2*3*4 mi_nombre [i now]",
        );
        back(
            "h1:Hola\n>:uno\n>:\n>:dos",
            "# Hi\n> one\n>\n> two",
            "h1:Hi\n>:one\n>:\n>:two",
        );
        back("   [b uno]\ndos", "   **one**\ntwo", "   [b one]\ntwo");
    }

    #[test]
    fn it_never_gets_more_marks_and_never_loses_words() {
        back("[b uno] dos", "**one** and **two**", "[b one] and two");
        back("[b uno] dos", "**one two", "one two");
        back("[b uno] dos", "one** two", "one two");
        back(
            "[b uno] [i dos] tres",
            "**one *two** three*",
            "[b one two] three",
        );
        back("[c a] [b b]", "`**x**` **y**", "[c a] [b y]");
        back("uno\ndos", "# one\n> two", "# one\n> two");
    }

    #[test]
    fn code_and_links_come_back_word_for_word() {
        let code = "mira:\ncode:let x = 1;\ncode:\ncode:x\nusa [c /ayuda]\ncode:y\nfin";
        let whole = "look:\ncode:let x = 1;\ncode:\ncode:x\nuse [c /ayuda]\ncode:y\nend";
        back(
            code,
            "look:\n```\n1\n```\nuse `/help`\n```\n2\n```\nend",
            whole,
        );
        back(
            code,
            "look:\n```rust\n1\n```\nuse `/help`\n```2```\nend",
            whole,
        );
        let turned = "code:y\nuse\ncode:let x = 1;\ncode:\ncode:x";
        back(code, "```\n2\n```\nuse\n```\n1\n```", turned);
        let lost = "look\ncode:let x = 1;\ncode:\ncode:x\ncode:y";
        back(code, "look", lost);
        back(
            "mira [a https://a.b/c|https://a.b/c] y [ba esto|https://x.y]",
            "see https://a.b/c and **this**",
            "see [a https://a.b/c|https://a.b/c] and [b this]",
        );
    }

    #[test]
    fn code_never_ends_up_in_another_place() {
        // They came back as they were, only the other way around.
        back("[c a] y no [c b]", "`b` and not `a`", "[c b] and not [c a]");
        // One of them was translated.
        back("[c a] y [c b]", "`b` and `x`", "[c b] and [c a]");
        back("code:x = 1\nhola", "```\n1\n```\nhi", "code:x = 1\nhi");
        back("code:x = 1\nhola", "1\nhi", "code:x = 1\nhi");
        // A fence that never ends keeps the text after it.
        back(
            "code:x = 1\nhola\nadiós",
            "```\n1\nhi\nbye",
            "code:x = 1\nhi\nbye",
        );
        back(
            "hola\ncode:x = 1\nadiós",
            "hi\n```\nbye",
            "hi\nbye\ncode:x = 1",
        );
        // A number that the text has itself.
        back(
            "1\ncode:x = 1\nhola",
            "1\n```\n1\n```\nhi",
            "1\ncode:x = 1\nhi",
        );
    }

    #[test]
    fn text_that_is_only_code_is_translated() {
        let text = marked("code:hola a todos\ncode:adiós");
        assert_eq!(text.sent(), "hola a todos\nadiós");
        let back = text.read_back("hi all\nbye");
        assert_eq!(show(&back), "code:hi all\ncode:bye");
    }

    #[test]
    fn signs_in_code_are_no_marks() {
        let text = marked("[b hola] [c a ** b]\ncode:x ** y __z__ `");
        assert_eq!(text.sent(), "**hola** `a ** b`\n```\n1\n```");
    }

    #[test]
    fn a_part_of_a_word_can_be_marked() {
        back("pal[i ab]ra 2 ya", "w*or*d 2 now", "w[i or]d 2 now");
        back("2*3*4 pal[i ab]ra", "2*3*4 word", "2*3*4 word");
    }

    #[test]
    fn links_go_to_whole_words() {
        back(
            "ve a [a Go|https://go.dev] en Google",
            "on Google, go to Go",
            "on Google, go to [a Go|https://go.dev]",
        );
        back(
            "usa [c Go] o [a Go|https://go.dev]",
            "use `Go` or Go",
            "use [c Go] or [a Go|https://go.dev]",
        );
        back(
            "[a 公式サイト|https://a.b]を見て",
            "看公式サイト",
            "看公式サイト",
        );
        // One that says where it goes isn't repeated.
        let text = marked("[a https://a.b/c|https://a.b/c?d=1] [a a.b|https://a.b]");
        assert_eq!(text.markdown(), "https://a.b/c [a.b](https://a.b)");
    }

    #[test]
    fn the_message_that_it_answers_is_left_out() {
        let without = |text| show(&marked(text).without_answered());
        let answered = ">:[a Mateo|https://x.y]\n>:[ab ¿vienes?|https://x.y]\n\nclaro\n\nsí";
        assert_eq!(without(answered), "claro\n\nsí");
        for text in [
            ">:una cita\nsí",
            ">:[a Mateo|https://x.y] dijo\nsí",
            ">:[a https://x.y|https://x.y]\nmira",
            ">:[a Mateo|https://x.y]",
            "[a Mateo|https://x.y]\nsí",
        ] {
            assert_eq!(without(text), text);
        }
    }

    #[test]
    fn names_stay_names() {
        let talk = "name:Mateo:\n[b hola]\nname:雪:\nqué tal\nbien\nname:Mateo:\nsí";
        let text = marked(talk);
        assert_eq!(
            text.sent(),
            "Mateo:\n**hola**\n雪:\nqué tal\nbien\nMateo:\nsí"
        );
        assert_eq!(
            text.markdown(),
            "**Mateo:**\n**hola**\n**雪:**\nqué tal\nbien\n**Mateo:**\nsí"
        );
        assert_eq!(text.words(), "hola\nqué tal\nbien\nsí");
        let all = "name:Mateo:\n[b hi]\nname:雪:\nhow are you\ngood\nname:Mateo:\nyes";
        // One of them was translated.
        let answer = "Mateo:\n**hi**\nSnow:\nhow are you\ngood\nMateo:\nyes";
        back(talk, answer, all);
        // Two lines became one.
        let answer = "Mateo:\n**hi**\n雪:\nhow are you, good\nMateo:\nyes";
        let fewer = "name:Mateo:\n[b hi]\nname:雪:\nhow are you, good\nname:Mateo:\nyes";
        back(talk, answer, fewer);
    }

    #[test]
    fn whole_lines_get_their_marks_back() {
        back("- uno\n  - dos", "- one\n- two", "- one\n  - two");
        back(
            "[b uno]\n[i dos]\nsmall:tres",
            "one\n*two*\nthree",
            "[b one]\n[i two]\nsmall:three",
        );
        back("h1:uno\n>:dos", "one\ntwo", "h1:one\n>:two");
        back("h1:uno\n>:dos", "one two", "one two");
    }

    #[test]
    fn it_can_be_pasted_in_discord() {
        let text = marked(
            "h1:Hola\nsmall:ver [a aquí|https://a.b] o [a https://c.d|https://c.d]\ncode:x = 1\n[b sí]",
        );
        assert_eq!(
            text.markdown(),
            "# Hola\n-# ver [aquí](https://a.b) o https://c.d\n```\nx = 1\n```\n**sí**"
        );
    }

    #[test]
    fn only_the_words_tell_the_language() {
        let text = marked("hola [c println] [a https://a.b|https://a.b]\ncode:fn main() {}\nadiós");
        assert_eq!(text.words(), "hola  \nadiós");
    }

    fn look(text: &str, marks: &[Mark], kind: Option<Kind>) -> Look {
        Look {
            text: text.into(),
            marks: marks.to_vec(),
            kind,
        }
    }

    #[test]
    fn looks_are_added_to_the_same_letters() {
        let mut text = marked("hola [b muy] bien\nadiós [a aquí|x]");
        text.lines[0].runs[2].text = " :wave: bien".into();
        text.lines[0].runs.insert(
            2,
            Run {
                text: ":ok:".into(),
                counts: Some(1),
                ..Run::default()
            },
        );
        let looks = [
            look("hola", &[], None),
            look("muy \u{fffc} :wa", &[Mark::Underline], None),
            look("ve: bien\n", &[], None),
            look("adiós", &[Mark::Italic], Some(Kind::Quote)),
            look("aquí", &[Mark::Underline], Some(Kind::Quote)),
        ];
        text.add_looks(&looks);
        let text = text.tidy().unwrap();
        assert_eq!(
            show(&text),
            "hola [bu muy][u :ok: :wa]ve: bien\n>:[i adiós] [a aquí|x]"
        );
        // Where it isn't the same text, nobody knows what looks how.
        let mut text = marked("uno dos tres");
        text.add_looks(&[
            look("uno", &[Mark::Bold], None),
            look("doce", &[Mark::Bold], None),
        ]);
        assert_eq!(show(&text.tidy().unwrap()), "[b uno] dos tres");
    }

    #[test]
    fn a_part_keeps_its_marks_and_lines() {
        let text = marked("hola [b muy importante]\n\ncode:x = 1\nadiós");
        let part = |from, said| text.part(from, said).map(|p| show(&p));
        assert_eq!(part(4, "muy imp").as_deref(), Some("[b muy imp]"));
        let long = part(7, "importante\nx = 1\nad");
        assert_eq!(long.as_deref(), Some("[b importante]\n\ncode:x = 1\nad"));
        assert_eq!(part(5, "muy imp"), None, "not what it says there");
    }

    #[test]
    fn only_the_ends_are_tidied() {
        let text = Marked::from("\n \u{fffc}\n  uno   dos  \n\n\n tres \n\n");
        assert_eq!(text.tidy().unwrap().plain(), "  uno   dos\n\n\n tres");
        assert_eq!(Marked::from(" \n\u{fffc}\u{a0}").tidy(), None);
        let quote = marked(">:uno\n\n>:dos\n\ntres").tidy().unwrap();
        assert_eq!(show(&quote), ">:uno\n>:\n>:dos\n\ntres");
    }
}

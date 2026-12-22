//! Finds the text of one chat message, and how it looks, in a snapshot of what the app shows screen
//! readers.
//!
//! In Discord (checked December 2026) a message looks like this:
//!   ListItem id="chat-messages-<channel>-<message>"
//!     Group
//!       Button                                 a reply's quote, with a message-content of its own
//!       Text                                   author and time
//!       Group id="message-content-<message>"   the text, as runs, links, mentions and emoji
//!       Group                                  reactions, pictures, hover buttons

use crate::{
    lines::is_clock,
    marked::{self, Line, Mark, Marked, Run, letters},
};
use std::ops::Range;
use windows::Win32::Foundation::RECT;

/// Longer than any chat message. Keeps a wrong paste from being sent anywhere.
pub const LONGEST: usize = 4000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    Text,
    Button,
    Image,
    Link,
    /// With its level.
    Heading(i32),
    List,
    Item,
    Code,
    Marked(Mark),
    /// A time, such as the "(edited)" mark.
    Time,
    #[default]
    Other,
}

#[derive(Debug, Clone, Default)]
pub struct Node {
    pub kind: Kind,
    pub name: String,
    /// Where a link goes.
    pub address: String,
    pub area: RECT,
    pub children: Vec<Node>,
}

/// The message's number, if this element is a Discord message.
pub fn discord_message(id: &str) -> Option<&str> {
    id.strip_prefix("chat-messages-")?.rsplit('-').next()
}

/// All the text in it, with the lines and marks that the elements tell of. Not tidy yet, so that how
/// the app says that it looks can still be added.
pub fn text(node: &Node, in_discord: bool) -> Marked {
    let mut written = Written {
        in_discord,
        size: node.text_height(),
        lines: vec![Line::default()],
        last: None,
        is_apart: false,
        is_broken: true,
        is_new_item: false,
        code: None,
    };
    let around = Around {
        kind: marked::Kind::Text,
        marks: Vec::new(),
        link: None,
        lists: (node.kind == Kind::List).into(),
        block: node.area,
        in_block: true,
    };
    if node.children.is_empty() {
        written.add(node, &around);
    } else {
        node.children.iter().for_each(|c| written.add(c, &around));
    }
    Marked {
        lines: written.lines,
    }
}

/// Text of which only the words are known. None if there are none.
pub fn plain(raw: &str) -> Option<Marked> {
    let lines = ['\r', '\u{b}', '\u{2028}', '\u{2029}'];
    let raw = raw.replace("\r\n", "\n").replace(lines, "\n");
    Marked::from(raw.as_str()).tidy()
}

/// What people said, one after the other. As in a chat, a name is only there when someone else goes
/// on, and not at all if it was all the same person. Without a name, it is the one before.
pub fn conversation(said: Vec<(Option<String>, Marked)>) -> Option<Marked> {
    let mut now = None;
    let mut all = Vec::new();
    for (name, text) in said {
        now = name.or(now);
        all.extend(text.tidy().map(|text| (now.clone(), text)));
    }
    let known = || all.iter().filter_map(|(name, _)| name.as_ref());
    let is_talk = known().any(|name| Some(name) != known().next());
    let mut lines = Vec::new();
    let mut last = None;
    for (name, text) in all {
        if let Some(name) = name.as_ref().filter(|_| is_talk && name != last) {
            lines.push(Line {
                kind: marked::Kind::Name,
                runs: vec![Run::new(&format!("{name}:"))],
            });
        }
        last = name;
        lines.extend(text.lines);
    }
    Marked { lines }.tidy()
}

/// Text that an app copied. If those are whole messages, there is a line above each that says who
/// wrote it and when, such as "12/22/2026 2:31:05 PM - Mateo:" or "Mateo, [22.12.2026 14:31]". What
/// counts is how that line looks, not which app wrote it.
pub fn copied(text: &str) -> Option<Marked> {
    if text.lines().next().and_then(sender).is_none() {
        return plain(text);
    }
    let mut said: Vec<(Option<String>, Marked)> = Vec::new();
    for line in text.lines() {
        if let Some(name) = sender(line) {
            said.push((Some(name.into()), Marked::default()));
        } else if let Some((_, text)) = said.last_mut() {
            text.lines.extend(Marked::from(line).lines);
        }
    }
    conversation(said)
}

/// The name in such a line.
fn sender(line: &str) -> Option<&str> {
    let line = line.trim();
    let after = line.strip_suffix(':').and_then(|l| l.split_once(" - "));
    let before = line.strip_suffix(']').and_then(|l| l.rsplit_once(", ["));
    let (when, who) = after.or(before.map(|(who, when)| (when, who)))?;
    Some(who.trim()).filter(|who| !who.is_empty() && is_moment(when))
}

/// A date with a time: at least five numbers, and no words but such as "Tue Dec" or "p.m.".
fn is_moment(text: &str) -> bool {
    let count = |is: fn(char) -> bool| text.split(|c| !is(c)).filter(|p| !p.is_empty()).count();
    (5..=7).contains(&count(char::is_numeric)) && count(char::is_alphabetic) <= 2
}

impl Node {
    /// The name in what is above a message. There is also the time.
    pub fn person(&self) -> Option<String> {
        match self.kind {
            Kind::Time | Kind::Image => None,
            Kind::Other | Kind::Heading(_) => self.children.iter().find_map(Node::person),
            _ => {
                let shown = self.shown();
                let name = if shown.is_empty() { &self.name } else { &shown }.trim();
                (name.chars().any(|c| !c.is_ascii_punctuation() && c != '—') && !is_clock(name))
                    .then(|| name.into())
            }
        }
    }

    /// The parts that show or say something.
    pub fn parts(&self) -> impl Iterator<Item = &Node> {
        self.children.iter().filter(|c| !c.shown().is_empty())
    }

    /// The text that the app's own text has for it.
    pub fn shown(&self) -> String {
        if self.children.is_empty() || self.kind == Kind::Image {
            return self.name.clone();
        }
        self.children.iter().map(Node::shown).collect()
    }

    /// From the first to the last letter on its lines.
    fn text_area(&self) -> Option<RECT> {
        if self.children.is_empty() {
            return Some(self.area).filter(is_seen);
        }
        let all = self.children.iter().filter_map(Node::text_area);
        all.reduce(|a, b| RECT {
            left: a.left.min(b.left),
            right: a.right.max(b.right),
            ..a
        })
    }

    /// How high a line of its text is, or some lines if none stands alone.
    fn text_height(&self) -> i32 {
        fn lowest(node: &Node) -> Option<i32> {
            let own = (node.kind == Kind::Text && node.children.is_empty())
                .then_some(height(node.area))
                .filter(|h| *h > 0);
            own.into_iter()
                .chain(node.children.iter().filter_map(lowest))
                .min()
        }
        lowest(self).unwrap_or(20).min(40)
    }

    /// How high its first piece of text is.
    fn first_height(&self) -> i32 {
        match self.parts().next() {
            Some(first) => first.first_height(),
            None => height(self.area),
        }
    }

    /// Whether what is before and after it is on other lines.
    fn is_block(&self, around: &Around, line: i32) -> bool {
        let is_code = self.kind == Kind::Code;
        match self.kind {
            Kind::Heading(_) | Kind::List | Kind::Item => return true,
            Kind::Code if self.shown().contains('\n') => return true,
            Kind::Code | Kind::Other => {}
            _ => return false,
        }
        // A block is as wide as what it is in, or has more room than its text needs.
        let Some(inside) = self.text_area() else {
            return false;
        };
        let spare = if is_code { line / 2 } else { line / 3 };
        let (area, block) = (self.area, around.block);
        let fills = (area.left - block.left).abs() <= 1 && (area.right - block.right).abs() <= 1;
        inside.left - area.left > spare
            || area.right - inside.right > spare
            || (around.in_block && fills)
    }

    /// Whether it says nothing but a message, or a part of one: no buttons, pictures or times.
    pub fn is_text(&self) -> bool {
        let line = self.text_height();
        fn only_text(node: &Node, line: i32) -> bool {
            let is_marker = |item: &Node| {
                let first = item.parts().next().filter(|_| item.parts().count() > 1);
                first.is_some_and(|f| f.kind == Kind::Text && f.name.trim().chars().count() < 5)
            };
            match node.kind {
                Kind::Button => node.name.starts_with(['@', '#']) && height(node.area) < line * 2,
                Kind::Image => !node.name.is_empty() && height(node.area) <= line * 2,
                Kind::Time => false,
                // A list of messages has no signs in front of them.
                Kind::List if !node.parts().all(is_marker) => false,
                Kind::Text if node.children.is_empty() => true,
                _ => (0..node.children.len()).all(|i| {
                    // "at 10:30" is text, but a time that touches no words is the app's.
                    let (all, c) = (&node.children, &node.children[i]);
                    let touches = |o: Option<&Node>| {
                        o.is_some_and(|o| {
                            let gap = (c.area.left - o.area.right).max(o.area.left - c.area.right);
                            !o.shown().trim().is_empty()
                                && same_line(o.area, c.area)
                                && gap * 3 <= line
                        })
                    };
                    let near = touches(i.checked_sub(1).and_then(|i| all.get(i)))
                        || touches(all.get(i + 1));
                    let inline = matches!(node.kind, Kind::Marked(_) | Kind::Link | Kind::Code);
                    (inline || near || !is_clock(c.shown().trim())) && only_text(c, line)
                }),
            }
        }
        !is_clock(self.shown().trim()) && only_text(self, line)
    }

    /// Whether all of its parts are on one line, or go on in the next.
    pub fn is_line(&self) -> bool {
        let around = self.inside();
        let line = self.text_height();
        self.parts().all(|p| !p.is_block(&around, line))
    }

    /// The paragraphs around this one that look like they belong to the same text: right below each
    /// other, and with letters of the same size. A name above a message is mostly smaller.
    pub fn paragraphs(&self, place: usize) -> Range<usize> {
        let around = self.inside();
        let line = self.children[place].text_height();
        let is_paragraph = |p: &Node| p.is_text() && p.is_block(&around, line);
        let goes_on = |above: usize, below: usize| {
            let (above, below) = (&self.children[above], &self.children[below]);
            let gap = below.area.top - above.area.bottom;
            let (one, other) = (above.first_height(), below.first_height());
            let (small, large) = (one.min(other), one.max(other));
            is_paragraph(above)
                && is_paragraph(below)
                && (below.area.left - above.area.left).abs() <= line * 3
                && (-1..line * 3 / 2).contains(&gap)
                // More than one line of it is one piece, too.
                && (large <= small + 1
                    || large * 2 > small * 3
                    || [above, below].iter().any(|p| p.kind != Kind::Other))
        };
        let (mut start, mut end) = (place, place + 1);
        while start > 0 && goes_on(start - 1, start) {
            start -= 1;
        }
        while end < self.children.len() && goes_on(end - 1, end) {
            end += 1;
        }
        start..end
    }

    fn inside(&self) -> Around<'_> {
        Around {
            block: self.area,
            in_block: true,
            ..Around::default()
        }
    }
}

fn height(area: RECT) -> i32 {
    area.bottom - area.top
}

fn is_seen(area: &RECT) -> bool {
    area.bottom > area.top && area.right > area.left
}

/// What a piece of text is in.
#[derive(Default, Clone)]
struct Around<'a> {
    kind: marked::Kind,
    marks: Vec<Mark>,
    link: Option<&'a str>,
    lists: usize,
    block: RECT,
    /// Right in there, and not in something on one of its lines.
    in_block: bool,
}

struct Written {
    in_discord: bool,
    /// How high a line is.
    size: i32,
    lines: Vec<Line>,
    /// Where the last piece is, and whether it is part of a plain paragraph.
    last: Option<(RECT, bool)>,
    /// A block started or ended after it.
    is_apart: bool,
    /// It ended with a line break.
    is_broken: bool,
    is_new_item: bool,
    /// The last block of code.
    code: Option<RECT>,
}

impl Written {
    fn add(&mut self, node: &Node, around: &Around) {
        let mut inside = around.clone();
        let is_block = node.is_block(around, self.size);
        match node.kind {
            Kind::Time => return self.count(&node.shown()),
            // Discord shows a button for copying beside the code.
            Kind::Button if self.code.is_some_and(|code| is_in(node.area, code)) => {
                return self.count(&node.shown());
            }
            Kind::Button => {
                let run = Run {
                    counts: Some(letters(&node.shown()).count()),
                    ..Run::new(&node.name)
                };
                return self.write(run, node.area, around);
            }
            Kind::Image => {
                let run = Run {
                    counts: Some(1),
                    ..Run::new(&node.name)
                };
                return self.write(run, node.area, around);
            }
            Kind::Link => {
                inside.link = Some(&node.address).filter(|a| !a.is_empty()).map(|a| &**a);
                if node.shown().is_empty() {
                    return self.write(Run::new(&node.name), node.area, &inside);
                }
            }
            Kind::Marked(mark) if !inside.marks.contains(&mark) => inside.marks.push(mark),
            Kind::Heading(level) => {
                inside.kind = match level {
                    1 => marked::Kind::H1,
                    2 => marked::Kind::H2,
                    _ => marked::Kind::H3,
                }
            }
            Kind::Code if is_block => {
                inside.kind = marked::Kind::Code;
                self.code = Some(node.area);
            }
            Kind::Code => inside.marks.push(Mark::Code),
            Kind::List => inside.lists += 1,
            Kind::Item => self.is_new_item = true,
            _ => {}
        }
        if node.children.is_empty() {
            return self.write(Run::new(&node.name), node.area, &inside);
        }
        inside.in_block = is_block;
        if is_block {
            inside.block = node.area;
            self.is_apart = true;
        }
        let pauses = matches!(node.kind, Kind::Heading(_) | Kind::Item) && self.in_discord;
        for (i, child) in node.children.iter().enumerate() {
            // Discord hides a comma at the end, so that screen readers pause.
            let next = node.children.get(i + 1);
            let ends = i > 0 && next.is_none_or(|n| n.kind == Kind::List);
            if pauses && ends && child.shown() == "," {
                self.count(",");
            } else {
                self.add(child, &inside);
            }
        }
        self.is_apart |= is_block;
    }

    /// For text that isn't part of the message, but of what the app says about it.
    fn count(&mut self, text: &str) {
        self.push(Run {
            counts: Some(letters(text).count()),
            ..Run::default()
        });
    }

    fn push(&mut self, run: Run) {
        if let Some(line) = self.lines.last_mut() {
            line.runs.push(run);
        }
    }

    fn write(&mut self, mut run: Run, area: RECT, around: &Around) {
        run.marks.clone_from(&around.marks);
        run.link = around.link.map(Into::into);
        let is_blank = run.text.trim().is_empty();
        let is_plain = around.kind == marked::Kind::Text && around.lists == 0 && !is_blank;
        if !self.is_broken && self.is_on_next_line(area, around) {
            let paragraphs = self.is_apart && !self.in_discord && is_plain;
            let gap =
                |(last, plain): (RECT, bool)| plain && area.top - last.bottom >= self.size / 3;
            if paragraphs && self.last.is_some_and(gap) {
                self.lines.push(Line::default());
            }
            self.lines.push(Line::default());
        } else if !self.is_broken
            && self.is_away(area)
            && !run.text.starts_with(char::is_whitespace)
        {
            self.push(Run::new(" "));
        }
        let is_new = |l: &Line| l.runs.iter().all(|r| r.text.is_empty());
        if let Some(line) = self.lines.last_mut().filter(|l| is_new(l)) {
            line.kind = around.kind; // the last block may have ended with a line break
        }
        for (i, part) in run.text.split('\n').enumerate() {
            if i > 0 {
                self.lines.push(Line {
                    kind: around.kind,
                    ..Line::default()
                });
            }
            if part.is_empty() {
                continue;
            }
            if self.lines.last().is_some_and(is_new) {
                let level = around.lists.saturating_sub(self.is_new_item.into());
                if around.kind != marked::Kind::Code {
                    self.push(Run::new(&"  ".repeat(level)));
                }
                self.is_new_item = false;
            }
            self.push(Run {
                text: part.into(),
                ..run.clone()
            });
        }
        self.is_broken = run.text.ends_with('\n');
        self.is_apart = false;
        if is_seen(&area) {
            self.last = Some((area, is_plain));
        }
    }

    /// Only a line that is too long goes on in the next one without a line break in the text. A block
    /// has lines of its own.
    fn is_on_next_line(&self, area: RECT, around: &Around) -> bool {
        let Some((last, _)) = self.last.filter(|_| is_seen(&area)) else {
            return self.is_apart;
        };
        if same_line(last, area) {
            return false;
        }
        let single = |area: RECT| height(area) * 2 < self.size * 3;
        let fits = last.right + (area.right - area.left) + self.size < around.block.right;
        // From right to left, the last piece of a line is at its left end.
        let rtl = |c: char| matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fefc}');
        let turned = || {
            self.lines
                .last()
                .is_some_and(|l| l.runs.iter().any(|r| r.text.contains(rtl)))
        };
        self.is_apart || (single(last) && single(area) && area.top >= last.top && fits && !turned())
    }

    /// Whether there is more than nothing between it and the last piece on this line.
    fn is_away(&self, area: RECT) -> bool {
        let mut runs = self.lines.last().into_iter().flat_map(|l| &l.runs);
        let (Some(run), Some((last, _))) = (runs.rfind(|r| !r.text.is_empty()), self.last) else {
            return false;
        };
        let gap = (area.left - last.right).max(last.left - area.right);
        is_seen(&area)
            && same_line(last, area)
            && gap * 3 > self.size
            && !run.text.ends_with(char::is_whitespace)
    }
}

fn is_in(area: RECT, outer: RECT) -> bool {
    area.left >= outer.left
        && area.right <= outer.right
        && area.top >= outer.top
        && area.bottom <= outer.bottom
}

fn same_line(a: RECT, b: RECT) -> bool {
    let overlap = a.bottom.min(b.bottom) - a.top.max(b.top);
    overlap * 2 > height(a).min(height(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::marked::tests::show;

    /// Lines are 20 high.
    fn node(kind: Kind, name: &str, left: i32, right: i32, line: i32) -> Node {
        Node {
            kind,
            name: name.into(),
            area: RECT {
                left,
                top: line * 20,
                right,
                bottom: line * 20 + 20 + 20 * name.matches('\n').count() as i32,
            },
            ..Node::default()
        }
    }

    fn words(name: &str, left: i32, line: i32) -> Node {
        let longest = name
            .split('\n')
            .map(|l| l.chars().count())
            .max()
            .unwrap_or(0);
        node(Kind::Text, name, left, left + 8 * longest as i32, line)
    }

    /// As big as what is in it.
    fn inline(kind: Kind, children: Vec<Node>) -> Node {
        let all = children.iter().map(|c| c.area).reduce(|a, b| RECT {
            left: a.left.min(b.left),
            top: a.top.min(b.top),
            right: a.right.max(b.right),
            bottom: a.bottom.max(b.bottom),
        });
        Node {
            kind,
            area: all.unwrap_or_default(),
            children,
            ..Node::default()
        }
    }

    /// As wide as the message, or less by this much on the left.
    fn block(kind: Kind, left: i32, children: Vec<Node>) -> Node {
        let mut node = inline(kind, children);
        node.area.left = left;
        node.area.right = 500;
        node
    }

    /// A line break has no place.
    fn br() -> Node {
        Node {
            kind: Kind::Text,
            name: "\n".into(),
            ..Node::default()
        }
    }

    fn read(children: Vec<Node>, in_discord: bool) -> String {
        let text = text(&block(Kind::Other, 0, children), in_discord);
        text.tidy().map_or(String::new(), |t| show(&t))
    }

    fn discord(children: Vec<Node>) -> String {
        read(children, true)
    }

    #[test]
    fn joins_runs_with_their_marks() {
        let mention = node(Kind::Button, "@Mateo", 32, 80, 0);
        let both = inline(
            Kind::Marked(Mark::Bold),
            vec![
                words("ya ", 120, 0),
                inline(Kind::Marked(Mark::Italic), vec![words("ya", 144, 0)]),
            ],
        );
        let link = Node {
            address: "https://a.b".into(),
            ..inline(Kind::Link, vec![words("aquí", 0, 1)])
        };
        let edited = inline(Kind::Time, vec![words("(edited)", 90, 1)]);
        let found = discord(vec![
            words("oye ", 0, 0),
            mention,
            words(" ven ", 80, 0),
            both,
            node(Kind::Image, ":wave:", 160, 180, 0),
            words("\npor  favor ", 0, 0),
            link,
            words(" ", 88, 1),
            edited,
        ]);
        assert_eq!(
            found,
            "oye @Mateo ven [b ya ][bi ya]:wave:\npor  favor [a aquí|https://a.b]"
        );
    }

    #[test]
    fn blocks_go_on_their_own_line() {
        let heading = |level, name, line| {
            let children = vec![words(name, 0, line), words(",", 0, line)];
            block(Kind::Heading(level), 0, children)
        };
        let quote = block(Kind::Other, 0, vec![words("primera\n\ntercera", 16, 7)]);
        let found = discord(vec![
            words("uno\n\n", 0, 0),
            heading(2, "Título", 2),
            words("\ndos", 0, 3),
            heading(1, "Hola", 5),
            heading(3, "Más", 6),
            quote,
            words("fin", 0, 10),
        ]);
        assert_eq!(
            found,
            "uno\n\nh2:Título\n\ndos\nh1:Hola\nh3:Más\nprimera\n\ntercera\nfin"
        );
    }

    fn item(left: i32, line: i32, mark: &str, mut children: Vec<Node>) -> Node {
        children.insert(0, words(mark, left - 20, line));
        block(Kind::Item, left, children)
    }

    #[test]
    fn lists_keep_their_signs_and_steps() {
        let inner = vec![words("dentro", 40, 3), words(",", 40, 3)];
        let inner = block(Kind::List, 40, vec![item(40, 3, "■ ", inner)]);
        let first = item(20, 0, "◦ ", vec![words("uno", 20, 0)]);
        let second = item(20, 1, "◦ ", vec![words("dos\ny más", 20, 1), inner]);
        let numbers = [("9. ", "nueve", 4), ("10. ", "diez", 5)];
        let numbers = numbers.map(|(n, name, line)| item(20, line, n, vec![words(name, 20, line)]));
        let found = discord(vec![
            block(Kind::List, 20, vec![first, second]),
            block(Kind::List, 20, numbers.into()),
        ]);
        assert_eq!(
            found,
            "◦ uno\n◦ dos\n  y más\n  ■ dentro\n9. nueve\n10. diez"
        );
    }

    #[test]
    fn code_is_a_block_or_part_of_a_line() {
        let code = block(
            Kind::Code,
            0,
            vec![words("fn", 8, 1), words(" main() {\n\n}\n", 24, 1)],
        );
        let found = discord(vec![
            words("mira:", 0, 0),
            code,
            node(Kind::Button, "Copy", 470, 490, 1),
            words("\ndespués ", 0, 4),
            inline(Kind::Code, vec![words("/ayuda", 72, 5)]),
        ]);
        assert_eq!(
            found,
            "mira:\ncode:fn main() {\ncode:\ncode:}\n\ndespués [c /ayuda]"
        );
        let only = inline(Kind::Code, vec![words("x = 1", 0, 0)]);
        assert_eq!(discord(vec![only]), "[c x = 1]");
        // A line of code that is as wide as the message.
        let line = block(Kind::Code, 0, vec![words("x = 1", 8, 0)]);
        assert_eq!(discord(vec![line, words("y", 0, 1)]), "code:x = 1\ny");
    }

    #[test]
    fn a_line_that_was_too_long_goes_on() {
        let long = words("esto es una línea que llega casi al ", 0, 0);
        for kind in [
            Kind::Link,
            Kind::Code,
            Kind::Marked(Mark::Bold),
            Kind::Other,
        ] {
            let next = inline(
                kind,
                vec![words("https://example.com/aaaaaaaaaaaaaaaaaaa", 0, 1)],
            );
            let found = discord(vec![long.clone(), next, words(" fin", 320, 1)]);
            assert_eq!(found.lines().count(), 1, "{found}");
        }
        // It would have fitted there, so the author broke the line.
        let next = words("sí", 0, 1);
        assert_eq!(discord(vec![words("no", 0, 0), next]), "no\nsí");
    }

    #[test]
    fn paragraphs_have_the_space_between_them_that_they_show() {
        let paragraph = |name, line, more: i32| {
            let mut text = words(name, 0, line);
            text.area.top += more;
            text.area.bottom += more;
            block(Kind::Other, 0, vec![text])
        };
        for (gap, breaks) in [(0, "\n"), (8, "\n\n"), (16, "\n\n")] {
            let all = || vec![paragraph("uno", 0, 0), paragraph("dos", 1, gap)];
            assert_eq!(read(all(), false), format!("uno{breaks}dos"));
            assert_eq!(read(all(), true), "uno\ndos");
        }
        let empty = block(Kind::Other, 0, vec![br()]);
        let all = vec![paragraph("uno", 0, 0), empty, paragraph("dos", 2, 0)];
        assert_eq!(read(all, false), "uno\n\ndos");
        // Discord's newer way.
        let line = |name, line| inline(Kind::Other, vec![words(name, 0, line), br()]);
        let all = vec![line("uno", 0), br(), line("dos", 2)];
        assert_eq!(read(all, true), "uno\n\ndos");
    }

    #[test]
    fn a_list_on_its_own_is_like_one_in_a_message() {
        let points = [("uno", 0), ("dos\ny más", 1)];
        let points = points.map(|(name, line)| item(20, line, "• ", vec![words(name, 20, line)]));
        let list = block(Kind::List, 20, points.into());
        let found = text(&list, false).tidy().unwrap();
        assert_eq!(show(&found), "• uno\n• dos\n  y más");
    }

    #[test]
    fn code_in_a_list_has_only_its_own_spaces() {
        let code = block(Kind::Code, 20, vec![words("if x:\n  y", 28, 1)]);
        let point = item(20, 0, "• ", vec![words("uno", 20, 0), code]);
        let found = discord(vec![block(Kind::List, 20, vec![point])]);
        assert_eq!(found, "• uno\ncode:if x:\ncode:  y");
    }

    #[test]
    fn a_line_from_right_to_left_goes_on() {
        let bold = inline(Kind::Marked(Mark::Bold), vec![words("مهم", 440, 1)]);
        let found = discord(vec![words("هذا السطر طويل ", 20, 0), bold]);
        assert_eq!(found, "هذا السطر طويل [b مهم]");
    }

    #[test]
    fn a_time_in_a_sentence_is_text() {
        let line = |parts| block(Kind::Other, 0, parts);
        let sentence = vec![
            words("a las ", 0, 0),
            inline(Kind::Marked(Mark::Bold), vec![words("10:30", 48, 0)]),
            words(" cuesta ", 88, 0),
            words("9.50", 152, 0),
        ];
        assert!(line(sentence).is_text());
        assert!(!line(vec![words("10:30", 0, 0)]).is_text());
        // The app's own time, beside the text or below it.
        assert!(!line(vec![words("hola", 0, 0), words("10:30", 440, 0)]).is_text());
        assert!(!line(vec![words("hola", 0, 0), words("10:30", 0, 1)]).is_text());
    }

    #[test]
    fn pieces_apart_on_a_line_get_a_space() {
        let all = vec![
            words("uno", 0, 0),
            words("dos", 40, 0),
            words("tres", 64, 0),
        ];
        assert_eq!(read(all, false), "uno dostres");
    }

    #[test]
    fn a_hidden_spoiler_stays_hidden() {
        let hidden = Node {
            children: vec![words("Spoiler", 0, 0)],
            ..node(Kind::Button, "Spoiler", 0, 56, 0)
        };
        let shown = inline(Kind::Other, vec![words("secreto", 64, 0)]);
        assert_eq!(
            discord(vec![hidden, words(" ", 56, 0), shown]),
            "Spoiler secreto"
        );
    }

    fn copy(text: &str) -> String {
        show(&copied(text).unwrap())
    }

    #[test]
    fn copied_messages_have_no_times_and_only_the_names_they_need() {
        // The time is written the way that the computer's language does it.
        for when in [
            "12/22/2026 2:31:05 PM",
            "22.12.2026 14:31:05",
            "2026-12-22 14:31:05",
            "Tue Dec 22 14:31:05 2026",
            "2026/12/22 14:31:05",
            "22/12/2026 02:31:05 p. m.",
            "22.12.2026 14.31.05",
        ] {
            let said = |who, what| format!("{when} - {who}:\n{what}\n");
            let first = said("Mateo", "hola\n\n- uno") + &said("Mateo", "a las 10:30");
            assert_eq!(copy(&first), "hola\n\n- uno\na las 10:30", "{when}");
            let both = first + &said("Yuki - 雪", "vale") + &said("Mateo", "sí");
            assert_eq!(
                copy(&both),
                "name:Mateo:\nhola\n\n- uno\na las 10:30\nname:Yuki - 雪:\nvale\nname:Mateo:\nsí"
            );
        }
        let text = "Mateo R., [22.12.2026 14:31]\nhola\n\nYuki, [22.12.2026 14:32]\nqué tal";
        assert_eq!(copy(text), "name:Mateo R.:\nhola\nname:Yuki:\nqué tal");
        // What people write themselves.
        for text in [
            "14:30 - Final:\nsala 2",
            "nos vemos 22/12/2026 14:30",
            "el 22/12/2026 a las 14:30 - trae:\nvino",
            "22/12/2026 14:30 - Final: sala 2\n22/12/2026 18:00 - Cena: casa",
            "hola\n12/22/2026 2:31:05 PM - Mateo:\nhola",
        ] {
            assert_eq!(copy(text), text);
        }
    }

    #[test]
    fn names_are_only_there_when_someone_else_goes_on() {
        let talk = |all: &[(&str, &str)]| {
            let name = |name: &str| Some(name.to_string()).filter(|n| !n.is_empty());
            let said = all
                .iter()
                .map(|(who, what)| (name(who), Marked::from(*what)));
            conversation(said.collect()).map(|text| show(&text))
        };
        let said = talk(&[
            ("Ana", "uno"),
            ("", "dos"),
            ("Yuki", "tres"),
            ("Yuki", "4"),
            ("Ana", "5"),
        ]);
        assert_eq!(
            said.as_deref(),
            Some("name:Ana:\nuno\ndos\nname:Yuki:\ntres\n4\nname:Ana:\n5")
        );
        let said = talk(&[("Ana", "uno"), ("", "dos"), ("Ana", "tres")]);
        assert_eq!(said.as_deref(), Some("uno\ndos\ntres"));
        // Who only sent a picture says nothing, but what comes next is still from them.
        let said = talk(&[("Ana", "uno"), ("Yuki", ""), ("", "dos"), ("Leo", " ")]);
        assert_eq!(said.as_deref(), Some("name:Ana:\nuno\nname:Yuki:\ndos"));
        assert_eq!(
            talk(&[("Ana", "uno"), ("Yuki", "")]).as_deref(),
            Some("uno")
        );
        assert_eq!(talk(&[("Ana", "")]), None);
    }

    #[test]
    fn a_picture_has_no_text() {
        assert_eq!(discord(vec![]), "");
        assert_eq!(discord(vec![words("\u{fffc}", 0, 0)]), "");
        assert_eq!(plain(" \r\n"), None);
        assert_eq!(plain("uno\r\n\r\n dos").unwrap().plain(), "uno\n\n dos");
    }

    #[test]
    fn two_messages_never_become_one() {
        let line = |name, line| block(Kind::Other, 0, vec![words(name, 0, line)]);
        let around = |children| block(Kind::Other, 0, children);
        let two = around(vec![line("uno", 0), line("dos", 1)]);
        assert!(two.is_text() && !two.is_line());
        let run = around(vec![
            words("uno ", 0, 0),
            inline(Kind::Marked(Mark::Bold), vec![words("dos", 32, 0)]),
            node(Kind::Image, "👋", 56, 76, 0),
        ]);
        assert!(run.is_text() && run.is_line());
        // In an entry of a list, which the caller knows, the paragraphs beside this one belong to it.
        // Not a name above them, a time below them, or something to press.
        let button = node(Kind::Button, "Reply", 0, 50, 5);
        let mut name = line("Mateo", 0);
        name.children[0].area.top += 4;
        let mut all = vec![
            name,
            line("uno", 1),
            line("dos\ny más", 2),
            line("10:05", 4),
            button,
        ];
        assert_eq!(around(all.clone()).paragraphs(1), 1..3);
        assert_eq!(around(all.clone()).paragraphs(2), 1..3);
        all[2].area.top += 40;
        assert_eq!(around(all).paragraphs(1), 1..2);
        // The list of messages itself.
        let entry = |name, at| block(Kind::Item, 0, vec![words(name, 0, at)]);
        assert!(!block(Kind::List, 0, vec![entry("uno", 0), entry("dos", 1)]).is_text());
        let points = vec![item(20, 0, "• ", vec![words("uno", 20, 0)])];
        assert!(block(Kind::List, 20, points).is_text());
    }
}

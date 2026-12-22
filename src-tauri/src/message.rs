//! Finds the text of one chat message in a snapshot of what the app shows screen readers.
//!
//! In Discord (checked December 2026) a message looks like this:
//!   ListItem id="chat-messages-<channel>-<message>"
//!     Group
//!       Button                                 a reply's quote, with a message-content of its own
//!       Text                                   author and time
//!       Group id="message-content-<message>"   the text, as runs, links, mentions and emoji
//!       Group                                  reactions, pictures, hover buttons

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    Text,
    Button,
    Image,
    Link,
    List,
    #[default]
    Other,
}

#[derive(Debug, Clone, Default)]
pub struct Node {
    pub kind: Kind,
    pub id: String,
    pub name: String,
    /// A time, such as the "(edited)" mark.
    pub is_time: bool,
    pub top: i32,
    pub bottom: i32,
    pub children: Vec<Node>,
}

/// The message's number, if this element is a Discord message.
pub fn discord_message(id: &str) -> Option<&str> {
    id.strip_prefix("chat-messages-")?.rsplit('-').next()
}

/// The text of a Discord message, or None if it has none (a picture, a sticker, a system line).
pub fn discord_text(item: &Node) -> Option<String> {
    let content = format!("message-content-{}", discord_message(&item.id)?);
    text(item.find(&content)?)
}

/// All the text in it, one line per line on screen where the author broke it.
pub fn text(node: &Node) -> Option<String> {
    let mut written = Written::default();
    written.add(node);
    tidy(&written.text)
}

/// Without extra spaces and empty lines, and without what stands for a picture. None if nothing is
/// left.
pub fn tidy(text: &str) -> Option<String> {
    let text = text.replace('\u{fffc}', "").replace('\r', "\n");
    let lines: Vec<_> = text
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

impl Node {
    fn find(&self, id: &str) -> Option<&Node> {
        if self.id == id {
            return Some(self);
        }
        self.children.iter().find_map(|c| c.find(id))
    }
}

#[derive(Default)]
struct Written {
    text: String,
    /// Top and bottom of the last piece.
    last: Option<(i32, i32)>,
}

impl Written {
    fn add(&mut self, node: &Node) {
        if node.is_time {
            return;
        }
        let whole = matches!(node.kind, Kind::Button | Kind::Image | Kind::Link);
        if !whole && !node.children.is_empty() {
            node.children.iter().for_each(|c| self.add(c));
            return;
        }
        // Lists, quotes and headings are on lines of their own without a line break in the text.
        if node.bottom > node.top {
            if self
                .last
                .is_some_and(|last| !same_line(last, (node.top, node.bottom)))
            {
                self.text.push('\n');
            }
            self.last = Some((node.top, node.bottom));
        }
        self.text.push_str(&node.name);
    }
}

fn same_line(a: (i32, i32), b: (i32, i32)) -> bool {
    let overlap = a.1.min(b.1) - a.0.max(b.0);
    overlap * 2 > (a.1 - a.0).min(b.1 - b.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(kind: Kind, name: &str, top: i32) -> Node {
        Node {
            kind,
            name: name.into(),
            top,
            bottom: top + 20,
            ..Node::default()
        }
    }

    fn content(id: &str, children: Vec<Node>) -> Node {
        Node {
            id: format!("message-content-{id}"),
            children,
            ..node(Kind::Other, "", 0)
        }
    }

    fn item(children: Vec<Node>) -> Node {
        Node {
            id: "chat-messages-1-2".into(),
            children: vec![Node {
                children,
                ..Node::default()
            }],
            ..node(Kind::Other, "Mateo 10:01 hola", 0)
        }
    }

    #[test]
    fn takes_only_the_message_itself() {
        let quote = Node {
            children: vec![content("1", vec![node(Kind::Text, "an older message", 0)])],
            ..node(Kind::Button, "an older message", 0)
        };
        let found = discord_text(&item(vec![
            quote,
            node(Kind::Text, "Mateo 10:01", 20),
            content("2", vec![node(Kind::Text, "no mames wey", 40)]),
            node(Kind::Button, "Add reaction", 60),
        ]));
        assert_eq!(found.as_deref(), Some("no mames wey"));
    }

    #[test]
    fn joins_runs_and_keeps_line_breaks() {
        let bold = Node {
            children: vec![node(Kind::Text, "ya", 0)],
            ..node(Kind::Other, "", 0)
        };
        let edited = Node {
            is_time: true,
            ..node(Kind::Text, "(edited)", 20)
        };
        let found = text(&content(
            "2",
            vec![
                node(Kind::Text, "oye ", 0),
                node(Kind::Button, "@Mateo", 0),
                node(Kind::Text, " ven ", 0),
                bold,
                node(Kind::Image, ":wave:", 0),
                Node {
                    bottom: 0,
                    ..node(Kind::Text, "\n", 0)
                },
                node(Kind::Text, "por favor ", 20),
                edited,
            ],
        ));
        assert_eq!(found.as_deref(), Some("oye @Mateo ven ya:wave:\npor favor"));
    }

    #[test]
    fn blocks_go_on_their_own_line() {
        let found = text(&content(
            "2",
            vec![node(Kind::Text, "una cita", 0), node(Kind::Text, "uno", 30)],
        ));
        assert_eq!(found.as_deref(), Some("una cita\nuno"));
    }

    #[test]
    fn a_picture_has_no_text() {
        assert_eq!(
            discord_text(&item(vec![node(Kind::Image, "Image", 20)])),
            None
        );
        assert_eq!(discord_text(&item(vec![content("2", vec![])])), None);
    }
}

//! Reads chat messages and text boxes through UI Automation, the interface screen readers use.

use crate::{
    clipboard::Borrowed,
    draft,
    keys::Press,
    marked::{self, Look, Mark, Marked, letters},
    message::{self, LONGEST},
    place::inside,
    windows_list::{exe_of, is_discord, is_terminal, process_of},
};
use message::{Kind, Node};
use serde::Serialize;
use std::{
    mem::ManuallyDrop,
    sync::mpsc,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{HWND, POINT, RECT},
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
                CoTaskMemFree,
            },
            Ole::SafeArrayDestroy,
            Variant::VARIANT,
        },
        UI::{
            Accessibility::*,
            WindowsAndMessaging::{
                GA_ROOT, GUITHREADINFO, GetAncestor, GetClassNameW, GetDesktopWindow,
                GetForegroundWindow, GetGUIThreadInfo, GetWindowRect, GetWindowTextW,
                GetWindowThreadProcessId, WindowFromPoint,
            },
        },
    },
    core::{BSTR, IUnknown, Interface, Result},
};

pub struct Uia {
    automation: IUIAutomation,
    walker: IUIAutomationTreeWalker,
    snapshot: IUIAutomationCacheRequest,
    /// The same without any text.
    places: IUIAutomationCacheRequest,
    /// What a single element is.
    role: IUIAutomationCacheRequest,
    /// Which window a single element is, if it is one.
    handle: IUIAutomationCacheRequest,
    /// Where an element is, and where the ones right in it are.
    parts: IUIAutomationCacheRequest,
    /// What the app answers if not all of a text looks the same.
    mixed: IUnknown,
    /// Matches what a window with readable content has at least one of.
    content: IUIAutomationCondition,
}

/// Where a text to translate comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// The app gave the text of the whole message.
    Message,
    /// The user selected it.
    Selection,
    /// From a picture of the screen, so a letter may be wrong.
    Screen,
}

/// A message under the pointer, or what the user selected.
pub struct Found {
    pub text: Marked,
    pub rect: RECT,
    pub source: Source,
    pub in_discord: bool,
    /// None if it isn't a whole message that the app gave.
    pub whole: Option<Whole>,
}

pub struct Whole {
    element: ManuallyDrop<IUIAutomationElement>,
    /// Where that was. It can be only the first of some paragraphs.
    was: RECT,
    /// Everything that the app counts as its text, and where that is. Only while it is read.
    text: Marked,
    range: Option<IUIAutomationTextRange>,
}

impl Drop for Whole {
    /// Even this waits for the app.
    fn drop(&mut self) {
        let element = Sent(unsafe { ManuallyDrop::take(&mut self.element) });
        std::thread::spawn(move || drop(element));
    }
}

/// Something of UI Automation that goes to another thread. All of them share it, see `Uia::new`.
struct Sent<T>(T);

unsafe impl<T> Send for Sent<T> {}

/// A message under a resting pointer.
pub struct Words {
    pub rect: RECT,
    /// None if it is a picture, for example.
    pub words: Option<RECT>,
    element: IUIAutomationElement,
}

/// What the user had typed when they pressed the shortcut.
#[derive(Clone)]
pub struct Draft {
    pub window: HWND,
    pub chat: String,
    pub text: String,
    pub rect: RECT,
    place: Place,
}

/// The text box a draft is in.
#[derive(Clone)]
enum Place {
    Seen(IUIAutomationElement),
    /// Somewhere in this window, which has the keyboard but shows Windows only a picture. Gajim is
    /// like that. Its text can only be copied and pasted.
    Hidden(HWND),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadError {
    /// The pointer is between messages, or the app shows Windows nothing there.
    NoMessage,
    /// A picture, a sticker or a system line.
    NoText,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DraftError {
    NoTextBox,
    /// There may be one, but Windows can't look into this app. `hidden_draft` can.
    Hidden,
    Empty,
    /// Nothing was copied: no text box, an empty one, or one that doesn't let its text be copied.
    NothingCopied,
    /// The clipboard is busy, or holds something that couldn't be put back.
    Clipboard,
    /// A Japanese, Chinese or Korean word is still being typed.
    Composing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocked {
    /// Another window, chat, text box or draft since the shortcut was pressed. Nothing was typed.
    Changed,
    /// Mentions, emoji or code would be lost. Nothing was typed.
    Rich,
    /// The text had to be pasted, but the clipboard couldn't be used. Nothing was typed.
    Clipboard,
    /// The app didn't take the new text. The box still has the draft.
    Fixed,
    /// The translation has other links than the draft, or fewer emoji. Nothing was typed.
    Lost,
    /// The text was typed, but the box doesn't show what it should.
    Unsure,
}

/// What the user selected at this spot of the window, or else the message there. An app that hangs is
/// asked on another thread, and has nothing to say.
pub fn read(window: HWND, point: POINT) -> std::result::Result<Found, ReadError> {
    let window = Sent(window);
    let found = in_time(Duration::from_secs(3), move || {
        let Sent(window) = { window };
        let uia = Uia::new().map_err(|_| ReadError::NoMessage)?;
        uia.read(window, point)
    });
    found.unwrap_or(Err(ReadError::NoMessage))
}

/// Does it on another thread. None if that takes longer.
fn in_time<T: 'static>(limit: Duration, work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (sender, result) = mpsc::channel();
    std::thread::spawn(move || sender.send(Sent(work())));
    result.recv_timeout(limit).ok().map(|Sent(done)| done)
}

/// Whether this window is the one that shows at this spot.
pub fn is_over(window: HWND, point: POINT) -> bool {
    let top = unsafe { GetAncestor(WindowFromPoint(point), GA_ROOT) };
    top == window
}

pub fn same_rect(a: RECT, b: RECT) -> bool {
    (a.left, a.top, a.right, a.bottom) == (b.left, b.top, b.right, b.bottom)
}

/// How long Discord or a browser may take to know what is at a spot. On a busy computer this can be
/// long. Most of the time it is some hundredths of a second.
const SLOW: Duration = Duration::from_millis(1000);
/// How much of a text box is read. That is far more than what can be translated, and a listed app may
/// have a whole book open.
const MOST: i32 = 100_000;

/// Whether this is Discord, a browser or another app that is a web page inside.
fn is_page(window: HWND) -> bool {
    let mut name = [0; 64];
    let length = unsafe { GetClassNameW(window, &mut name) };
    String::from_utf16_lossy(&name[..length.max(0) as usize]).starts_with("Chrome_WidgetWin_")
}

/// How far the pointer may be from selected text: they let go of the button a little beside it.
const NEAR: i32 = 24;

fn overlap(a: RECT, b: RECT) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

/// The smallest place with both of these.
fn joined(a: RECT, b: RECT) -> RECT {
    RECT {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    }
}

/// Waits for something the chat app does a moment after it is asked to.
fn wait_for(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    loop {
        if done() {
            return true;
        }
        if start.elapsed() > limit {
            return false;
        }
        std::thread::sleep(Duration::from_millis(8));
    }
}

pub fn title(window: HWND) -> String {
    let mut buffer = [0; 512];
    let length = unsafe { GetWindowTextW(window, &mut buffer) };
    String::from_utf16_lossy(&buffer[..length.max(0) as usize])
}

impl Draft {
    pub fn in_discord(&self) -> bool {
        is_discord(&exe_of(process_of(self.window)))
    }

    /// Whether its text can only be known by copying it.
    pub fn is_hidden(&self) -> bool {
        matches!(self.place, Place::Hidden(_))
    }

    pub fn with_text(&self, text: String) -> Self {
        Self {
            text,
            ..self.clone()
        }
    }
}

impl Uia {
    /// Call on the thread that will use it.
    pub fn new() -> Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            // A chat app that hangs must not hang the translator.
            let limits: IUIAutomation2 = automation.cast()?;
            limits.SetConnectionTimeout(1000)?;
            limits.SetTransactionTimeout(1500)?;

            let snapshot_of = |properties: &[UIA_PROPERTY_ID], mode| {
                let request = automation.CreateCacheRequest()?;
                for property in properties {
                    request.AddProperty(*property)?;
                }
                request.SetTreeScope(TreeScope_Subtree)?;
                request.SetTreeFilter(&automation.RawViewCondition()?)?;
                request.SetAutomationElementMode(mode)?;
                Ok::<_, windows::core::Error>(request)
            };
            let all = [
                UIA_ControlTypePropertyId,
                UIA_AutomationIdPropertyId,
                UIA_NamePropertyId,
                UIA_BoundingRectanglePropertyId,
                UIA_AriaRolePropertyId,
                UIA_LevelPropertyId,
                UIA_ValueValuePropertyId,
            ];
            let snapshot = snapshot_of(&all, AutomationElementMode_Full)?;
            let some = [
                UIA_ControlTypePropertyId,
                UIA_AutomationIdPropertyId,
                UIA_BoundingRectanglePropertyId,
            ];
            let places = snapshot_of(&some, AutomationElementMode_None)?;
            let some = [UIA_ControlTypePropertyId, UIA_AriaRolePropertyId];
            let role = snapshot_of(&some, AutomationElementMode_Full)?;
            role.SetTreeScope(TreeScope_Element)?;
            let some = [UIA_NativeWindowHandlePropertyId];
            let handle = snapshot_of(&some, AutomationElementMode_Full)?;
            handle.SetTreeScope(TreeScope_Element)?;
            let some = [UIA_BoundingRectanglePropertyId];
            let parts = snapshot_of(&some, AutomationElementMode_Full)?;
            parts.SetTreeScope(TreeScope(TreeScope_Element.0 | TreeScope_Children.0))?;

            // Not buttons: a title bar has those even when there is nothing else.
            let kinds = [
                UIA_TextControlTypeId,
                UIA_EditControlTypeId,
                UIA_DocumentControlTypeId,
                UIA_HyperlinkControlTypeId,
                UIA_ListItemControlTypeId,
            ];
            let mut content = automation.CreateFalseCondition()?;
            for kind in kinds {
                let one = automation
                    .CreatePropertyCondition(UIA_ControlTypePropertyId, &kind.0.into())?;
                content = automation.CreateOrCondition(&content, &one)?;
            }
            Ok(Self {
                content,
                walker: automation.RawViewWalker()?,
                mixed: automation.ReservedMixedAttributeValue()?,
                automation,
                snapshot,
                places,
                role,
                handle,
                parts,
            })
        }
    }

    /// Asks the app for its text once, because browsers and Discord only prepare it on request.
    pub fn wake(&self, window: HWND) {
        unsafe {
            let Ok(root) = self.automation.ElementFromHandle(window) else {
                return;
            };
            let document = UIA_DocumentControlTypeId.0.into();
            if let Ok(condition) = self
                .automation
                .CreatePropertyCondition(UIA_ControlTypePropertyId, &document)
            {
                let _ = root.FindFirst(TreeScope_Subtree, &condition);
            }
        }
    }

    /// What `read` does, on this thread.
    pub fn read(&self, window: HWND, point: POINT) -> std::result::Result<Found, ReadError> {
        // A page only gets its text ready once someone asks.
        let limit = if is_page(window) {
            SLOW
        } else {
            Duration::ZERO
        };
        if !wait_for(limit, || !self.shows_nothing(window)) {
            return Err(ReadError::NoMessage);
        }
        let mut found = self.message_in(window, point);
        if let Some(selected) = self.selected_at(point, found.as_ref().ok())
            && is_over(window, point)
        {
            return Ok(selected);
        }
        if let Some(whole) = found.as_mut().ok().and_then(|f| f.whole.as_mut()) {
            whole.range = None;
        }
        found
    }

    /// The message at this spot, if the spot belongs to this window and not to one beside or over it.
    fn message_in(&self, window: HWND, point: POINT) -> std::result::Result<Found, ReadError> {
        let inside = || is_over(window, point);
        if !inside() {
            return Err(ReadError::NoMessage);
        }
        // Browsers and Discord first guess what is there, and only know it a moment later.
        let mut found = Err(ReadError::NoMessage);
        let start = Instant::now();
        wait_for(SLOW, || {
            let is_late = start.elapsed() > Duration::from_millis(100);
            // Asked before the message: if it is known by now what is there, that counts.
            let is_known = is_late && !(is_page(window) && self.is_guess(point));
            found = self.message_at(point);
            is_known || !matches!(found, Err(ReadError::NoMessage))
        });
        // Another window may have come over it in the meantime, and then it was that one's text.
        if inside() {
            found
        } else {
            Err(ReadError::NoMessage)
        }
    }

    /// What is at this spot of the screen.
    fn element_at(&self, point: POINT) -> Option<IUIAutomationElement> {
        let found = unsafe {
            self.automation
                .ElementFromPointBuildCache(point, &self.handle)
        };
        let found = found.ok()?;
        // Sometimes Windows says for every spot that only the desktop is there, whatever is open.
        let is_desktop = unsafe { found.CachedNativeWindowHandle() == Ok(GetDesktopWindow()) };
        if !is_desktop {
            return Some(found);
        }
        let window = unsafe { GetAncestor(WindowFromPoint(point), GA_ROOT) };
        self.part_at(window, point)
    }

    /// What is at this spot of a window, found by where its parts are, without asking Windows for it.
    pub fn part_at(&self, window: HWND, point: POINT) -> Option<IUIAutomationElement> {
        let root = unsafe {
            self.automation
                .ElementFromHandleBuildCache(window, &self.parts)
        };
        let root = root.ok()?;
        let area = |e: &IUIAutomationElement| {
            let r = unsafe { e.CachedBoundingRectangle() }.unwrap_or_default();
            i64::from(r.right - r.left) * i64::from(r.bottom - r.top)
        };
        let whole = area(&root);
        let mut smallest = root.clone();
        let mut open = vec![root];
        // Much more than there is around one spot, but an app may have anything.
        for _ in 0..200 {
            let Some(element) = open.pop() else { break };
            let before = open.len();
            open.extend(children_of(&element).filter_map(|child| {
                let place = unsafe { child.CachedBoundingRectangle() }.ok()?;
                let child = inside(place, point, 0).then_some(child)?;
                unsafe { child.BuildUpdatedCache(&self.parts) }.ok()
            }));
            // The last one is on top, so it is next. Discord has empty layers over everything.
            if open.len() == before {
                if area(&element) * 2 < whole {
                    return Some(element);
                }
                if area(&element) < area(&smallest) {
                    smallest = element;
                }
            }
        }
        Some(smallest)
    }

    /// Whether a page only says that this spot is somewhere in it. In Discord that is always the first
    /// answer, because it has layers over everything.
    fn is_guess(&self, point: POINT) -> bool {
        let Some(leaf) = self.element_at(point) else {
            return true;
        };
        let size = |e: &IUIAutomationElement| {
            let place = unsafe { e.CurrentBoundingRectangle() }.unwrap_or_default();
            (place.right - place.left, place.bottom - place.top)
        };
        let (width, height) = size(&leaf);
        let mut now = Some(leaf);
        for _ in 0..10 {
            let Some(element) = now else { break };
            if unsafe { element.CurrentControlType() } == Ok(UIA_DocumentControlTypeId) {
                // Nearly as large is enough, because of scroll bars.
                let page = size(&element);
                return width * 10 >= page.0 * 9 && height * 10 >= page.1 * 9;
            }
            now = unsafe { self.walker.GetParentElement(&element) }.ok();
        }
        false
    }

    pub fn message_at(&self, point: POINT) -> std::result::Result<Found, ReadError> {
        let leaf = self.element_at(point).ok_or(ReadError::NoMessage)?;
        if let Some((element, id)) = self.discord_message(&leaf) {
            let content = self.snapshot(&element).and_then(|e| content_of(e, &id));
            return self.found(&[content.ok_or(ReadError::NoText)?], element, true);
        }
        // Discord's own controls and names are not messages. Other apps give the paragraph.
        if self.is_discord(&leaf) {
            return Err(ReadError::NoMessage);
        }
        let leaf = self.text_at(leaf, point).ok_or(ReadError::NoMessage)?;
        let parts = self.paragraphs(leaf);
        let first = parts.first().ok_or(ReadError::NoMessage)?.clone();
        self.found(&parts, first, false)
    }

    /// The text at this spot of the element. Where text is right in an entry of a list, Windows only
    /// tells of the entry.
    fn text_at(&self, element: IUIAutomationElement, spot: POINT) -> Option<IUIAutomationElement> {
        fn find(element: IUIAutomationElement, spot: POINT) -> Option<IUIAutomationElement> {
            let is_text = unsafe { element.CachedControlType() } == Ok(UIA_TextControlTypeId);
            let deeper = children_of(&element).find_map(|child| find(child, spot));
            deeper.or_else(|| {
                let area = unsafe { element.CachedBoundingRectangle() }.ok()?;
                (is_text && inside(area, spot, 0)).then_some(element)
            })
        }
        let kind = unsafe { element.CurrentControlType() }.ok()?;
        if kind == UIA_TextControlTypeId {
            return Some(element);
        }
        let role = || unsafe { element.CurrentAriaRole() }.unwrap_or_default();
        if kind != UIA_ListItemControlTypeId && role() != "row" {
            return None;
        }
        find(self.snapshot(&element)?, spot)
    }

    /// The Discord message that this is a part of, and its id.
    fn discord_message(
        &self,
        leaf: &IUIAutomationElement,
    ) -> Option<(IUIAutomationElement, String)> {
        let mut element = leaf.clone();
        for _ in 0..30 {
            let id = unsafe { element.CurrentAutomationId() }
                .unwrap_or_default()
                .to_string();
            if let Some(id) = message::discord_message(&id) {
                return Some((element, id.to_string()));
            }
            element = unsafe { self.walker.GetParentElement(&element) }.ok()?;
        }
        None
    }

    /// Where the Discord message at this spot is, and where its words are, if it has any. It doesn't
    /// look at what they say.
    pub fn words_at(&self, point: POINT) -> Option<Words> {
        let leaf = self.element_at(point)?;
        let (element, id) = self.discord_message(&leaf)?;
        let rect = unsafe { element.CurrentBoundingRectangle() }.ok()?;
        Some(Words {
            words: self.words_in(&element, &id),
            rect,
            element,
        })
    }

    fn words_in(&self, element: &IUIAutomationElement, id: &str) -> Option<RECT> {
        fn collect(element: &IUIAutomationElement, all: &mut Vec<RECT>) {
            if unsafe { element.CachedControlType() } == Ok(UIA_TextControlTypeId) {
                all.extend(unsafe { element.CachedBoundingRectangle() });
            }
            for child in children_of(element) {
                collect(&child, all);
            }
        }
        let root = unsafe { element.BuildUpdatedCache(&self.places) }.ok()?;
        let content = content_of(root, id)?;
        let mut parts = Vec::new();
        collect(&content, &mut parts);
        // The last words: they end the lowest, and there the furthest to the right.
        let parts = parts.into_iter().filter(|r| r.right > r.left);
        parts.max_by_key(|r| (r.bottom, r.right))
    }

    /// Whether these are no longer where they were.
    pub fn words_moved(&self, words: &Words) -> bool {
        unsafe { words.element.CurrentBoundingRectangle() }
            .map_or(true, |r| !same_rect(r, words.rect))
    }

    /// Where this spot of a message is now, or None if the message is gone.
    pub fn follow(&self, words: &Words, spot: POINT) -> Option<POINT> {
        match unsafe { words.element.CurrentBoundingRectangle() } {
            Ok(now) if now.bottom > now.top => Some(POINT {
                x: spot.x + now.left - words.rect.left,
                y: spot.y + now.top - words.rect.top,
            }),
            // The app may have made a new one in the same place.
            _ => {
                let now = self.words_at(spot)?;
                same_rect(now.rect, words.rect).then_some(spot)
            }
        }
    }

    /// What these say, one after the other. All of them are the message, or a part of it.
    fn found(
        &self,
        parts: &[IUIAutomationElement],
        message: IUIAutomationElement,
        in_discord: bool,
    ) -> std::result::Result<Found, ReadError> {
        let was =
            unsafe { message.CurrentBoundingRectangle() }.map_err(|_| ReadError::NoMessage)?;
        let mut nodes: Vec<Node> = parts.iter().map(node_from_cache).collect();
        let rect = nodes.iter().skip(1).fold(was, |all, n| joined(all, n.area));
        let node = match nodes.len() {
            1 => nodes.remove(0),
            _ => Node {
                area: rect,
                children: nodes,
                ..Node::default()
            },
        };
        let mut whole = message::text(&node, in_discord);
        if whole.clone().tidy().is_none() {
            return Err(ReadError::NoText);
        }
        let range = self.range_over(parts);
        // Nobody will see how a longer one looks.
        let is_short = letters(&node.shown()).count() <= LONGEST;
        if let Some(range) = range.as_ref().filter(|_| is_short) {
            whole.add_looks(&self.looks(range, in_discord));
        }
        let text = whole.clone().tidy().ok_or(ReadError::NoText)?;
        Ok(Found {
            text: if in_discord {
                text
            } else {
                text.without_answered()
            },
            rect,
            source: Source::Message,
            in_discord,
            whole: Some(Whole {
                element: ManuallyDrop::new(message),
                was,
                text: whole,
                range,
            }),
        })
    }

    fn range_over(&self, parts: &[IUIAutomationElement]) -> Option<IUIAutomationTextRange> {
        let (first, rest) = parts.split_first()?;
        let range = self.range_of(first)?;
        if let Some(last) = rest.last() {
            let (last, end) = (self.range_of(last)?, TextPatternRangeEndpoint_End);
            unsafe { range.MoveEndpointByRange(end, &last, end) }.ok()?;
        }
        Some(range)
    }

    /// Where the element is in the app's text, if the app has that. In browsers the whole page has it,
    /// in simpler apps the element itself.
    fn range_of(&self, element: &IUIAutomationElement) -> Option<IUIAutomationTextRange> {
        let mut now = element.clone();
        for i in 0..40 {
            let pattern =
                unsafe { now.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) };
            match pattern {
                Ok(pattern) if i == 0 => return unsafe { pattern.DocumentRange() }.ok(),
                Ok(pattern) => return unsafe { pattern.RangeFromChild(element) }.ok(),
                Err(_) => now = unsafe { self.walker.GetParentElement(&now) }.ok()?,
            }
        }
        None
    }

    /// How the app says that this text looks. If it takes too long, only of the start.
    fn looks(&self, range: &IUIAutomationTextRange, in_discord: bool) -> Vec<Look> {
        const LIMIT: Duration = Duration::from_millis(200);
        let start = Instant::now();
        // The elements tell the rest in Discord.
        let rest = [
            UIA_FontWeightAttributeId,
            UIA_IsItalicAttributeId,
            UIA_StrikethroughStyleAttributeId,
            UIA_FontNameAttributeId,
        ];
        let mut asked = vec![UIA_UnderlineStyleAttributeId, UIA_StyleIdAttributeId];
        match in_discord {
            true => asked.push(UIA_FontSizeAttributeId),
            false => asked.extend(rest),
        }
        let mut same = Style::default();
        asked.retain(|id| match self.ask(range, *id) {
            Answer::Mixed => true,
            Answer::Same(value) => {
                same.set(*id, &value);
                false
            }
            Answer::Nothing => false,
        });
        // A whole message in bold or in a small font is how this app shows all of them.
        same.weight = 0;
        same.is_code = false;
        let mut styles = Vec::new();
        let done = self.each_style(range, &asked, &same, |text, style| {
            styles.push((text, style));
            start.elapsed() < LIMIT
        });
        if done.is_err() {
            // What it said until then is still right.
        }
        let sizes = styles.iter().filter(|(_, s)| !s.is_heading());
        let size = sizes.map(|(_, s)| s.size).fold(0.0, f64::max);
        let looks = styles.into_iter().map(|(text, style)| Look {
            text,
            marks: style.marks(),
            kind: if style.style == StyleId_Quote.0 {
                Some(marked::Kind::Quote)
            } else if !style.is_heading() && style.size < size * 0.9 {
                Some(marked::Kind::Small)
            } else {
                None
            },
        });
        looks.collect()
    }

    /// Goes through the text in pieces that look the same, until `then` says no.
    fn each_style(
        &self,
        range: &IUIAutomationTextRange,
        asked: &[UIA_TEXTATTRIBUTE_ID],
        same: &Style,
        mut then: impl FnMut(String, Style) -> bool,
    ) -> Result<()> {
        let (start, end) = (TextPatternRangeEndpoint_Start, TextPatternRangeEndpoint_End);
        unsafe {
            if asked.is_empty() {
                then(range.GetText(-1)?.to_string(), same.clone());
                return Ok(());
            }
            let now = range.Clone()?;
            now.MoveEndpointByRange(end, range, start)?;
            while now.MoveEndpointByUnit(end, TextUnit_Format, 1)? > 0 {
                let mut is_last = now.CompareEndpoints(end, range, end)? >= 0;
                if is_last {
                    now.MoveEndpointByRange(end, range, end)?;
                }
                // A quote and the text below it can come as one piece.
                let mixed =
                    |id: &UIA_TEXTATTRIBUTE_ID| matches!(self.ask(&now, *id), Answer::Mixed);
                if asked.iter().any(mixed) {
                    let first = now.Clone()?;
                    first.MoveEndpointByRange(end, &now, start)?;
                    first.MoveEndpointByUnit(end, TextUnit_Paragraph, 1)?;
                    if first.CompareEndpoints(end, &now, end)? < 0
                        && first.CompareEndpoints(end, &now, start)? > 0
                    {
                        now.MoveEndpointByRange(end, &first, end)?;
                        is_last = false;
                    }
                }
                let mut style = same.clone();
                for id in asked {
                    let mut answer = self.ask(&now, *id);
                    if matches!(answer, Answer::Mixed) {
                        let first = now.Clone()?;
                        first.MoveEndpointByRange(end, &now, start)?;
                        first.MoveEndpointByUnit(end, TextUnit_Character, 1)?;
                        answer = self.ask(&first, *id);
                    }
                    if let Answer::Same(value) = answer {
                        style.set(*id, &value);
                    }
                }
                if !then(now.GetText(-1)?.to_string(), style) || is_last {
                    break;
                }
                now.MoveEndpointByRange(start, &now, end)?;
            }
        }
        Ok(())
    }

    fn ask(&self, range: &IUIAutomationTextRange, id: UIA_TEXTATTRIBUTE_ID) -> Answer {
        let Ok(value) = (unsafe { range.GetAttributeValue(id) }) else {
            return Answer::Nothing;
        };
        match IUnknown::try_from(&value) {
            Ok(it) if it == self.mixed => Answer::Mixed,
            Ok(_) => Answer::Nothing,
            Err(_) => Answer::Same(value),
        }
    }

    /// This part of the message with its marks, if it is one.
    fn part(&self, whole: &Whole, selected: &IUIAutomationTextRange, text: &str) -> Option<Marked> {
        let (start, end) = (TextPatternRangeEndpoint_Start, TextPatternRangeEndpoint_End);
        let range = whole.range.as_ref()?;
        let before = unsafe {
            let starts_in = range.CompareEndpoints(start, selected, start).ok()? <= 0;
            let ends_in = range.CompareEndpoints(end, selected, end).ok()? >= 0;
            if !starts_in || !ends_in {
                return None;
            }
            let before = range.Clone().ok()?;
            before.MoveEndpointByRange(end, selected, start).ok()?;
            before.GetText(-1).ok()?.to_string()
        };
        whole.text.part(letters(&before).count(), text)
    }

    /// What is selected of some Discord messages, without the times and what else is around them.
    fn messages_in(&self, selected: &IUIAutomationTextRange) -> Option<Marked> {
        let (start, end) = (TextPatternRangeEndpoint_Start, TextPatternRangeEndpoint_End);
        let mut all = Vec::new();
        let mut length = 0;
        let first = unsafe {
            let first = selected.Clone().ok()?;
            first.MoveEndpointByRange(end, selected, start).ok()?;
            first.MoveEndpointByUnit(end, TextUnit_Character, 1).ok()?;
            let leaf = first.GetEnclosingElement().ok()?;
            self.discord_message(&leaf)?.0
        };
        let mut now = Some(first.clone());
        while let Some(element) = now {
            let id = unsafe { element.CurrentAutomationId() }.unwrap_or_default();
            // There are other things between the messages, such as a line for a new day.
            if let Some(id) = message::discord_message(&id.to_string()) {
                let range = self.range_of(&element)?;
                if unsafe { range.CompareEndpoints(start, selected, end) }.ok()? >= 0 {
                    break;
                }
                let message = self.snapshot(&element)?;
                let name = person_in(&message, id);
                let said = content_of(message, id).and_then(|c| self.selected_of(&c, selected));
                let said = said.unwrap_or_default();
                length += letters(&said.plain()).count();
                all.push((name, said));
            }
            if length > LONGEST {
                break; // too long anyway
            }
            now = unsafe { self.walker.GetNextSiblingElement(&element) }.ok();
        }
        // A name is only above the first of some messages.
        if let Some((name @ None, _)) = all.first_mut() {
            *name = self.person_before(first);
        }
        message::conversation(all)
    }

    /// Who wrote the messages right before this one.
    fn person_before(&self, message: IUIAutomationElement) -> Option<String> {
        let mut now = message;
        for _ in 0..30 {
            now = unsafe { self.walker.GetPreviousSiblingElement(&now) }.ok()?;
            let id = unsafe { now.CurrentAutomationId() }.unwrap_or_default();
            let name = message::discord_message(&id.to_string())
                .and_then(|id| person_in(&self.snapshot(&now)?, id));
            if name.is_some() {
                return name;
            }
        }
        None
    }

    /// The part of this message's text that is selected.
    fn selected_of(
        &self,
        content: &IUIAutomationElement,
        selected: &IUIAutomationTextRange,
    ) -> Option<Marked> {
        let (start, end) = (TextPatternRangeEndpoint_Start, TextPatternRangeEndpoint_End);
        let found = self
            .found(std::slice::from_ref(content), content.clone(), true)
            .ok()?;
        let whole = found.whole.as_ref()?;
        let part = unsafe { whole.range.as_ref()?.Clone() }.ok()?;
        let (from, to) = unsafe {
            (
                part.CompareEndpoints(start, selected, start).ok()?,
                part.CompareEndpoints(end, selected, end).ok()?,
            )
        };
        if from >= 0 && to <= 0 {
            return Some(found.text);
        }
        let text = unsafe {
            if from < 0 {
                part.MoveEndpointByRange(start, selected, start).ok()?;
            }
            if to > 0 {
                part.MoveEndpointByRange(end, selected, end).ok()?;
            }
            part.GetText(-1).ok()?.to_string()
        };
        let marked = self.part(whole, &part, &text);
        marked.or_else(|| message::plain(&text))
    }

    /// What the user has selected at this spot. Not if they point at a `message` that it isn't in,
    /// because then they mean that one, and not in a text box, because that is their own. Without a
    /// message it has to be right there: a selection elsewhere may be old and private.
    pub fn selected_at(&self, point: POINT, message: Option<&Found>) -> Option<Found> {
        let leaf = self.element_at(point)?;
        // The whole page knows it, or in simpler apps the text itself.
        let mut element = Some(leaf);
        for _ in 0..40 {
            let now = element?;
            if let Some((range, text, rects)) = self.selected_in(&now) {
                let near = RECT {
                    left: point.x - NEAR,
                    top: point.y - NEAR,
                    right: point.x + NEAR,
                    bottom: point.y + NEAR,
                };
                let place = message.map_or(near, |m| m.rect);
                let (first, rest) = rects.split_first()?;
                let around = unsafe { range.GetEnclosingElement() }.ok()?;
                if !rects.iter().any(|r| overlap(*r, place)) || self.is_typed(around) {
                    return None;
                }
                let whole = message.and_then(|m| m.whole.as_ref());
                let part = whole.and_then(|w| self.part(w, &range, &text));
                let messages = || self.messages_in(&range);
                let marked = part.or_else(messages).or_else(|| message::plain(&text));
                return Some(Found {
                    text: marked?,
                    rect: rest.iter().fold(*first, |all, r| joined(all, *r)),
                    source: Source::Selection,
                    in_discord: message.is_some_and(|m| m.in_discord),
                    whole: None,
                });
            }
            element = unsafe { self.walker.GetParentElement(&now) }.ok();
        }
        None
    }

    /// Where it is in the text, what it says, and where the parts of it are that can be seen.
    fn selected_in(
        &self,
        element: &IUIAutomationElement,
    ) -> Option<(IUIAutomationTextRange, String, Vec<RECT>)> {
        unsafe {
            let pattern: IUIAutomationTextPattern =
                element.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
            let all = pattern.GetSelection().ok()?;
            (0..all.Length().ok()?).find_map(|i| {
                let range = all.GetElement(i).ok()?;
                let text = range.GetText(-1).ok()?.to_string();
                message::plain(&text)?;
                let rects = self.rects_of(&range)?;
                Some((range, text, rects))
            })
        }
    }

    fn rects_of(&self, range: &IUIAutomationTextRange) -> Option<Vec<RECT>> {
        unsafe {
            let array = range.GetBoundingRectangles().ok()?;
            let mut rects = std::ptr::null_mut();
            let count = self
                .automation
                .SafeArrayToRectNativeArray(array, &mut rects);
            let _ = SafeArrayDestroy(array);
            let count = usize::try_from(count.ok()?).ok()?;
            let all = if rects.is_null() {
                Vec::new()
            } else {
                std::slice::from_raw_parts(rects, count).to_vec()
            };
            CoTaskMemFree(Some(rects.cast()));
            Some(all)
        }
    }

    fn is_typed(&self, element: IUIAutomationElement) -> bool {
        let mut element = Some(element);
        for _ in 0..10 {
            let Some(now) = element else { break };
            if is_writable(&now) {
                return true;
            }
            element = unsafe { self.walker.GetParentElement(&now) }.ok();
        }
        false
    }

    fn is_discord(&self, element: &IUIAutomationElement) -> bool {
        let process = unsafe { element.CurrentProcessId() }.unwrap_or_default();
        is_discord(&exe_of(process as u32))
    }

    /// The largest element around a piece of text that holds only one text: a paragraph with what is
    /// in it, or the paragraphs of an entry in a list of messages. In snapshots.
    fn paragraphs(&self, leaf: IUIAutomationElement) -> Vec<IUIAutomationElement> {
        let mut around = Vec::new();
        let mut in_entry = 0;
        let mut now = leaf.clone();
        for _ in 0..14 {
            let Ok(parent) = (unsafe { self.walker.GetParentElementBuildCache(&now, &self.role) })
            else {
                break;
            };
            let kind = unsafe { parent.CachedControlType() }.unwrap_or_default();
            let role = unsafe { parent.CachedAriaRole() }
                .unwrap_or_default()
                .to_string();
            if kind == UIA_DocumentControlTypeId || role.ends_with("cell") {
                break;
            }
            around.push(parent.clone());
            if kind == UIA_ListItemControlTypeId || role == "row" {
                in_entry = around.len();
            }
            now = parent;
        }
        let mut now = leaf.clone();
        let mut best = vec![self.snapshot(&leaf).unwrap_or(leaf)];
        for (i, parent) in around.into_iter().enumerate() {
            let Some(root) = self.snapshot(&parent) else {
                break;
            };
            let node = node_from_cache(&root);
            if node.is_text() && node.parts().count() < 2 {
                now = parent;
                continue;
            }
            if node.is_text() && (node.is_line() || node.kind == Kind::List) {
                best = vec![root];
                now = parent;
                continue;
            }
            // Beside the paragraph there can be others of the same message, but beside an entry only
            // other messages.
            if i < in_entry && node.kind != Kind::List {
                let mut all: Vec<_> = children_of(&root).collect();
                if let Some(place) = all.iter().position(|c| self.same_element(c, &now)) {
                    let run = node.paragraphs(place);
                    if run.len() > 1 {
                        best = all.drain(run).collect();
                    }
                }
            }
            break;
        }
        best
    }

    fn snapshot(&self, element: &IUIAutomationElement) -> Option<IUIAutomationElement> {
        unsafe { element.BuildUpdatedCache(&self.snapshot) }.ok()
    }

    fn node(&self, element: &IUIAutomationElement) -> Option<Node> {
        Some(node_from_cache(&self.snapshot(element)?))
    }

    /// Where the message is now, or else where it was: new messages push the older ones up.
    pub fn place_of_message(&self, found: &Found) -> RECT {
        let now = found.whole.as_ref().and_then(|w| {
            let now = unsafe { w.element.CurrentBoundingRectangle() }.ok()?;
            let (right, down) = (now.left - w.was.left, now.top - w.was.top);
            (now.bottom > now.top).then_some(RECT {
                left: found.rect.left + right,
                top: found.rect.top + down,
                right: found.rect.right + right,
                bottom: found.rect.bottom + down,
            })
        });
        now.unwrap_or(found.rect)
    }

    /// Whether this window shows Windows no text at all, only a picture.
    pub fn shows_nothing(&self, window: HWND) -> bool {
        unsafe { self.automation.ElementFromHandle(window) }.is_ok_and(|root| self.is_blank(&root))
    }

    fn is_blank(&self, element: &IUIAutomationElement) -> bool {
        unsafe { element.FindFirst(TreeScope_Descendants, &self.content) }.is_err()
    }

    /// The text box with the keyboard focus, and what is typed in it, if it is in this window.
    pub fn draft(&self, window: HWND) -> std::result::Result<Draft, DraftError> {
        let element =
            unsafe { self.automation.GetFocusedElement() }.map_err(|_| DraftError::NoTextBox)?;
        let draft = self.draft_in(window, element)?;
        if self.has_focus(&draft) {
            Ok(draft)
        } else {
            Err(DraftError::NoTextBox)
        }
    }

    pub fn draft_in(
        &self,
        window: HWND,
        element: IUIAutomationElement,
    ) -> std::result::Result<Draft, DraftError> {
        let exe = exe_of(process_of(window));
        let password = unsafe { element.CurrentIsPassword() }.is_ok_and(|p| p.as_bool());
        let kind = unsafe { element.CurrentControlType() }.unwrap_or_default();
        let writable = is_writable(&element);
        let usable = if password {
            false
        } else if is_discord(&exe) {
            // Only the boxes for messages: its search is a combo box, and names, settings and the
            // like have a single line.
            let properties = unsafe { element.CurrentAriaProperties() }.unwrap_or_default();
            let lines = properties.to_string().contains("multiline=true");
            kind == UIA_EditControlTypeId && lines && writable
        } else {
            // Notepad calls its text box a document, and some web pages a group.
            [
                UIA_EditControlTypeId,
                UIA_DocumentControlTypeId,
                UIA_GroupControlTypeId,
                UIA_CustomControlTypeId,
            ]
            .contains(&kind)
                && writable
        };
        // Before the text, because that changes with every key of a word that is being composed.
        let composes = usable && composing(&element);
        let Some(text) = usable.then(|| self.text_of(&element)).flatten() else {
            let text_box = usable || self.is_hidden(&element, kind);
            let hidden = !password && !is_discord(&exe) && !is_terminal(&exe) && text_box;
            return Err(if hidden {
                DraftError::Hidden
            } else {
                DraftError::NoTextBox
            });
        };
        if composes {
            return Err(DraftError::Composing);
        }
        // Some web pages report a thing without text in an empty box.
        let empty = |c: char| c.is_whitespace() || c == '\u{fffc}';
        if text.chars().all(empty) || is_only_label(&element, &text) {
            return Err(DraftError::Empty);
        }
        let rect = unsafe { element.CurrentBoundingRectangle() }.unwrap_or_default();
        Ok(Draft {
            window,
            chat: draft::chat_name(&title(window)),
            text,
            rect,
            place: Place::Seen(element),
        })
    }

    /// Whether the keyboard goes to something that says nothing about itself. A list or a button does.
    fn is_hidden(&self, element: &IUIAutomationElement, kind: UIA_CONTROLTYPE_ID) -> bool {
        let vague = [
            UIA_WindowControlTypeId,
            UIA_PaneControlTypeId,
            UIA_CustomControlTypeId,
            UIA_GroupControlTypeId,
            UIA_DocumentControlTypeId,
        ];
        vague.contains(&kind) && self.is_blank(element)
    }

    /// The draft in a window that Windows can't look into. Copies it the way a person would, and
    /// puts the clipboard back.
    pub fn hidden_draft(
        &self,
        window: HWND,
        press: impl Fn(Press) -> bool,
    ) -> std::result::Result<Draft, DraftError> {
        let place = Place::Hidden(focus_of(window));
        let mut clipboard = Borrowed::new().ok_or(DraftError::Clipboard)?;
        let copied = clipboard.copied(window, COPYING, || press(Press::CopyAll));
        let text = draft::visible(&copied.ok_or(DraftError::NothingCopied)?);
        if text.trim().is_empty() {
            return Err(DraftError::Empty);
        }
        Ok(Draft {
            window,
            chat: draft::chat_name(&title(window)),
            text,
            rect: bottom_of(window),
            place,
        })
    }

    fn text_of(&self, element: &IUIAutomationElement) -> Option<String> {
        unsafe {
            let pattern: IUIAutomationTextPattern =
                element.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
            let raw = pattern.DocumentRange().ok()?.GetText(MOST).ok()?;
            if raw.len() >= MOST as usize {
                return Some(raw.to_string()); // too long, whatever there is in it
            }
            Some(draft::visible(&raw.to_string()))
        }
    }

    /// What the draft's text box holds now, if that can be known without copying it.
    pub fn current_text(&self, draft: &Draft) -> Option<String> {
        match &draft.place {
            Place::Seen(element) => self.text_of(element),
            Place::Hidden(_) => None,
        }
    }

    /// Whether the keyboard still goes to the draft's window and text box.
    pub fn has_focus(&self, draft: &Draft) -> bool {
        let same = || match &draft.place {
            Place::Seen(element) => unsafe { self.automation.GetFocusedElement() }
                .is_ok_and(|now| self.same_element(&now, element)),
            Place::Hidden(place) => focus_of(draft.window) == *place,
        };
        let front = unsafe { GetForegroundWindow() };
        front == draft.window && same()
    }

    /// Where the draft's text box is now, or else the bottom of its window.
    pub fn place_of(&self, draft: &Draft) -> RECT {
        let now = match &draft.place {
            Place::Seen(element) => unsafe { element.CurrentBoundingRectangle() },
            Place::Hidden(_) => Ok(RECT::default()),
        }
        .unwrap_or_default();
        if now.right > now.left {
            now
        } else {
            bottom_of(draft.window)
        }
    }

    pub fn same_box(&self, a: &Draft, b: &Draft) -> bool {
        let same = match (&a.place, &b.place) {
            (Place::Seen(a), Place::Seen(b)) => self.same_element(a, b),
            (Place::Hidden(a), Place::Hidden(b)) => a == b,
            _ => false,
        };
        a.window == b.window && a.chat == b.chat && same
    }

    fn same_element(&self, a: &IUIAutomationElement, b: &IUIAutomationElement) -> bool {
        unsafe { self.automation.CompareElements(a, b) }.is_ok_and(|same| same.as_bool())
    }

    fn same_chat(&self, draft: &Draft) -> bool {
        draft::chat_name(&title(draft.window)) == draft.chat
    }

    /// Whether the same chat still holds the same draft, wherever the focus is. For a hidden draft
    /// only the chat is known.
    pub fn same_text(&self, draft: &Draft) -> bool {
        let same = || self.current_text(draft).as_deref() == Some(&draft.text);
        self.same_chat(draft) && (draft.is_hidden() || same())
    }

    /// Whether the draft was edited or sent. Not known while the user is in another chat.
    pub fn is_gone(&self, draft: &Draft) -> bool {
        self.same_chat(draft)
            && self
                .current_text(draft)
                .is_some_and(|now| now != draft.text)
    }

    /// Turns the draft into `new` by selecting what changes and typing over it. Its first lines stay
    /// untouched if they are the same, so adding a translation below never types the user's own text
    /// again. Writing the value directly would change what is shown, but the chat app would still send
    /// the old text.
    ///
    /// `in_place` says whether the keyboard still goes to the draft's box. It is asked before
    /// anything is touched, because selecting would pull the focus back, and right before typing.
    /// `ready` gets the text that `type_text` will, which is nothing if what is selected has to go.
    /// What takes time belongs there, because nothing is sure any more after a wait.
    pub fn replace(
        &self,
        draft: &Draft,
        new: &str,
        in_place: impl Fn() -> bool,
        ready: impl FnOnce(&str) -> bool,
        type_text: impl FnOnce(&str) -> bool,
    ) -> std::result::Result<(), Blocked> {
        let Place::Seen(element) = &draft.place else {
            return Err(Blocked::Changed);
        };
        if !self.same_text(draft) || composing(element) || !in_place() {
            return Err(Blocked::Changed);
        }
        if draft::visible(new) == draft.text {
            return Ok(());
        }
        let pattern: IUIAutomationTextPattern =
            unsafe { element.GetCurrentPatternAs(UIA_TextPatternId) }
                .map_err(|_| Blocked::Changed)?;
        let all = unsafe { pattern.DocumentRange() }.map_err(|_| Blocked::Changed)?;
        let kept = draft::kept(&draft.text, new);
        // Better not at all than by typing again what should stay.
        let place = after(&all, &draft.text[..kept]).ok_or(Blocked::Fixed)?;
        let (stays, goes) = draft.text.split_at(kept);
        let retypes = !goes.is_empty() && kept < new.len();
        if !draft::is_plain(&draft.text) || (retypes && self.has_objects(element)) {
            return Err(Blocked::Rich);
        }
        if !in_place() {
            return Err(Blocked::Changed);
        }
        if !ready(&new[kept..]) {
            return Err(Blocked::Clipboard);
        }
        if !in_place() {
            return Err(Blocked::Changed);
        }
        let selected =
            || selection(&pattern, &all).is_some_and(|(b, now)| b == stays && now == goes);
        // Mostly the cursor is at the end already.
        if !selected() {
            unsafe { place.Select() }.map_err(|_| Blocked::Changed)?;
            // The app selects a moment later. Typing before that would land somewhere else.
            wait_for(Duration::from_millis(400), selected);
            if kept > 0 {
                // Discord's editor looks at its selection only ten times a second. A letter makes it
                // look, but a line break or Delete goes to where the cursor was before.
                std::thread::sleep(Duration::from_millis(200));
            }
        }
        // The box as a whole too: they may have typed something behind the cursor. The selection last,
        // because that is what a click changes without leaving any other trace.
        let same = || self.same_text(draft) && !composing(element) && in_place() && selected();
        let blocked = if !same() {
            Blocked::Changed
        } else if !type_text(&new[kept..]) {
            Blocked::Unsure
        } else {
            let expected = draft::visible(new);
            let done = wait_for(Duration::from_millis(1500), || {
                self.current_text(draft).as_deref() == Some(&expected)
            });
            return if done { Ok(()) } else { Err(Blocked::Unsure) };
        };
        // Left selected, the draft would be wiped by the next key the user presses. Selecting also
        // takes the focus, so this is only for when the user is still in the box.
        unsafe {
            if element
                .CurrentHasKeyboardFocus()
                .is_ok_and(|yes| yes.as_bool())
            {
                let _ = all
                    .MoveEndpointByRange(
                        TextPatternRangeEndpoint_Start,
                        &all,
                        TextPatternRangeEndpoint_End,
                    )
                    .and_then(|()| all.Select());
            }
        }
        Err(blocked)
    }

    /// The same for a hidden draft: copies it to see that it is unchanged, pastes over it or at its
    /// end, and copies again to see that it worked. A paste never sends, even with line breaks.
    ///
    /// Nothing shows what a key or a click does in there, so `in_place` must say no after any of them.
    /// `press` must not press anything in another window.
    pub fn replace_hidden(
        &self,
        draft: &Draft,
        new: &str,
        in_place: impl Fn() -> bool,
        press: impl Fn(Press) -> bool,
    ) -> std::result::Result<(), Blocked> {
        if !draft::is_plain(&draft.text) {
            return Err(Blocked::Rich);
        }
        let mut clipboard = Borrowed::new().ok_or(Blocked::Clipboard)?;
        if !self.same_chat(draft) || !in_place() {
            return Err(Blocked::Changed);
        }
        let copy = |clipboard: &mut Borrowed, how: Press| {
            let copied = clipboard.copied(draft.window, COPYING, || press(how));
            copied.map(|raw| draft::lines(&raw))
        };
        // This leaves the cursor at the end.
        let now = copy(&mut clipboard, Press::CopyAll).unwrap_or_default();
        if draft::visible(&now) != draft.text || !in_place() {
            return Err(Blocked::Changed);
        }
        if draft::visible(new) == draft.text {
            return Ok(());
        }
        // Only what is missing at the end, if the rest can stay. With more blank lines there than
        // that has, it can't be added without taking them away.
        let added = if draft::kept(&draft.text, new) == draft.text.len() {
            Some(new.strip_prefix(&now).ok_or(Blocked::Fixed)?)
        } else {
            None
        };
        if !clipboard.put(added.unwrap_or(new)) {
            return Err(Blocked::Clipboard);
        }
        if !clipboard.noticed(&in_place) || !self.same_chat(draft) {
            return Err(if clipboard.is_unchanged() {
                Blocked::Changed
            } else {
                Blocked::Clipboard
            });
        }
        let (paste, look) = match added {
            // Pasting late does no harm here, as long as nothing is selected.
            Some(_) => (Press::Paste, Press::CopyAll),
            None => (Press::PasteAll, Press::CopyAllSelected),
        };
        if !press(paste) {
            return Err(Blocked::Unsure);
        }
        let expected = draft::visible(new);
        let mut now = None;
        let mut selected = false;
        wait_for(Duration::from_millis(3000), || {
            // The app takes the text off the clipboard a moment later. Copying before that would take
            // it away.
            std::thread::sleep(Duration::from_millis(150));
            // The user went on, and the keys would get in their way. Or someone copied something, and
            // copying again would lose it.
            if !in_place() || !clipboard.is_ours() {
                now = None;
                return true;
            }
            now = copy(&mut clipboard, look).map(|now| draft::visible(&now));
            // GTK pastes only once it gets the clipboard, which another program can hold up for a
            // second. Without a selection by then, it would add to the draft instead.
            if added.is_none() {
                selected = now.as_ref().is_none_or(|now| *now == draft.text);
                if !selected {
                    press(Press::Unselect);
                }
            }
            now.as_deref() == Some(&expected)
        });
        if selected {
            press(Press::Unselect);
        }
        match now {
            Some(text) if text == expected => Ok(()),
            Some(text) if text == draft.text => Err(Blocked::Fixed),
            _ => Err(Blocked::Unsure),
        }
    }

    /// Emoji, mentions and links the chat app has already turned into objects.
    fn has_objects(&self, element: &IUIAutomationElement) -> bool {
        fn any(node: &Node) -> bool {
            node.children.iter().any(|c| {
                matches!(c.kind, Kind::Image | Kind::Button | Kind::Link | Kind::List) || any(c)
            })
        }
        self.node(element).is_none_or(|n| any(&n))
    }
}

/// Longer than any app needs to copy a chat message, unless there is nothing to copy.
const COPYING: Duration = Duration::from_millis(400);

/// Where the text box is in most chat apps.
pub fn bottom_of(window: HWND) -> RECT {
    let mut place = RECT::default();
    let _ = unsafe { GetWindowRect(window, &mut place) };
    RECT {
        // Beside the list of chats that most apps have on the left.
        left: place.left + (place.right - place.left) / 3,
        top: place.bottom - 60,
        ..place
    }
}

/// The window inside this one that gets the key presses.
fn focus_of(window: HWND) -> HWND {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let _ = GetGUIThreadInfo(GetWindowThreadProcessId(window, None), &mut info);
    }
    info.hwndFocus
}

/// Whether the user can type in it.
fn is_writable(element: &IUIAutomationElement) -> bool {
    unsafe {
        if let Ok(value) =
            element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
        {
            return value.CurrentIsReadOnly().is_ok_and(|r| !r.as_bool());
        }
        // Formatted text has no simple value, but says it of its text.
        element
            .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
            .and_then(|p| {
                p.DocumentRange()?
                    .GetAttributeValue(UIA_IsReadOnlyAttributeId)
            })
            .is_ok_and(|r| bool::try_from(&r) == Ok(false))
    }
}

/// Browsers give an empty box's label as its text: "Type a message".
fn is_only_label(element: &IUIAutomationElement, text: &str) -> bool {
    unsafe {
        element.CurrentName().is_ok_and(|name| name == text)
            && element
                .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                .and_then(|p| p.CurrentValue())
                .is_ok_and(|value| draft::visible(&value.to_string()).trim().is_empty())
    }
}

fn composing(element: &IUIAutomationElement) -> bool {
    unsafe {
        element
            .GetCurrentPatternAs::<IUIAutomationTextEditPattern>(UIA_TextEditPatternId)
            .and_then(|p| p.GetActiveComposition())
            .and_then(|range| range.GetText(-1))
            .is_ok_and(|text| !text.is_empty())
    }
}

/// What is before the selection, and what is selected.
fn selection(
    pattern: &IUIAutomationTextPattern,
    all: &IUIAutomationTextRange,
) -> Option<(String, String)> {
    unsafe {
        let all_selected = pattern.GetSelection().ok()?;
        if all_selected.Length().ok()? != 1 {
            return None;
        }
        let now = all_selected.GetElement(0).ok()?;
        let before = all.Clone().ok()?;
        before
            .MoveEndpointByRange(
                TextPatternRangeEndpoint_End,
                &now,
                TextPatternRangeEndpoint_Start,
            )
            .ok()?;
        let text = |range: &IUIAutomationTextRange| Some(range.GetText(-1).ok()?.to_string());
        Some((draft::lines(&text(&before)?), draft::visible(&text(&now)?)))
    }
}

/// From right after this text, which `all` starts with, to the end.
fn after(all: &IUIAutomationTextRange, text: &str) -> Option<IUIAutomationTextRange> {
    let (start, end) = (TextPatternRangeEndpoint_Start, TextPatternRangeEndpoint_End);
    unsafe {
        let rest = all.Clone().ok()?;
        if text.is_empty() {
            return Some(rest);
        }
        let before = all.Clone().ok()?;
        before.MoveEndpointByRange(end, all, start).ok()?;
        // Apps count invisible marks too, and some characters differently.
        for _ in 0..8 {
            let now = draft::lines(&before.GetText(-1).ok()?.to_string());
            if now == text {
                rest.MoveEndpointByRange(start, &before, end).ok()?;
                return Some(rest);
            }
            let missing = draft::steps(text) - draft::steps(&now);
            if missing == 0 || before.MoveEndpointByUnit(end, TextUnit_Character, missing) == Ok(0)
            {
                return None;
            }
        }
        None
    }
}

enum Answer {
    Same(VARIANT),
    Mixed,
    Nothing,
}

/// How a piece of text looks.
#[derive(Clone, Default)]
struct Style {
    weight: i32,
    size: f64,
    /// Windows' number for headings, quotes and so on.
    style: i32,
    is_italic: bool,
    is_underlined: bool,
    is_struck: bool,
    is_code: bool,
}

impl Style {
    #[allow(non_upper_case_globals)]
    fn set(&mut self, id: UIA_TEXTATTRIBUTE_ID, value: &VARIANT) {
        let number = || i32::try_from(value).unwrap_or_default();
        match id {
            UIA_FontWeightAttributeId => self.weight = number(),
            UIA_FontSizeAttributeId => self.size = f64::try_from(value).unwrap_or_default(),
            UIA_StyleIdAttributeId => self.style = number(),
            UIA_IsItalicAttributeId => self.is_italic = bool::try_from(value).unwrap_or_default(),
            UIA_UnderlineStyleAttributeId => self.is_underlined = number() != 0,
            UIA_StrikethroughStyleAttributeId => self.is_struck = number() != 0,
            UIA_FontNameAttributeId => {
                let name = BSTR::try_from(value).unwrap_or_default().to_string();
                let name = name.to_lowercase();
                let fonts = ["mono", "consolas", "courier", "menlo", "monaco", "cascadia"];
                self.is_code = fonts.iter().any(|f| name.contains(f));
            }
            _ => {}
        }
    }

    fn is_heading(&self) -> bool {
        (StyleId_Heading1.0..=StyleId_Heading9.0).contains(&self.style)
    }

    fn marks(&self) -> Vec<Mark> {
        let all = [
            (self.weight >= 600, Mark::Bold),
            (self.is_italic, Mark::Italic),
            (self.is_underlined, Mark::Underline),
            (self.is_struck, Mark::Strike),
            (self.is_code, Mark::Code),
        ];
        let has = all.into_iter().filter(|(has, _)| *has);
        has.map(|(_, mark)| mark).collect()
    }
}

/// What the author wrote, in a snapshot of a Discord message.
fn content_of(message: IUIAutomationElement, id: &str) -> Option<IUIAutomationElement> {
    let id = format!("message-content-{id}");
    first_in(message, &|e| has_id(e, &id))
}

/// Who wrote it, in a snapshot of a Discord message, if it says so above the text.
fn person_in(message: &IUIAutomationElement, id: &str) -> Option<String> {
    let is_heading = |e: &IUIAutomationElement| {
        unsafe { e.CachedAriaRole() }.is_ok_and(|role| role == "heading")
    };
    let (name, content) = (
        format!("message-username-{id}"),
        format!("message-content-{id}"),
    );
    let is_any = |e: &_| has_id(e, &name) || has_id(e, &content) || is_heading(e);
    let above = first_in(message.clone(), &is_any).filter(|e| !has_id(e, &content))?;
    node_from_cache(&above).person()
}

fn has_id(element: &IUIAutomationElement, id: &str) -> bool {
    unsafe { element.CachedAutomationId() }.is_ok_and(|i| i == id)
}

/// The first one in a snapshot that is like this.
fn first_in(
    element: IUIAutomationElement,
    is: &dyn Fn(&IUIAutomationElement) -> bool,
) -> Option<IUIAutomationElement> {
    if is(&element) {
        return Some(element);
    }
    children_of(&element).find_map(|child| first_in(child, is))
}

fn children_of(element: &IUIAutomationElement) -> impl Iterator<Item = IUIAutomationElement> {
    let list = unsafe { element.GetCachedChildren() }.ok();
    let count = list
        .as_ref()
        .map_or(0, |l| unsafe { l.Length() }.unwrap_or(0));
    (0..count).filter_map(move |i| unsafe { list.as_ref()?.GetElement(i) }.ok())
}

#[allow(non_upper_case_globals)]
fn node_from_cache(element: &IUIAutomationElement) -> Node {
    unsafe {
        let value = |id| element.GetCachedPropertyValue(id);
        let role = element.CachedAriaRole().unwrap_or_default().to_string();
        let kind = match (
            role.as_str(),
            element.CachedControlType().unwrap_or_default(),
        ) {
            ("heading", _) => {
                let level = value(UIA_LevelPropertyId).and_then(|v| i32::try_from(&v));
                Kind::Heading(level.unwrap_or_default())
            }
            ("strong", _) => Kind::Marked(Mark::Bold),
            ("emphasis", _) => Kind::Marked(Mark::Italic),
            ("insertion", _) => Kind::Marked(Mark::Underline),
            ("deletion", _) => Kind::Marked(Mark::Strike),
            ("code", _) => Kind::Code,
            ("time", _) => Kind::Time,
            (_, UIA_TextControlTypeId) => Kind::Text,
            (_, UIA_ButtonControlTypeId) => Kind::Button,
            (_, UIA_ImageControlTypeId) => Kind::Image,
            (_, UIA_HyperlinkControlTypeId) => Kind::Link,
            (_, UIA_ListControlTypeId) => Kind::List,
            (_, UIA_ListItemControlTypeId) => Kind::Item,
            _ => Kind::Other,
        };
        let address = value(UIA_ValueValuePropertyId).and_then(|v| BSTR::try_from(&v));
        let address = address.ok().filter(|_| kind == Kind::Link);
        let children = children_of(element).map(|child| node_from_cache(&child));
        Node {
            kind,
            name: element.CachedName().unwrap_or_default().to_string(),
            address: address.unwrap_or_default().to_string(),
            area: element.CachedBoundingRectangle().unwrap_or_default(),
            children: children.collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_does_not_wait_for_an_app_that_hangs() {
        let limit = Duration::from_millis(30);
        assert_eq!(in_time(Duration::from_secs(5), || 1), Some(1));
        assert_eq!(in_time(limit, move || std::thread::sleep(limit * 10)), None);
    }
}

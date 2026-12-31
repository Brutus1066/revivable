//! The full-screen view: choices on the left, what they do on the right,
//! results that fill in while GitHub answers.

use crate::brief::brief;
use crate::collect::Filter;
use crate::date::years_before;
use crate::engine::{Engine, Event, Outcome, Request, Sort, arrange, surprise};
use crate::kinds::{self, Kind};
use crate::name::Name;
use crate::report::{self, Item, clean};
use crate::verdict::Verdict;
use crate::view::{self, Role, cut, short_number};
use ratatui::Frame;
use ratatui::crossterm::event::{self, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::symbols::border;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Padding, Paragraph, Wrap};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use unicode_width::UnicodeWidthStr;

const PAGE: usize = 24;
/// From this width on, the list and one project stand side by side.
const WIDE: u16 = 110;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    Wanted,
    Kinds,
    Surprise,
    Search,
    Check,
    Stars,
    Deps,
    Active,
}

const CHOICES: [(Choice, &str, &str, &str); 8] = [
    (
        Choice::Wanted,
        "Owners asking for help",
        "Projects whose owner says, in an open issue or the README, that they are looking for a \
         maintainer. The surest way to be welcome.",
        "revivable wanted",
    ),
    (
        Choice::Kinds,
        "Quiet projects by kind",
        "Nothing pushed for three years, yet people still star, use or ask for them. Pick one kind \
         or several, from old torrent trackers to games.",
        "revivable find trackers seedbox",
    ),
    (
        Choice::Surprise,
        "Surprise me",
        "Three random kinds from a random place in the list. Good for ideas.",
        "revivable find --surprise",
    ),
    (
        Choice::Search,
        "Search by words",
        "Quiet projects with your words in the name, the description or the README.",
        "revivable search terminal music",
    ),
    (
        Choice::Check,
        "Look at one project",
        "Is it dead, who carries it on, what does the licence allow, and what do people want from \
         it? Type OWNER/NAME or paste its address.",
        "revivable check plietar/librespot",
    ),
    (
        Choice::Stars,
        "Starred projects that went quiet",
        "Goes through your stars, or those of anyone else, and shows what stopped and where it \
         continues.",
        "revivable stars",
    ),
    (
        Choice::Deps,
        "Dependencies that went quiet",
        "Reads the package files in a folder and shows which direct dependencies are quiet, \
         archived or marked as deprecated.",
        "revivable deps .",
    ),
    (
        Choice::Active,
        "Living projects by kind",
        "The same kinds, but projects with recent work, to use or to help.",
        "revivable find privacy --active",
    ),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Screen {
    Home,
    Kinds,
    Results,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Purpose {
    Search,
    Check,
    Stars,
    Deps,
    Language,
    Narrow,
}

struct Input {
    purpose: Purpose,
    text: String,
}

struct Results {
    request: Request,
    /// The same thing on the command line.
    command: String,
    items: Vec<Item>,
    notes: Vec<String>,
    next: Option<usize>,
    total: Option<usize>,
    left_out: usize,
    is_done: bool,
    problem: Option<String>,
    selected: usize,
    offset: usize,
    scroll: u16,
    is_open: bool,
    narrow: String,
    sort: Sort,
}

enum Message {
    Event(Event),
    Done(Result<Outcome, String>),
}

pub struct App {
    engine: Arc<Engine>,
    sender: Sender<(u64, Message)>,
    receiver: Receiver<(u64, Message)>,
    /// Answers to an earlier request are thrown away.
    run: u64,
    screen: Screen,
    choice: usize,
    kind: usize,
    chosen: Vec<bool>,
    wants_active: bool,
    language: Option<String>,
    input: Option<Input>,
    results: Option<Results>,
    says: Option<(Role, String)>,
    shows_help: bool,
    has_color: bool,
    tick: usize,
    is_over: bool,
}

pub fn run(engine: Engine) -> Result<(), String> {
    let mut app = App::new(engine);
    // Also puts the screen back if the program should ever panic.
    let mut terminal = ratatui::try_init().map_err(|e| format!("no full-screen view: {e}"))?;
    let result = (|| -> std::io::Result<()> {
        while !app.is_over {
            app.listen();
            terminal.draw(|frame| app.draw(frame))?;
            if event::poll(Duration::from_millis(120))?
                && let event::Event::Key(key) = event::read()?
                // Windows also reports letting go of a key.
                && key.kind != KeyEventKind::Release
            {
                app.press(key);
            }
            app.tick = app.tick.wrapping_add(1);
        }
        Ok(())
    })();
    ratatui::restore();
    result.map_err(|e| e.to_string())
}

impl App {
    pub fn new(engine: Engine) -> Self {
        let (sender, receiver) = channel();
        Self {
            engine: Arc::new(engine),
            sender,
            receiver,
            run: 0,
            screen: Screen::Home,
            choice: 0,
            kind: 0,
            chosen: vec![false; kinds::all().len()],
            wants_active: false,
            language: None,
            input: None,
            results: None,
            says: None,
            shows_help: false,
            has_color: std::env::var_os("NO_COLOR").is_none_or(|value| value.is_empty()),
            tick: 0,
            is_over: false,
        }
    }

    // Asking

    fn start(&mut self, request: Request, command: String) {
        self.run += 1;
        let sort = request.usual_sort();
        self.screen = Screen::Results;
        self.says = None;
        self.results = Some(Results {
            request: request.clone(),
            command,
            items: Vec::new(),
            notes: Vec::new(),
            next: None,
            total: None,
            left_out: 0,
            is_done: false,
            problem: None,
            selected: 0,
            offset: 0,
            scroll: 0,
            is_open: matches!(request, Request::Check(_)),
            narrow: String::new(),
            sort,
        });
        let (engine, sender, run) = (self.engine.clone(), self.sender.clone(), self.run);
        std::thread::spawn(move || {
            let outcome = engine.run(&request, sort, &|event| {
                let _ = sender.send((run, Message::Event(event)));
            });
            let _ = sender.send((run, Message::Done(outcome)));
        });
    }

    fn listen(&mut self) {
        while let Ok((run, message)) = self.receiver.try_recv() {
            let Some(results) = self.results.as_mut().filter(|_| run == self.run) else {
                continue;
            };
            let selected = results.name_of_selected();
            match message {
                Message::Event(Event::Total(total)) => results.total = Some(total),
                Message::Event(Event::LeftOut) => results.left_out += 1,
                Message::Event(Event::Found(item)) => {
                    results.items.push(*item);
                    arrange(&mut results.items, results.sort);
                }
                Message::Done(Ok(outcome)) => {
                    results.items = outcome.items;
                    results.notes = outcome.notes;
                    results.next = outcome.next;
                    results.is_done = true;
                    // The order may have been changed in the meantime.
                    arrange(&mut results.items, results.sort);
                }
                Message::Done(Err(problem)) => {
                    results.problem = Some(problem);
                    results.is_done = true;
                }
            }
            results.select(selected);
        }
    }

    fn filter(&self, min_stars: u64, years: u32) -> Filter {
        Filter {
            language: self.language.clone(),
            min_stars,
            day: years_before(self.engine.today(), years),
            ..Filter::default()
        }
    }

    fn language_option(&self) -> String {
        match &self.language {
            Some(language) if language.contains([' ', '+', '#']) => {
                format!(" --language \"{language}\"")
            }
            Some(language) => format!(" --language {language}"),
            None => String::new(),
        }
    }

    fn find(&mut self, kinds: Vec<&'static Kind>, skip: usize) {
        let names: Vec<&str> = kinds.iter().map(|kind| kind.name).collect();
        let mut command = format!(
            "revivable find {}{}",
            names.join(" "),
            self.language_option()
        );
        if self.wants_active {
            command += " --active";
        }
        if skip > 0 {
            command += &format!(" --skip {skip}");
        }
        let filter = Filter {
            is_active: self.wants_active,
            ..self.filter(50, if self.wants_active { 1 } else { 3 })
        };
        let request = Request::Find {
            kinds,
            filter,
            min_stars: None,
            skip,
            limit: PAGE,
        };
        self.start(request, command);
    }

    fn wanted(&mut self, skip: usize) {
        let mut command = format!("revivable wanted{}", self.language_option());
        if skip > 0 {
            command += &format!(" --skip {skip}");
        }
        let request = Request::Wanted {
            filter: Filter {
                day: self.engine.asked_since(None),
                ..self.filter(100, 2)
            },
            skip,
            limit: PAGE,
        };
        self.start(request, command);
    }

    fn choose(&mut self) {
        let ask = |purpose| {
            Some(Input {
                purpose,
                text: String::new(),
            })
        };
        match CHOICES[self.choice].0 {
            Choice::Wanted => self.wanted(0),
            choice @ (Choice::Kinds | Choice::Active) => {
                self.wants_active = choice == Choice::Active;
                self.screen = Screen::Kinds;
            }
            Choice::Surprise => {
                let now = SystemTime::now().duration_since(UNIX_EPOCH);
                let (kinds, skip) =
                    surprise(kinds::all(), now.map_or(1, |now| now.as_nanos() as u64));
                self.wants_active = false;
                self.find(kinds, skip);
            }
            Choice::Search => self.input = ask(Purpose::Search),
            Choice::Check => self.input = ask(Purpose::Check),
            Choice::Stars => self.input = ask(Purpose::Stars),
            Choice::Deps => self.input = ask(Purpose::Deps),
        }
    }

    fn answer(&mut self, input: Input) {
        let text = input.text.trim().to_string();
        match input.purpose {
            Purpose::Language => self.language = Some(text).filter(|text| !text.is_empty()),
            // Applied while typing.
            Purpose::Narrow => {}
            Purpose::Search if text.is_empty() => {}
            Purpose::Search => {
                let command = format!("revivable search {text}{}", self.language_option());
                let filter = Filter {
                    words: Some(text),
                    ..self.filter(100, 3)
                };
                self.start(
                    Request::Search {
                        filter,
                        limit: PAGE,
                    },
                    command,
                );
            }
            Purpose::Check => match Name::parse(&text) {
                Ok(name) => {
                    let command = format!("revivable check {name}");
                    self.start(Request::Check(vec![name]), command);
                }
                Err(problem) => self.says = Some((Role::Bad, problem)),
            },
            Purpose::Stars => {
                let command = format!("revivable stars {text}");
                let request = Request::Stars {
                    user: Some(text).filter(|text| !text.is_empty()),
                    day: years_before(self.engine.today(), 2),
                    limit: 30,
                };
                self.start(request, command.trim_end().into());
            }
            Purpose::Deps => {
                let folder = if text.is_empty() { ".".into() } else { text };
                let command = format!("revivable deps \"{folder}\"");
                let folder = PathBuf::from(folder);
                self.start(Request::Deps { folder, limit: 100 }, command);
            }
        }
    }

    // Keys

    pub fn press(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            // Raw mode takes Ctrl+C away from the system.
            self.is_over |= key.code == KeyCode::Char('c');
            return;
        }
        if self.shows_help {
            self.shows_help = false;
            return;
        }
        self.says = None;
        if self.input.is_some() {
            self.type_in(key.code);
            return;
        }
        match key.code {
            KeyCode::Char('q') => self.is_over = true,
            KeyCode::Char('?') | KeyCode::F(1) => self.shows_help = true,
            code => match self.screen {
                Screen::Home => self.press_home(code),
                Screen::Kinds => self.press_kinds(code),
                Screen::Results => self.press_results(code),
            },
        }
    }

    fn type_in(&mut self, code: KeyCode) {
        let Some(input) = self.input.as_mut() else {
            return;
        };
        match code {
            KeyCode::Char(c) if input.text.chars().count() < 200 => input.text.push(c),
            KeyCode::Backspace => {
                input.text.pop();
            }
            KeyCode::Esc => {
                if input.purpose == Purpose::Narrow {
                    self.narrow(String::new());
                }
                self.input = None;
                return;
            }
            KeyCode::Enter => {
                if let Some(input) = self.input.take() {
                    self.answer(input);
                }
                return;
            }
            _ => {}
        }
        if let Some(input) = self.input.as_ref().filter(|i| i.purpose == Purpose::Narrow) {
            self.narrow(input.text.clone());
        }
    }

    fn narrow(&mut self, text: String) {
        if let Some(results) = &mut self.results {
            let selected = results.name_of_selected();
            results.narrow = text;
            results.select(selected);
        }
    }

    fn press_home(&mut self, code: KeyCode) {
        match code {
            KeyCode::Up | KeyCode::Char('k') => self.choice = self.choice.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                self.choice = (self.choice + 1).min(CHOICES.len() - 1)
            }
            KeyCode::Enter | KeyCode::Right => self.choose(),
            KeyCode::Char('l') => self.ask_language(),
            KeyCode::Char(c) => {
                let number = c.to_digit(10).and_then(|n| (n as usize).checked_sub(1));
                if let Some(number) = number.filter(|n| *n < CHOICES.len()) {
                    self.choice = number;
                    self.choose();
                }
            }
            _ => {}
        }
    }

    fn ask_language(&mut self) {
        self.input = Some(Input {
            purpose: Purpose::Language,
            text: self.language.clone().unwrap_or_default(),
        });
    }

    fn press_kinds(&mut self, code: KeyCode) {
        match code {
            KeyCode::Up | KeyCode::Char('k') => self.kind = self.kind.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                self.kind = (self.kind + 1).min(kinds::all().len() - 1)
            }
            KeyCode::Char(' ') => self.chosen[self.kind] = !self.chosen[self.kind],
            KeyCode::Char('l') => self.ask_language(),
            KeyCode::Enter => {
                let marked = kinds::all()
                    .iter()
                    .zip(&self.chosen)
                    .filter(|(_, is_chosen)| **is_chosen);
                let mut kinds: Vec<&'static Kind> = marked.map(|(kind, _)| kind).collect();
                if kinds.is_empty() {
                    kinds.push(&kinds::all()[self.kind]);
                }
                self.find(kinds, 0);
            }
            KeyCode::Esc | KeyCode::Left | KeyCode::Backspace => self.screen = Screen::Home,
            _ => {}
        }
    }

    fn press_results(&mut self, code: KeyCode) {
        let Some(results) = &mut self.results else {
            self.screen = Screen::Home;
            return;
        };
        let last = results.shown().len().saturating_sub(1);
        let selected = results.selected;
        match code {
            KeyCode::Up | KeyCode::Char('k') if results.is_open => {
                results.scroll = results.scroll.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') if results.is_open => results.scroll += 1,
            KeyCode::PageUp if results.is_open => {
                results.scroll = results.scroll.saturating_sub(10)
            }
            KeyCode::PageDown | KeyCode::Char(' ') if results.is_open => results.scroll += 10,
            KeyCode::Up | KeyCode::Char('k') => results.selected = selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => results.selected = (selected + 1).min(last),
            KeyCode::PageUp => results.selected = selected.saturating_sub(10),
            KeyCode::PageDown | KeyCode::Char(' ') => results.selected = (selected + 10).min(last),
            KeyCode::Home => results.selected = 0,
            KeyCode::End => results.selected = last,
            KeyCode::Enter | KeyCode::Right if !results.shown().is_empty() => {
                results.is_open = true;
            }
            KeyCode::Esc | KeyCode::Left | KeyCode::Backspace => {
                if results.is_open && !matches!(results.request, Request::Check(_)) {
                    results.is_open = false;
                } else if !results.narrow.is_empty() {
                    self.narrow(String::new());
                } else {
                    // Whatever is still on its way is no longer wanted.
                    self.run += 1;
                    self.screen = match results.request {
                        Request::Find { .. } if CHOICES[self.choice].0 != Choice::Surprise => {
                            Screen::Kinds
                        }
                        _ => Screen::Home,
                    };
                }
                return;
            }
            KeyCode::Char('/') => {
                let text = results.narrow.clone();
                self.input = Some(Input {
                    purpose: Purpose::Narrow,
                    text,
                });
            }
            KeyCode::Char('s') => {
                results.sort = results.sort.next();
                let name = results.name_of_selected();
                arrange(&mut results.items, results.sort);
                results.select(name);
                self.says = Some((Role::Accent, format!("sorted by {}", results.sort.name())));
            }
            KeyCode::Char('n') => self.next_page(),
            KeyCode::Char('o') => {
                if let Some(item) = results.current() {
                    self.says = Some(open(&item.url()));
                }
            }
            KeyCode::Char('b') => {
                if let Some(item) = results.current() {
                    let name = item.evidence.project.name.as_ref();
                    let stem = name.map_or("project".into(), |n| format!("{}-{}", n.owner, n.repo));
                    self.says = Some(save(&format!("revive-{stem}"), &brief(item)));
                }
            }
            KeyCode::Char('w') if !results.items.is_empty() => {
                let stem = format!("revivable-{}", self.engine.today());
                self.says = Some(save(&stem, &report::markdown(&results.items)));
            }
            _ => {}
        }
        if let Some(results) = &mut self.results
            && results.selected != selected
        {
            results.scroll = 0;
        }
    }

    fn next_page(&mut self) {
        let next = self.results.as_ref().and_then(|results| {
            let next = results.next?;
            Some((results.request.clone(), next))
        });
        match next {
            Some((Request::Find { kinds, .. }, next)) => self.find(kinds, next),
            Some((Request::Wanted { .. }, next)) => self.wanted(next),
            _ => self.says = Some((Role::Quiet, "there is no next page".into())),
        }
    }

    // Drawing

    fn style(&self, role: Role) -> Style {
        let (color, modifier) = match role {
            Role::Plain => (None, Modifier::empty()),
            Role::Strong => (None, Modifier::BOLD),
            Role::Quiet => (None, Modifier::DIM),
            Role::Good => (Some(Color::LightGreen), Modifier::empty()),
            Role::Warn => (Some(Color::LightYellow), Modifier::empty()),
            Role::Bad => (Some(Color::LightRed), Modifier::empty()),
            Role::Accent => (Some(Color::LightCyan), Modifier::empty()),
            Role::Link => (Some(Color::LightBlue), Modifier::empty()),
        };
        let style = Style::new().add_modifier(modifier);
        match color {
            Some(color) if self.has_color => style.fg(color),
            _ => style,
        }
    }

    fn span(&self, role: Role, text: impl Into<String>) -> Span<'static> {
        Span::styled(text.into(), self.style(role))
    }

    /// The styled lines of the plain output.
    fn lines(&self, lines: Vec<view::Line>) -> Vec<Line<'static>> {
        let spans = |line: view::Line| line.into_iter().map(|(role, text)| self.span(role, text));
        lines
            .into_iter()
            .map(|line| Line::from_iter(spans(line)))
            .collect()
    }

    fn block(&self, title: &str, is_active: bool) -> Block<'static> {
        const ASCII: border::Set = border::Set {
            top_left: "+",
            top_right: "+",
            bottom_left: "+",
            bottom_right: "+",
            vertical_left: "|",
            vertical_right: "|",
            horizontal_top: "-",
            horizontal_bottom: "-",
        };
        let set = if view::is_rich() {
            border::ROUNDED
        } else {
            ASCII
        };
        let role = if is_active { Role::Good } else { Role::Quiet };
        let title = if title.is_empty() {
            String::new()
        } else {
            format!(" {title} ")
        };
        Block::bordered()
            .border_set(set)
            .border_style(self.style(role))
            .title(self.span(Role::Strong, title))
    }

    pub fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();
        if area.width < 40 || area.height < 10 {
            let text = "Please make the window larger. q quits.";
            frame.render_widget(Paragraph::new(text).wrap(Wrap { trim: true }), area);
            return;
        }
        let rows = [
            Constraint::Length(1),
            Constraint::Min(3),
            Constraint::Length(1),
        ];
        let [top, middle, bottom] = Layout::vertical(rows).areas(area);
        self.draw_top(frame, top);
        match self.screen {
            Screen::Home => self.draw_home(frame, middle),
            Screen::Kinds => self.draw_kinds(frame, middle),
            Screen::Results => self.draw_results(frame, middle),
        }
        self.draw_bottom(frame, bottom);
        if self.input.is_some() {
            self.draw_input(frame, area);
        }
        if self.shows_help {
            self.draw_help(frame, area);
        }
    }

    fn draw_top(&self, frame: &mut Frame, area: Rect) {
        let mut spans = vec![
            self.span(Role::Good, format!(" {} ", view::bar())),
            self.span(Role::Strong, "revivable"),
            self.span(Role::Quiet, format!(" {}", env!("CARGO_PKG_VERSION"))),
        ];
        if let (Screen::Results, Some(results)) = (self.screen, &self.results) {
            let command = cut(
                &clean(&results.command),
                usize::from(area.width).saturating_sub(24),
            );
            spans.push(self.span(Role::Quiet, "   $ "));
            spans.push(self.span(Role::Accent, command));
        } else if let Some(language) = &self.language {
            spans.push(self.span(Role::Quiet, "   language "));
            spans.push(self.span(Role::Accent, clean(language)));
        }
        frame.render_widget(Paragraph::new(Line::from(spans)), area);
    }

    fn draw_bottom(&self, frame: &mut Frame, area: Rect) {
        if let Some((role, text)) = &self.says {
            let text = format!(" {}", clean(text));
            frame.render_widget(Paragraph::new(self.span(*role, text)), area);
            return;
        }
        let is_open = self.results.as_ref().is_some_and(|results| results.is_open);
        // The most useful first: a narrow window cuts off the end.
        let keys: &[(&str, &str)] = match self.screen {
            Screen::Home => &[
                ("enter", "go"),
                ("1-8", "pick"),
                ("l", "language"),
                ("?", "keys"),
                ("q", "quit"),
            ],
            Screen::Kinds => &[
                ("enter", "go"),
                ("space", "mark"),
                ("l", "language"),
                ("esc", "back"),
                ("?", "keys"),
                ("q", "quit"),
            ],
            Screen::Results if is_open => &[
                ("esc", "back"),
                ("o", "browser"),
                ("b", "takeover plan"),
                ("up/down", "scroll"),
                ("?", "keys"),
                ("q", "quit"),
            ],
            Screen::Results => &[
                ("enter", "details"),
                ("esc", "back"),
                ("o", "browser"),
                ("s", "sort"),
                ("/", "filter"),
                ("n", "next"),
                ("w", "report"),
                ("?", "keys"),
                ("q", "quit"),
            ],
        };
        let mut spans = vec![Span::raw(" ")];
        for (key, what) in keys {
            spans.push(self.span(Role::Accent, *key));
            spans.push(self.span(Role::Quiet, format!(" {what}   ")));
        }
        frame.render_widget(Paragraph::new(Line::from(spans)), area);
    }

    /// Two columns, or only the first when there is no room.
    fn columns(area: Rect, left: u16, min_right: u16) -> (Rect, Option<Rect>) {
        if area.width < left + min_right {
            return (area, None);
        }
        let columns = [Constraint::Length(left), Constraint::Min(min_right)];
        let [left, right] = Layout::horizontal(columns).areas(area);
        (left, Some(right))
    }

    fn marker(&self, is_selected: bool) -> Span<'static> {
        self.span(Role::Good, if is_selected { " > " } else { "   " })
    }

    fn draw_home(&self, frame: &mut Frame, area: Rect) {
        let (left, right) = Self::columns(area, 42, 36);
        let rows = CHOICES.iter().enumerate().map(|(i, (_, name, _, _))| {
            let is_selected = i == self.choice;
            let role = if is_selected {
                Role::Strong
            } else {
                Role::Plain
            };
            Line::from(vec![
                self.marker(is_selected),
                self.span(Role::Accent, format!("{}  ", i + 1)),
                self.span(role, *name),
            ])
        });
        // Air between the lines when the window is tall enough.
        let is_tall = usize::from(left.height) >= CHOICES.len() * 2 + 3;
        let mut lines = Vec::new();
        for row in rows {
            if is_tall {
                lines.push(Line::default());
            }
            lines.push(row);
        }
        frame.render_widget(
            Paragraph::new(lines).block(self.block("What are you after?", true)),
            left,
        );
        let Some(right) = right else {
            return;
        };
        let (_, name, about, command) = CHOICES[self.choice];
        let mut lines = vec![Line::default(), Line::from(about), Line::default()];
        lines.push(Line::from(self.span(Role::Quiet, "The same as a command")));
        lines.push(Line::from(vec![
            self.span(Role::Quiet, "$ "),
            self.span(Role::Accent, command),
        ]));
        lines.push(Line::default());
        if !self.engine.is_logged_in() {
            let text = if CHOICES[self.choice].0 == Choice::Wanted {
                "Without a GitHub login this shows the list made every Monday."
            } else {
                "This needs a GitHub login. Run gh auth login once, then start revivable again."
            };
            lines.push(Line::from(self.span(Role::Warn, text)));
            lines.push(Line::default());
        }
        lines.push(Line::from(self.span(
            Role::Quiet,
            "Every command also takes --json and --markdown. revivable only reads: it never posts, \
             stars or forks anything.",
        )));
        let block = self
            .block(name, false)
            .padding(ratatui::widgets::Padding::horizontal(1));
        frame.render_widget(
            Paragraph::new(lines)
                .wrap(Wrap { trim: false })
                .block(block),
            right,
        );
    }

    fn draw_kinds(&self, frame: &mut Frame, area: Rect) {
        let all = kinds::all();
        let width = all.iter().map(|kind| kind.name.len()).max().unwrap_or(0) + 2;
        let (left, right) = Self::columns(area, u16::try_from(width).unwrap_or(22) + 24, 44);
        let height = usize::from(left.height.saturating_sub(2)).max(1);
        let first = (self.kind + 1).saturating_sub(height);
        let rows = all
            .iter()
            .enumerate()
            .skip(first)
            .take(height)
            .map(|(i, kind)| {
                let is_selected = i == self.kind;
                let is_chosen = self.chosen[i];
                let mark = if is_chosen { "[x] " } else { "[ ] " };
                let role = if is_selected {
                    Role::Strong
                } else {
                    Role::Plain
                };
                let mut line = vec![
                    self.marker(is_selected),
                    self.span(if is_chosen { Role::Good } else { Role::Quiet }, mark),
                    self.span(role, format!("{:<width$}", kind.name)),
                ];
                if right.is_none() {
                    line.push(self.span(Role::Quiet, kind.about));
                }
                Line::from(line)
            });
        let title = if self.wants_active {
            "Living projects: which kinds?"
        } else {
            "Quiet projects: which kinds?"
        };
        let list = Paragraph::new(rows.collect::<Vec<_>>()).block(self.block(title, true));
        frame.render_widget(list, left);
        let Some(right) = right else {
            return;
        };
        let kind = &all[self.kind];
        let mut lines = vec![Line::default(), Line::from(kind.about), Line::default()];
        for (label, searches) in [("GitHub topics", kind.topics), ("Words", kind.words)] {
            if !searches.is_empty() {
                lines.push(Line::from(self.span(Role::Quiet, label)));
                lines.push(Line::from(searches.join(", ")));
                lines.push(Line::default());
            }
        }
        let marked: Vec<&str> = all
            .iter()
            .zip(&self.chosen)
            .filter(|(_, is_chosen)| **is_chosen)
            .map(|(kind, _)| kind.name)
            .collect();
        let names = if marked.is_empty() {
            kind.name.to_string()
        } else {
            marked.join(" ")
        };
        let active = if self.wants_active { " --active" } else { "" };
        let command = format!("revivable find {names}{}{active}", self.language_option());
        lines.push(Line::from(self.span(Role::Quiet, "The same as a command")));
        lines.push(Line::from(vec![
            self.span(Role::Quiet, "$ "),
            self.span(Role::Accent, command),
        ]));
        lines.push(Line::default());
        lines.push(Line::from(
            self.span(Role::Quiet, "Your own kinds: revivable kinds shows how."),
        ));
        frame.render_widget(
            Paragraph::new(lines)
                .wrap(Wrap { trim: false })
                .block(self.block(kind.name, false).padding(Padding::horizontal(1))),
            right,
        );
    }

    fn draw_results(&mut self, frame: &mut Frame, area: Rect) {
        let Some(mut results) = self.results.take() else {
            return;
        };
        let is_single = matches!(results.request, Request::Check(_));
        let has_item = results.current().is_some();
        if has_item && (is_single || results.is_open && area.width < WIDE) {
            self.draw_detail(frame, area, &mut results, true);
        } else if has_item && area.width >= WIDE {
            let columns = [Constraint::Percentage(46), Constraint::Percentage(54)];
            let [left, right] = Layout::horizontal(columns).areas(area);
            let is_open = results.is_open;
            self.draw_list(frame, left, &mut results, !is_open);
            self.draw_detail(frame, right, &mut results, is_open);
        } else {
            self.draw_list(frame, area, &mut results, true);
        }
        self.results = Some(results);
    }

    fn draw_detail(&self, frame: &mut Frame, area: Rect, results: &mut Results, is_active: bool) {
        let block = self.block("", is_active);
        let inner = block.inner(area);
        let Some(item) = results.current() else {
            return;
        };
        let lines = self.lines(view::detail(
            item,
            usize::from(inner.width.saturating_sub(1)),
        ));
        let hidden = lines.len().saturating_sub(usize::from(inner.height));
        let hidden = u16::try_from(hidden).unwrap_or(u16::MAX);
        results.scroll = results.scroll.min(hidden);
        let more = if results.scroll < hidden {
            " more below "
        } else {
            ""
        };
        let block = block.title_bottom(Line::from(self.span(Role::Quiet, more)).right_aligned());
        let text = Paragraph::new(lines)
            .scroll((results.scroll, 0))
            .block(block);
        frame.render_widget(text, area);
    }

    fn draw_list(&self, frame: &mut Frame, area: Rect, results: &mut Results, is_active: bool) {
        let shown = results.shown();
        let title = match (results.is_done, results.total) {
            (true, _) if results.narrow.is_empty() => format!("{} projects", shown.len()),
            (true, _) => format!(
                "{} of {} with \"{}\"",
                shown.len(),
                results.items.len(),
                clean(&results.narrow)
            ),
            (false, Some(total)) => {
                format!(
                    "{} {} of {total}",
                    self.spinner(),
                    results.items.len() + results.left_out
                )
            }
            (false, None) => format!("{} asking GitHub", self.spinner()),
        };
        let block = self.block(&title, is_active);
        let inner = block.inner(area);
        frame.render_widget(block, area);
        let notes: Vec<Line> = results
            .notes
            .iter()
            .map(|note| Line::from(self.span(Role::Quiet, clean(note))))
            .collect();
        if shown.is_empty() {
            let mut lines = vec![Line::default()];
            if let Some(problem) = &results.problem {
                lines.push(Line::from(self.span(Role::Bad, clean(problem))));
            } else if results.is_done {
                let text = match results.request {
                    Request::Deps { .. } => "Nothing here needs a look.",
                    Request::Check(_) => {
                        "GitHub has no public repository there. Check the spelling."
                    }
                    _ => "Nothing matches.",
                };
                lines.push(Line::from(text));
                lines.push(Line::default());
                lines.extend(notes);
            } else {
                lines.push(Line::from(
                    self.span(Role::Quiet, " The first projects arrive in a few seconds."),
                ));
            }
            frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), inner);
            return;
        }
        let width = usize::from(inner.width);
        let notes = Paragraph::new(notes).wrap(Wrap { trim: true });
        let wanted: usize = results
            .notes
            .iter()
            .map(|note| note.width() / width.max(1) + 1)
            .sum();
        let room = usize::from(inner.height) / 3;
        let foot = u16::try_from(wanted.min(room)).unwrap_or(0);
        let rows = [
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(foot),
        ];
        let [head, body, foot] = Layout::vertical(rows).areas(inner);
        frame.render_widget(notes, foot);

        // The name gets what the numbers leave over.
        let has_used = width >= 58;
        let has_answer = width >= 70;
        let numbers = 7 + 7 + if has_used { 9 } else { 0 } + if has_answer { 10 } else { 0 };
        let name_width = width.saturating_sub(numbers + 6).max(10);
        let mut header = format!(
            "     {:<name_width$}{:>7}{:>7}",
            "project", "stars", "quiet"
        );
        if has_used {
            header += &format!("{:>9}", "used/mo");
        }
        if has_answer {
            header += "  answer";
        }
        frame.render_widget(Paragraph::new(self.span(Role::Quiet, header)), head);

        let height = usize::from(body.height).max(1);
        let selected = results.selected;
        results.offset = results
            .offset
            .min(selected)
            .max((selected + 1).saturating_sub(height));
        let visible = shown.iter().enumerate().skip(results.offset).take(height);
        let rows = visible.map(|(i, index)| {
            let item = &results.items[*index];
            let evidence = &item.evidence;
            let is_selected = i == selected;
            let verdict = item.decision.verdict;
            let name = cut(&clean(&item.name()), name_width - 1);
            let pad = " ".repeat(name_width - name.width());
            let (age_role, age) = view::short_age(item);
            let mut spans = vec![
                self.marker(is_selected),
                self.span(view::role_of(verdict), format!("{} ", view::bar())),
                self.span(
                    if is_selected {
                        Role::Strong
                    } else {
                        Role::Plain
                    },
                    name + &pad,
                ),
                self.span(
                    Role::Warn,
                    format!("{:>7}", short_number(evidence.project.stars)),
                ),
                self.span(age_role, format!("{age:>7}")),
            ];
            if has_used {
                let downloads = evidence.usage.as_ref().and_then(|usage| usage.downloads);
                let used = downloads.map(|d| d.a_month()).filter(|n| *n > 0);
                let used = used.map(short_number).unwrap_or_default();
                spans.push(self.span(Role::Accent, format!("{used:>9}")));
            }
            if has_answer {
                spans.push(self.span(
                    view::role_of(verdict),
                    format!("  {}", short_answer(verdict)),
                ));
            }
            Line::from(spans)
        });
        frame.render_widget(Paragraph::new(rows.collect::<Vec<_>>()), body);
    }

    fn spinner(&self) -> &'static str {
        ["|", "/", "-", "\\"][self.tick / 2 % 4]
    }

    fn popup(area: Rect, width: u16, height: u16) -> Rect {
        let (width, height) = (width.min(area.width), height.min(area.height));
        Rect {
            x: area.x + (area.width - width) / 2,
            y: area.y + (area.height - height) / 2,
            width,
            height,
        }
    }

    fn draw_input(&self, frame: &mut Frame, area: Rect) {
        let Some(input) = &self.input else {
            return;
        };
        let (title, hint) = match input.purpose {
            Purpose::Search => ("Search for", "words in the name, description or README"),
            Purpose::Check => ("Which project?", "OWNER/NAME or its address"),
            Purpose::Stars => ("Whose stars?", "a GitHub user; empty for yourself"),
            Purpose::Deps => ("Which folder?", "empty for the one you are in"),
            Purpose::Language => ("Language", "such as rust or c++; empty for all"),
            Purpose::Narrow => ("Show only", "part of a name, topic or language"),
        };
        let popup = Self::popup(area, 64, 5);
        let block = self
            .block(title, true)
            .padding(ratatui::widgets::Padding::horizontal(1));
        let inner = block.inner(popup);
        // Show the end of a long text, where the typing happens.
        let room = usize::from(inner.width).saturating_sub(1);
        let mut start = 0;
        while input.text[start..].width() > room {
            start += input.text[start..].chars().next().map_or(1, char::len_utf8);
        }
        let text = &input.text[start..];
        let lines = vec![
            Line::from(self.span(Role::Strong, text)),
            Line::default(),
            Line::from(self.span(Role::Quiet, format!("{hint}. enter, or esc"))),
        ];
        frame.render_widget(Clear, popup);
        frame.render_widget(Paragraph::new(lines).block(block), popup);
        let column = inner.x + u16::try_from(text.width()).unwrap_or(0);
        frame.set_cursor_position((column, inner.y));
    }

    fn draw_help(&self, frame: &mut Frame, area: Rect) {
        let keys = [
            ("up down, j k", "move, or scroll an open project"),
            ("enter", "open"),
            ("esc", "back"),
            ("o", "open the project in your browser"),
            ("b", "save a takeover plan for it (Markdown)"),
            ("w", "save a report on the whole list (Markdown)"),
            ("s", "sort: wanted, stars, used, new"),
            ("/", "show only some of the list"),
            ("n", "the next ones"),
            ("l", "language, on the first screen"),
            ("q, ctrl+c", "quit"),
        ];
        let mut lines = vec![Line::default()];
        lines.extend(keys.iter().map(|(key, what)| {
            Line::from(vec![
                self.span(Role::Accent, format!(" {key:<14}")),
                Span::raw(*what),
            ])
        }));
        let height = u16::try_from(lines.len()).unwrap_or(0) + 3;
        let popup = Self::popup(area, 62, height);
        frame.render_widget(Clear, popup);
        frame.render_widget(Paragraph::new(lines).block(self.block("Keys", true)), popup);
    }
}

fn short_answer(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::OwnerAsks => "asks",
        Verdict::WorthALook => "look",
        Verdict::NoClearLicence => "licence?",
        Verdict::MovedOn => "moved on",
        Verdict::StillActive => "active",
        Verdict::Unclear => "unclear",
    }
}

impl Results {
    /// Which items the filter leaves.
    fn shown(&self) -> Vec<usize> {
        let wanted = self.narrow.to_lowercase();
        let has = |item: &Item| {
            let project = &item.evidence.project;
            let language = project.language.as_deref().unwrap_or("");
            let texts = [
                &item.name(),
                project.description.as_str(),
                language,
                item.tag.as_deref().unwrap_or(""),
            ];
            texts
                .iter()
                .any(|text| text.to_lowercase().contains(&wanted))
                || project.topics.iter().any(|topic| topic.contains(&wanted))
        };
        let items = self.items.iter().enumerate();
        items
            .filter(|(_, item)| has(item))
            .map(|(i, _)| i)
            .collect()
    }

    fn current(&self) -> Option<&Item> {
        self.items.get(*self.shown().get(self.selected)?)
    }

    fn name_of_selected(&self) -> Option<String> {
        // At the top, stay at the top while better ones arrive.
        if self.selected == 0 && !self.is_open {
            return None;
        }
        self.current().map(Item::name)
    }

    fn select(&mut self, name: Option<String>) {
        let shown = self.shown();
        let place = name.and_then(|name| shown.iter().position(|i| self.items[*i].name() == name));
        self.selected = place.unwrap_or(0);
    }
}

/// Only addresses built from a checked name get here.
fn open(url: &str) -> (Role, String) {
    let commands: &[(&str, &[&str])] = if cfg!(windows) {
        &[("rundll32", &["url.dll,FileProtocolHandler"])]
    } else if cfg!(target_os = "macos") {
        &[("open", &[])]
    } else {
        // The first exists where Linux runs inside Windows.
        &[("wslview", &[]), ("xdg-open", &[])]
    };
    for (program, arguments) in commands {
        let child = Command::new(program)
            .args(*arguments)
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        if let Ok(mut child) = child {
            std::thread::spawn(move || child.wait());
            return (Role::Good, format!("opened {url}"));
        }
    }
    (
        Role::Warn,
        format!("no browser found; the address is {url}"),
    )
}

/// A new file in the current folder, never over an existing one.
fn save(stem: &str, text: &str) -> (Role, String) {
    let names =
        std::iter::once(format!("{stem}.md")).chain((2..100).map(|n| format!("{stem}-{n}.md")));
    for name in names {
        match std::fs::File::create_new(&name) {
            Ok(mut file) => {
                return match file.write_all(text.as_bytes()) {
                    Ok(()) => {
                        let path = std::path::absolute(&name).unwrap_or_else(|_| name.into());
                        (Role::Good, format!("saved {}", path.display()))
                    }
                    Err(e) => (Role::Bad, format!("could not write {name}: {e}")),
                };
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return (Role::Bad, format!("could not create {name}: {e}")),
        }
    }
    (
        Role::Bad,
        "there are too many of these files in this folder".into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github::{Answer, Graph};
    use crate::verdict::{Commit, Evidence, Project, decide};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    struct Offline;

    impl Graph for Offline {
        fn ask(&self, _: &str) -> Result<Answer, String> {
            Err("no network in tests".into())
        }
    }

    fn app() -> App {
        App::new(Engine::with(Box::new(Offline), None, "2026-12-23".into()))
    }

    fn item(name: &str, stars: u64) -> Item {
        let evidence = Evidence {
            project: Project {
                name: Name::parse(name).ok(),
                description: "A \u{1b}[31mhostile\u{202e} \u{65e5}\u{672c}\u{8a9e} tool".into(),
                stars,
                licence: Some("MIT".into()),
                commits: vec![Commit {
                    sha: "a".into(),
                    day: "2020-01-01".into(),
                    title: "Last one".into(),
                    is_bot: false,
                }],
                ..Project::default()
            },
            ..Evidence::default()
        };
        Item {
            decision: decide(&evidence, "2025-12-23"),
            evidence,
            tag: None,
            today: "2026-12-23".into(),
        }
    }

    fn screen(app: &mut App, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| app.draw(frame)).unwrap();
        terminal.backend().to_string()
    }

    fn press(app: &mut App, keys: &str) {
        for c in keys.chars() {
            let code = match c {
                '\n' => KeyCode::Enter,
                '\u{1b}' => KeyCode::Esc,
                c => KeyCode::Char(c),
            };
            app.press(KeyEvent::new(code, KeyModifiers::NONE));
        }
    }

    fn with_results(names: &[(&str, u64)]) -> App {
        let mut app = app();
        app.wanted(0);
        app.run += 1;
        let results = app.results.as_mut().unwrap();
        results.items = names
            .iter()
            .map(|(name, stars)| item(name, *stars))
            .collect();
        results.is_done = true;
        app
    }

    #[test]
    fn every_screen_fits_every_size() {
        for (width, height) in [
            (1, 1),
            (39, 9),
            (40, 10),
            (80, 24),
            (109, 30),
            (110, 30),
            (250, 70),
        ] {
            let mut app = with_results(&[("a/first", 9000), ("b/second", 50)]);
            for keys in [
                "", "\n", "?", "x", "\u{1b}", "/", "sec", "\n", "\u{1b}", "\u{1b}", "2", " ",
                "\u{1b}", "l",
            ] {
                press(&mut app, keys);
                let text = screen(&mut app, width, height);
                assert!(
                    !text.contains('\u{1b}') && !text.contains('\u{202e}'),
                    "{text}"
                );
            }
        }
    }

    #[test]
    fn a_kind_shows_what_it_searches() {
        let mut app = app();
        press(&mut app, "2");
        let at = kinds::all().iter().position(|kind| kind.name == "trackers");
        for _ in 0..at.unwrap() {
            press(&mut app, "j");
        }
        press(&mut app, " lphp\n");
        let text = screen(&mut app, 120, 34);
        for part in [
            "[x] trackers",
            "tbdev",
            "revivable find trackers --language php",
        ] {
            assert!(text.contains(part), "{part}: {text}");
        }
        // The last kinds can be reached in a small window too.
        press(&mut app, &"j".repeat(50));
        let last = kinds::all().last().unwrap().name;
        assert!(screen(&mut app, 60, 12).contains(last));
    }

    #[test]
    fn moves_opens_and_narrows() {
        let mut app = with_results(&[("a/first", 9000), ("b/second", 50), ("c/third", 40)]);
        let text = screen(&mut app, 80, 24);
        assert!(
            text.contains("a/first") && text.contains("9,000") && text.contains("6y"),
            "{text}"
        );
        press(&mut app, "j\n");
        let text = screen(&mut app, 80, 24);
        assert!(
            text.contains("https://github.com/b/second") && !text.contains("a/first"),
            "{text}"
        );
        press(&mut app, "\u{1b}/thi");
        let text = screen(&mut app, 80, 24);
        assert!(
            text.contains("c/third") && !text.contains("b/second"),
            "{text}"
        );
        assert_eq!(
            app.results.as_ref().unwrap().current().unwrap().name(),
            "c/third"
        );
        // Letters go into the text, not to the commands.
        press(&mut app, "q");
        assert!(!app.is_over);
        press(&mut app, "\u{1b}");
        assert_eq!(app.results.as_ref().unwrap().shown().len(), 3);
        press(&mut app, "\u{1b}");
        assert_eq!(app.screen, Screen::Home);
        press(&mut app, "q");
        assert!(app.is_over);
    }

    #[test]
    fn answers_to_an_old_request_are_dropped() {
        let mut app = with_results(&[("a/first", 9000)]);
        app.sender
            .send((app.run - 1, Message::Done(Err("old".into()))))
            .unwrap();
        app.listen();
        assert!(app.results.as_ref().unwrap().problem.is_none());
        app.sender
            .send((
                app.run,
                Message::Event(Event::Found(Box::new(item("z/new", 99_999)))),
            ))
            .unwrap();
        app.listen();
        assert_eq!(
            app.results.as_ref().unwrap().current().unwrap().name(),
            "z/new"
        );
    }

    #[test]
    fn shows_what_went_wrong() {
        let mut app = app();
        press(&mut app, "1");
        let (run, message) = app.receiver.recv_timeout(Duration::from_secs(10)).unwrap();
        app.sender.send((run, message)).unwrap();
        app.listen();
        let text = screen(&mut app, 100, 24);
        assert!(
            text.contains("no network in tests") && text.contains("$ revivable wanted"),
            "{text}"
        );
        press(&mut app, "\u{1b}5not a name\n");
        assert!(matches!(app.says, Some((Role::Bad, _))));
    }
}

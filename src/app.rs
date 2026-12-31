//! The full-screen view: choices on the left, what they do on the right,
//! results that fill in while GitHub answers.

use crate::brief::brief;
use crate::collect::Filter;
use crate::date::years_before;
use crate::engine::{Engine, Event, Outcome, Request, Sort, arrange, surprise};
use crate::kept::{self, Kept, Shortlist};
use crate::kinds::{self, Kind};
use crate::like::Pulse;
use crate::logo;
use crate::name::Name;
use crate::report::{self, Item, clean};
use crate::theme::{self, THEMES};
use crate::verdict::Verdict;
use crate::view::{self, Role, cut, short_number};
use ratatui::Frame;
use ratatui::crossterm::event::{self, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::crossterm::style::force_color_output;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Style, Stylize};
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
/// How many years a line of a list shows.
const LIFE: usize = 12;
/// How many lists the way back goes through.
const MOST_BEFORE: usize = 20;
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
    Kept,
}

const CHOICES: [(Choice, &str, &str, &str); 9] = [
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
    (
        Choice::Kept,
        "Your shortlist",
        "The projects you kept with f, and what changed since: new commits, a new answer, more \
         stars.",
        "revivable keep",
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
    /// The lists that led to this one, by asking for more like something.
    before: Vec<Results>,
    shortlist: Option<Shortlist>,
    kept: Vec<Kept>,
    theme: usize,
    remembers_theme: bool,
    says: Option<(Role, String)>,
    shows_help: bool,
    has_color: bool,
    has_all_colors: bool,
    tick: usize,
    is_over: bool,
}

pub fn run(engine: Engine) -> Result<(), String> {
    let mut app = App::new(engine);
    let start = theme::start();
    app.theme = start.theme;
    app.has_color = start.has_color;
    app.has_all_colors = start.has_all_colors;
    // Otherwise the library below looks at NO_COLOR itself, and only once.
    force_color_output(true);
    match Shortlist::usual().and_then(|list| Ok((list.read()?, list))) {
        Ok((kept, list)) => (app.kept, app.shortlist) = (kept, Some(list)),
        // Better said now than when a project is lost.
        Err(problem) => app.says = Some((Role::Bad, problem)),
    }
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
    if app.remembers_theme {
        theme::remember(app.theme);
    }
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
            before: Vec::new(),
            shortlist: None,
            kept: Vec::new(),
            theme: theme::TERMINAL,
            remembers_theme: false,
            says: None,
            shows_help: false,
            has_color: true,
            has_all_colors: true,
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
            Choice::Kept => match self.shortlist.clone() {
                Some(list) => self.start(Request::Kept(list), "revivable keep".into()),
                None => self.says = Some((Role::Bad, NO_SHORTLIST.into())),
            },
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

    /// The way back leads to the list this was asked from.
    fn more_like_this(&mut self) {
        let Some(mut results) = self.results.take() else {
            return;
        };
        let name = results
            .current()
            .and_then(|item| item.evidence.project.name.clone());
        let Some(name) = name else {
            self.results = Some(results);
            return;
        };
        if !results.is_done {
            // Its other answers are thrown away from here on.
            results.is_done = true;
            results.notes = vec!["Stopped before every project was looked at.".into()];
        }
        if self.before.len() == MOST_BEFORE {
            self.before.remove(0);
        }
        self.before.push(results);
        let command = format!("revivable like {name}{}", self.language_option());
        let request = Request::Like {
            name,
            language: self.language.clone(),
            pulse: Pulse::Any,
            limit: PAGE,
        };
        self.start(request, command);
    }

    fn keep(&mut self) {
        let Some(item) = self.results.as_ref().and_then(Results::current) else {
            return;
        };
        let name = item.name();
        let Some(list) = &self.shortlist else {
            self.says = Some((Role::Bad, NO_SHORTLIST.into()));
            return;
        };
        let is_kept = kept::place(&self.kept, &name).is_some();
        let done = if is_kept {
            list.remove(&name).map(|_| "taken off your shortlist")
        } else {
            list.add(item).map(|_| "is on your shortlist now")
        };
        self.says = Some(match done.and_then(|what| Ok((what, list.read()?))) {
            Ok((what, kept)) => {
                self.kept = kept;
                (Role::Good, format!("{name} {what}"))
            }
            Err(problem) => (Role::Bad, problem),
        });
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
            KeyCode::Char('t') => self.next_theme(1),
            KeyCode::Char('T') => self.next_theme(THEMES.len() - 1),
            code => match self.screen {
                Screen::Home => self.press_home(code),
                Screen::Kinds => self.press_kinds(code),
                Screen::Results => self.press_results(code),
            },
        }
    }

    fn next_theme(&mut self, by: usize) {
        // Whoever asks for a theme wants colours, whatever NO_COLOR says; the
        // first one is the one that was named all along.
        if self.has_color {
            self.theme = (self.theme + by) % THEMES.len();
        }
        self.has_color = true;
        self.remembers_theme = true;
        let names = THEMES.iter().enumerate().map(|(i, theme)| {
            if i == self.theme {
                format!("[{}]", theme.name)
            } else {
                theme.name.to_string()
            }
        });
        let names = names.collect::<Vec<_>>().join("  ");
        self.says = Some((Role::Accent, format!("theme  {names}")));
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
                    if let Some(before) = self.before.pop() {
                        self.results = Some(before);
                        return;
                    }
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
            KeyCode::Char('m') => self.more_like_this(),
            KeyCode::Char('f') => self.keep(),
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
        self.without_color(THEMES[self.theme].style(role))
    }

    /// `NO_COLOR` leaves only bold, dim and reversed.
    fn without_color(&self, style: Style) -> Style {
        if self.has_color && self.has_all_colors {
            return style;
        }
        if self.has_color {
            return Style {
                fg: style.fg.map(theme::nearest),
                bg: style.bg.map(theme::nearest),
                ..style
            };
        }
        Style {
            fg: None,
            bg: None,
            ..style
        }
    }

    fn base(&self) -> Style {
        self.without_color(THEMES[self.theme].base())
    }

    fn selected(&self) -> Style {
        self.without_color(THEMES[self.theme].selected())
    }

    /// Empties a part of the window for something on top of it.
    fn clear(&self, frame: &mut Frame, area: Rect) {
        frame.render_widget(Clear, area);
        frame.buffer_mut().set_style(area, self.base());
    }

    /// A key as a little cap.
    fn key(&self, key: &str) -> Span<'static> {
        let style = self.style(Role::Accent).patch(self.selected());
        let is_flat = self.selected() == Style::new();
        Span::styled(
            if is_flat {
                key.to_string()
            } else {
                format!(" {key} ")
            },
            style,
        )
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
        let title = if title.is_empty() {
            String::new()
        } else {
            format!(" {title} ")
        };
        Block::bordered()
            .border_set(set)
            .border_style(self.without_color(THEMES[self.theme].border(is_active)))
            .title(
                self.span(
                    if is_active {
                        Role::Accent
                    } else {
                        Role::Strong
                    },
                    title,
                )
                .bold(),
            )
    }

    pub fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();
        frame.buffer_mut().set_style(area, self.base());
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
            self.span(Role::Accent, format!(" {} ", view::bar())),
            self.span(Role::Strong, "revivable"),
            self.span(Role::Quiet, format!(" {}", env!("CARGO_PKG_VERSION"))),
        ];
        if self.screen == Screen::Home && Self::has_logo(area.width, frame.area().height) {
            // The name stands right below, and larger.
            spans.drain(..2);
        }
        let theme = if self.has_color {
            THEMES[self.theme].name
        } else {
            "no colours"
        };
        let right = format!("{} kept   {theme} ", self.kept.len());
        let room = usize::from(area.width).saturating_sub(24 + right.width());
        if let (Screen::Results, Some(results)) = (self.screen, &self.results) {
            let command = cut(&clean(&results.command), room);
            spans.push(self.span(Role::Quiet, "   $ "));
            spans.push(self.span(Role::Accent, command));
        } else if let Some(language) = &self.language {
            spans.push(self.span(Role::Quiet, "   language "));
            spans.push(self.span(Role::Accent, cut(&clean(language), room)));
        }
        frame.render_widget(Paragraph::new(Line::from(spans)), area);
        if area.width >= 70 {
            let right = Line::from(self.span(Role::Quiet, right)).right_aligned();
            let width = u16::try_from(right.width()).unwrap_or(0).min(area.width);
            let place = Rect {
                x: area.right() - width,
                width,
                ..area
            };
            frame.render_widget(right, place);
        }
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
                ("1-9", "pick"),
                ("l", "language"),
                ("t", "theme"),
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
                ("m", "more like this"),
                ("f", "keep"),
                ("b", "takeover plan"),
                ("?", "keys"),
                ("q", "quit"),
            ],
            Screen::Results => &[
                ("enter", "details"),
                ("esc", "back"),
                ("m", "more like this"),
                ("f", "keep"),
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
            spans.push(self.key(key));
            spans.push(self.span(Role::Quiet, format!(" {what}  ")));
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

    fn has_logo(width: u16, height: u16) -> bool {
        view::is_rich() && width >= 40 && height >= 26
    }

    fn draw_large_logo(&self, frame: &mut Frame, area: Rect) {
        let name = Rect {
            x: area.x + 2,
            width: logo::WIDTH,
            ..area
        };
        let theme = &THEMES[self.theme];
        let fit = |style| self.without_color(style);
        logo::draw(frame.buffer_mut(), name, theme, self.tick, fit);
        let left = logo::WIDTH + 6;
        if area.width >= left + 30 {
            let lines = vec![
                Line::from(self.span(Role::Strong, SAYS[0])),
                Line::from(self.span(Role::Strong, SAYS[1])),
                Line::default(),
                Line::from(self.span(Role::Quiet, "From ash to ember.")),
            ];
            let place = Rect {
                x: area.x + left,
                y: area.y + 2,
                width: area.width - left,
                height: 4,
            };
            frame.render_widget(Paragraph::new(lines), place);
        }
    }

    /// The same in a small window.
    fn draw_logo(&self, frame: &mut Frame, area: Rect) {
        const LETTERS: [[&str; 2]; 9] = [
            ["█▀█", "█▀▄"],
            ["█▀▀", "██▄"],
            ["█ █", "▀▄▀"],
            ["█", "█"],
            ["█ █", "▀▄▀"],
            ["▄▀█", "█▀█"],
            ["█▄▄", "█▄█"],
            ["█  ", "█▄▄"],
            ["█▀▀", "██▄"],
        ];
        let line = |row: usize| {
            let mut spans = vec![Span::raw("  ")];
            for (i, letter) in LETTERS.iter().enumerate() {
                let heat = Role::Heat(u8::try_from(i).unwrap_or(8));
                spans.push(self.span(heat, format!("{} ", letter[row])));
            }
            if area.width >= 74 {
                spans.push(self.span(Role::Quiet, format!("   {}", SAYS[row])));
            }
            Line::from(spans)
        };
        let lines = vec![Line::default(), line(0), line(1)];
        frame.render_widget(Paragraph::new(lines), area);
    }

    /// What the colours and signs of the lists mean.
    fn legend(&self) -> Vec<Line<'static>> {
        let answers = [
            (Verdict::OwnerAsks, "the owner looks for someone"),
            (Verdict::WorthALook, "quiet, and nobody carries it on"),
            (Verdict::NoClearLicence, "ask before you reuse the code"),
            (Verdict::MovedOn, "someone carries it on elsewhere"),
            (Verdict::StillActive, "people work on it"),
        ];
        let mut lines = vec![Line::from(self.span(Role::Quiet, "The answers"))];
        for (verdict, meaning) in answers {
            let label = format!(" {} ", report::label(verdict));
            let gap = " ".repeat(31_usize.saturating_sub(label.width()));
            lines.push(Line::from(vec![
                self.span(Role::Badge(verdict), label),
                Span::raw(gap),
                Span::raw(meaning),
            ]));
        }
        lines.push(Line::default());
        lines.push(Line::from(self.span(Role::Quiet, "The life line")));
        let signs = ["▂", "▅", "█", "▆", "▃", "▁", "·", "·", "·", "·"];
        let heats = [3, 5, 8, 6, 4, 3, 0, 0, 0, 0];
        let mut line: Vec<Span> = signs
            .iter()
            .zip(heats)
            .map(|(sign, heat)| self.span(Role::Heat(heat), *sign))
            .collect();
        line.push(Span::raw(" ".repeat(21)));
        line.push(Span::raw("commits, a sign for each year"));
        lines.push(Line::from(line));
        lines
    }

    /// Colours line `line` inside a block, over its whole width.
    fn mark(&self, frame: &mut Frame, block: Rect, line: usize) {
        let y = block.y + 1 + u16::try_from(line).unwrap_or(0);
        if y + 1 < block.bottom() && block.width > 2 {
            let row = Rect {
                x: block.x + 1,
                y,
                width: block.width - 2,
                height: 1,
            };
            frame.buffer_mut().set_style(row, self.selected());
        }
    }

    fn draw_home(&self, frame: &mut Frame, area: Rect) {
        let mut area = area;
        if Self::has_logo(area.width, frame.area().height) {
            let is_large = area.height >= 30 && area.width >= logo::WIDTH + 4;
            let height = if is_large { logo::ROWS + 1 } else { 4 };
            let rows = [Constraint::Length(height), Constraint::Min(3)];
            let [top, rest] = Layout::vertical(rows).areas(area);
            if is_large {
                self.draw_large_logo(frame, top);
            } else {
                self.draw_logo(frame, top);
            }
            area = rest;
        }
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
        let line = if is_tall {
            2 * self.choice + 1
        } else {
            self.choice
        };
        self.mark(frame, left, line);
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
        if view::is_rich() && right.height >= 26 && right.width >= 66 {
            lines.push(Line::default());
            lines.extend(self.legend());
        }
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
        self.mark(frame, left, self.kind - first);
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
            let columns = [Constraint::Percentage(52), Constraint::Percentage(48)];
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
        let block = self
            .block(&title, is_active)
            .title_bottom(self.summary(results, &shown));
        let inner = block.inner(area);
        frame.render_widget(block, area);
        // What is new with the selected one stands below the shortlist.
        let news = results.current().and_then(|item| item.news.clone());
        let texts: Vec<String> = news.into_iter().chain(results.notes.clone()).collect();
        let notes: Vec<Line> = texts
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
                lines.push(Line::from(vec![
                    Span::raw(" "),
                    self.span(Role::Strong, "Asking GitHub"),
                ]));
                let text = match &results.request {
                    Request::Find { kinds, .. } => {
                        let all = kinds
                            .iter()
                            .flat_map(|kind| kind.topics.iter().chain(kind.words));
                        let all: Vec<&str> = all.copied().collect();
                        format!("for {}", all.join(", "))
                    }
                    Request::Like { name, .. } => {
                        format!("for projects that share topics and words with {name}")
                    }
                    Request::Kept(_) => "what is new with the projects you kept".into(),
                    _ => "The first projects arrive in a few seconds.".into(),
                };
                lines.push(Line::from(
                    self.span(Role::Quiet, format!(" {}", clean(&text))),
                ));
                lines.push(Line::default());
                lines.push(Line::from(self.progress(results, 40)));
            }
            frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), inner);
            return;
        }
        let width = usize::from(inner.width);
        let notes = Paragraph::new(notes).wrap(Wrap { trim: true });
        let wanted: usize = texts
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
        let has_life = width >= 50;
        let has_used = width >= 68;
        let has_answer = width >= 78;
        let mut numbers = 7 + 7;
        for (is_shown, columns) in [(has_life, LIFE + 2), (has_used, 9), (has_answer, 11)] {
            numbers += if is_shown { columns } else { 0 };
        }
        let name_width = width.saturating_sub(numbers + 6).max(10);
        let mut header = format!(
            "     {:<name_width$}{:>7}{:>7}",
            "project", "stars", "quiet"
        );
        if has_life {
            let year = results.items[shown[0]]
                .today
                .get(..4)
                .unwrap_or("")
                .to_string();
            header += &format!("  {:<gap$}{year}", "life to", gap = LIFE - year.len());
        }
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
            let is_kept = kept::place(&self.kept, &item.name()).is_some();
            let sign = match (is_kept, view::is_rich()) {
                _ if item.has_news() => " new",
                (true, true) => " ◆",
                (true, false) => " +",
                (false, _) => "",
            };
            let name = cut(&clean(&item.name()), name_width - 1 - sign.width());
            let pad = " ".repeat(name_width - name.width() - sign.width());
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
                    name,
                ),
                self.span(Role::Accent, sign),
                Span::raw(pad),
                self.span(
                    Role::Warn,
                    format!("{:>7}", short_number(evidence.project.stars)),
                ),
                self.span(age_role, format!("{age:>7}")),
            ];
            if has_life {
                spans.push(Span::raw("  "));
                let line = view::life_line(item, LIFE).into_iter();
                spans.extend(line.map(|(role, sign)| self.span(role, sign)));
            }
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
        let row = Rect {
            y: body.y + u16::try_from(selected - results.offset).unwrap_or(0),
            height: 1,
            ..body
        };
        frame
            .buffer_mut()
            .set_style(row.intersection(body), self.selected());
    }

    /// How far it is, and then how many there are of each answer.
    fn summary(&self, results: &Results, shown: &[usize]) -> Line<'static> {
        if results.is_done {
            return self.counts(results, shown);
        }
        if results.items.is_empty() {
            // The empty list shows it, and larger.
            return Line::default();
        }
        Line::from(self.progress(results, 20))
    }

    fn progress(&self, results: &Results, cells: usize) -> Vec<Span<'static>> {
        let done = results.items.len() + results.left_out;
        let all = results.total.unwrap_or(0).max(1);
        let full = (done * cells / all).min(cells);
        let (on, off) = if view::is_rich() {
            ("━", "─")
        } else {
            ("=", "-")
        };
        let line = (0..cells).map(|i| {
            if i < full {
                let heat = u8::try_from(3 + i * 5 / (cells - 1)).unwrap_or(8);
                self.span(Role::Heat(heat), on)
            } else {
                self.span(Role::Heat(0), off)
            }
        });
        std::iter::once(Span::raw(" "))
            .chain(line)
            .chain([Span::raw(" ")])
            .collect()
    }

    fn counts(&self, results: &Results, shown: &[usize]) -> Line<'static> {
        let mut counts: Vec<(Verdict, usize)> = Vec::new();
        for index in shown {
            let verdict = results.items[*index].decision.verdict;
            match counts.iter_mut().find(|(known, _)| *known == verdict) {
                Some((_, count)) => *count += 1,
                None => counts.push((verdict, 1)),
            }
        }
        counts.sort();
        let spans = counts.into_iter().map(|(verdict, count)| {
            let text = format!(" {count} {} ", short_answer(verdict));
            self.span(view::role_of(verdict), text)
        });
        Line::from_iter(spans)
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
        self.clear(frame, popup);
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
            ("m", "more like this one, dead or alive"),
            ("f", "keep it on your shortlist, or take it off"),
            ("b", "save a takeover plan for it (Markdown)"),
            ("w", "save a report on the whole list (Markdown)"),
            ("s", "sort: wanted, stars, used, new"),
            ("/", "show only some of the list"),
            ("n", "the next ones"),
            ("l", "language, before a search"),
            ("t, T", "the next colour theme, or the one before"),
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
        self.clear(frame, popup);
        frame.render_widget(Paragraph::new(lines).block(self.block("Keys", true)), popup);
    }
}

const SAYS: [&str; 2] = ["Open source that went quiet,", "and who could carry it on."];

const NO_SHORTLIST: &str = "the shortlist could not be read, so nothing is changed";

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
                &project.about(),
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
            news: None,
            rank: 0,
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
    fn keeps_and_forgets_a_project() {
        let folder = tempfile::tempdir().unwrap();
        let mut app = with_results(&[("a/first", 9000), ("b/second", 50)]);
        press(&mut app, "f");
        assert!(screen(&mut app, 120, 24).contains("could not be read"));
        app.shortlist = Some(Shortlist::at(folder.path().join("kept.json")));
        press(&mut app, "jf");
        let text = screen(&mut app, 120, 24);
        assert!(text.contains("b/second is on your shortlist now"), "{text}");
        assert!(
            text.contains("1 kept") && text.contains("b/second +"),
            "{text}"
        );
        press(&mut app, "f");
        assert!(screen(&mut app, 120, 24).contains("taken off") && app.kept.is_empty());
    }

    #[test]
    fn more_like_this_leads_back() {
        let mut app = with_results(&[("a/first", 9000), ("b/second", 50)]);
        press(&mut app, "jm");
        let results = app.results.as_ref().unwrap();
        assert_eq!(results.command, "revivable like b/second");
        assert!(matches!(&results.request, Request::Like { name, .. } if name.repo == "second"));
        // The list from before, with the same project selected.
        press(&mut app, "\u{1b}");
        let results = app.results.as_ref().unwrap();
        assert_eq!(results.current().unwrap().name(), "b/second");
        assert!(app.before.is_empty() && app.screen == Screen::Results);
    }

    #[test]
    fn every_theme_draws_and_no_color_means_none() {
        let mut app = with_results(&[("a/first", 9000)]);
        for has_color in [true, false] {
            app.has_color = has_color;
            for theme in 0..THEMES.len() {
                app.theme = theme;
                let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
                terminal.draw(|frame| app.draw(frame)).unwrap();
                let cells = &terminal.backend().buffer().content;
                let is_plain = |cell: &ratatui::buffer::Cell| {
                    let reset = ratatui::style::Color::Reset;
                    cell.fg == reset && cell.bg == reset
                };
                assert_eq!(cells.iter().all(is_plain), !has_color);
            }
        }
    }

    #[test]
    fn asking_for_a_theme_brings_colours_back() {
        let mut app = app();
        (app.theme, app.has_color) = (0, false);
        assert!(screen(&mut app, 120, 30).contains("no colours"));
        press(&mut app, "t");
        let text = screen(&mut app, 120, 30);
        assert!(app.has_color && text.contains("[ember]"), "{text}");
        press(&mut app, "t");
        assert!(screen(&mut app, 120, 30).contains("[tide]"));
        press(&mut app, "TT");
        assert!(screen(&mut app, 120, 30).contains("[terminal]"));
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

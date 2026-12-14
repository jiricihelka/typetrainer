//! Application state: owns the practice session and routes input to it.

use ratatui::crossterm::event::KeyCode;
use typetrainer_core::engine::Session;

pub struct App<'a> {
    pub session: Session<'a>,
    pub should_quit: bool,
}

impl<'a> App<'a> {
    pub fn new(texts: &'a [&'a str]) -> Self {
        Self {
            session: Session::new(texts[0]),
            should_quit: false,
        }
    }

    pub fn on_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc => self.should_quit = true,
            KeyCode::Backspace => self.session.on_backspace(),
            KeyCode::Char(c) => self.session.on_char(c),
            KeyCode::Tab => self.session.restart(),
            _ => {}
        }
    }
}

use crate::app::{App, Modal, Screen};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

mod modals;
mod site_info;
mod site_selector;
mod text_submit;
mod workspace;

use site_selector::handle_site_selector_keys;
use workspace::handle_workspace_keys;

pub fn handle_key_event(app: &mut App, key: KeyEvent) {
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
        app.should_quit = true;
        return;
    }

    // 1. Handle active modal first
    if !matches!(app.modal, Modal::None) {
        modals::handle_modal_key(app, key);
        return;
    }

    if key.code == KeyCode::Char('?') {
        app.modal = Modal::Help;
        return;
    }

    match app.screen {
        Screen::Auth => match key.code {
            KeyCode::Esc => app.should_quit = true,
            KeyCode::Enter => app.trigger_browser_login(),
            KeyCode::F(2) => app.trigger_device_code_login(),
            KeyCode::Char('d') | KeyCode::Char('D')
                if key.modifiers.contains(KeyModifiers::CONTROL) =>
            {
                app.trigger_device_code_login();
            }
            KeyCode::Backspace => {
                app.login_email_input.pop();
            }
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                app.login_email_input.push(c);
            }
            _ => {}
        },
        Screen::SiteSelector => handle_site_selector_keys(app, key),
        Screen::SiteWorkspace => handle_workspace_keys(app, key),
    }
}

pub(super) fn move_list_index(current: usize, len: usize, code: KeyCode) -> usize {
    if len == 0 {
        return 0;
    }
    match code {
        KeyCode::Down | KeyCode::Char('j') => (current + 1) % len,
        KeyCode::Up | KeyCode::Char('k') => current.checked_sub(1).unwrap_or(len - 1),
        KeyCode::PageDown => (current + 10).min(len - 1),
        KeyCode::PageUp => current.saturating_sub(10),
        KeyCode::Home => 0,
        KeyCode::End => len - 1,
        _ => current,
    }
}


use crate::preferences::{self, Click, Detail, Layout, Preferences, Source, Summary};
use crate::{providers, wide, Status};
use std::ptr::null;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const FIRST_PREFERENCE: usize = 100;

#[derive(Clone)]
pub enum Action {
    Toggle(String),
    Layout(Layout),
    Detail(Detail),
    Summary(Summary),
    Click(String, Click),
    Source(String, Source),
    OpenData,
    EditCustom,
    Reload,
}

impl Action {
    pub fn resolve(actions: &[Self], command: usize) -> Option<Self> {
        actions.get(command.checked_sub(FIRST_PREFERENCE)?).cloned()
    }
}

unsafe fn branch(parent: HMENU, label: &str) -> HMENU {
    let menu = CreatePopupMenu();
    AppendMenuW(parent, MF_POPUP, menu as usize, wide(label).as_ptr());
    menu
}

unsafe fn entry(menu: HMENU, actions: &mut Vec<Action>, label: &str, action: Action, selected: bool) {
    let flags = MF_STRING | if selected { MF_CHECKED } else { MF_UNCHECKED };
    AppendMenuW(menu, flags, FIRST_PREFERENCE + actions.len(), wide(label).as_ptr());
    actions.push(action);
}

pub unsafe fn add_to(menu: HMENU, st: &[Status], prefs: &Preferences) -> Vec<Action> {
    let mut actions = Vec::new();
    let catalog = branch(menu, "Show or hide AIs");
    for group in ["Chat and research", "Coding", "Build and create"] {
        let choices = branch(catalog, group);
        for provider in st.iter().filter(|p| p.custom_url.is_none() && providers::catalog::group(&p.id) == group) {
            entry(choices, &mut actions, &provider.name, Action::Toggle(provider.id.clone()), prefs.enabled(&provider.id));
        }
    }
    if !prefs.custom.is_empty() {
        let choices = branch(catalog, "Custom");
        for (id, provider) in &prefs.custom {
            entry(choices, &mut actions, &provider.name, Action::Toggle(id.clone()), prefs.enabled(id));
        }
    }

    let layout = branch(menu, "Layout");
    for (option, label) in [(Layout::Vertical, "Vertical strip"), (Layout::Horizontal, "Horizontal strip"), (Layout::Compact, "Compact icons")] {
        entry(layout, &mut actions, label, Action::Layout(option), prefs.layout == option);
    }
    AppendMenuW(layout, MF_SEPARATOR, 0, null());
    for (option, label) in [(Detail::All, "Hover card: all providers"), (Detail::Hovered, "Hover card: one provider")] {
        entry(layout, &mut actions, label, Action::Detail(option), prefs.detail == option);
    }
    AppendMenuW(layout, MF_SEPARATOR, 0, null());
    for (option, label) in [(Summary::Weekly, "Pill: weekly if available"), (Summary::Tightest, "Pill: lowest remaining")] {
        entry(layout, &mut actions, label, Action::Summary(option), prefs.summary == option);
    }

    if !prefs.visible.is_empty() {
        let manage = branch(menu, "Provider settings");
        for provider in prefs.visible.iter().filter_map(|id| st.iter().find(|p| &p.id == id)) {
            let options = branch(manage, &provider.name);
            let selected = prefs.provider(&provider.id);
            let source = branch(options, "Usage source");
            for &mode in preferences::sources(&provider.id) {
                if mode == Source::Automatic && !providers::has_automatic_usage(&provider.id) { continue; }
                let label = match mode {
                    Source::Automatic => "Automatic",
                    Source::Local => "Local CLI account",
                    Source::Browser => "Signed-in Chrome tab",
                    Source::Api => "API key",
                    Source::File => "Local usage file",
                    Source::Shortcut => "Shortcut only",
                };
                let shortcut_default = selected.source == Source::Automatic && !providers::has_automatic_usage(&provider.id);
                entry(source, &mut actions, label, Action::Source(provider.id.clone(), mode),
                    mode == selected.source || mode == Source::Shortcut && shortcut_default);
            }
            let click = branch(options, "Click action");
            for (mode, label) in [
                (Click::Automatic, "Automatic"),
                (Click::Browser, "Open in browser"),
                (Click::Desktop, "Open desktop app"),
                (Click::Cli, "Open CLI"),
                (Click::None, "Do nothing"),
            ] {
                if mode == Click::Desktop && provider.open.app_id.is_none() { continue; }
                if mode == Click::Cli && providers::catalog::command(&provider.id).is_none() { continue; }
                entry(click, &mut actions, label, Action::Click(provider.id.clone(), mode), mode == selected.click);
            }
        }
    }
    let files = branch(menu, "Settings files");
    entry(files, &mut actions, "Edit custom AI list", Action::EditCustom, false);
    entry(files, &mut actions, "Open Halo settings folder", Action::OpenData, false);
    entry(files, &mut actions, "Reload preferences", Action::Reload, false);
    actions
}

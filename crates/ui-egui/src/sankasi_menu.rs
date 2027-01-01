//! Sankasi OS: the whole menu in the desktop's top bar. Slides is a ribbon app with no menu bar of its own, so the
//! menus are built from its command list: the engine's commands (each carries its ribbon tab and group as the menu
//! path) and the app's UI commands. A command that needs a value the menu cannot give (a path, a size, a colour)
//! is left to the ribbon; every other command is one row. Chosen rows come back through the framework's command
//! queue, as a ribbon button's click does. `None` off Sankasi: nothing is installed.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use craft::menu::{Gate, ItemRole, ItemState, MenuRole, LayoutOptions, MenuBar, NativeMenu, Row, Target, apply_keymap, apply_state, from_items, layout, sankasi};
use craft::ui::contract::Tracked;
use craft::ui::runtime::commands::{self, CommandRef, FireSource, QuitCommand};
use craft::ui::runtime::windows::WindowHost;

use crate::SlideApp;

const TOPS: &[&str] =
    &["File", "Edit", "View", "Insert", "Format", "Arrange", "Design", "Transitions", "Animations", "Slide Show", "Review", "Window", "Help"];

/// Rows placed by hand: (menu, command id). Their labels come from the command lists.
const FIXED: &[(&str, &str)] = &[
    ("File", "file.new"),
    ("File", "app.openDialog"),
    ("File", "file.save"),
    ("File", "app.saveAsDialog"),
    ("File", "app.exportDialog"),
    ("File", "app.print"),
    ("File", "app.closePresentation"),
    ("Edit", "edit.cut"),
    ("Edit", "edit.copy"),
    ("Edit", "edit.paste"),
    ("Edit", "app.pasteSpecial"),
    ("Edit", "app.find"),
    ("Edit", "app.replace"),
    ("Edit", "app.preferences"),
    ("View", "view.normal"),
    ("View", "view.outline"),
    ("View", "view.sorter"),
    ("View", "view.notesPage"),
    ("View", "view.reading"),
    ("View", "view.notes"),
    ("View", "view.ruler"),
    ("View", "view.gridlines"),
    ("View", "view.guides"),
    ("View", "view.gridOptions"),
    ("View", "view.zoomIn"),
    ("View", "view.zoomOut"),
    ("View", "view.zoomDialog"),
    ("View", "view.fit"),
    ("View", "view.dark"),
    ("View", "view.grayscale"),
    ("View", "view.collapseRibbon"),
    ("Insert", "app.insertPictureDialog"),
    ("Insert", "app.insertAudioDialog"),
    ("Insert", "app.insertVideoDialog"),
    ("Insert", "app.reuseSlidesDialog"),
    ("Design", "app.browseThemeDialog"),
    ("Animations", "animation.preview"),
    ("Review", "app.compareDialog"),
    ("Window", "view.newWindow"),
    ("Help", "app.palette"),
    ("Help", "app.about"),
];

/// Commands that never get a row: they talk to the upstream, or take an id the menu cannot give.
const NEVER: &[&str] = &["app.checkUpdates", "app.links", "app.dialog", "app.qat", "app.backstage", "app.home", "app.forgetRecent", "app.language"];

struct Installed {
    native: NativeMenu,
    model: Tracked<MenuBar>,
}

thread_local! {
    static STATE: RefCell<(bool, Option<Installed>)> = const { RefCell::new((false, None)) };
}

/// Whether every parameter in a command's parameter text (`{path, format?: png}`) is optional.
fn optional_only(params: &str) -> bool {
    let head = params.split('→').next().unwrap_or("").trim();
    let Some(body) = head.strip_prefix('{') else { return head.is_empty() };
    let Some(end) = body.rfind('}') else { return false };
    let body = &body[..end];
    let (mut depth, mut cur, mut parts) = (0_i32, String::new(), Vec::new());
    for ch in body.chars() {
        match ch {
            '[' | '(' | '{' => depth += 1,
            ']' | ')' | '}' => depth -= 1,
            _ => {}
        }
        if ch == ',' && depth == 0 {
            parts.push(std::mem::take(&mut cur));
        } else {
            cur.push(ch);
        }
    }
    parts.push(cur);
    parts.iter().map(|p| p.trim()).filter(|p| !p.is_empty()).all(|p| {
        let key = p.split(':').next().unwrap_or("").trim();
        !key.contains('|') && key.ends_with('?')
    })
}

/// The top menu and submenu a ribbon path (tab, group) lands in.
fn place(menu: &[&'static str]) -> (&'static str, Option<&'static str>) {
    let tab = menu[0];
    let sub = menu.get(1).copied();
    match tab {
        "File" | "Edit" | "View" | "Insert" | "Arrange" | "Design" | "Transitions" | "Animations" | "Slide Show" | "Window" | "Review" => (tab, sub),
        "Home" => ("Format", Some(sub.unwrap_or("General"))),
        "Comments" => ("Review", Some("Comments")),
        "Tools" => ("Review", Some("Tools")),
        "Slide Master" | "Handout Master" | "Notes Master" | "Selection Pane" => ("View", Some(tab)),
        "Animation Pane" => ("Animations", Some(tab)),
        "Format" => ("Format", Some(sub.unwrap_or("Paragraph"))),
        other => ("Format", Some(other)),
    }
}

fn build(app: &SlideApp) -> MenuBar {
    // id -> (label, params) from both command lists.
    let mut known: HashMap<&'static str, (&'static str, &'static str)> = HashMap::new();
    let engine = app.session.commands();
    for c in &engine {
        known.insert(c.id, (c.label, c.params));
    }
    for row in crate::app::catalog::UI_COMMANDS {
        known.entry(row.id).or_insert((row.label, row.params));
    }
    let mut rows: Vec<Row> = Vec::new();
    let mut seen: HashSet<&'static str> = HashSet::new();
    for &(top, id) in FIXED {
        if NEVER.contains(&id) {
            continue;
        }
        if let Some(&(label, _)) = known.get(id)
            && seen.insert(id)
        {
            rows.push(Row::new(&[top], CommandRef::new(id), label));
        } else if matches!(id, "edit.cut" | "edit.copy" | "edit.paste") && seen.insert(id) {
            let label = match id {
                "edit.cut" => "Cut",
                "edit.copy" => "Copy",
                _ => "Paste",
            };
            rows.push(Row::new(&[top], CommandRef::new(id), label));
        }
    }
    for c in &engine {
        if c.menu.is_empty() || NEVER.contains(&c.id) || !optional_only(c.params) || !seen.insert(c.id) {
            continue;
        }
        let (top, sub) = place(&c.menu);
        let path: Vec<&str> = std::iter::once(top).chain(sub).collect();
        rows.push(Row::new(&path, CommandRef::new(c.id), c.label));
    }
    rows.push(Row::new(&["File"], QuitCommand::Quit, format!("Quit {}", crate::flavor::app_name())));
    let mut bar = from_items(TOPS, &rows);
    for menu in &mut bar.menus {
        menu.role = match menu.title.as_str() {
            "File" => MenuRole::File,
            "Edit" => MenuRole::Edit,
            "View" => MenuRole::View,
            "Window" => MenuRole::Window,
            "Help" => MenuRole::Help,
            _ => MenuRole::Other,
        };
    }
    bar.tag_item(&CommandRef::from(QuitCommand::Quit), ItemRole::Quit);
    bar
}

fn state(ctx: &egui::Context, command: &CommandRef) -> ItemState {
    let resolved = commands::resolve(ctx, command.clone());
    ItemState::default().enabled(resolved.enabled).checked(resolved.checked)
}

/// Once a pass: installs the menu the first time, then keeps its states current and runs the rows the top bar sent.
pub(crate) fn frame(app: &SlideApp, ctx: &egui::Context) {
    STATE.with(|cell| {
        let mut cell = cell.borrow_mut();
        let options = LayoutOptions::new(crate::flavor::app_name());
        if cell.1.is_none() {
            if cell.0 {
                return;
            }
            cell.0 = true;
            let model = build(app);
            let Some(native) = sankasi::install(ctx, &layout(&model, Target::Linux, &options).bar, "sankasi-slides") else { return };
            cell.1 = Some(Installed { native, model: Tracked::new(model) });
        }
        let Some(Installed { native, model }) = cell.1.as_mut() else { return };
        if let Some(keymap) = commands::keymap(ctx) {
            apply_keymap(model, &keymap);
        }
        apply_state(model, |command| state(ctx, command));
        native.poll(ctx);
        native.set_gate(Gate::default().text_editing(WindowHost::of(ctx).typing()));
        for command in native.take_clicks(ctx) {
            // Quit (the top bar's row and Cmd+Q) is the window's own close request: the app's close decision then asks about
            // unsaved presentations and the window closes when it is allowed. The framework's QuitCommand has no handler here.
            if command == CommandRef::from(QuitCommand::Quit) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                continue;
            }
            let _ = commands::fire(ctx, command, FireSource::Menu);
        }
        let shown = &*model;
        native.sync_with(shown, || layout(shown, Target::Linux, &options));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every hand-placed top-bar row names a command that exists (engine or UI list) and is
    /// not excluded: a row for a missing command would be silently dropped by `build`.
    #[test]
    fn fixed_rows_name_existing_commands() {
        let session = deckcraft_engine::Session::new();
        let mut known: std::collections::HashSet<&'static str> = session.commands().into_iter().map(|c| c.id).collect();
        known.extend(crate::app::catalog::UI_COMMANDS.iter().map(|c| c.id));
        for &(top, id) in FIXED {
            assert!(known.contains(id), "{top} row {id} has no command");
            assert!(!NEVER.contains(&id), "{top} row {id} is in NEVER and would be dropped");
        }
    }
}

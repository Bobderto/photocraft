//! #17484: keyboard commits in Fill and Stroke Opacity under explicit regional number formats.

use std::sync::Arc;

use craft::host::{AppInfo, Host};
use craft::i18n::{Digits, I18n, Region};
use craft::ui::runtime::env::{Env, RootEnv};
use craft::ui::runtime::frame::{FrameInput, set_input};
use egui::accesskit::Role;
use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;

use crate::PhotocraftApp;

type H = Harness<'static, Box<PhotocraftApp>>;

fn dialog(open: fn(&mut PhotocraftApp), decimal: char, grouping: char) -> H {
    let mut app = PhotocraftApp::new(photocraft_engine::Session::new(), crate::Services::default());
    app.run("file.new", json!({"width": 40, "height": 30})).unwrap();
    app.run("select.rect", json!({"x": 5, "y": 5, "width": 10, "height": 10})).unwrap();
    crate::theme::install_runtime(app.ctx(), None, None);
    crate::theme::apply(app.ctx(), &crate::theme::AppTheme::pro());
    // Give this context its own formatter so concurrent dialogs can use the app-wide catalogs.
    let (i18n, _) = I18n::from_owned([], &["en"]);
    i18n.set_region(&Region { decimal: Some(decimal), grouping: Some(Some(grouping)), ..Region::default() }, Digits::Latin);
    let host = Host::builder(AppInfo { id: "photocraft", name: "PhotoCraft", version: env!("CARGO_PKG_VERSION") }).i18n(Arc::new(i18n)).build();
    set_input(app.ctx(), FrameInput::new(RootEnv::new()).host(Arc::new(host)));
    let mut open = Some(open);
    let mut h = Harness::builder().with_context(app.ctx().clone()).with_size(vec2(1200.0, 900.0)).with_step_dt(1.0 / 60.0).build_ui_state(
        move |ui, app: &mut Box<PhotocraftApp>| {
            if let Some(open) = open.take() {
                assert_eq!(Env::of_root(ui.ctx()).format().separators(), (decimal, Some(grouping)));
                open(app);
            }
            crate::dialogs::run(app, ui);
        },
        app,
    );
    h.run_steps(4);
    h
}

fn fill(app: &mut PhotocraftApp) {
    super::open(app);
}

fn stroke(app: &mut PhotocraftApp) {
    crate::dialogs::stroke_ui::open(app);
}

fn opacity<'a>(h: &'a H) -> egui_kittest::Node<'a> {
    h.query_all_by_role(Role::SpinButton)
        .find(|node| node.accesskit_node().label().is_some_and(|label| label.trim_end_matches(':') == "Opacity"))
        .expect("the Opacity field")
}

fn type_and_tab(h: &mut H, text: &str) {
    let at = opacity(h).rect().center();
    h.hover_at(at);
    h.run_steps(1);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.run_steps(1);
    }
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(1);
    h.event(egui::Event::Text(text.into()));
    h.run_steps(1);
    h.key_press(egui::Key::Tab);
    h.run_steps(4);
}

fn check_rows(h: &mut H, title: &str, rows: &[(&str, f64, bool)]) {
    for &(typed, kept, alerts) in rows {
        type_and_tab(h, "40");
        assert_eq!(opacity(h).accesskit_node().numeric_value(), Some(40.0));
        type_and_tab(h, typed);
        assert_eq!(opacity(h).accesskit_node().numeric_value(), Some(kept), "{title}: typed {typed}");
        let dialogs = h.state().framework.dialogs.open_dialogs();
        let alert = dialogs.iter().find(|d| d.key.as_deref() == Some("alert"));
        assert_eq!(alert.is_some(), alerts, "{title}: alert after typing {typed}");
        if let Some(alert) = alert {
            let message = alert.fields.as_ref().and_then(|fields| fields.get("message")).and_then(|message| message.as_str()).expect("alert message");
            assert!(message.contains("integer between 1") && message.contains("100"), "{title}: {message}");
            let titles: Vec<_> = h.query_all_by_role(Role::Dialog).chain(h.query_all_by_role(Role::AlertDialog)).map(|n| n.accesskit_node().label()).collect();
            assert!(titles.len() == 2 && titles.iter().all(|label| label.as_deref() == Some(title)), "{title}: {titles:?}");
            h.state_mut().framework.dialogs.close_by_id(alert.id);
            h.run_steps(3);
        }
    }
}

fn check(open: fn(&mut PhotocraftApp), title: &str) {
    check_rows(
        &mut dialog(open, ',', '.'),
        title,
        &[
            ("12.3", 100.0, true),
            ("1.5", 15.0, false),
            ("1.000", 100.0, true),
            ("1,5,3", 1.0, true),
            ("50,5,3", 50.0, true),
            ("1,9,9", 40.0, false),
            ("50,5", 51.0, true),
            ("abc", 40.0, false),
        ],
    );
    check_rows(
        &mut dialog(open, '.', ','),
        title,
        &[
            ("12,3", 100.0, true),
            ("12,7", 100.0, true),
            ("50,5", 100.0, true),
            ("50,0", 100.0, true),
            ("1,000", 100.0, true),
            ("12,", 12.0, false),
            ("12.3", 12.0, true),
            ("50.5.3", 40.0, false),
            ("abc", 40.0, false),
        ],
    );
}

#[test]
fn fill_opacity_ignores_the_other_separator() {
    check(fill, "Fill");
}

#[test]
fn stroke_opacity_ignores_the_other_separator() {
    check(stroke, "Stroke");
}

#[test]
fn a_region_with_a_different_decimal_symbol_keeps_the_standard_reader() {
    check_rows(&mut dialog(fill, ':', '\''), "Fill", &[("12.3", 40.0, false), ("12:5", 13.0, true), ("1'000", 100.0, true)]);
}

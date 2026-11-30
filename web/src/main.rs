//! sql2mermaid web app. Draws the Mermaid entity diagram of pasted SQL,
//! entirely client-side in WebAssembly.

mod render;

use std::collections::BTreeSet;
use std::rc::Rc;

use base64::Engine;
use dioxus::prelude::*;
use dioxus_code::{CodeTheme, Theme};
use dioxus_code_editor::{CodeEditor, Language};
use mermaid_builder::prelude::Direction;
use sql2mermaid::{Columns, Comments, Labels, OutsideReferences, SettingsBuilder};

use crate::render::{Dialect, Drawing, Painter, draw, font_faces};

const REPO_URL: &str = "https://github.com/connetto-rs/sql2mermaid";
const MERMAID_URL: &str = "https://mermaid.js.org/syntax/entityRelationshipDiagram.html";

const EXAMPLE: &str = "CREATE TABLE users (id INT PRIMARY KEY, email TEXT NOT NULL UNIQUE);
CREATE TABLE posts (id INT PRIMARY KEY, author_id INT NOT NULL REFERENCES users, title TEXT);
CREATE TABLE likes (post_id INT REFERENCES posts, user_id INT REFERENCES users,
                    PRIMARY KEY (post_id, user_id));
";

const COLUMNS: &[(Columns, &str)] = &[(Columns::All, "All"), (Columns::Keys, "Keys only")];
const COMMENTS: &[(Comments, &str)] = &[
    (Comments::Automatic, "Automatic"),
    (Comments::Documentation, "COMMENT ON only"),
    (Comments::Enumerations, "Enum members only"),
    (Comments::Hidden, "Hidden"),
];
const OUTSIDE: &[(OutsideReferences, &str)] =
    &[(OutsideReferences::Stubs, "Drawn as stubs"), (OutsideReferences::Hidden, "Hidden")];
const LABELS: &[(Labels, &str)] = &[
    (Labels::Automatic, "Automatic"),
    (Labels::Columns, "Referencing columns"),
    (Labels::Hidden, "Hidden"),
];
const DIRECTIONS: &[(Direction, &str)] = &[
    (Direction::LeftToRight, "Left to right"),
    (Direction::TopToBottom, "Top to bottom"),
    (Direction::RightToLeft, "Right to left"),
    (Direction::BottomToTop, "Bottom to top"),
];
const DIALECTS: &[(Dialect, &str)] = &[
    (Dialect::ALL[0], Dialect::ALL[0].name()),
    (Dialect::ALL[1], Dialect::ALL[1].name()),
    (Dialect::ALL[2], Dialect::ALL[2].name()),
    (Dialect::ALL[3], Dialect::ALL[3].name()),
];

fn main() {
    dioxus::launch(App);
}

/// Syntax theme that follows the OS light or dark preference through CSS.
fn code_theme() -> CodeTheme {
    CodeTheme::system(Theme::GITHUB_LIGHT, Theme::GITHUB_DARK)
}

/// Copies `text` to the clipboard. `navigator.clipboard` needs a secure
/// context and a user gesture, so this runs inside an `onclick`.
fn copy_to_clipboard(text: &str) {
    let Ok(literal) = serde_json::to_string(text) else { return };
    spawn(async move {
        if let Err(error) =
            document::eval(&format!("navigator.clipboard.writeText({literal});")).await
        {
            dioxus::logger::tracing::warn!("copying the Mermaid text failed: {error}");
        }
    });
}

/// Returns `svg` as a `data:` URL the download link points at.
fn svg_data_url(svg: &str) -> String {
    format!("data:image/svg+xml;base64,{}", base64::engine::general_purpose::STANDARD.encode(svg))
}

#[component]
fn App() -> Element {
    let painter = use_hook(|| Painter::new().map(Rc::new).map_err(|error| error.to_string()));
    let mut sql = use_signal(|| EXAMPLE.to_owned());
    let dialect = use_signal(Dialect::default);
    let columns = use_signal(Columns::default);
    let comments = use_signal(Comments::default);
    let outside = use_signal(OutsideReferences::default);
    let labels = use_signal(Labels::default);
    let direction = use_signal(Direction::default);
    let hidden = use_signal(BTreeSet::<String>::new);
    let mut copied = use_signal(|| false);

    let outcome = use_memo(move || {
        let painter = painter.as_ref().map_err(Clone::clone)?;
        let settings = SettingsBuilder::default()
            .columns(columns())
            .comments(comments())
            .outside(outside())
            .labels(labels())
            .direction(direction())
            .build();
        draw(&sql.read(), dialect(), settings, &hidden.read(), painter)
            .map_err(|error| error.to_string())
    });
    // A paste that breaks keeps the last picture on screen, with the error above it.
    let mut last_good = use_signal(|| None::<Drawing>);
    use_effect(move || {
        if let Ok(drawing) = &*outcome.read() {
            last_good.set(Some(drawing.clone()));
            copied.set(false);
        }
    });

    let error = outcome.read().as_ref().err().cloned();
    let shown = last_good.read().clone();

    rsx! {
        FontFaces {}
        main {
            header {
                h1 { "sql2mermaid" }
                p { class: "tagline",
                    "Paste "
                    code { "CREATE TABLE" }
                    " statements and get their "
                    a { href: MERMAID_URL, target: "_blank", rel: "noopener", "Mermaid entity diagram" }
                    ", drawn in your browser. Nothing leaves the page. "
                    a { href: REPO_URL, target: "_blank", rel: "noopener", "Source on GitHub" }
                    "."
                }
            }
            section { class: "controls", aria_label: "Diagram settings",
                {choice("Dialect", dialect, DIALECTS)}
                {choice("Columns", columns, COLUMNS)}
                {choice("Column comments", comments, COMMENTS)}
                {choice("Tables outside the selection", outside, OUTSIDE)}
                {choice("Relationship labels", labels, LABELS)}
                {choice("Direction", direction, DIRECTIONS)}
            }
            div { class: "layout",
                section { class: "pane input",
                    h2 { "SQL" }
                    CodeEditor {
                        value: sql(),
                        language: Language::Sql,
                        theme: code_theme(),
                        aria_label: "SQL schema",
                        placeholder: "CREATE TABLE ...",
                        oninput: move |value: String| sql.set(value),
                    }
                    if let Some(shown) = &shown {
                        if !shown.tables.is_empty() {
                            fieldset { class: "tables",
                                legend { "Tables to draw" }
                                {shown.tables.iter().map(|table| table_toggle(table, hidden))}
                            }
                        }
                    }
                }
                section { class: "pane output",
                    h2 { "Diagram" }
                    if let Some(error) = error {
                        p { class: "error", role: "alert", "{error}" }
                    }
                    if let Some(shown) = shown {
                        div { class: "diagram", dangerous_inner_html: "{shown.svg}" }
                        div { class: "actions",
                            button {
                                onclick: {
                                    let text = shown.mermaid.clone();
                                    move |_| {
                                        copy_to_clipboard(&text);
                                        copied.set(true);
                                    }
                                },
                                if copied() { "Copied" } else { "Copy Mermaid" }
                            }
                            a { class: "button", href: svg_data_url(&shown.svg), download: "diagram.svg", "Download SVG" }
                        }
                        pre { class: "mermaid-text", code { "{shown.mermaid}" } }
                    }
                }
            }
        }
    }
}

/// Serves the diagram font. Its own component, so the megabyte of base64 is
/// built once instead of on every keystroke.
#[component]
fn FontFaces() -> Element {
    let faces = use_hook(|| Rc::new(font_faces()));
    rsx! {
        document::Style { "{faces}" }
    }
}

/// A labelled picker over `options`, writing the chosen value to `value`.
fn choice<T: Copy + PartialEq + 'static>(
    title: &'static str,
    mut value: Signal<T>,
    options: &'static [(T, &'static str)],
) -> Element {
    rsx! {
        label { class: "choice",
            span { "{title}" }
            select {
                onchange: move |event| {
                    let picked = event.value();
                    if let Some((option, _)) = options.iter().find(|(_, name)| *name == picked) {
                        value.set(*option);
                    }
                },
                for (candidate, name) in options.iter().copied() {
                    option { value: name, selected: candidate == value(), "{name}" }
                }
            }
        }
    }
}

/// A checkbox that draws or hides the table labelled `table`.
fn table_toggle(table: &str, mut hidden: Signal<BTreeSet<String>>) -> Element {
    let drawn = !hidden.read().contains(table);
    rsx! {
        label { key: "{table}", class: "table-toggle",
            input {
                r#type: "checkbox",
                checked: drawn,
                onchange: {
                    let table = table.to_owned();
                    move |_| {
                        let mut hidden = hidden.write();
                        if !hidden.remove(&table) {
                            hidden.insert(table.clone());
                        }
                    }
                },
            }
            "{table}"
        }
    }
}

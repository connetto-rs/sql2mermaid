//! sql2mermaid web app. Draws the Mermaid entity diagram of pasted SQL,
//! entirely client-side in WebAssembly.

mod examples;
mod highlight;
mod render;

use std::collections::BTreeSet;
use std::rc::Rc;

use base64::Engine;
use dioxus::prelude::*;
use dioxus_code::advanced::{CodeThemeStyles, TokenSpan};
use dioxus_code::{CodeTheme, Theme};
use dioxus_code_editor::{CodeEditor, Language};
use dioxus_free_icons::Icon;
use dioxus_free_icons::icons::fa_brands_icons::FaGithub;
use dioxus_free_icons::icons::fa_solid_icons::{
    FaCartShopping, FaCheck, FaCopy, FaDatabase, FaDownload, FaEye, FaFeather, FaHeart,
    FaLayerGroup, FaPenNib, FaSitemap, FaTriangleExclamation,
};
use mermaid_builder::prelude::Direction;
use sql2mermaid::{Columns, Comments, Labels, OutsideReferences, SettingsBuilder};

use crate::examples::{EXAMPLES, ExampleIcon};
use crate::highlight::mermaid_segments;
use crate::render::{Dialect, Drawing, Painter, Views, draw, font_faces};

const REPO_URL: &str = "https://github.com/connetto-rs/sql2mermaid";
const SPONSOR_URL: &str = "https://github.com/sponsors/LucaCappelletti94";
const MERMAID_URL: &str = "https://mermaid.js.org/syntax/entityRelationshipDiagram.html";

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
const VIEWS: &[(Views, &str)] = &[(Views::Drawn, "Drawn"), (Views::Hidden, "Hidden")];

fn main() {
    dioxus::launch(App);
}

/// Syntax theme that follows the OS light or dark preference through CSS.
fn code_theme() -> CodeTheme {
    CodeTheme::system(Theme::GITHUB_LIGHT, Theme::GITHUB_DARK)
}

/// The boxes whose text a corner button copies.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Copied {
    /// The SQL in the editor.
    Sql,
    /// The Mermaid text of the diagram.
    Mermaid,
}

/// Copies `text` to the clipboard and marks `target` as copied once it is.
/// `navigator.clipboard` exists only in a secure context, so over plain HTTP
/// the text goes through a hidden text area and `execCommand("copy")`.
fn copy_to_clipboard(text: &str, target: Copied, mut copied: Signal<Option<Copied>>) {
    let Ok(literal) = serde_json::to_string(text) else { return };
    spawn(async move {
        let script = format!(
            r#"const text = {literal};
if (window.isSecureContext && navigator.clipboard) {{
    await navigator.clipboard.writeText(text);
    return true;
}}
const area = document.createElement("textarea");
area.value = text;
area.setAttribute("readonly", "");
area.style.position = "fixed";
area.style.opacity = "0";
document.body.appendChild(area);
area.select();
const copied = document.execCommand("copy");
area.remove();
return copied;"#
        );
        match document::eval(&script).await {
            Ok(outcome) if outcome.as_bool() == Some(true) => copied.set(Some(target)),
            Ok(_) => dioxus::logger::tracing::warn!("the browser refused to copy"),
            Err(error) => dioxus::logger::tracing::warn!("copying failed: {error}"),
        }
    });
}

/// Returns `svg` as a `data:` URL the download link points at.
fn svg_data_url(svg: &str) -> String {
    format!("data:image/svg+xml;base64,{}", base64::engine::general_purpose::STANDARD.encode(svg))
}

/// Font Awesome glyph for an example pill.
fn example_icon(icon: ExampleIcon) -> Element {
    match icon {
        ExampleIcon::Blog => rsx! { Icon { width: 12, height: 12, icon: FaPenNib } },
        ExampleIcon::Shop => rsx! { Icon { width: 12, height: 12, icon: FaCartShopping } },
        ExampleIcon::Organisation => rsx! { Icon { width: 12, height: 12, icon: FaSitemap } },
        ExampleIcon::Schemas => rsx! { Icon { width: 12, height: 12, icon: FaLayerGroup } },
        ExampleIcon::Sqlite => rsx! { Icon { width: 12, height: 12, icon: FaFeather } },
        ExampleIcon::MySql => rsx! { Icon { width: 12, height: 12, icon: FaDatabase } },
        ExampleIcon::Views => rsx! { Icon { width: 12, height: 12, icon: FaEye } },
    }
}

#[component]
fn App() -> Element {
    let painter = use_hook(|| Painter::new().map(Rc::new).map_err(|error| error.to_string()));
    let mut sql = use_signal(|| EXAMPLES[0].sql.to_owned());
    let mut dialect = use_signal(|| EXAMPLES[0].dialect);
    let mut active_example = use_signal(|| Some(0));
    let columns = use_signal(Columns::default);
    let comments = use_signal(Comments::default);
    let outside = use_signal(OutsideReferences::default);
    let labels = use_signal(Labels::default);
    let direction = use_signal(Direction::default);
    let views = use_signal(Views::default);
    let mut hidden = use_signal(BTreeSet::<String>::new);
    let mut copied = use_signal(|| None::<Copied>);

    let outcome = use_memo(move || {
        let painter = painter.as_ref().map_err(Clone::clone)?;
        let settings = SettingsBuilder::default()
            .columns(columns())
            .comments(comments())
            .outside(outside())
            .labels(labels())
            .direction(direction())
            .build();
        draw(&sql.read(), dialect(), settings, views(), &hidden.read(), painter)
            .map_err(|error| error.to_string())
    });
    // A paste that breaks keeps the last picture on screen, with the error above it.
    let mut last_good = use_signal(|| None::<Drawing>);
    use_effect(move || {
        if let Ok(drawing) = &*outcome.read() {
            last_good.set(Some(drawing.clone()));
            copied.set(None);
        }
    });

    let error = outcome.read().as_ref().err().cloned();
    let shown = last_good.read().clone();
    let theme = code_theme();

    rsx! {
        FontFaces {}
        CodeThemeStyles { theme }
        main {
            header {
                div { class: "subtitle-row",
                    h1 { "sql2mermaid" }
                    nav { class: "topbar-actions", aria_label: "Project resources",
                        a {
                            class: "icon-link",
                            href: REPO_URL,
                            target: "_blank",
                            rel: "noopener",
                            title: "GitHub repository. Opens in a new tab.",
                            "aria-label": "GitHub repository. Opens in a new tab.",
                            Icon { width: 15, height: 15, icon: FaGithub }
                        }
                        a {
                            class: if shown.is_some() { "icon-link heartbtn heart-attention" } else { "icon-link heartbtn" },
                            href: SPONSOR_URL,
                            target: "_blank",
                            rel: "noopener",
                            title: "Support this project. Opens in a new tab.",
                            "aria-label": "Support this project. Opens in a new tab.",
                            Icon { width: 15, height: 15, icon: FaHeart }
                        }
                    }
                }
                p { class: "tagline",
                    "Paste "
                    code { "CREATE TABLE" }
                    " and "
                    code { "CREATE VIEW" }
                    " statements and get their "
                    a { href: MERMAID_URL, target: "_blank", rel: "noopener", "Mermaid entity diagram" }
                    ", drawn in your browser. Nothing leaves the page."
                }
            }
            section { class: "controls", aria_label: "Diagram settings",
                {choice("Dialect", dialect, DIALECTS)}
                {choice("Columns", columns, COLUMNS)}
                {choice("Column comments", comments, COMMENTS)}
                {choice("Tables outside the selection", outside, OUTSIDE)}
                {choice("Views", views, VIEWS)}
                {choice("Relationship labels", labels, LABELS)}
                {choice("Direction", direction, DIRECTIONS)}
            }
            div { class: "layout",
                section { class: "pane input", aria_label: "SQL schema",
                    div { class: "pills", role: "group", aria_label: "Examples",
                        for (index, example) in EXAMPLES.iter().enumerate() {
                            button {
                                r#type: "button",
                                class: if active_example() == Some(index) { "pill active" } else { "pill" },
                                title: "{example.description}",
                                aria_label: "Load the {example.label} example",
                                "aria-pressed": (active_example() == Some(index)).to_string(),
                                onclick: move |_| {
                                    sql.set(example.sql.to_owned());
                                    dialect.set(example.dialect);
                                    hidden.write().clear();
                                    active_example.set(Some(index));
                                },
                                {example_icon(example.icon)}
                                "{example.label}"
                            }
                        }
                    }
                    div { class: "boxed",
                        CodeEditor {
                            value: sql(),
                            language: Language::Sql,
                            theme,
                            aria_label: "SQL schema",
                            placeholder: "CREATE TABLE ...",
                            oninput: move |value: String| {
                                sql.set(value);
                                active_example.set(None);
                                copied.set(None);
                            },
                        }
                        {copy_button(sql(), Copied::Sql, copied, "Copy the SQL")}
                    }
                    if let Some(shown) = &shown {
                        if !shown.relations.is_empty() {
                            fieldset { class: "tables",
                                legend { "Relations to draw" }
                                {shown.relations.iter().map(|relation| table_toggle(relation, hidden))}
                            }
                        }
                    }
                }
                section { class: "pane output", aria_label: "Diagram",
                    if let Some(error) = error {
                        p { class: "error", role: "alert",
                            Icon { width: 14, height: 14, icon: FaTriangleExclamation }
                            "{error}"
                        }
                    }
                    if let Some(shown) = &shown {
                        div { class: "boxed",
                            div { class: "diagram", dangerous_inner_html: "{shown.svg}" }
                            a {
                                class: "icon-button corner on-white",
                                href: svg_data_url(&shown.svg),
                                download: "diagram.svg",
                                title: "Download the diagram as SVG",
                                "aria-label": "Download the diagram as SVG",
                                Icon { width: 14, height: 14, icon: FaDownload }
                            }
                        }
                        div { class: "boxed",
                            pre {
                                class: "mermaid-text dxc {theme.classes()}",
                                "data-language": "mermaid",
                                code {
                                    for (piece, tag) in mermaid_segments(&shown.mermaid) {
                                        if let Some(tag) = tag {
                                            TokenSpan { text: piece, tag }
                                        } else {
                                            span { "{piece}" }
                                        }
                                    }
                                }
                            }
                            {copy_button(shown.mermaid.clone(), Copied::Mermaid, copied, "Copy the Mermaid text")}
                        }
                    }
                }
            }
        }
    }
}

/// An icon button in a box's top right corner that copies `text`, showing a
/// tick once `copied` marks `target`.
fn copy_button(
    text: String,
    target: Copied,
    copied: Signal<Option<Copied>>,
    label: &'static str,
) -> Element {
    let done = copied() == Some(target);
    rsx! {
        button {
            r#type: "button",
            class: "icon-button corner",
            title: if done { "Copied" } else { label },
            "aria-label": label,
            onclick: move |_| copy_to_clipboard(&text, target, copied),
            if done {
                Icon { width: 14, height: 14, icon: FaCheck }
            } else {
                Icon { width: 14, height: 14, icon: FaCopy }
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

/// A checkbox that draws or hides the relation labelled `table`.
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

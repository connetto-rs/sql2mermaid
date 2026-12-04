//! sql2mermaid web app. Draws the Mermaid entity diagram of pasted SQL,
//! entirely client-side in WebAssembly.

mod examples;
mod highlight;
mod render;
mod upload;
mod viewport;

use std::collections::BTreeSet;
use std::rc::Rc;

use base64::Engine;
use dioxus::html::FileData;
use dioxus::html::geometry::WheelDelta;
use dioxus::prelude::*;
use dioxus_code::advanced::{CodeThemeStyles, TokenSpan};
use dioxus_code::{CodeTheme, Theme};
use dioxus_code_editor::{CodeEditor, Language};
use dioxus_free_icons::Icon;
use dioxus_free_icons::icons::fa_brands_icons::FaGithub;
use dioxus_free_icons::icons::fa_solid_icons::{
    FaArrowUpRightFromSquare, FaCartShopping, FaCheck, FaChevronDown, FaChevronLeft,
    FaChevronRight, FaChevronUp, FaCircleNodes, FaComment, FaCopy, FaDatabase, FaDiagramProject,
    FaDownload, FaEye, FaFeather, FaFolderOpen, FaHeart, FaMagnifyingGlassMinus,
    FaMagnifyingGlassPlus, FaMaximize, FaPalette, FaPenFancy, FaRightLeft, FaSitemap, FaSliders,
    FaTableCells, FaTableColumns, FaTag, FaTriangleExclamation, FaUpload, FaXmark,
};
use mermaid_builder::prelude::{Direction, Look, Theme as DiagramTheme};
use sql2mermaid::svg::{Layout, Painter, font_faces};
use sql2mermaid::{Columns, Comments, Labels, OutsideReferences, SettingsBuilder};

use crate::examples::{EXAMPLES, ExampleIcon};
use crate::highlight::mermaid_segments;
use crate::render::{
    Choices, Dialect, DialectChoice, Drawing, Focus, LayoutChoice, Split, Views, draw,
};
use crate::upload::{is_schema_file, joined};
use crate::viewport::View;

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
const DIALECTS: &[(DialectChoice, &str)] = &[
    (DialectChoice::Automatic, "Automatic"),
    (DialectChoice::Only(Dialect::ALL[0]), Dialect::ALL[0].name()),
    (DialectChoice::Only(Dialect::ALL[1]), Dialect::ALL[1].name()),
    (DialectChoice::Only(Dialect::ALL[2]), Dialect::ALL[2].name()),
    (DialectChoice::Only(Dialect::ALL[3]), Dialect::ALL[3].name()),
];
const VIEWS: &[(Views, &str)] = &[(Views::Drawn, "Drawn"), (Views::Hidden, "Hidden")];
const SPLITS: &[(Split, &str)] = &[
    (Split::Automatic, "Large schemas only"),
    (Split::Off, "Never"),
    (Split::Coarse, "Always, fewer modules"),
    (Split::Fine, "Always, more modules"),
];

const LAYOUTS: &[(LayoutChoice, &str)] = &[
    (LayoutChoice::Automatic, "Automatic"),
    (LayoutChoice::Only(Layout::Layered), "Layered (Dagre)"),
    (LayoutChoice::Only(Layout::Grid), "Grid (ELK box)"),
    (LayoutChoice::Only(Layout::Tree), "Tree (ELK mrtree)"),
];
const THEMES: &[(Option<DiagramTheme>, &str)] = &[
    (None, "Default"),
    (Some(DiagramTheme::Neutral), "Neutral"),
    (Some(DiagramTheme::Forest), "Forest"),
    (Some(DiagramTheme::Base), "Base"),
    (Some(DiagramTheme::Dark), "Dark"),
    (Some(DiagramTheme::Neo), "Neo"),
    (Some(DiagramTheme::NeoDark), "Neo dark"),
    (Some(DiagramTheme::Redux), "Redux"),
    (Some(DiagramTheme::ReduxDark), "Redux dark"),
];
const LOOKS: &[(Option<Look>, &str)] =
    &[(None, "Classic"), (Some(Look::HandDrawn), "Hand-drawn"), (Some(Look::Neo), "Neo")];
fn main() {
    dioxus::launch(App);
}

/// Syntax theme that follows the OS light or dark preference through CSS.
fn code_theme() -> CodeTheme {
    CodeTheme::system(Theme::GITHUB_LIGHT, Theme::GITHUB_DARK)
}

/// Copies `text` to the clipboard and sets `copied` once it is.
/// `navigator.clipboard` exists only in a secure context, so over plain HTTP
/// the text goes through a hidden text area and `execCommand("copy")`.
fn copy_to_clipboard(text: &str, mut copied: Signal<bool>) {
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
            Ok(outcome) if outcome.as_bool() == Some(true) => copied.set(true),
            Ok(_) => dioxus::logger::tracing::warn!("the browser refused to copy"),
            Err(error) => dioxus::logger::tracing::warn!("copying failed: {error}"),
        }
    });
}

/// Returns `text` as a `data:` URL of `mime` that a download link points at.
fn data_url(mime: &str, text: &str) -> String {
    format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(text))
}

/// Draws `mermaid`, laid out as `layout`, as PNG on `ground` and hands the
/// browser the file to save.
fn download_png(painter: &Painter, mermaid: &str, layout: Layout, ground: &str) {
    let png = match painter.png(mermaid, layout, ground) {
        Ok(png) => png,
        Err(error) => {
            dioxus::logger::tracing::warn!("the PNG cannot be drawn: {error}");
            return;
        }
    };
    let encoded = base64::engine::general_purpose::STANDARD.encode(png);
    spawn(async move {
        let script = format!(
            r#"const bytes = Uint8Array.from(atob("{encoded}"), (character) => character.charCodeAt(0));
const url = URL.createObjectURL(new Blob([bytes], {{ type: "image/png" }}));
const link = document.createElement("a");
link.href = url;
link.download = "diagram.png";
document.body.appendChild(link);
link.click();
link.remove();
setTimeout(() => URL.revokeObjectURL(url), 1000);"#
        );
        if let Err(error) = document::eval(&script).await {
            dioxus::logger::tracing::warn!("the PNG download failed: {error}");
        }
    });
}

/// Font Awesome glyph for an example pill.
fn example_icon(icon: ExampleIcon) -> Element {
    match icon {
        ExampleIcon::Shop => rsx! { Icon { width: 12, height: 12, icon: FaCartShopping } },
        ExampleIcon::Organisation => rsx! { Icon { width: 12, height: 12, icon: FaSitemap } },
        ExampleIcon::Sqlite => rsx! { Icon { width: 12, height: 12, icon: FaFeather } },
        ExampleIcon::MySql => rsx! { Icon { width: 12, height: 12, icon: FaDatabase } },
        ExampleIcon::Large => rsx! { Icon { width: 12, height: 12, icon: FaDiagramProject } },
    }
}

/// The two views of the drawing the output pane switches between.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    /// The drawn diagram, zoomable and movable.
    Diagram,
    /// The Mermaid text of the diagram.
    Mermaid,
}

/// How much one press of a zoom button magnifies.
const ZOOM_STEP: f64 = 1.25;

#[component]
fn App() -> Element {
    let painter = use_hook(|| Painter::new().map(Rc::new).map_err(|error| error.to_string()));
    let mut sql = use_signal(|| EXAMPLES[0].sql.to_owned());
    let dialect = use_signal(DialectChoice::default);
    let mut active_example = use_signal(|| Some(0));
    let columns = use_signal(Columns::default);
    let comments = use_signal(Comments::default);
    let outside = use_signal(OutsideReferences::default);
    let labels = use_signal(Labels::default);
    let direction = use_signal(Direction::default);
    let views = use_signal(Views::default);
    let split = use_signal(Split::default);
    let layout = use_signal(LayoutChoice::default);
    let diagram_theme = use_signal(|| None::<DiagramTheme>);
    let look = use_signal(|| None::<Look>);
    let mut focus = use_signal(Focus::default);
    let mut hidden = use_signal(BTreeSet::<String>::new);
    let mut copied = use_signal(|| false);
    let mut settings_open = use_signal(|| false);
    let mut sql_open = use_signal(|| true);
    let mut relations_open = use_signal(|| true);
    let tab = use_signal(|| Tab::Diagram);
    let mut view = use_signal(View::default);
    let mut frame = use_signal(|| None::<Rc<MountedData>>);
    let mut drag = use_signal(|| None::<(f64, f64)>);

    let outcome = use_memo({
        let painter = painter.clone();
        move || {
            let painter = painter.as_ref().map_err(Clone::clone)?;
            let settings = SettingsBuilder::default()
                .columns(columns())
                .comments(comments())
                .outside(outside())
                .labels(labels())
                .direction(direction());
            let settings = match diagram_theme() {
                Some(theme) => settings.theme(theme),
                None => settings,
            };
            let settings = match look() {
                Some(look) => settings.look(look),
                None => settings,
            };
            let choices = Choices {
                dialect: dialect(),
                settings: settings.build(),
                views: views(),
                split: split(),
                focus: focus(),
                layout: layout(),
            };
            draw(&sql.read(), choices, &hidden.read(), painter).map_err(|error| error.to_string())
        }
    });
    // A paste that breaks keeps the last picture on screen, with the error above it.
    let mut last_good = use_signal(|| None::<Drawing>);
    use_effect(move || {
        if let Ok(drawing) = &*outcome.read() {
            last_good.set(Some(drawing.clone()));
            copied.set(false);
        }
    });

    // Reads uploaded files into the editor. Picked files join in name order, and
    // a folder's SQL joins in path order without its `down` migrations.
    let load = move |uploaded: Vec<FileData>, folder: bool| {
        spawn(async move {
            let mut texts = Vec::new();
            for file in uploaded {
                let path = file.path();
                if folder && !is_schema_file(&path) {
                    continue;
                }
                let key = if folder { path.to_string_lossy().into_owned() } else { file.name() };
                match file.read_string().await {
                    Ok(text) => texts.push((key, text)),
                    Err(error) => dioxus::logger::tracing::warn!("reading {key} failed: {error}"),
                }
            }
            if texts.is_empty() {
                return;
            }
            sql.set(joined(texts));
            hidden.write().clear();
            focus.set(Focus::Overview);
            view.set(View::default());
            active_example.set(None);
        });
    };

    // Zooms around the middle of the diagram frame.
    let zoom_centre = move |factor: f64| {
        spawn(async move {
            let mounted = frame();
            let centre = match mounted {
                Some(mounted) => mounted
                    .get_client_rect()
                    .await
                    .ok()
                    .map(|rect| (rect.size.width / 2.0, rect.size.height / 2.0)),
                None => None,
            };
            let (x, y) = centre.unwrap_or_default();
            view.set(view().zoom_at(factor, x, y));
        });
    };

    let error = outcome.read().as_ref().err().cloned();
    let shown = last_good.read().clone();
    let theme = code_theme();

    rsx! {
        FontFaces {}
        CodeThemeStyles { theme }
        main { class: "app",
            header { class: "topbar",
                div { class: "brand",
                    img { class: "logo", src: "logo.svg", alt: "", width: 46, height: 36 }
                    h1 { "sql2mermaid" }
                }
                p { class: "tagline",
                    "Paste "
                    code { "CREATE TABLE" }
                    " and "
                    code { "CREATE VIEW" }
                    " statements and get their "
                    a { href: MERMAID_URL, target: "_blank", rel: "noopener", "Mermaid entity diagram" }
                    "."
                }
                nav { class: "topbar-actions", aria_label: "Project resources",
                    button {
                        r#type: "button",
                        class: "icon-link",
                        title: "Diagram settings",
                        "aria-label": "Diagram settings",
                        "aria-expanded": settings_open().to_string(),
                        "aria-controls": "settings",
                        onclick: move |_| settings_open.toggle(),
                        Icon { width: 15, height: 15, icon: FaSliders }
                    }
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
            if settings_open() {
                div { class: "backdrop", onclick: move |_| settings_open.set(false) }
            }
            aside {
                id: "settings",
                class: if settings_open() { "sidebar open" } else { "sidebar" },
                aria_label: "Diagram settings",
                onkeydown: move |event| {
                    if event.key() == Key::Escape {
                        settings_open.set(false);
                    }
                },
                div { class: "sidebar-head",
                    h2 { "Settings" }
                    button {
                        r#type: "button",
                        class: "icon-link",
                        title: "Close the settings",
                        "aria-label": "Close the settings",
                        onclick: move |_| settings_open.set(false),
                        Icon { width: 14, height: 14, icon: FaXmark }
                    }
                }
                {choice("Dialect", rsx! { Icon { width: 12, height: 12, icon: FaDatabase } }, dialect, DIALECTS)}
                if let (DialectChoice::Automatic, Some(shown)) = (dialect(), &shown) {
                    p { class: "choice-note", "Read as {shown.dialect}" }
                }
                {choice("Columns", rsx! { Icon { width: 12, height: 12, icon: FaTableColumns } }, columns, COLUMNS)}
                {choice("Column comments", rsx! { Icon { width: 12, height: 12, icon: FaComment } }, comments, COMMENTS)}
                {choice("Tables outside the selection", rsx! { Icon { width: 12, height: 12, icon: FaArrowUpRightFromSquare } }, outside, OUTSIDE)}
                {choice("Views", rsx! { Icon { width: 12, height: 12, icon: FaEye } }, views, VIEWS)}
                {choice("Split into modules", rsx! { Icon { width: 12, height: 12, icon: FaCircleNodes } }, split, SPLITS)}
                {choice("Relationship labels", rsx! { Icon { width: 12, height: 12, icon: FaTag } }, labels, LABELS)}
                {choice("Direction", rsx! { Icon { width: 12, height: 12, icon: FaRightLeft } }, direction, DIRECTIONS)}
                {choice("Layout", rsx! { Icon { width: 12, height: 12, icon: FaTableCells } }, layout, LAYOUTS)}
                {choice("Theme", rsx! { Icon { width: 12, height: 12, icon: FaPalette } }, diagram_theme, THEMES)}
                {choice("Look", rsx! { Icon { width: 12, height: 12, icon: FaPenFancy } }, look, LOOKS)}
            }
            div { class: if sql_open() { "workspace" } else { "workspace sql-hidden" },
                section { id: "sql-pane", class: "pane input", aria_label: "SQL schema",
                    div { class: "pane-bar",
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
                                    hidden.write().clear();
                                    focus.set(Focus::Overview);
                                    view.set(View::default());
                                    active_example.set(Some(index));
                                },
                                {example_icon(example.icon)}
                                "{example.label}"
                            }
                        }
                    }
                    div { class: "uploads",
                        label {
                            class: "upload",
                            title: "Upload SQL files, joined in filename order",
                            Icon { width: 14, height: 14, icon: FaUpload }
                            input {
                                class: "file-input",
                                r#type: "file",
                                accept: ".sql,.txt,text/plain",
                                multiple: true,
                                aria_label: "Upload SQL files, joined in filename order",
                                onchange: move |event| load(event.files(), false),
                            }
                        }
                        label {
                            class: "upload",
                            title: "Upload a folder of migrations, its SQL files joined in path order without down migrations",
                            Icon { width: 14, height: 14, icon: FaFolderOpen }
                            input {
                                class: "file-input",
                                r#type: "file",
                                directory: true,
                                aria_label: "Upload a folder of SQL migrations, joined in path order",
                                onchange: move |event| load(event.files(), true),
                            }
                        }
                    }
                    }
                    div { class: "editor-box",
                        CodeEditor {
                            value: sql(),
                            language: Language::Sql,
                            theme,
                            aria_label: "SQL schema",
                            placeholder: "CREATE TABLE ...",
                            oninput: move |value: String| {
                                sql.set(value);
                                active_example.set(None);
                            },
                        }
                    }
                    if let Some(shown) = &shown {
                        if !shown.relations.is_empty() {
                            button {
                                r#type: "button",
                                class: "hbar",
                                title: if relations_open() { "Hide the relations to draw" } else { "Show the relations to draw" },
                                "aria-expanded": relations_open().to_string(),
                                "aria-controls": "relations",
                                onclick: move |_| relations_open.toggle(),
                                if relations_open() {
                                    Icon { width: 10, height: 10, icon: FaChevronDown }
                                } else {
                                    Icon { width: 10, height: 10, icon: FaChevronUp }
                                }
                                "Relations to draw"
                            }
                            if relations_open() {
                                fieldset { id: "relations", class: "tables", aria_label: "Relations to draw",
                                    {shown.relations.iter().map(|relation| table_toggle(relation, hidden))}
                                }
                            }
                        }
                    }
                }
                button {
                    r#type: "button",
                    class: "divider",
                    title: if sql_open() { "Hide the SQL" } else { "Show the SQL" },
                    "aria-label": if sql_open() { "Hide the SQL" } else { "Show the SQL" },
                    "aria-expanded": sql_open().to_string(),
                    "aria-controls": "sql-pane",
                    onclick: move |_| sql_open.toggle(),
                    if sql_open() {
                        Icon { width: 10, height: 10, icon: FaChevronLeft }
                    } else {
                        Icon { width: 10, height: 10, icon: FaChevronRight }
                    }
                }
                section { class: "pane output", aria_label: "Diagram",
                    div { class: "tabbar",
                        div { class: "tabs", role: "tablist", aria_label: "Output",
                            {tab_button("Diagram", Tab::Diagram, tab)}
                            {tab_button("Mermaid", Tab::Mermaid, tab)}
                        }
                        if let Some(shown) = &shown {
                            div { class: "tab-actions",
                                if tab() == Tab::Diagram {
                                    a {
                                        class: "icon-button labelled",
                                        href: data_url("image/svg+xml", &shown.svg),
                                        download: "diagram.svg",
                                        title: "Download the diagram as SVG",
                                        "aria-label": "Download the diagram as SVG",
                                        Icon { width: 12, height: 12, icon: FaDownload }
                                        "SVG"
                                    }
                                    button {
                                        r#type: "button",
                                        class: "icon-button labelled",
                                        title: "Download the diagram as PNG",
                                        "aria-label": "Download the diagram as PNG",
                                        onclick: {
                                            let painter = painter.clone();
                                            let mermaid = shown.mermaid.clone();
                                            let layout = shown.layout;
                                            let ground = shown.ground;
                                            move |_| {
                                                if let Ok(painter) = &painter {
                                                    download_png(painter, &mermaid, layout, ground);
                                                }
                                            }
                                        },
                                        Icon { width: 12, height: 12, icon: FaDownload }
                                        "PNG"
                                    }
                                } else {
                                    a {
                                        class: "icon-button labelled",
                                        href: data_url("text/vnd.mermaid", &shown.mermaid),
                                        download: "diagram.mmd",
                                        title: "Download the Mermaid text",
                                        "aria-label": "Download the Mermaid text",
                                        Icon { width: 12, height: 12, icon: FaDownload }
                                        "MMD"
                                    }
                                    {copy_button(shown.mermaid.clone(), copied, "Copy the Mermaid text")}
                                }
                            }
                        }
                    }
                    if let Some(error) = error {
                        p { class: "error", role: "alert",
                            Icon { width: 14, height: 14, icon: FaTriangleExclamation }
                            "{error}"
                        }
                    }
                    if let Some(shown) = &shown {
                        if tab() == Tab::Diagram {
                            if !shown.modules.is_empty() {
                                div { class: "pills", role: "group", aria_label: "Modules",
                                    button {
                                        r#type: "button",
                                        class: if focus() == Focus::Overview { "pill active" } else { "pill" },
                                        title: "One box per module, with the links between modules",
                                        "aria-pressed": (focus() == Focus::Overview).to_string(),
                                        onclick: move |_| {
                                            focus.set(Focus::Overview);
                                            view.set(View::default());
                                        },
                                        Icon { width: 12, height: 12, icon: FaCircleNodes }
                                        "Overview"
                                    }
                                    for (index, name) in shown.modules.iter().enumerate() {
                                        button {
                                            key: "{name}",
                                            r#type: "button",
                                            class: if focus() == Focus::Module(index) { "pill active" } else { "pill" },
                                            title: "Draw the {name} module in full",
                                            "aria-pressed": (focus() == Focus::Module(index)).to_string(),
                                            onclick: move |_| {
                                                focus.set(Focus::Module(index));
                                                view.set(View::default());
                                            },
                                            "{name}"
                                        }
                                    }
                                }
                            }
                            div {
                                class: if drag().is_some() { "diagram-frame dragging" } else { "diagram-frame" },
                                style: "background: {shown.ground}",
                                role: "tabpanel",
                                aria_label: "Diagram. Scroll to zoom, drag to move, double-click to fit.",
                                onmounted: move |event| frame.set(Some(event.data())),
                                onwheel: move |event| {
                                    let pixels = match event.delta() {
                                        WheelDelta::Pixels(delta) => delta.y,
                                        WheelDelta::Lines(delta) => delta.y * 16.0,
                                        WheelDelta::Pages(delta) => delta.y * 400.0,
                                    };
                                    let point = event.element_coordinates();
                                    view.set(view().wheel(pixels, point.x, point.y));
                                },
                                onpointerdown: move |event| {
                                    let point = event.client_coordinates();
                                    drag.set(Some((point.x, point.y)));
                                },
                                onpointermove: move |event| {
                                    if let Some((x, y)) = drag() {
                                        let point = event.client_coordinates();
                                        view.set(view().pan(point.x - x, point.y - y));
                                        drag.set(Some((point.x, point.y)));
                                    }
                                },
                                onpointerup: move |_| drag.set(None),
                                onpointerleave: move |_| drag.set(None),
                                onpointercancel: move |_| drag.set(None),
                                ondoubleclick: move |_| view.set(View::default()),
                                div {
                                    class: "diagram",
                                    style: "transform: {view().transform()}",
                                    dangerous_inner_html: "{shown.svg}",
                                }
                                div { class: "zoom-controls",
                                    button {
                                        r#type: "button",
                                        class: "icon-button on-white",
                                        title: "Zoom out",
                                        "aria-label": "Zoom out",
                                        onpointerdown: move |event| event.stop_propagation(),
                                        onclick: move |_| zoom_centre(1.0 / ZOOM_STEP),
                                        Icon { width: 13, height: 13, icon: FaMagnifyingGlassMinus }
                                    }
                                    button {
                                        r#type: "button",
                                        class: "icon-button on-white",
                                        title: "Zoom in",
                                        "aria-label": "Zoom in",
                                        onpointerdown: move |event| event.stop_propagation(),
                                        onclick: move |_| zoom_centre(ZOOM_STEP),
                                        Icon { width: 13, height: 13, icon: FaMagnifyingGlassPlus }
                                    }
                                    button {
                                        r#type: "button",
                                        class: "icon-button on-white",
                                        title: "Fit to the frame",
                                        "aria-label": "Fit to the frame",
                                        onpointerdown: move |event| event.stop_propagation(),
                                        onclick: move |_| view.set(View::default()),
                                        Icon { width: 13, height: 13, icon: FaMaximize }
                                    }
                                }
                            }
                        } else {
                            div { class: "mermaid-box", role: "tabpanel",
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
                            }
                        }
                    }
                }
            }
        }
    }
}

/// A tab titled `title` that shows `target` when pressed.
fn tab_button(title: &'static str, target: Tab, mut tab: Signal<Tab>) -> Element {
    let selected = tab() == target;
    rsx! {
        button {
            r#type: "button",
            class: "tab",
            role: "tab",
            "aria-selected": selected.to_string(),
            onclick: move |_| tab.set(target),
            "{title}"
        }
    }
}

/// An icon button that copies `text`, showing a tick once `copied` is set.
fn copy_button(text: String, copied: Signal<bool>, label: &'static str) -> Element {
    let done = copied();
    rsx! {
        button {
            r#type: "button",
            class: "icon-button",
            title: if done { "Copied" } else { label },
            "aria-label": label,
            onclick: move |_| copy_to_clipboard(&text, copied),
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

/// A picker over `options` titled `title` beside `icon`, writing the chosen
/// value to `value`.
fn choice<T: Copy + PartialEq + 'static>(
    title: &'static str,
    icon: Element,
    mut value: Signal<T>,
    options: &'static [(T, &'static str)],
) -> Element {
    rsx! {
        label { class: "choice",
            span { class: "choice-title",
                {icon}
                "{title}"
            }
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

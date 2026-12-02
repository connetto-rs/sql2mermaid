//! The page's work outside the UI: pasted SQL in, Mermaid text and its drawn
//! picture out.

use std::collections::BTreeSet;

use base64::Engine;
use mermaid_builder::prelude::{Diagram, ERDiagram, Theme};
use merman::svg::export::RasterOptions;
use merman::{
    MermaidConfig, OperationControl, PngRequest, RenderOutput, RenderRequest, Renderer,
    SemanticParser, SvgEnvironment, SvgRequest,
};
use merman_export::{NativeFontContext, NativeFontError, NativeFontLimits, bundled_font_data};
use sql_traits::prelude::{ParserDB, Relation};
use sql2mermaid::Settings;
use sqlparser::dialect::{GenericDialect, MySqlDialect, PostgreSqlDialect, SQLiteDialect};

/// Must name the family of `bundled_font_data`, which measures the text.
const FONT_FAMILY: &str = "Cousine";

/// An SQL dialect the pasted text can be read in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialect {
    /// PostgreSQL.
    PostgreSql,
    /// MySQL.
    MySql,
    /// SQLite.
    Sqlite,
    /// The dialect-neutral grammar of `sqlparser`.
    Generic,
}

impl Dialect {
    /// Every dialect, in the order [`DialectChoice::Automatic`] tries them. The
    /// stricter grammars come first, so backquoted names read as MySQL before
    /// SQLite's grammar, which also takes them.
    pub const ALL: [Self; 4] = [Self::PostgreSql, Self::MySql, Self::Sqlite, Self::Generic];

    /// Returns the name the picker shows.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::PostgreSql => "PostgreSQL",
            Self::Sqlite => "SQLite",
            Self::MySql => "MySQL",
            Self::Generic => "Generic",
        }
    }

    /// Parses `sql` as this dialect.
    fn parse(self, sql: &str) -> Result<ParserDB, sql_traits::errors::Error> {
        match self {
            Self::PostgreSql => ParserDB::parse::<PostgreSqlDialect>(sql),
            Self::Sqlite => ParserDB::parse::<SQLiteDialect>(sql),
            Self::MySql => ParserDB::parse::<MySqlDialect>(sql),
            Self::Generic => ParserDB::parse::<GenericDialect>(sql),
        }
    }
}

impl std::fmt::Display for Dialect {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.name())
    }
}

/// Which dialects the pasted text is read in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DialectChoice {
    /// The first of [`Dialect::ALL`] the SQL reads in.
    #[default]
    Automatic,
    /// This dialect alone.
    Only(Dialect),
}

impl DialectChoice {
    /// Reads `sql` in the chosen dialects, returning the database and the
    /// dialect it was read in.
    ///
    /// When no dialect reads it, the error is the first dialect's whose grammar
    /// accepted the syntax, else the first dialect's.
    fn read(self, sql: &str) -> Result<(ParserDB, Dialect), Error> {
        let (first, rest) = match self {
            Self::Automatic => (Dialect::ALL[0], &Dialect::ALL[1..]),
            Self::Only(dialect) => (dialect, &[][..]),
        };
        let syntax = |error: &sql_traits::errors::Error| {
            matches!(error, sql_traits::errors::Error::SqlParserError { .. })
        };
        let mut refusal = match first.parse(sql) {
            Ok(database) => return Ok((database, first)),
            Err(source) => (first, source),
        };
        for &dialect in rest {
            match dialect.parse(sql) {
                Ok(database) => return Ok((database, dialect)),
                Err(source) if syntax(&refusal.1) && !syntax(&source) => {
                    refusal = (dialect, source);
                }
                Err(_) => {}
            }
        }
        let (dialect, source) = refusal;
        Err(Error::Parse { dialect, source })
    }
}

/// Whether the page draws the schema's views and materialized views.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Views {
    /// Views are drawn after the tables.
    #[default]
    Drawn,
    /// Only tables are drawn.
    Hidden,
}

/// Above this many drawn relations, [`Split::Automatic`] splits them into modules.
pub const SPLIT_ABOVE: usize = 25;

/// When the page splits the drawn relations into Leiden modules.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Split {
    /// Split only above [`SPLIT_ABOVE`] drawn relations.
    #[default]
    Automatic,
    /// Never split.
    Off,
    /// Always split, into fewer and larger modules.
    Coarse,
    /// Always split, into more and smaller modules.
    Fine,
}

impl Split {
    /// Returns the Leiden resolution to split `count` drawn relations at, or
    /// `None` when they are drawn whole.
    fn resolution(self, count: usize) -> Option<f64> {
        match self {
            Self::Automatic => (count > SPLIT_ABOVE).then_some(1.0),
            Self::Off => None,
            Self::Coarse => Some(0.5),
            Self::Fine => Some(2.0),
        }
    }
}

/// The part of a split schema the diagram shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Focus {
    /// One entity per module, with the links between modules.
    #[default]
    Overview,
    /// The module at this position, drawn in full.
    Module(usize),
}

/// Everything the page picks about how one paste is drawn.
#[derive(Clone, Copy, Debug, Default)]
pub struct Choices {
    /// The dialects the paste is read in.
    pub dialect: DialectChoice,
    /// The library's diagram settings.
    pub settings: Settings,
    /// Whether views are drawn.
    pub views: Views,
    /// When the drawn relations are split into modules.
    pub split: Split,
    /// The part of a split schema shown.
    pub focus: Focus,
    /// How the diagram is laid out.
    pub layout: LayoutChoice,
}

/// Why the pasted SQL has no picture.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The SQL does not read as `dialect`, the chosen one or, when chosen
    /// automatically, the one that came closest.
    #[error("the SQL does not read as {dialect}: {source}")]
    Parse {
        /// The dialect whose refusal is reported.
        dialect: Dialect,
        /// Why it refused the SQL.
        source: sql_traits::errors::Error,
    },
    /// sql2mermaid cannot build the diagram of the parsed schema.
    #[error("the diagram cannot be built: {0}")]
    Diagram(#[from] sql2mermaid::Error),
    /// The font the diagram is measured with does not load.
    #[error("the diagram font does not load: {0}")]
    Font(#[from] NativeFontError),
    /// merman cannot draw the Mermaid text.
    #[error("the diagram cannot be drawn: {0}")]
    Draw(#[from] merman::RenderError),
    /// merman read the Mermaid text as no diagram at all.
    #[error("the diagram drew nothing")]
    Empty,
}

/// How merman places the boxes of a diagram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// Ranked along the links, by Dagre.
    Layered,
    /// Packed in rows by ELK's box layout, links drawn straight across.
    Grid,
    /// Each connected group drawn as a tree by ELK's mrtree layout, the groups
    /// packed in rows.
    Tree,
}

impl Layout {
    /// Returns the Mermaid name of the layout.
    const fn name(self) -> &'static str {
        match self {
            Self::Layered => "dagre",
            Self::Grid => "elk.box",
            Self::Tree => "elk.mrtree",
        }
    }
}

/// Which layout the page draws with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LayoutChoice {
    /// [`Layout::Grid`] for a diagram without links, which Dagre would stack
    /// in one column, else [`Layout::Layered`].
    #[default]
    Automatic,
    /// This layout whatever the diagram.
    Only(Layout),
}

impl LayoutChoice {
    /// Returns the layout `diagram` is drawn with.
    fn resolve(self, diagram: &ERDiagram) -> Layout {
        match self {
            Self::Automatic if diagram.edges().next().is_none() => Layout::Grid,
            Self::Automatic => Layout::Layered,
            Self::Only(layout) => layout,
        }
    }
}

/// The diagram of one paste.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawing {
    /// The dialect the paste was read in.
    pub dialect: Dialect,
    /// Every parsed relation the page may draw, by its diagram label: the
    /// tables in the order sql-traits lists them, then the views when drawn.
    pub relations: Vec<String>,
    /// The names of the modules the drawn relations were split into, largest
    /// first, or none when they are drawn whole.
    pub modules: Vec<String>,
    /// The Mermaid text of the diagram.
    pub mermaid: String,
    /// How the diagram is laid out.
    pub layout: Layout,
    /// The colour the diagram is drawn on, dark for the dark themes.
    pub ground: &'static str,
    /// The diagram drawn as SVG, its text set in the font served by [`font_faces`].
    pub svg: String,
}

/// Draws Mermaid text as SVG, measuring its text with the font the page serves.
pub struct Painter {
    /// Carries the loaded font, so each drawing reuses it.
    environment: SvgEnvironment,
}

impl Painter {
    /// Loads the font the diagram text is measured with.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Font`] when the bundled font does not load.
    pub fn new() -> Result<Self, Error> {
        let fonts = NativeFontContext::from_font_bytes(
            bundled_font_data(),
            NativeFontLimits::default(),
            &OperationControl::new(),
        )?;
        Ok(Self { environment: SvgEnvironment::deterministic().with_native_font_context(fonts)? })
    }

    /// Draws `mermaid` as SVG, laid out as `layout`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Draw`] when merman rejects the text and [`Error::Empty`]
    /// when it reads no diagram in it.
    pub fn paint(&self, mermaid: &str, layout: Layout) -> Result<String, Error> {
        match renderer(layout).render(RenderRequest::svg(
            mermaid,
            OperationControl::new(),
            self.svg_request(),
        ))? {
            RenderOutput::Svg(Some(svg)) => Ok(svg.svg().to_owned()),
            _ => Err(Error::Empty),
        }
    }

    /// Draws `mermaid`, laid out as `layout`, as a PNG at twice its SVG size on
    /// `matte`, its text set in the font the SVG is measured with.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Draw`] when merman rejects the text or cannot rasterize
    /// it and [`Error::Empty`] when it reads no diagram in it.
    pub fn png(&self, mermaid: &str, layout: Layout, matte: &str) -> Result<Vec<u8>, Error> {
        let request = PngRequest {
            svg: self.svg_request(),
            options: RasterOptions::default().with_scale(2.0).with_matte(matte),
        };
        match renderer(layout).render(RenderRequest::png(
            mermaid,
            OperationControl::new(),
            request,
        ))? {
            RenderOutput::Png(Some(png)) => Ok(png.into_bytes()),
            _ => Err(Error::Empty),
        }
    }

    /// Returns the SVG request carrying the loaded font.
    fn svg_request(&self) -> SvgRequest {
        SvgRequest { environment: self.environment.clone(), ..SvgRequest::default() }
    }
}

/// Returns a renderer whose site configuration sets the font [`Painter`]
/// measures with and `layout`, which the diagram's front matter may override
/// as it would in Mermaid.
fn renderer(layout: Layout) -> Renderer {
    let site = MermaidConfig::from_value(serde_json::json!({
        "fontFamily": FONT_FAMILY,
        "layout": layout.name(),
    }));
    Renderer::new().with_semantic_parser(SemanticParser::new().with_site_config(site))
}

/// Parses `sql` and draws the relations `choices` let through whose labels
/// `hidden` does not hold, whole or as the chosen part of their modules.
///
/// # Errors
///
/// Returns [`Error`] when the SQL does not parse or its diagram cannot be built
/// or drawn.
pub fn draw(
    sql: &str,
    choices: Choices,
    hidden: &BTreeSet<String>,
    painter: &Painter,
) -> Result<Drawing, Error> {
    let (database, dialect) = choices.dialect.read(sql)?;
    let shown: Vec<(Relation<'_, ParserDB>, String)> = sql2mermaid::relations(&database)
        .filter(|relation| choices.views == Views::Drawn || matches!(relation, Relation::Table(_)))
        .filter_map(|relation| sql2mermaid::label(&relation).map(|label| (relation, label)))
        .collect();
    let drawn: Vec<Relation<'_, ParserDB>> = shown
        .iter()
        .filter(|(_, label)| !hidden.contains(label))
        .map(|(relation, _)| *relation)
        .collect();
    let mut modules = Vec::new();
    let diagram = match choices.split.resolution(drawn.len()) {
        Some(resolution) => {
            let split = sql2mermaid::modules(&database, drawn.iter().copied(), resolution)?;
            if split.as_slice().len() > 1 {
                modules = split.as_slice().iter().map(|module| module.name().to_owned()).collect();
                match choices.focus {
                    Focus::Module(index) if index < split.as_slice().len() => sql2mermaid::diagram(
                        &database,
                        split.as_slice()[index].relations().iter().copied(),
                        choices.settings,
                    )?,
                    Focus::Overview | Focus::Module(_) => split.overview(choices.settings)?,
                }
            } else {
                sql2mermaid::diagram(&database, drawn, choices.settings)?
            }
        }
        None => sql2mermaid::diagram(&database, drawn, choices.settings)?,
    };
    let layout = choices.layout.resolve(&diagram);
    let mermaid = diagram.to_string();
    let svg = painter.paint(&mermaid, layout)?;
    Ok(Drawing {
        dialect,
        relations: shown.into_iter().map(|(_, label)| label).collect(),
        modules,
        mermaid,
        layout,
        ground: ground(choices.settings.theme()),
        svg,
    })
}

/// Returns the colour a diagram in `theme` is drawn on.
const fn ground(theme: Option<Theme>) -> &'static str {
    match theme {
        Some(Theme::Dark | Theme::NeoDark | Theme::ReduxDark) => "#333333",
        _ => "#ffffff",
    }
}

/// Returns the `@font-face` rules serving the bytes [`Painter`] measures with,
/// so the browser draws the text in the font it was measured in.
#[must_use]
pub fn font_faces() -> String {
    let mut faces = String::new();
    for (bytes, (weight, style)) in
        bundled_font_data().zip([("normal", "normal"), ("bold", "normal"), ("normal", "italic")])
    {
        faces.push_str("@font-face{font-family:\"");
        faces.push_str(FONT_FAMILY);
        faces.push_str("\";font-weight:");
        faces.push_str(weight);
        faces.push_str(";font-style:");
        faces.push_str(style);
        faces.push_str(";src:url(data:font/ttf;base64,");
        base64::engine::general_purpose::STANDARD.encode_string(bytes, &mut faces);
        faces.push_str(")}");
    }
    faces
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use mermaid_builder::prelude::{Look, Theme};
    use sql2mermaid::SettingsBuilder;

    use super::{
        Choices, Dialect, DialectChoice, Drawing, Error, Focus, Layout, LayoutChoice, Painter,
        Split, Views, draw, font_faces,
    };

    const BLOG: &str = "CREATE TABLE users (id INT PRIMARY KEY, email TEXT NOT NULL UNIQUE);
        CREATE TABLE posts (id INT PRIMARY KEY, author_id INT NOT NULL REFERENCES users, title TEXT);
        CREATE TABLE likes (post_id INT REFERENCES posts, user_id INT REFERENCES users,
                            PRIMARY KEY (post_id, user_id));";

    const VIEWS: &str = "CREATE TABLE users (id INT PRIMARY KEY, email TEXT NOT NULL);
        CREATE VIEW contacts AS SELECT email FROM users;
        CREATE MATERIALIZED VIEW user_count AS SELECT count(*) AS n FROM users;";

    /// SQLite reads `IS` between two expressions as null-safe equality, which
    /// PostgreSQL and MySQL refuse.
    const SQLITE_TRIGGER: &str = "CREATE TABLE accounts (id INTEGER PRIMARY KEY, balance INTEGER);
        CREATE TABLE audit (account_id INTEGER REFERENCES accounts (id), balance INTEGER);
        CREATE TRIGGER audit_balance AFTER UPDATE ON accounts
        WHEN NOT (new.balance IS old.balance)
        BEGIN INSERT INTO audit VALUES (new.id, new.balance); END;";

    /// Draws `sql` read only as `dialect`, with the default settings, `views`
    /// and the labels in `hidden` left out.
    fn drawn(sql: &str, dialect: Dialect, views: Views, hidden: &[&str]) -> Result<Drawing, Error> {
        chosen(
            sql,
            Choices { dialect: DialectChoice::Only(dialect), views, ..Choices::default() },
            hidden,
        )
    }

    /// Draws `sql` as `choices` pick, the labels in `hidden` left out.
    fn chosen(sql: &str, choices: Choices, hidden: &[&str]) -> Result<Drawing, Error> {
        let Ok(painter) = Painter::new() else { panic!("the bundled font does not load") };
        let hidden: BTreeSet<String> = hidden.iter().map(|label| (*label).to_owned()).collect();
        draw(sql, choices, &hidden, &painter)
    }

    /// Two stars of `leaves` tables around `hub_a` and `hub_b`, joined by one foreign key.
    fn two_stars(leaves: usize) -> String {
        let hubs = "CREATE TABLE hub_a (id INT PRIMARY KEY);
             CREATE TABLE hub_b (id INT PRIMARY KEY, a_id INT REFERENCES hub_a);"
            .to_owned();
        (0..leaves).fold(hubs, |sql, leaf| {
            sql + &format!(
                "CREATE TABLE a_{leaf} (id INT PRIMARY KEY, hub_id INT REFERENCES hub_a);
                 CREATE TABLE b_{leaf} (id INT PRIMARY KEY, hub_id INT REFERENCES hub_b);"
            )
        })
    }

    #[test]
    fn a_small_schema_is_drawn_whole() {
        let drawing = chosen(&two_stars(3), Choices::default(), &[]);
        let Ok(drawing) = drawing else { panic!("{drawing:?}") };
        assert!(drawing.modules.is_empty(), "{:?}", drawing.modules);
    }

    #[test]
    fn a_large_schema_opens_on_the_overview_of_its_modules() {
        let drawing = chosen(&two_stars(12), Choices::default(), &[]);
        let Ok(drawing) = drawing else { panic!("{drawing:?}") };
        assert_eq!(drawing.modules, ["hub_a", "hub_b"]);
        assert!(drawing.mermaid.contains("\"1 link\""), "{}", drawing.mermaid);
        assert!(drawing.mermaid.contains("table a_0"), "{}", drawing.mermaid);
    }

    /// Returns the width and height of the `viewBox` of `svg`.
    fn extent(svg: &str) -> (f64, f64) {
        let view_box = svg.split("viewBox=\"").nth(1).and_then(|rest| rest.split('"').next());
        let numbers: Vec<f64> = view_box
            .into_iter()
            .flat_map(str::split_whitespace)
            .filter_map(|number| number.parse().ok())
            .collect();
        let [_, _, width, height] = numbers[..] else { panic!("no viewBox in {svg}") };
        (width, height)
    }

    #[test]
    fn a_drawing_without_links_is_packed_in_a_grid() {
        let loners = (0..30).fold(String::new(), |sql, loner| {
            sql + &format!("CREATE TABLE loner_{loner} (id INT PRIMARY KEY, name TEXT);")
        });
        let drawing = chosen(&loners, Choices::default(), &[]);
        let Ok(drawing) = drawing else { panic!("{drawing:?}") };
        assert!(drawing.modules.is_empty(), "{:?}", drawing.modules);
        assert_eq!(drawing.layout, Layout::Grid);
        let (width, height) = extent(&drawing.svg);
        assert!(height < 3.0 * width, "{width} wide and {height} tall");
    }

    #[test]
    fn a_drawing_with_links_is_layered() {
        let drawing = chosen(BLOG, Choices::default(), &[]);
        let Ok(drawing) = drawing else { panic!("{drawing:?}") };
        assert_eq!(drawing.layout, Layout::Layered);
    }

    #[test]
    fn a_chosen_layout_is_drawn_whatever_the_links() {
        for layout in [Layout::Grid, Layout::Tree, Layout::Layered] {
            let choices = Choices { layout: LayoutChoice::Only(layout), ..Choices::default() };
            let drawing = chosen(BLOG, choices, &[]);
            let Ok(drawing) = drawing else { panic!("{layout:?}: {drawing:?}") };
            assert_eq!(drawing.layout, layout);
            assert!(drawing.svg.contains("likes"), "{layout:?}");
        }
    }

    #[test]
    fn a_dark_theme_is_written_and_drawn_on_a_dark_ground() {
        let settings = SettingsBuilder::default().theme(Theme::Dark).look(Look::HandDrawn).build();
        let drawing = chosen(BLOG, Choices { settings, ..Choices::default() }, &[]);
        let Ok(drawing) = drawing else { panic!("{drawing:?}") };
        assert!(
            drawing.mermaid.starts_with("---\nconfig:\n  theme: dark\n  look: handDrawn\n---\n"),
            "{}",
            drawing.mermaid
        );
        assert_eq!(drawing.ground, "#333333");
        let light = chosen(BLOG, Choices::default(), &[]);
        let Ok(light) = light else { panic!("{light:?}") };
        assert_eq!(light.ground, "#ffffff");
    }

    #[test]
    fn a_large_schema_with_loners_pools_them_into_a_packed_last_module() {
        let loners = (0..3).fold(two_stars(12), |sql, loner| {
            sql + &format!("CREATE TABLE loner_{loner} (id INT PRIMARY KEY);")
        });
        let drawing = chosen(&loners, Choices::default(), &[]);
        let Ok(drawing) = drawing else { panic!("{drawing:?}") };
        assert_eq!(drawing.modules, ["hub_a", "hub_b", "Unlinked"]);
        assert_eq!(drawing.layout, Layout::Layered);
        let choices = Choices { focus: Focus::Module(2), ..Choices::default() };
        let drawing = chosen(&loners, choices, &[]);
        let Ok(drawing) = drawing else { panic!("{drawing:?}") };
        assert_eq!(drawing.layout, Layout::Grid);
        assert!(drawing.mermaid.contains("loner_0"), "{}", drawing.mermaid);
    }

    #[test]
    fn a_focused_module_is_drawn_in_full_with_stubs_for_outside_links() {
        let choices = Choices { focus: Focus::Module(1), ..Choices::default() };
        let drawing = chosen(&two_stars(12), choices, &[]);
        let Ok(drawing) = drawing else { panic!("{drawing:?}") };
        assert!(drawing.mermaid.contains("int hub_id FK"), "{}", drawing.mermaid);
        assert!(drawing.mermaid.contains("v0[\"b_0\"]"), "{}", drawing.mermaid);
        assert!(
            drawing.mermaid.contains("[\"hub_a\"]\n"),
            "hub_a is not a stub: {}",
            drawing.mermaid
        );
        assert!(!drawing.mermaid.contains("a_0"), "{}", drawing.mermaid);
    }

    #[test]
    fn a_drawing_downloads_as_a_png() {
        let Ok(painter) = Painter::new() else { panic!("the bundled font does not load") };
        let drawing = chosen(BLOG, Choices::default(), &[]);
        let Ok(drawing) = drawing else { panic!("{drawing:?}") };
        let png = painter.png(&drawing.mermaid, drawing.layout, "white");
        let Ok(png) = png else { panic!("{png:?}") };
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"), "{:?}", &png[..png.len().min(8)]);
        let dimension = |at: usize| {
            png.get(at..at + 4)
                .map(|bytes| bytes.iter().fold(0_u32, |value, &byte| value << 8 | u32::from(byte)))
        };
        assert!(dimension(16).is_some_and(|width| width > 0), "width");
        assert!(dimension(20).is_some_and(|height| height > 0), "height");
    }

    #[test]
    fn splitting_off_draws_a_large_schema_whole() {
        let choices = Choices { split: Split::Off, ..Choices::default() };
        let drawing = chosen(&two_stars(12), choices, &[]);
        let Ok(drawing) = drawing else { panic!("{drawing:?}") };
        assert!(drawing.modules.is_empty(), "{:?}", drawing.modules);
        assert!(drawing.mermaid.contains("a_0") && drawing.mermaid.contains("b_0"));
    }

    #[test]
    fn every_table_is_drawn_in_the_served_font() {
        let drawing = drawn(BLOG, Dialect::PostgreSql, Views::Drawn, &[]);
        let Ok(drawing) = drawing else { panic!("{drawing:?}") };
        assert_eq!(drawing.relations, ["likes", "posts", "users"]);
        for name in ["users", "posts", "likes", "author_id", "email"] {
            assert!(drawing.mermaid.contains(name), "{name} missing from {}", drawing.mermaid);
            assert!(drawing.svg.contains(name), "{name} missing from the SVG");
        }
        assert!(drawing.svg.contains("Cousine"));
    }

    #[test]
    fn a_hidden_table_leaves_the_list_but_not_the_checkboxes() {
        let drawing = drawn(BLOG, Dialect::PostgreSql, Views::Drawn, &["likes"]);
        let Ok(drawing) = drawing else { panic!("{drawing:?}") };
        assert_eq!(drawing.relations, ["likes", "posts", "users"]);
        assert!(!drawing.mermaid.contains("likes"), "{}", drawing.mermaid);
    }

    #[test]
    fn a_hidden_referenced_table_is_drawn_without_its_columns() {
        let drawing = drawn(BLOG, Dialect::PostgreSql, Views::Drawn, &["users"]);
        let Ok(drawing) = drawing else { panic!("{drawing:?}") };
        assert!(drawing.mermaid.contains("users"), "{}", drawing.mermaid);
        assert!(!drawing.mermaid.contains("email"), "{}", drawing.mermaid);
    }

    #[test]
    fn views_follow_the_tables_and_are_drawn_dashed() {
        let drawing = drawn(VIEWS, Dialect::PostgreSql, Views::Drawn, &[]);
        let Ok(drawing) = drawing else { panic!("{drawing:?}") };
        assert_eq!(
            drawing.relations,
            ["users", "contacts (view)", "user_count (materialized view)"]
        );
        assert!(drawing.svg.contains("contacts (view)"), "the view is missing from the SVG");
        assert!(drawing.svg.contains("stroke-dasharray"), "the view border is not dashed");
    }

    #[test]
    fn hidden_views_leave_the_diagram_and_the_checkboxes() {
        let drawing = drawn(VIEWS, Dialect::PostgreSql, Views::Hidden, &[]);
        let Ok(drawing) = drawing else { panic!("{drawing:?}") };
        assert_eq!(drawing.relations, ["users"]);
        assert!(!drawing.mermaid.contains("view"), "{}", drawing.mermaid);
    }

    #[test]
    fn the_dialect_decides_what_parses() {
        let sql = "CREATE TABLE `accounts` (id INT PRIMARY KEY);";
        let mysql = drawn(sql, Dialect::MySql, Views::Drawn, &[]);
        let Ok(mysql) = mysql else { panic!("{mysql:?}") };
        assert_eq!(mysql.relations, ["accounts"]);
        assert_eq!(mysql.dialect, Dialect::MySql);
        let postgres = drawn(sql, Dialect::PostgreSql, Views::Drawn, &[]);
        assert!(
            matches!(postgres, Err(Error::Parse { dialect: Dialect::PostgreSql, .. })),
            "{postgres:?}"
        );
    }

    #[test]
    fn an_automatic_paste_is_read_in_the_first_dialect_it_parses_in() {
        let refused = drawn(SQLITE_TRIGGER, Dialect::PostgreSql, Views::Drawn, &[]);
        assert!(matches!(refused, Err(Error::Parse { .. })), "{refused:?}");
        let drawing = chosen(SQLITE_TRIGGER, Choices::default(), &[]);
        let Ok(drawing) = drawing else { panic!("{drawing:?}") };
        assert_eq!(drawing.dialect, Dialect::Sqlite);
        assert_eq!(drawing.relations, ["accounts", "audit"]);
    }

    #[test]
    fn an_automatic_paste_reads_postgresql_first() {
        let drawing = chosen(BLOG, Choices::default(), &[]);
        let Ok(drawing) = drawing else { panic!("{drawing:?}") };
        assert_eq!(drawing.dialect, Dialect::PostgreSql);
    }

    #[test]
    fn an_unparsable_automatic_paste_reports_the_first_dialect() {
        let drawing = chosen("CREATE TABLE (", Choices::default(), &[]);
        assert!(
            matches!(drawing, Err(Error::Parse { dialect: Dialect::PostgreSql, .. })),
            "{drawing:?}"
        );
    }

    #[test]
    fn an_automatic_paste_reports_the_dialect_that_read_its_syntax() {
        let sql = "CREATE TABLE accounts (id INTEGER PRIMARY KEY);
            CREATE TABLE accounts (id INTEGER PRIMARY KEY);
            CREATE TRIGGER audit_balance AFTER UPDATE ON accounts
            WHEN NOT (new.id IS old.id)
            BEGIN SELECT 1; END;";
        let drawing = chosen(sql, Choices::default(), &[]);
        match drawing {
            Err(Error::Parse { dialect, source }) => {
                assert_ne!(dialect, Dialect::PostgreSql, "{source}");
                assert!(
                    !matches!(source, sql_traits::errors::Error::SqlParserError { .. }),
                    "{source}"
                );
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn broken_sql_is_a_parse_error() {
        let drawing = drawn("CREATE TABLE (", Dialect::PostgreSql, Views::Drawn, &[]);
        assert!(matches!(drawing, Err(Error::Parse { .. })), "{drawing:?}");
    }

    #[test]
    fn markup_in_a_table_name_never_reaches_the_svg_as_markup() {
        let sql = r#"CREATE TABLE "<img src=x onerror=alert(1)>" (id INT PRIMARY KEY);"#;
        match drawn(sql, Dialect::PostgreSql, Views::Drawn, &[]) {
            Ok(drawing) => assert!(!drawing.svg.contains("<img"), "{}", drawing.svg),
            Err(error) => assert!(matches!(error, Error::Diagram(_)), "{error:?}"),
        }
    }
    #[test]
    fn the_page_serves_every_measured_face() {
        let faces = font_faces();
        assert_eq!(faces.matches("@font-face").count(), 3);
        assert!(faces.contains("font-weight:bold"));
        assert!(faces.contains("font-style:italic"));
    }
}

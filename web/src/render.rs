//! The page's work outside the UI: pasted SQL in, Mermaid text and its drawn
//! picture out.

use std::collections::BTreeSet;

use base64::Engine;
use merman::{OperationControl, RenderOutput, RenderRequest, Renderer, SvgEnvironment, SvgRequest};
use merman_export::{NativeFontContext, NativeFontError, NativeFontLimits, bundled_font_data};
use sql_traits::prelude::{ParserDB, Relation};
use sql2mermaid::Settings;
use sqlparser::dialect::{GenericDialect, MySqlDialect, PostgreSqlDialect, SQLiteDialect};

/// Must name the family of `bundled_font_data`, which measures the text.
const FONT_FAMILY: &str = "Cousine";

/// The SQL dialect the pasted text is parsed in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dialect {
    /// PostgreSQL.
    #[default]
    PostgreSql,
    /// SQLite.
    Sqlite,
    /// MySQL.
    MySql,
    /// The dialect-neutral grammar of `sqlparser`.
    Generic,
}

impl Dialect {
    /// Every dialect, in the order the picker lists them.
    pub const ALL: [Self; 4] = [Self::PostgreSql, Self::Sqlite, Self::MySql, Self::Generic];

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

/// Whether the page draws the schema's views and materialized views.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Views {
    /// Views are drawn after the tables.
    #[default]
    Drawn,
    /// Only tables are drawn.
    Hidden,
}

/// Why the pasted SQL has no picture.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The SQL does not parse in the chosen dialect.
    #[error("the SQL does not parse: {0}")]
    Parse(#[from] sql_traits::errors::Error),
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

/// The diagram of one paste.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawing {
    /// Every parsed relation the page may draw, by its diagram label: the
    /// tables in the order sql-traits lists them, then the views when drawn.
    pub relations: Vec<String>,
    /// The Mermaid text of the diagram.
    pub mermaid: String,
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

    /// Draws `mermaid` as SVG.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Draw`] when merman rejects the text and [`Error::Empty`]
    /// when it reads no diagram in it.
    pub fn paint(&self, mermaid: &str) -> Result<String, Error> {
        let source = format!("%%{{init: {{\"fontFamily\": \"{FONT_FAMILY}\"}}}}%%\n{mermaid}");
        let request = SvgRequest { environment: self.environment.clone(), ..SvgRequest::default() };
        match Renderer::new().render(RenderRequest::svg(
            &source,
            OperationControl::new(),
            request,
        ))? {
            RenderOutput::Svg(Some(svg)) => Ok(svg.svg().to_owned()),
            _ => Err(Error::Empty),
        }
    }
}

/// Parses `sql` as `dialect` and draws the relations `views` lets through
/// whose labels `hidden` does not hold, as `settings` choose.
///
/// # Errors
///
/// Returns [`Error`] when the SQL does not parse or its diagram cannot be built
/// or drawn.
pub fn draw(
    sql: &str,
    dialect: Dialect,
    settings: Settings,
    views: Views,
    hidden: &BTreeSet<String>,
    painter: &Painter,
) -> Result<Drawing, Error> {
    let database = dialect.parse(sql)?;
    let shown: Vec<(Relation<'_, ParserDB>, String)> = sql2mermaid::relations(&database)
        .filter(|relation| views == Views::Drawn || matches!(relation, Relation::Table(_)))
        .filter_map(|relation| sql2mermaid::label(&relation).map(|label| (relation, label)))
        .collect();
    let drawn =
        shown.iter().filter(|(_, label)| !hidden.contains(label)).map(|(relation, _)| *relation);
    let mermaid = sql2mermaid::diagram(&database, drawn, settings)?.to_string();
    let svg = painter.paint(&mermaid)?;
    Ok(Drawing { relations: shown.into_iter().map(|(_, label)| label).collect(), mermaid, svg })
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

    use sql2mermaid::Settings;

    use super::{Dialect, Drawing, Error, Painter, Views, draw, font_faces};

    const BLOG: &str = "CREATE TABLE users (id INT PRIMARY KEY, email TEXT NOT NULL UNIQUE);
        CREATE TABLE posts (id INT PRIMARY KEY, author_id INT NOT NULL REFERENCES users, title TEXT);
        CREATE TABLE likes (post_id INT REFERENCES posts, user_id INT REFERENCES users,
                            PRIMARY KEY (post_id, user_id));";

    const VIEWS: &str = "CREATE TABLE users (id INT PRIMARY KEY, email TEXT NOT NULL);
        CREATE VIEW contacts AS SELECT email FROM users;
        CREATE MATERIALIZED VIEW user_count AS SELECT count(*) AS n FROM users;";

    /// Draws `sql` with the default settings, `views` and the labels in `hidden` left out.
    fn drawn(sql: &str, dialect: Dialect, views: Views, hidden: &[&str]) -> Result<Drawing, Error> {
        let Ok(painter) = Painter::new() else { panic!("the bundled font does not load") };
        let hidden: BTreeSet<String> = hidden.iter().map(|label| (*label).to_owned()).collect();
        draw(sql, dialect, Settings::default(), views, &hidden, &painter)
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
        let postgres = drawn(sql, Dialect::PostgreSql, Views::Drawn, &[]);
        assert!(matches!(postgres, Err(Error::Parse(_))), "{postgres:?}");
    }

    #[test]
    fn broken_sql_is_a_parse_error() {
        let drawing = drawn("CREATE TABLE (", Dialect::PostgreSql, Views::Drawn, &[]);
        assert!(matches!(drawing, Err(Error::Parse(_))), "{drawing:?}");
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

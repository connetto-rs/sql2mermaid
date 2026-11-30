//! The page's work outside the UI: pasted SQL in, Mermaid text and its drawn
//! picture out.

use std::collections::BTreeSet;

use base64::Engine;
use merman::{OperationControl, RenderOutput, RenderRequest, Renderer, SvgEnvironment, SvgRequest};
use merman_export::{NativeFontContext, NativeFontError, NativeFontLimits, bundled_font_data};
use sql_traits::prelude::{DatabaseLike, ParserDB, TableLike};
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
    /// Every parsed table by its diagram label, in the order sql-traits lists them, drawn or not.
    pub tables: Vec<String>,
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

/// Parses `sql` as `dialect` and draws the tables whose labels `hidden` does
/// not hold, as `settings` choose.
///
/// # Errors
///
/// Returns [`Error`] when the SQL does not parse or its diagram cannot be built
/// or drawn.
pub fn draw(
    sql: &str,
    dialect: Dialect,
    settings: Settings,
    hidden: &BTreeSet<String>,
    painter: &Painter,
) -> Result<Drawing, Error> {
    let database = dialect.parse(sql)?;
    let tables: Vec<String> = database.tables().map(label).collect();
    let drawn = database.tables().filter(|table| !hidden.contains(&label(*table)));
    let mermaid = sql2mermaid::diagram(&database, drawn, settings)?.to_string();
    let svg = painter.paint(&mermaid)?;
    Ok(Drawing { tables, mermaid, svg })
}

/// Returns the label sql2mermaid titles `table` with.
fn label<Table: TableLike>(table: &Table) -> String {
    table.stored_table_schema().map_or_else(
        || table.stored_table_name().into_owned(),
        |schema| format!("{schema}.{}", table.stored_table_name()),
    )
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

    use super::{Dialect, Error, Painter, draw, font_faces};

    const BLOG: &str = "CREATE TABLE users (id INT PRIMARY KEY, email TEXT NOT NULL UNIQUE);
        CREATE TABLE posts (id INT PRIMARY KEY, author_id INT NOT NULL REFERENCES users, title TEXT);
        CREATE TABLE likes (post_id INT REFERENCES posts, user_id INT REFERENCES users,
                            PRIMARY KEY (post_id, user_id));";

    fn painter() -> Painter {
        match Painter::new() {
            Ok(painter) => painter,
            Err(error) => panic!("the bundled font does not load: {error}"),
        }
    }

    fn hidden(labels: &[&str]) -> BTreeSet<String> {
        labels.iter().map(|label| (*label).to_owned()).collect()
    }

    #[test]
    fn every_table_is_drawn_in_the_served_font() {
        let drawing =
            draw(BLOG, Dialect::PostgreSql, Settings::default(), &hidden(&[]), &painter());
        let Ok(drawing) = drawing else { panic!("{drawing:?}") };
        assert_eq!(drawing.tables, ["likes", "posts", "users"]);
        for name in ["users", "posts", "likes", "author_id", "email"] {
            assert!(drawing.mermaid.contains(name), "{name} missing from {}", drawing.mermaid);
            assert!(drawing.svg.contains(name), "{name} missing from the SVG");
        }
        assert!(drawing.svg.contains("Cousine"));
    }

    #[test]
    fn a_hidden_table_leaves_the_list_but_not_the_checkboxes() {
        let drawing =
            draw(BLOG, Dialect::PostgreSql, Settings::default(), &hidden(&["likes"]), &painter());
        let Ok(drawing) = drawing else { panic!("{drawing:?}") };
        assert_eq!(drawing.tables, ["likes", "posts", "users"]);
        assert!(!drawing.mermaid.contains("likes"), "{}", drawing.mermaid);
    }

    #[test]
    fn a_hidden_referenced_table_is_drawn_without_its_columns() {
        let drawing =
            draw(BLOG, Dialect::PostgreSql, Settings::default(), &hidden(&["users"]), &painter());
        let Ok(drawing) = drawing else { panic!("{drawing:?}") };
        assert!(drawing.mermaid.contains("users"), "{}", drawing.mermaid);
        assert!(!drawing.mermaid.contains("email"), "{}", drawing.mermaid);
    }

    #[test]
    fn the_dialect_decides_what_parses() {
        let sql = "CREATE TABLE `accounts` (id INT PRIMARY KEY);";
        let painter = painter();
        let mysql = draw(sql, Dialect::MySql, Settings::default(), &hidden(&[]), &painter);
        let Ok(mysql) = mysql else { panic!("{mysql:?}") };
        assert_eq!(mysql.tables, ["accounts"]);
        let postgres = draw(sql, Dialect::PostgreSql, Settings::default(), &hidden(&[]), &painter);
        assert!(matches!(postgres, Err(Error::Parse(_))), "{postgres:?}");
    }

    #[test]
    fn broken_sql_is_a_parse_error() {
        let drawing = draw(
            "CREATE TABLE (",
            Dialect::PostgreSql,
            Settings::default(),
            &hidden(&[]),
            &painter(),
        );
        assert!(matches!(drawing, Err(Error::Parse(_))), "{drawing:?}");
    }

    #[test]
    fn markup_in_a_table_name_never_reaches_the_svg_as_markup() {
        let sql = r#"CREATE TABLE "<img src=x onerror=alert(1)>" (id INT PRIMARY KEY);"#;
        match draw(sql, Dialect::PostgreSql, Settings::default(), &hidden(&[]), &painter()) {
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

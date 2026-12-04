//! Exact diagram contracts for views and materialized views.

use sql_traits::{
    errors::LookupError,
    prelude::{DatabaseLike, ParserDB, Relation, TargetName},
};
use sql2mermaid::{Columns, Labels, OutsideReferences, Settings, SettingsBuilder};
use sqlparser::dialect::PostgreSqlDialect;

#[derive(Debug, thiserror::Error)]
enum TestError {
    #[error(transparent)]
    Parse(#[from] sql_traits::errors::Error),
    #[error(transparent)]
    Lookup(#[from] LookupError),
    #[error("view {0} is not in the schema")]
    MissingView(String),
    #[error(transparent)]
    Diagram(#[from] sql2mermaid::Error),
}

const HEADER: &str = "erDiagram\n  direction LR\n";
const VIEW_CLASS: &str = "  classDef view stroke-dasharray: 5 5\n";
const MATERIALIZED_CLASS: &str =
    "  classDef materialized_view stroke-dasharray: 2 2,stroke-width: 2px\n";

const BLOG: &str = "CREATE TABLE users (id INT PRIMARY KEY, email TEXT NOT NULL);
    CREATE TABLE posts (id INT PRIMARY KEY, author_id INT NOT NULL REFERENCES users, title TEXT);
    CREATE VIEW authors AS
        SELECT u.id, u.email, count(p.id) AS posts, CAST(u.id AS BIGINT) AS big
        FROM users u JOIN posts p ON p.author_id = u.id GROUP BY u.id, u.email;
    CREATE VIEW prolific AS SELECT a.email, a.posts FROM authors a WHERE a.posts > 10;
    CREATE MATERIALIZED VIEW post_counts AS SELECT count(*) AS n FROM posts;";

/// Draws every relation of `schema`: tables, then views, then materialized views.
fn render(schema: &str, settings: Settings) -> Result<String, TestError> {
    let database = ParserDB::parse::<PostgreSqlDialect>(schema)?;
    Ok(sql2mermaid::diagram(&database, sql2mermaid::relations(&database), settings, &[])?
        .to_string())
}

/// Draws the views of `schema` named in `selection`, in that order.
fn render_views(schema: &str, selection: &[&str], settings: Settings) -> Result<String, TestError> {
    let database = ParserDB::parse::<PostgreSqlDialect>(schema)?;
    let views = selection
        .iter()
        .map(|name| {
            database
                .view_by_target(TargetName::new(name, false), database.identifier_case())?
                .map(Relation::View)
                .ok_or_else(|| TestError::MissingView((*name).to_owned()))
        })
        .collect::<Result<Vec<_>, TestError>>()?;
    Ok(sql2mermaid::diagram(&database, views, settings, &[])?.to_string())
}

#[test]
fn views_follow_the_tables_with_their_outputs_and_the_relations_they_read() -> Result<(), TestError>
{
    assert_eq!(
        render(BLOG, Settings::default())?,
        format!(
            "{HEADER}{VIEW_CLASS}{MATERIALIZED_CLASS}  v0[\"posts\"] {{\n      int id PK\n      int author_id FK\n      text title\n  }}\n  v1[\"users\"] {{\n      int id PK\n      text email\n  }}\n  v2[\"authors (view)\"] {{\n      int id\n      text email\n      computed posts\n      bigint big\n  }}\n  class v2 view\n  v3[\"prolific (view)\"] {{\n      text email\n      computed posts\n  }}\n  class v3 view\n  v4[\"post_counts (materialized view)\"] {{\n      computed n\n  }}\n  class v4 materialized_view\n  v0 }}o..|| v1 : \"author_id\"\n  v2 }}o..o{{ v1 : \"reads\"\n  v2 }}o..o{{ v0 : \"reads\"\n  v3 }}o..o{{ v2 : \"reads\"\n  v4 }}o..o{{ v0 : \"reads\"\n"
        )
    );
    Ok(())
}

#[test]
fn a_view_read_outside_the_selection_is_a_stub() -> Result<(), TestError> {
    assert_eq!(
        render_views(BLOG, &["prolific"], Settings::default())?,
        format!(
            "{HEADER}{VIEW_CLASS}  v0[\"prolific (view)\"] {{\n      text email\n      computed posts\n  }}\n  class v0 view\n  v1[\"authors (view)\"]\n  class v1 view\n  v0 }}o..o{{ v1 : \"reads\"\n"
        )
    );
    Ok(())
}

#[test]
fn a_hidden_outside_view_takes_its_edge_along() -> Result<(), TestError> {
    let settings = SettingsBuilder::default().outside(OutsideReferences::Hidden).build();
    assert_eq!(
        render_views(BLOG, &["prolific"], settings)?,
        format!(
            "{HEADER}{VIEW_CLASS}  v0[\"prolific (view)\"] {{\n      text email\n      computed posts\n  }}\n  class v0 view\n"
        )
    );
    Ok(())
}

#[test]
fn hidden_labels_hide_reads_too() -> Result<(), TestError> {
    let settings = SettingsBuilder::default().labels(Labels::Hidden).build();
    assert_eq!(
        render_views(BLOG, &["prolific", "authors"], settings)?,
        format!(
            "{HEADER}{VIEW_CLASS}  v0[\"prolific (view)\"] {{\n      text email\n      computed posts\n  }}\n  class v0 view\n  v1[\"authors (view)\"] {{\n      int id\n      text email\n      computed posts\n      bigint big\n  }}\n  class v1 view\n  v2[\"users\"]\n  v3[\"posts\"]\n  v0 }}o..o{{ v1 : \"\"\n  v1 }}o..o{{ v2 : \"\"\n  v1 }}o..o{{ v3 : \"\"\n"
        )
    );
    Ok(())
}

#[test]
fn keys_only_draws_a_view_without_columns() -> Result<(), TestError> {
    let settings = SettingsBuilder::default()
        .columns(Columns::Keys)
        .outside(OutsideReferences::Hidden)
        .build();
    assert_eq!(
        render_views(BLOG, &["authors"], settings)?,
        format!("{HEADER}{VIEW_CLASS}  v0[\"authors (view)\"]\n  class v0 view\n")
    );
    Ok(())
}

#[test]
fn declared_names_wildcards_and_written_casts_shape_the_outputs() -> Result<(), TestError> {
    assert_eq!(
        render(
            "CREATE TABLE users (id INT PRIMARY KEY, created_at TIMESTAMPTZ);
             CREATE VIEW everything AS SELECT * FROM users;
             CREATE VIEW joined (who, day) AS SELECT id, created_at::date FROM users;",
            Settings::default(),
        )?,
        format!(
            "{HEADER}{VIEW_CLASS}  v0[\"users\"] {{\n      int id PK\n      timestamptz created_at\n  }}\n  v1[\"everything (view)\"] {{\n      int id\n      timestamptz created_at\n  }}\n  class v1 view\n  v2[\"joined (view)\"] {{\n      int who\n      date day\n  }}\n  class v2 view\n  v1 }}o..o{{ v0 : \"reads\"\n  v2 }}o..o{{ v0 : \"reads\"\n"
        )
    );
    Ok(())
}

#[test]
fn outputs_whose_count_or_name_is_not_modeled_are_left_out() -> Result<(), TestError> {
    assert_eq!(
        render(
            "CREATE VIEW series AS SELECT * FROM generate_series(1, 3);
             CREATE VIEW normalized AS SELECT 'abc' IS NORMALIZED;",
            Settings::default(),
        )?,
        format!(
            "{HEADER}{VIEW_CLASS}  v0[\"normalized (view)\"]\n  class v0 view\n  v1[\"series (view)\"]\n  class v1 view\n"
        )
    );
    Ok(())
}

#[test]
fn view_columns_mermaid_cannot_write_are_respelled_and_kept_in_the_comment() -> Result<(), TestError>
{
    assert_eq!(
        render(
            "CREATE TABLE t (id INT PRIMARY KEY);
             CREATE VIEW totals AS SELECT id AS \"line total\" FROM t;",
            Settings::default(),
        )?,
        format!(
            "{HEADER}{VIEW_CLASS}  v0[\"t\"] {{\n      int id PK\n  }}\n  v1[\"totals (view)\"] {{\n      int line_total \"line total\"\n  }}\n  class v1 view\n  v1 }}o..o{{ v0 : \"reads\"\n"
        )
    );
    Ok(())
}

#[test]
fn sequences_are_neither_drawn_nor_read() -> Result<(), TestError> {
    let database = ParserDB::parse::<PostgreSqlDialect>(
        "CREATE SEQUENCE ticket; CREATE VIEW next_ticket AS SELECT nextval('ticket') AS n;",
    )?;
    let selection = sql2mermaid::relations(&database)
        .chain(database.sequences().map(Relation::Sequence))
        .collect::<Vec<_>>();
    assert_eq!(
        sql2mermaid::diagram(&database, selection, Settings::default(), &[])?.to_string(),
        format!(
            "{HEADER}{VIEW_CLASS}  v0[\"next_ticket (view)\"] {{\n      computed n\n  }}\n  class v0 view\n"
        )
    );
    Ok(())
}

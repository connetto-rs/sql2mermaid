//! Exact schema diagram contracts.

use mermaid_builder::prelude::{Direction, Look, Theme};
use sql_traits::{
    errors::LookupError,
    prelude::{DatabaseLike, ParserDB, Relation, TargetName},
};
use sql2mermaid::{Columns, Comments, Labels, OutsideReferences, Settings, SettingsBuilder};
use sqlparser::dialect::{MySqlDialect, PostgreSqlDialect};

#[derive(Debug, thiserror::Error)]
enum TestError {
    #[error(transparent)]
    Parse(#[from] sql_traits::errors::Error),
    #[error(transparent)]
    Lookup(#[from] LookupError),
    #[error("table {0} is not in the schema")]
    MissingTable(String),
    #[error(transparent)]
    Diagram(#[from] sql2mermaid::Error),
}

const HEADER: &str = "erDiagram\n  direction LR\n";

/// Draws every table of `schema` in the order the database lists them.
fn render(schema: &str, settings: Settings) -> Result<String, TestError> {
    let database = ParserDB::parse::<PostgreSqlDialect>(schema)?;
    Ok(sql2mermaid::diagram(&database, sql2mermaid::relations(&database), settings, &[])?
        .to_string())
}

/// Draws the tables of `schema` named in `selection`, in that order.
fn render_selected(
    schema: &str,
    selection: &[&str],
    settings: Settings,
) -> Result<String, TestError> {
    let database = ParserDB::parse::<PostgreSqlDialect>(schema)?;
    let tables = selection
        .iter()
        .map(|name| {
            database
                .table_by_target(TargetName::new(name, false), database.identifier_case())?
                .map(Relation::Table)
                .ok_or_else(|| TestError::MissingTable((*name).to_owned()))
        })
        .collect::<Result<Vec<_>, TestError>>()?;
    Ok(sql2mermaid::diagram(&database, tables, settings, &[])?.to_string())
}

#[test]
fn composite_keys_preserve_column_order_and_both_markers() -> Result<(), TestError> {
    assert_eq!(
        render_selected(
            "CREATE TABLE parents (first INT, second INT, PRIMARY KEY (second, first));
             CREATE TABLE children (first INT, second INT, note TEXT,
             PRIMARY KEY (second, first), FOREIGN KEY (second, first) REFERENCES parents);",
            &["parents", "children"],
            Settings::default(),
        )?,
        format!(
            "{HEADER}  v0[\"parents\"] {{\n      int first PK\n      int second PK\n  }}\n  v1[\"children\"] {{\n      int first PK, FK\n      int second PK, FK\n      text note\n  }}\n  v1 |o--|| v0 : \"second, first\"\n"
        )
    );
    Ok(())
}

#[test]
fn nullable_foreign_keys_are_optional_and_many() -> Result<(), TestError> {
    assert_eq!(
        render_selected(
            "CREATE TABLE parents (id INT PRIMARY KEY); CREATE TABLE children (parent_id INT REFERENCES parents);",
            &["children", "parents"],
            Settings::default(),
        )?,
        format!(
            "{HEADER}  v0[\"children\"] {{\n      int parent_id FK\n  }}\n  v1[\"parents\"] {{\n      int id PK\n  }}\n  v0 }}o..o| v1 : \"parent_id\"\n"
        )
    );
    Ok(())
}

#[test]
fn unique_foreign_keys_are_optional_one_to_one() -> Result<(), TestError> {
    assert_eq!(
        render_selected(
            "CREATE TABLE parents (id INT PRIMARY KEY);
             CREATE TABLE children (parent_id INT NOT NULL UNIQUE REFERENCES parents);
             CREATE TABLE others (parent_id INT NOT NULL REFERENCES parents);
             CREATE UNIQUE INDEX ON others (parent_id);",
            &["parents", "children", "others"],
            Settings::default(),
        )?,
        format!(
            "{HEADER}  v0[\"parents\"] {{\n      int id PK\n  }}\n  v1[\"children\"] {{\n      int parent_id FK, UK\n  }}\n  v2[\"others\"] {{\n      int parent_id FK, UK\n  }}\n  v1 |o..|| v0 : \"parent_id\"\n  v2 |o..|| v0 : \"parent_id\"\n"
        )
    );
    Ok(())
}

#[test]
fn expression_unique_indexes_leave_foreign_keys_many() -> Result<(), TestError> {
    assert_eq!(
        render_selected(
            "CREATE TABLE parents (id INT PRIMARY KEY);
             CREATE TABLE children (parent_id INT NOT NULL REFERENCES parents);
             CREATE UNIQUE INDEX ON children (abs(parent_id));",
            &["parents", "children"],
            Settings::default(),
        )?,
        format!(
            "{HEADER}  v0[\"parents\"] {{\n      int id PK\n  }}\n  v1[\"children\"] {{\n      int parent_id FK\n  }}\n  v1 }}o..|| v0 : \"parent_id\"\n"
        )
    );
    Ok(())
}

#[test]
fn self_references_preserve_declaration_order() -> Result<(), TestError> {
    assert_eq!(
        render(
            "CREATE TABLE nodes (id INT PRIMARY KEY, parent_id INT REFERENCES nodes, owner_id INT NOT NULL REFERENCES nodes);",
            Settings::default(),
        )?,
        format!(
            "{HEADER}  v0[\"nodes\"] {{\n      int id PK\n      int parent_id FK\n      int owner_id FK\n  }}\n  v0 }}o..o| v0 : \"parent_id\"\n  v0 }}o..|| v0 : \"owner_id\"\n"
        )
    );
    Ok(())
}

#[test]
fn identifying_lines_need_the_child_key_to_hold_a_parent_key() -> Result<(), TestError> {
    assert_eq!(
        render_selected(
            "CREATE TABLE parents (scope INT NOT NULL, id INT NOT NULL, archived BOOLEAN NOT NULL,
             PRIMARY KEY (scope, id), UNIQUE (scope, id, archived));
             CREATE TABLE children (scope INT NOT NULL, parent_id INT NOT NULL, position INT NOT NULL,
             archived BOOLEAN NOT NULL, PRIMARY KEY (scope, parent_id, position),
             FOREIGN KEY (scope, parent_id, archived) REFERENCES parents (scope, id, archived));
             CREATE TABLE notes (scope INT NOT NULL, id INT NOT NULL, parent_id INT NOT NULL,
             PRIMARY KEY (scope, id), FOREIGN KEY (scope, parent_id) REFERENCES parents (scope, id));",
            &["parents", "children", "notes"],
            Settings::default(),
        )?,
        format!(
            "{HEADER}  v0[\"parents\"] {{\n      int scope PK\n      int id PK\n      boolean archived\n  }}\n  v1[\"children\"] {{\n      int scope PK, FK\n      int parent_id PK, FK\n      int position PK\n      boolean archived FK\n  }}\n  v2[\"notes\"] {{\n      int scope PK, FK\n      int id PK\n      int parent_id FK\n  }}\n  v1 }}o--|| v0 : \"scope, parent_id, archived\"\n  v2 }}o..|| v0 : \"scope, parent_id\"\n"
        )
    );
    Ok(())
}

#[test]
fn unique_keys_mark_columns_that_alone_are_unique() -> Result<(), TestError> {
    assert_eq!(
        render(
            "CREATE TABLE users (id INT PRIMARY KEY, email TEXT NOT NULL UNIQUE, code TEXT,
             nickname TEXT, handle TEXT, first_name TEXT, last_name TEXT, UNIQUE (first_name, last_name));
             CREATE UNIQUE INDEX ON users (code);
             CREATE UNIQUE INDEX ON users (nickname) WHERE nickname IS NOT NULL;
             CREATE UNIQUE INDEX ON users (lower(handle));",
            Settings::default(),
        )?,
        format!(
            "{HEADER}  v0[\"users\"] {{\n      int id PK\n      text email UK\n      text code UK\n      text nickname\n      text handle\n      text first_name\n      text last_name\n  }}\n"
        )
    );
    Ok(())
}

#[test]
fn functional_unique_key_parts_leave_columns_unmarked() -> Result<(), TestError> {
    let database = ParserDB::parse::<MySqlDialect>(
        "CREATE TABLE users (id INT PRIMARY KEY, name VARCHAR(10), UNIQUE KEY lowered ((lower(name))));",
    )?;
    assert_eq!(
        sql2mermaid::diagram(
            &database,
            sql2mermaid::relations(&database),
            Settings::default(),
            &[]
        )?
        .to_string(),
        format!("{HEADER}  v0[\"users\"] {{\n      int id PK\n      varchar name\n  }}\n")
    );
    Ok(())
}

#[test]
fn schema_qualified_tables_keep_their_schema() -> Result<(), TestError> {
    assert_eq!(
        render(
            "CREATE SCHEMA billing; CREATE TABLE billing.invoices (id INT PRIMARY KEY);",
            Settings::default()
        )?,
        format!("{HEADER}  v0[\"billing.invoices\"] {{\n      int id PK\n  }}\n")
    );
    Ok(())
}

#[test]
fn quoted_type_names_keep_their_case() -> Result<(), TestError> {
    assert_eq!(
        render(
            "CREATE TYPE \"Mood\" AS ENUM ('calm'); CREATE SCHEMA s; CREATE TYPE s.\"Odd Type\" AS ENUM ('odd');
             CREATE TABLE moods (id INT PRIMARY KEY, feeling \"Mood\", oddities s.\"Odd Type\"[]);",
            SettingsBuilder::default().comments(Comments::Hidden).build(),
        )?,
        format!(
            "{HEADER}  v0[\"moods\"] {{\n      int id PK\n      Mood feeling\n      s.Odd_Type[] oddities\n  }}\n"
        )
    );
    Ok(())
}

#[test]
fn multiword_types_use_single_mermaid_words() -> Result<(), TestError> {
    assert_eq!(
        render(
            "CREATE TABLE events (stamp TIMESTAMP WITH TIME ZONE, measure DOUBLE PRECISION, PRIMARY KEY (stamp, measure));",
            Settings::default(),
        )?,
        format!(
            "{HEADER}  v0[\"events\"] {{\n      timestamp_with_time_zone stamp PK\n      double_precision measure PK\n  }}\n"
        )
    );
    Ok(())
}

#[test]
fn key_columns_leave_out_plain_columns() -> Result<(), TestError> {
    assert_eq!(
        render(
            "CREATE TABLE users (id INT PRIMARY KEY, email TEXT UNIQUE, bio TEXT, manager_id INT REFERENCES users);",
            SettingsBuilder::default().columns(Columns::Keys).build(),
        )?,
        format!(
            "{HEADER}  v0[\"users\"] {{\n      int id PK\n      text email UK\n      int manager_id FK\n  }}\n  v0 }}o..o| v0 : \"manager_id\"\n"
        )
    );
    Ok(())
}

#[test]
fn comments_come_from_documentation_or_enum_members() -> Result<(), TestError> {
    let schema = "CREATE TYPE role AS ENUM ('reader', 'writer', 'admin');
         CREATE TABLE grants (id INT PRIMARY KEY, role role NOT NULL, fallback role, note TEXT);
         COMMENT ON COLUMN grants.role IS 'the granted role';
         COMMENT ON COLUMN grants.note IS 'free \"text\"';";
    for (comments, role, fallback, note) in [
        (
            Comments::Automatic,
            " \"the granted role\"",
            " \"reader, writer, admin\"",
            " \"free #quot;text#quot;\"",
        ),
        (Comments::Documentation, " \"the granted role\"", "", " \"free #quot;text#quot;\""),
        (Comments::Enumerations, " \"reader, writer, admin\"", " \"reader, writer, admin\"", ""),
        (Comments::Hidden, "", "", ""),
    ] {
        assert_eq!(
            render(schema, SettingsBuilder::default().comments(comments).build())?,
            format!(
                "{HEADER}  v0[\"grants\"] {{\n      int id PK\n      role role{role}\n      role fallback{fallback}\n      text note{note}\n  }}\n"
            ),
            "{comments:?}"
        );
    }
    Ok(())
}

#[test]
fn outside_references_draw_stubs_by_default() -> Result<(), TestError> {
    let schema = "CREATE TABLE parents (id INT PRIMARY KEY);
         CREATE TABLE children (id INT PRIMARY KEY, parent_id INT REFERENCES parents);";
    let children = "  v0[\"children\"] {\n      int id PK\n      int parent_id FK\n  }\n";
    assert_eq!(
        render_selected(schema, &["children"], Settings::default())?,
        format!("{HEADER}{children}  v1[\"parents\"]\n  v0 }}o..o| v1 : \"parent_id\"\n")
    );
    assert_eq!(
        render_selected(
            schema,
            &["children"],
            SettingsBuilder::default().outside(OutsideReferences::Hidden).build(),
        )?,
        format!("{HEADER}{children}")
    );
    Ok(())
}

#[test]
fn labels_prefer_constraint_comments_then_declared_names() -> Result<(), TestError> {
    let schema = "CREATE TABLE users (id INT PRIMARY KEY);
         CREATE TABLE posts (id INT PRIMARY KEY, author_id INT NOT NULL, editor_id INT,
         reviewer_id INT, approver_id INT,
         CONSTRAINT posts_written_by FOREIGN KEY (author_id) REFERENCES users,
         CONSTRAINT posts_edited_by FOREIGN KEY (editor_id) REFERENCES users,
         FOREIGN KEY (reviewer_id) REFERENCES users,
         FOREIGN KEY (approver_id) REFERENCES users);
         COMMENT ON CONSTRAINT posts_written_by ON posts IS 'writes';
         COMMENT ON CONSTRAINT posts_reviewer_id_fkey ON posts IS 'reviews';";
    let nodes = "  v0[\"users\"] {\n      int id PK\n  }\n  v1[\"posts\"] {\n      int id PK\n      int author_id FK\n      int editor_id FK\n      int reviewer_id FK\n      int approver_id FK\n  }\n";
    for (labels, [author, editor, reviewer, approver]) in [
        (Labels::Automatic, ["writes", "posts_edited_by", "reviews", "approver_id"]),
        (Labels::Columns, ["author_id", "editor_id", "reviewer_id", "approver_id"]),
        (Labels::Hidden, ["", "", "", ""]),
    ] {
        assert_eq!(
            render_selected(
                schema,
                &["users", "posts"],
                SettingsBuilder::default().labels(labels).build()
            )?,
            format!(
                "{HEADER}{nodes}  v1 }}o..|| v0 : \"{author}\"\n  v1 }}o..o| v0 : \"{editor}\"\n  v1 }}o..o| v0 : \"{reviewer}\"\n  v1 }}o..o| v0 : \"{approver}\"\n"
            ),
            "{labels:?}"
        );
    }
    Ok(())
}

#[test]
fn direction_is_written_as_set() -> Result<(), TestError> {
    assert_eq!(
        render(
            "CREATE TABLE items (id INT PRIMARY KEY);",
            SettingsBuilder::default().direction(Direction::TopToBottom).build(),
        )?,
        "erDiagram\n  direction TB\n  v0[\"items\"] {\n      int id PK\n  }\n"
    );
    Ok(())
}

#[test]
fn theme_and_look_are_written_as_front_matter_only_when_set() -> Result<(), TestError> {
    let schema = "CREATE TABLE items (id INT PRIMARY KEY);";
    let body = "erDiagram\n  direction LR\n  v0[\"items\"] {\n      int id PK\n  }\n";
    assert_eq!(render(schema, Settings::default())?, body);
    let settings = SettingsBuilder::default().theme(Theme::Dark).look(Look::HandDrawn).build();
    assert_eq!(settings.theme(), Some(Theme::Dark));
    assert_eq!(settings.look(), Some(Look::HandDrawn));
    assert_eq!(
        render(schema, settings)?,
        format!("---\nconfig:\n  theme: dark\n  look: handDrawn\n---\n{body}")
    );
    Ok(())
}

#[test]
fn names_mermaid_cannot_write_are_respelled_and_kept_in_the_comment() -> Result<(), TestError> {
    let schema = "CREATE TABLE names (\"order items\" INT PRIMARY KEY, line$items INT, \"PK\" INT,
             \"1st\" INT, \"pk-x\" INT, id \"money$type\");
         COMMENT ON COLUMN names.\"order items\" IS 'Where receipts are sent';";
    for (comments, first) in [
        (Comments::Automatic, " \"order items · Where receipts are sent\""),
        (Comments::Hidden, " \"order items\""),
    ] {
        assert_eq!(
            render(schema, SettingsBuilder::default().comments(comments).build())?,
            format!(
                "{HEADER}  v0[\"names\"] {{\n      int order_items PK{first}\n      int line_items \"line$items\"\n      int PK_ \"PK\"\n      int _1st \"1st\"\n      int pk_-x \"pk-x\"\n      money_type id\n  }}\n"
            ),
            "{comments:?}"
        );
    }
    Ok(())
}

#[test]
fn letters_beyond_ascii_stay_while_their_spaces_are_respelled() -> Result<(), TestError> {
    assert_eq!(
        render(
            "CREATE TABLE città (\"perché\" INT, \"a\u{3000}b\" INT, \"c\u{feff}d\" INT);",
            Settings::default(),
        )?,
        format!(
            "{HEADER}  v0[\"città\"] {{\n      int perché\n      int a_b \"a\u{3000}b\"\n      int c_d \"c\u{feff}d\"\n  }}\n"
        )
    );
    Ok(())
}

#[test]
fn empty_selection_is_an_empty_diagram() -> Result<(), TestError> {
    let database = ParserDB::parse::<PostgreSqlDialect>("CREATE TABLE ignored (id INT);")?;
    assert_eq!(
        sql2mermaid::diagram(&database, std::iter::empty(), Settings::default(), &[])?.to_string(),
        HEADER
    );
    Ok(())
}

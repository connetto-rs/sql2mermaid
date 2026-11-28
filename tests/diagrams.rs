//! Exact schema diagram contracts.

use sql_traits::prelude::{ParserDB, TargetName};
use sqlparser::dialect::PostgreSqlDialect;

#[derive(Debug, thiserror::Error)]
enum TestError {
    #[error(transparent)]
    Parse(#[from] sql_traits::errors::Error),
    #[error(transparent)]
    Diagram(#[from] sql2mermaid::Error),
}

const HEADER: &str = "---\nconfig:\n  layout: dagre\n  theme: default\n  look: classic\n---\nerDiagram\n  direction LR\n";

fn render(schema: &str, selection: &[&str]) -> Result<String, TestError> {
    let database = ParserDB::parse::<PostgreSqlDialect>(schema)?;
    let selection: Vec<_> = selection.iter().map(|name| TargetName::new(name, false)).collect();
    Ok(sql2mermaid::diagram(&database, &selection)?.to_string())
}

#[test]
fn composite_keys_preserve_column_order_and_both_markers() -> Result<(), TestError> {
    let result = render(
        "CREATE TABLE parents (first INT, second INT, PRIMARY KEY (second, first));
         CREATE TABLE children (first INT, second INT, note TEXT,
         PRIMARY KEY (second, first), FOREIGN KEY (second, first) REFERENCES parents);",
        &["parents", "children"],
    )?;
    assert_eq!(
        result,
        format!(
            "{HEADER}  v0[\"parents\"] {{\n      int first PK\n      int second PK\n  }}\n  v1[\"children\"] {{\n      int first PK, FK\n      int second PK, FK\n  }}\n  v1 |o--|| v0 : \"second, first\"\n"
        )
    );
    Ok(())
}

#[test]
fn nullable_foreign_keys_are_optional_and_many() -> Result<(), TestError> {
    assert_eq!(
        render(
            "CREATE TABLE parents (id INT PRIMARY KEY); CREATE TABLE children (parent_id INT REFERENCES parents);",
            &["children", "parents"],
        )?,
        format!(
            "{HEADER}  v0[\"children\"] {{\n      int parent_id FK\n  }}\n  v1[\"parents\"] {{\n      int id PK\n  }}\n  v0 }}o--o| v1 : \"parent_id\"\n"
        )
    );
    Ok(())
}

#[test]
fn unique_foreign_keys_are_optional_one_to_one() -> Result<(), TestError> {
    assert_eq!(
        render(
            "CREATE TABLE parents (id INT PRIMARY KEY); CREATE TABLE children (parent_id INT NOT NULL UNIQUE REFERENCES parents);",
            &["parents", "children"],
        )?,
        format!(
            "{HEADER}  v0[\"parents\"] {{\n      int id PK\n  }}\n  v1[\"children\"] {{\n      int parent_id FK\n  }}\n  v1 |o--|| v0 : \"parent_id\"\n"
        )
    );
    Ok(())
}

#[test]
fn self_references_preserve_declaration_order() -> Result<(), TestError> {
    assert_eq!(
        render(
            "CREATE TABLE nodes (id INT PRIMARY KEY, parent_id INT REFERENCES nodes, owner_id INT NOT NULL REFERENCES nodes);",
            &["nodes"],
        )?,
        format!(
            "{HEADER}  v0[\"nodes\"] {{\n      int id PK\n      int parent_id FK\n      int owner_id FK\n  }}\n  v0 }}o--o| v0 : \"parent_id\"\n  v0 }}o--|| v0 : \"owner_id\"\n"
        )
    );
    Ok(())
}

#[test]
fn excluded_tables_omit_edges_and_foreign_only_columns() -> Result<(), TestError> {
    assert_eq!(
        render(
            "CREATE TABLE parents (id INT PRIMARY KEY); CREATE TABLE children (id INT PRIMARY KEY, parent_id INT REFERENCES parents);",
            &["children"],
        )?,
        format!("{HEADER}  v0[\"children\"] {{\n      int id PK\n  }}\n")
    );
    Ok(())
}

#[test]
fn missing_table_returns_its_selection_position() -> Result<(), TestError> {
    let database = ParserDB::parse::<PostgreSqlDialect>("CREATE TABLE present (id INT);")?;
    assert!(matches!(
        sql2mermaid::diagram(&database, &[TargetName::new("absent", false)]),
        Err(sql2mermaid::Error::MissingTable { position: 0 })
    ));
    Ok(())
}

#[test]
fn rejected_attribute_names_remain_typed_errors() -> Result<(), TestError> {
    let database =
        ParserDB::parse::<PostgreSqlDialect>("CREATE TABLE names (\"bad name\" INT PRIMARY KEY);")?;
    assert!(matches!(
        sql2mermaid::diagram(&database, &[TargetName::new("names", false)]),
        Err(sql2mermaid::Error::Node(mermaid_builder::NodeError::InvalidAttributeName(name))) if name == "bad name"
    ));
    Ok(())
}

#[test]
fn multiword_types_use_single_mermaid_words() -> Result<(), TestError> {
    assert_eq!(
        render(
            "CREATE TABLE events (stamp TIMESTAMP WITH TIME ZONE, measure DOUBLE PRECISION, PRIMARY KEY (stamp, measure));",
            &["events"],
        )?,
        format!(
            "{HEADER}  v0[\"events\"] {{\n      timestamp_with_time_zone stamp PK\n      double_precision measure PK\n  }}\n"
        )
    );
    Ok(())
}

#[test]
fn empty_selection_is_an_empty_diagram() -> Result<(), TestError> {
    assert_eq!(render("CREATE TABLE ignored (id INT);", &[])?, HEADER);
    Ok(())
}

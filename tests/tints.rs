//! Exact diagram contracts for caller tints.

use mermaid_builder::prelude::{Color, StyleClassBuilder, StyleProperty};
use sql_traits::{
    errors::LookupError,
    prelude::{DatabaseLike, ParserDB, Relation, TargetName},
};
use sql2mermaid::{OutsideReferences, Settings, SettingsBuilder, Tint};
use sqlparser::dialect::PostgreSqlDialect;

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
    #[error(transparent)]
    Class(#[from] mermaid_builder::StyleClassError),
}

const SCHEMA: &str = "CREATE TABLE users (id INT PRIMARY KEY);
    CREATE TABLE posts (id INT PRIMARY KEY, author_id INT REFERENCES users);
    CREATE TABLE tags (name TEXT PRIMARY KEY);
    CREATE VIEW authors AS SELECT id FROM users;";

/// Returns the class `name` filling with `fill` and stroked with `stroke`.
fn class(
    name: &str,
    fill: (u8, u8, u8),
    stroke: (u8, u8, u8),
) -> Result<StyleClassBuilder, TestError> {
    Ok(StyleClassBuilder::default()
        .name(name)?
        .property(StyleProperty::Fill(Color::from(fill)))?
        .property(StyleProperty::Stroke(Color::from(stroke)))?)
}

/// Returns the tint `added` on the labels in `added` and the tint `changed` on
/// those in `changed`.
fn tints(added: &[&str], changed: &[&str]) -> Result<[Tint; 2], TestError> {
    Ok([
        Tint::new(class("added", (220, 252, 231), (22, 163, 74))?, added.iter().copied()),
        Tint::new(class("changed", (254, 243, 199), (217, 119, 6))?, changed.iter().copied()),
    ])
}

/// Draws every relation of [`SCHEMA`] under `tints`.
fn render(tints: &[Tint]) -> Result<String, TestError> {
    let database = ParserDB::parse::<PostgreSqlDialect>(SCHEMA)?;
    let relations = sql2mermaid::relations(&database);
    Ok(sql2mermaid::diagram(&database, relations, Settings::default(), tints)?.to_string())
}

#[test]
fn tinted_relations_carry_their_class_and_others_none() -> Result<(), TestError> {
    assert_eq!(
        render(&tints(&["tags"], &["users", "authors (view)"])?)?,
        "erDiagram
  direction LR
  classDef view stroke-dasharray: 5 5
  classDef added fill: #dcfce7,stroke: #16a34a
  classDef changed fill: #fef3c7,stroke: #d97706
  v0[\"posts\"] {
      int id PK
      int author_id FK
  }
  v1[\"tags\"] {
      text name PK
  }
  class v1 added
  v2[\"users\"] {
      int id PK
  }
  class v2 changed
  v3[\"authors (view)\"] {
      int id
  }
  class v3 view
  class v3 changed
  v0 }o..o| v2 : \"author_id\"
  v3 }o..o{ v2 : \"reads\"
"
    );
    Ok(())
}

#[test]
fn a_tint_naming_no_drawn_relation_writes_no_class() -> Result<(), TestError> {
    assert_eq!(render(&tints(&["gone"], &[])?)?, render(&[])?);
    Ok(())
}

#[test]
fn an_outside_reference_drawn_as_a_stub_carries_its_tint() -> Result<(), TestError> {
    let database = ParserDB::parse::<PostgreSqlDialect>(SCHEMA)?;
    let posts = database
        .table_by_target(TargetName::new("posts", false), database.identifier_case())?
        .ok_or_else(|| TestError::MissingTable("posts".to_owned()))?;
    let settings = SettingsBuilder::default().outside(OutsideReferences::Stubs).build();
    let diagram = sql2mermaid::diagram(
        &database,
        [Relation::Table(posts)],
        settings,
        &tints(&[], &["users"])?,
    )?
    .to_string();
    assert!(
        diagram.ends_with("  v1[\"users\"]\n  class v1 changed\n  v0 }o..o| v1 : \"author_id\"\n"),
        "{diagram}"
    );
    Ok(())
}

#[test]
fn a_tint_named_like_the_view_class_is_refused() -> Result<(), TestError> {
    let tint = Tint::new(class("view", (0, 0, 0), (0, 0, 0))?, ["users"]);
    assert!(matches!(render(&[tint]), Err(TestError::Diagram(_))));
    Ok(())
}

#[test]
fn a_tint_without_properties_is_refused() -> Result<(), TestError> {
    let tint = Tint::new(StyleClassBuilder::default().name("bare")?, ["users"]);
    assert!(matches!(
        render(&[tint]),
        Err(TestError::Diagram(sql2mermaid::Error::Diagram(_) | sql2mermaid::Error::StyleClass(_)))
    ));
    Ok(())
}

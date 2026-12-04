# sql2mermaid

[![CI](https://github.com/connetto-rs/sql2mermaid/actions/workflows/rust.yml/badge.svg)](https://github.com/connetto-rs/sql2mermaid/actions/workflows/rust.yml)
[![Codecov](https://codecov.io/gh/connetto-rs/sql2mermaid/branch/main/graph/badge.svg)](https://codecov.io/gh/connetto-rs/sql2mermaid)
[![MIT](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/connetto-rs/sql2mermaid/blob/main/LICENSE)

Generate Mermaid entity diagrams from `sql-traits` schemas with `mermaid-builder`. Pass the tables and views to draw in display order, `relations` listing a whole schema's, and a `Settings` made through `SettingsBuilder`, which chooses the columns, the comments, the relations drawn for references leaving the selection, the edge labels and the direction, each defaulting to what a whole-schema diagram needs, and optionally a Mermaid theme and look, written as front matter. Column comments come from `COMMENT ON COLUMN` or enum members, and edge labels from `COMMENT ON CONSTRAINT`, a declared constraint name or the referencing columns.

A relationship is drawn solid, as identifying, when the referencing primary key holds the full primary or unique key of the referenced table, and dashed otherwise. `UK` marks a column that alone forms a unique key. A view or materialized view is titled with its kind and drawn with a dashed border, its columns typed from the table column they show, the cast they are written with, or else `computed`, and a dotted `reads` edge leads to every table or view its query reads. A column or type name Mermaid cannot write as one word, such as `"order items"`, is drawn with underscores, and a respelled column keeps its exact name at the head of its comment. A `Tint` puts a caller's style class on the relations whose labels it names. The `svg` feature draws a diagram as SVG through `merman`, measuring its text with a bundled font whose faces `svg::font_faces` serves to the page, and the `png` feature rasterizes it.

```rust
use sql2mermaid::Settings;
use sql_traits::prelude::ParserDB;
use sqlparser::dialect::PostgreSqlDialect;
# #[derive(Debug, thiserror::Error)]
# enum ExampleError {
#     #[error(transparent)]
#     Parse(#[from] sql_traits::errors::Error),
#     #[error(transparent)]
#     Diagram(#[from] sql2mermaid::Error),
# }
# fn main() -> Result<(), ExampleError> {
let database = ParserDB::parse::<PostgreSqlDialect>(
    "CREATE TABLE users (id INT PRIMARY KEY, email TEXT NOT NULL UNIQUE);
     CREATE TABLE posts (id INT PRIMARY KEY, author_id INT NOT NULL REFERENCES users, title TEXT);
     CREATE TABLE likes (post_id INT REFERENCES posts, user_id INT REFERENCES users,
                         PRIMARY KEY (post_id, user_id));",
)?;
let diagram = sql2mermaid::diagram(&database, sql2mermaid::relations(&database), Settings::default(), &[])?;
assert_eq!(diagram.to_string(), r#"erDiagram
  direction LR
  v0["likes"] {
      int post_id PK, FK
      int user_id PK, FK
  }
  v1["posts"] {
      int id PK
      int author_id FK
      text title
  }
  v2["users"] {
      int id PK
      text email UK
  }
  v0 }o--|| v1 : "post_id"
  v0 }o--|| v2 : "user_id"
  v1 }o..|| v2 : "author_id"
"#);
# Ok(())
# }
```

```mermaid
erDiagram
  direction LR
  v0["likes"] {
      int post_id PK, FK
      int user_id PK, FK
  }
  v1["posts"] {
      int id PK
      int author_id FK
      text title
  }
  v2["users"] {
      int id PK
      text email UK
  }
  v0 }o--|| v1 : "post_id"
  v0 }o--|| v2 : "user_id"
  v1 }o..|| v2 : "author_id"
```

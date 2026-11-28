# sql2mermaid

[![CI](https://github.com/connetto-rs/sql2mermaid/actions/workflows/rust.yml/badge.svg)](https://github.com/connetto-rs/sql2mermaid/actions/workflows/rust.yml)
[![crates.io](https://img.shields.io/crates/v/sql2mermaid.svg)](https://crates.io/crates/sql2mermaid)
[![docs.rs](https://docs.rs/sql2mermaid/badge.svg)](https://docs.rs/sql2mermaid)
[![MIT](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/connetto-rs/sql2mermaid/blob/main/LICENSE)

Generate Mermaid entity diagrams from `sql-traits` schemas with `mermaid-builder`. Select tables in display order to show their primary keys and foreign keys to other selected tables, with schema-derived cardinalities.

```rust
use sql_traits::prelude::{ParserDB, TargetName};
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
    "CREATE TABLE users (id INT PRIMARY KEY);
     CREATE TABLE posts (id INT PRIMARY KEY, author_id INT NOT NULL REFERENCES users);",
)?;
let diagram = sql2mermaid::diagram(
    &database,
    &[TargetName::new("users", false), TargetName::new("posts", false)],
)?;
assert_eq!(diagram.to_string(), r#"---
config:
  layout: dagre
  theme: default
  look: classic
---
erDiagram
  direction LR
  v0["users"] {
      int id PK
  }
  v1["posts"] {
      int id PK
      int author_id FK
  }
  v1 }o--|| v0 : "author_id"
"#);
# Ok(())
# }
```

```mermaid
---
config:
  layout: dagre
  theme: default
  look: classic
---
erDiagram
  direction LR
  v0["users"] {
      int id PK
  }
  v1["posts"] {
      int id PK
      int author_id FK
  }
  v1 }o--|| v0 : "author_id"
```

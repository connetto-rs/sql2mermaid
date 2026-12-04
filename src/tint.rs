//! Style classes a caller puts on the relations it names.

use std::collections::BTreeSet;

use mermaid_builder::prelude::StyleClassBuilder;

/// A style class [`diagram`](crate::diagram) puts on every entity whose
/// [`label`](crate::label) it names. A named relation the diagram does not
/// draw is passed over, and the class is written only when an entity carries it.
///
/// # Examples
///
/// A before and after pair, the relations the after schema added tinted green
/// and the ones it changed tinted amber.
///
/// ```rust
/// use mermaid_builder::prelude::{Color, StyleClassBuilder, StyleProperty};
/// use sql2mermaid::{Settings, Tint};
/// use sql_traits::prelude::ParserDB;
/// use sqlparser::dialect::{PostgreSqlDialect, SQLiteDialect};
/// # #[derive(Debug, thiserror::Error)]
/// # enum ExampleError {
/// #     #[error(transparent)]
/// #     Parse(#[from] sql_traits::errors::Error),
/// #     #[error(transparent)]
/// #     Diagram(#[from] sql2mermaid::Error),
/// #     #[error(transparent)]
/// #     Class(#[from] mermaid_builder::StyleClassError),
/// # }
/// # fn main() -> Result<(), ExampleError> {
/// let before = ParserDB::parse::<PostgreSqlDialect>("CREATE TABLE notes (body TEXT);")?;
/// let after = ParserDB::parse::<SQLiteDialect>(
///     "CREATE TABLE notes (body TEXT, stamp INTEGER);
///      CREATE TABLE notes_index (body TEXT);",
/// )?;
/// let tint = |name: &str, fill, stroke| -> Result<StyleClassBuilder, ExampleError> {
///     Ok(StyleClassBuilder::default()
///         .name(name)?
///         .property(StyleProperty::Fill(Color::from(fill)))?
///         .property(StyleProperty::Stroke(Color::from(stroke)))?)
/// };
/// let tints = [
///     Tint::new(tint("added", (220, 252, 231), (22, 163, 74))?, ["notes_index"]),
///     Tint::new(tint("changed", (254, 243, 199), (217, 119, 6))?, ["notes"]),
/// ];
/// let settings = Settings::default();
/// let left = sql2mermaid::diagram(&before, sql2mermaid::relations(&before), settings, &[])?;
/// let right = sql2mermaid::diagram(&after, sql2mermaid::relations(&after), settings, &tints)?;
/// assert!(!left.to_string().contains("classDef"));
/// assert_eq!(right.to_string(), r#"erDiagram
///   direction LR
///   classDef changed fill: #fef3c7,stroke: #d97706
///   classDef added fill: #dcfce7,stroke: #16a34a
///   v0["notes"] {
///       text body
///       int stamp
///   }
///   class v0 changed
///   v1["notes_index"] {
///       text body
///   }
///   class v1 added
/// "#);
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tint {
    /// The class put on the named relations.
    class: StyleClassBuilder,
    /// The labels of the relations the class goes on.
    labels: BTreeSet<String>,
}

impl Tint {
    /// Returns the tint putting `class` on the relations labelled as in `labels`.
    #[must_use]
    pub fn new(class: StyleClassBuilder, labels: impl IntoIterator<Item: Into<String>>) -> Self {
        Self { class, labels: labels.into_iter().map(Into::into).collect() }
    }

    /// Returns the class put on the named relations.
    #[must_use]
    pub(crate) const fn class(&self) -> &StyleClassBuilder {
        &self.class
    }

    /// Returns whether the relation labelled `label` carries the class.
    #[must_use]
    pub(crate) fn tints(&self, label: &str) -> bool {
        self.labels.contains(label)
    }
}

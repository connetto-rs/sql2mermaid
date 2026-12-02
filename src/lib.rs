#![doc = include_str!("../README.md")]

mod settings;

use std::{borrow::Cow, collections::BTreeSet, rc::Rc};

use mermaid_builder::prelude::{
    ArrowShape, ConfigurationBuilder, DiagramBuilder, ERDiagram, ERDiagramBuilder,
    ERDiagramConfigurationBuilder, EREdgeBuilder, ERNodeBuilder, EdgeBuilder,
    EntityRelationshipAttribute, EntityRelationshipKey, LineStyle, NodeBuilder,
    entity_relationship_node::ERNode,
};
pub use settings::{Columns, Comments, Labels, OutsideReferences, Settings, SettingsBuilder};
use sql_traits::{
    errors::LookupError,
    prelude::{ColumnLike, DataTypeLike, DatabaseLike, ForeignKeyLike, TableLike},
    traits::{IndexLike, TableIndexLike},
};

/// A schema lookup or Mermaid construction failure.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A schema accessor failed.
    #[error(transparent)]
    Lookup(#[from] LookupError),
    /// A table label or column attribute is invalid for Mermaid.
    #[error(transparent)]
    Node(#[from] mermaid_builder::NodeError),
    /// A relationship cannot be represented by Mermaid.
    #[error(transparent)]
    Edge(#[from] mermaid_builder::EdgeError),
    /// The diagram builder rejected a node, an edge or the configuration.
    #[error(transparent)]
    Diagram(#[from] mermaid_builder::Error),
}

/// Builds an entity diagram of `tables` in the order given, drawn as
/// `settings` choose.
///
/// # Errors
///
/// Returns [`Error`] for failed schema lookups, names Mermaid cannot read, or
/// a table given twice.
pub fn diagram<'db, Database: DatabaseLike>(
    database: &'db Database,
    tables: impl IntoIterator<Item = &'db Database::Table>,
    settings: Settings,
) -> Result<ERDiagram, Error> {
    let mut tables: Vec<&Database::Table> = tables.into_iter().collect();
    let selected = tables.len();
    if settings.outside() == OutsideReferences::Stubs {
        for position in 0..selected {
            for foreign_key in tables[position].foreign_keys(database)? {
                let referenced = foreign_key.referenced_table(database)?;
                if !tables.iter().any(|table| core::ptr::eq(*table, referenced)) {
                    tables.push(referenced);
                }
            }
        }
    }
    let mut builder = ERDiagramBuilder::default()
        .configuration(ERDiagramConfigurationBuilder::default().direction(settings.direction()))?;
    let mut nodes = Vec::with_capacity(tables.len());
    for (position, table) in tables.iter().enumerate() {
        let mut node = ERNodeBuilder::default().label(table_label(*table))?;
        if position < selected {
            for attribute in attributes(database, *table, settings)? {
                node = node.attribute(attribute);
            }
        }
        nodes.push(builder.node(node)?);
    }
    for (source, table) in tables[..selected].iter().enumerate() {
        for foreign_key in table.foreign_keys(database)? {
            let referenced = foreign_key.referenced_table(database)?;
            let Some(destination) =
                tables.iter().position(|table| core::ptr::eq(*table, referenced))
            else {
                continue;
            };
            builder.edge(relationship(
                database,
                *table,
                foreign_key,
                &nodes[source],
                &nodes[destination],
                settings.labels(),
            )?)?;
        }
    }
    Ok(builder.into())
}

/// Returns the entity label of `table`, schema qualified when it declares a
/// schema.
fn table_label<Table: TableLike>(table: &Table) -> String {
    table.stored_table_schema().map_or_else(
        || table.stored_table_name().into_owned(),
        |schema| format!("{schema}.{}", table.stored_table_name()),
    )
}

/// Returns the attributes `table` draws under `settings`, in declaration
/// order.
fn attributes<Database: DatabaseLike>(
    database: &Database,
    table: &Database::Table,
    settings: Settings,
) -> Result<Vec<EntityRelationshipAttribute>, Error> {
    let table_keys = unique_keys(database, table)?;
    let primary: BTreeSet<_> = table.primary_key_columns(database)?.collect();
    let mut foreign = BTreeSet::new();
    for foreign_key in table.foreign_keys(database)? {
        foreign.extend(foreign_key.host_columns(database)?);
    }
    let unique: BTreeSet<_> = table_keys
        .iter()
        .filter_map(|key| match key[..] {
            [column] if primary.len() != 1 || !primary.contains(column) => Some(column),
            _ => None,
        })
        .collect();
    let mut attributes = Vec::new();
    for column in table.columns(database)? {
        let keys = [
            (primary.contains(column), EntityRelationshipKey::PrimaryKey),
            (foreign.contains(column), EntityRelationshipKey::ForeignKey),
            (unique.contains(column), EntityRelationshipKey::UniqueKey),
        ];
        if settings.columns() == Columns::Keys && !keys.iter().any(|(marked, _)| *marked) {
            continue;
        }
        let name = column.stored_column_name();
        let word = attribute_word(&name);
        let respelled = matches!(word, Cow::Owned(_)).then_some(name.as_ref());
        let mut attribute = EntityRelationshipAttribute::new(
            attribute_type(&column.data_type(database).name(database)),
            word.as_ref(),
        )?;
        for (marked, key) in keys {
            if marked {
                attribute = attribute.with_key(key);
            }
        }
        let comment = comment(database, column, settings.comments())?;
        if let Some(comment) = named_comment(respelled, comment) {
            attribute = attribute.with_comment(comment);
        }
        attributes.push(attribute);
    }
    Ok(attributes)
}

/// Returns the column lists of the simple, predicate-free unique keys of
/// `table`, primary key included.
fn unique_keys<'db, Database: DatabaseLike>(
    database: &'db Database,
    table: &'db Database::Table,
) -> Result<Vec<Vec<&'db Database::Column>>, LookupError> {
    let mut keys = Vec::new();
    for unique in table.unique_indices(database)? {
        if let Some(key) = simple_key(database, unique)? {
            keys.push(key);
        }
    }
    for index in table.indices(database)? {
        if index.is_unique()
            && index.is_valid(database)?
            && let Some(key) = simple_key(database, index)?
        {
            keys.push(key);
        }
    }
    Ok(keys)
}

/// Returns the columns of `index` when it has no predicate and holds no expression.
fn simple_key<'db, Database: DatabaseLike, Index: TableIndexLike<DB = Database>>(
    database: &'db Database,
    index: &'db Index,
) -> Result<Option<Vec<&'db Database::Column>>, LookupError> {
    Ok(if index.predicate().is_none() && index.is_simple(database)? {
        Some(index.columns(database)?.collect())
    } else {
        None
    })
}

/// Returns whether `columns` hold every column of the primary key or of a
/// unique key of `table`.
fn holds_key<Database: DatabaseLike>(
    database: &Database,
    table: &Database::Table,
    columns: &[&Database::Column],
) -> Result<bool, LookupError> {
    let mut primary = table.primary_key_columns(database)?.peekable();
    if primary.peek().is_some() && primary.all(|column| columns.contains(&column)) {
        return Ok(true);
    }
    Ok(unique_keys(database, table)?
        .iter()
        .any(|key| !key.is_empty() && key.iter().all(|column| columns.contains(column))))
}

/// Returns how a type name reads as one Mermaid attribute word. Unquoted
/// parts are lowercased, quoted parts keep their case and lose their quotes,
/// and the result is spelled by [`attribute_word`].
fn attribute_type(name: &str) -> String {
    let mut spelled = String::with_capacity(name.len());
    let mut quoted = false;
    let mut characters = name.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '"' if quoted && characters.next_if_eq(&'"').is_some() => spelled.push('"'),
            '"' => quoted = !quoted,
            character if quoted => spelled.push(character),
            character => spelled.push(character.to_ascii_lowercase()),
        }
    }
    attribute_word(&spelled).into_owned()
}

/// Returns `name` as one Mermaid attribute word, borrowed when it already is
/// one. Every character a word cannot hold becomes `_`, a name that cannot
/// open a word gains a leading `_`, and a name the lexer would read as the key
/// `PK`, `FK` or `UK` gains `_` after those two letters.
fn attribute_word(name: &str) -> Cow<'_, str> {
    if name.starts_with(opens_word) && name.chars().all(fits_word) && !reads_as_key(name) {
        return Cow::Borrowed(name);
    }
    let mut spelled: String =
        name.chars().map(|character| if fits_word(character) { character } else { '_' }).collect();
    if !spelled.starts_with(opens_word) {
        spelled.insert(0, '_');
    }
    if reads_as_key(&spelled) {
        spelled.insert(2, '_');
    }
    Cow::Owned(spelled)
}

/// Returns whether the Mermaid lexer reads `character` inside an attribute
/// word. Characters from `À` on count as letters, whitespace excepted.
fn fits_word(character: char) -> bool {
    character.is_ascii_alphanumeric()
        || matches!(character, '-' | '_' | '[' | ']' | '(' | ')' | '.' | ',' | '*')
        || is_wide_letter(character)
}

/// Returns whether the Mermaid lexer reads `character` as the first character
/// of an attribute word.
fn opens_word(character: char) -> bool {
    matches!(character, '*' | '_') || character.is_ascii_alphabetic() || is_wide_letter(character)
}

/// Returns whether the case-insensitive Mermaid lexer takes `character` for a
/// letter of its `\u00C0-\uFFFF` range, which `µ` reaches through its upper
/// case `Μ`.
fn is_wide_letter(character: char) -> bool {
    (character >= '\u{c0}' || character == 'µ')
        && !character.is_whitespace()
        && character != '\u{feff}'
}

/// Returns whether the Mermaid lexer reads the start of `word` as the key
/// `PK`, `FK` or `UK`, which its rule `\b(PK|FK|UK)\b` matches before any word.
fn reads_as_key(word: &str) -> bool {
    word.get(..2)
        .is_some_and(|prefix| ["pk", "fk", "uk"].iter().any(|key| prefix.eq_ignore_ascii_case(key)))
        && !word[2..]
            .chars()
            .next()
            .is_some_and(|character| character.is_ascii_alphanumeric() || character == '_')
}

/// Returns the comment of an attribute whose name was respelled from
/// `original`, which leads the comment so the drawing keeps the exact name.
fn named_comment(original: Option<&str>, comment: Option<String>) -> Option<String> {
    match (original, comment) {
        (Some(original), Some(comment)) => Some(format!("{original} · {comment}")),
        (Some(original), None) => Some(original.to_owned()),
        (None, comment) => comment,
    }
}

/// Returns the comment `column` carries under `comments`.
fn comment<Database: DatabaseLike>(
    database: &Database,
    column: &Database::Column,
    comments: Comments,
) -> Result<Option<String>, LookupError> {
    let documentation = || column.column_doc(database).map(|doc| doc.map(str::to_owned));
    let enumeration = || {
        column.data_type(database).enumeration(database).and_then(|enumeration| {
            let mut members = String::new();
            for member in enumeration.into_members() {
                if !members.is_empty() {
                    members.push_str(", ");
                }
                members.push_str(member.label());
            }
            (!members.is_empty()).then_some(members)
        })
    };
    Ok(match comments {
        Comments::Automatic => documentation()?.or_else(enumeration),
        Comments::Documentation => documentation()?,
        Comments::Enumerations => enumeration(),
        Comments::Hidden => None,
    })
}

/// Returns the edge `foreign_key` of `table` draws from `source` to
/// `destination`.
fn relationship<Database: DatabaseLike>(
    database: &Database,
    table: &Database::Table,
    foreign_key: &Database::ForeignKey,
    source: &Rc<ERNode>,
    destination: &Rc<ERNode>,
    labels: Labels,
) -> Result<EREdgeBuilder, Error> {
    let columns: Vec<_> = foreign_key.host_columns(database)?.collect();
    let mut nullable = false;
    for column in &columns {
        nullable |= column.is_nullable(database)?;
    }
    let column_list =
        || columns.iter().map(|column| column.stored_column_name()).collect::<Vec<_>>().join(", ");
    let label = match labels {
        Labels::Automatic => match foreign_key.constraint_doc(database)? {
            Some(documentation) => documentation.to_owned(),
            None => foreign_key.foreign_key_name().map_or_else(column_list, str::to_owned),
        },
        Labels::Columns => column_list(),
        Labels::Hidden => String::new(),
    };
    let referenced_table = foreign_key.referenced_table(database)?;
    let primary: Vec<_> = table.primary_key_columns(database)?.collect();
    let covered: Vec<_> = columns
        .iter()
        .zip(foreign_key.referenced_columns(database)?)
        .filter_map(|(host, referenced)| primary.contains(host).then_some(referenced))
        .collect();
    let identifying = !covered.is_empty() && holds_key(database, referenced_table, &covered)?;
    let unique = holds_key(database, table, &columns)?;
    let edge = EREdgeBuilder::default()
        .source(source.clone())?
        .destination(destination.clone())?
        .left_arrow_shape(if unique { ArrowShape::ZeroOrOne } else { ArrowShape::ZeroOrMore })?
        .right_arrow_shape(if nullable { ArrowShape::ZeroOrOne } else { ArrowShape::ExactlyOne })?
        .line_style(if identifying { LineStyle::Solid } else { LineStyle::Dashed });
    Ok(if label.is_empty() { edge } else { edge.label(label)? })
}

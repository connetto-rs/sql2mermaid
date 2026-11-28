#![doc = include_str!("../README.md")]

use std::collections::BTreeSet;

use mermaid_builder::prelude::{
    ArrowShape, DiagramBuilder, ERDiagram, ERDiagramBuilder, EREdgeBuilder, ERNodeBuilder,
    EdgeBuilder, EntityRelationshipAttribute, EntityRelationshipKey, LineStyle, NodeBuilder,
};
use sql_traits::{
    errors::LookupError,
    prelude::{ColumnLike, DataTypeLike, DatabaseLike, ForeignKeyLike, TableLike, TargetName},
    traits::{IndexLike, TableIndexLike},
};

/// A schema lookup or Mermaid construction failure.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The selected table at this zero-based position does not exist.
    #[error("selected table at position {position} does not exist")]
    MissingTable {
        /// Zero-based position in the selection.
        position: usize,
    },
    /// A schema accessor failed.
    #[error(transparent)]
    Lookup(#[from] LookupError),
    /// A table label or column attribute is invalid for Mermaid.
    #[error(transparent)]
    Node(#[from] mermaid_builder::NodeError),
    /// A relationship cannot be represented by Mermaid.
    #[error(transparent)]
    Edge(#[from] mermaid_builder::EdgeError),
    /// The diagram builder rejected a node or edge.
    #[error(transparent)]
    Diagram(#[from] mermaid_builder::Error),
}

/// Builds an entity diagram in selection order with primary and selected foreign key columns.
///
/// Type names are lowercased with spaces replaced by underscores.
///
/// # Errors
///
/// Returns [`Error`] for missing or ambiguous tables, failed schema lookups, or invalid Mermaid names.
pub fn diagram<Database: DatabaseLike>(
    database: &Database,
    selection: &[TargetName<'_>],
) -> Result<ERDiagram, Error> {
    let tables = selection
        .iter()
        .enumerate()
        .map(|(position, target)| {
            database
                .table_by_target(target.clone(), database.identifier_case())?
                .ok_or(Error::MissingTable { position })
        })
        .collect::<Result<Vec<_>, Error>>()?;
    let mut builder = ERDiagramBuilder::default();
    let mut nodes = Vec::with_capacity(tables.len());
    for table in &tables {
        let primary_columns: BTreeSet<_> = table.primary_key_columns(database)?.collect();
        let mut foreign_columns = BTreeSet::new();
        for foreign_key in table.foreign_keys(database)? {
            if tables.contains(&foreign_key.referenced_table(database)?) {
                foreign_columns.extend(foreign_key.host_columns(database)?);
            }
        }
        let label = table.stored_table_schema().map_or_else(
            || table.stored_table_name().into_owned(),
            |schema| format!("{schema}.{}", table.stored_table_name()),
        );
        let mut node = ERNodeBuilder::default().label(label)?;
        for column in table.columns(database)? {
            let primary = primary_columns.contains(column);
            let foreign = foreign_columns.contains(column);
            if !primary && !foreign {
                continue;
            }
            let type_name =
                column.data_type(database).name(database).to_lowercase().replace(' ', "_");
            let mut attribute = EntityRelationshipAttribute::new(
                type_name,
                column.stored_column_name().into_owned(),
            )?;
            if primary {
                attribute = attribute.with_key(EntityRelationshipKey::PrimaryKey);
            }
            if foreign {
                attribute = attribute.with_key(EntityRelationshipKey::ForeignKey);
            }
            node = node.attribute(attribute);
        }
        nodes.push(builder.node(node)?);
    }
    for (source, table) in tables.iter().enumerate() {
        for foreign_key in table.foreign_keys(database)? {
            let referenced = foreign_key.referenced_table(database)?;
            let Some(destination) = tables.iter().position(|table| *table == referenced) else {
                continue;
            };
            let columns: Vec<_> = foreign_key.host_columns(database)?.collect();
            let mut nullable = false;
            let mut label = String::new();
            for column in &columns {
                nullable |= column.is_nullable(database)?;
                if !label.is_empty() {
                    label.push_str(", ");
                }
                label.push_str(&column.stored_column_name());
            }
            let unique = columns_are_unique(database, *table, &columns)?;
            builder.edge(
                EREdgeBuilder::default()
                    .source(nodes[source].clone())?
                    .destination(nodes[destination].clone())?
                    .left_arrow_shape(if unique {
                        ArrowShape::ZeroOrOne
                    } else {
                        ArrowShape::ZeroOrMore
                    })?
                    .right_arrow_shape(if nullable {
                        ArrowShape::ZeroOrOne
                    } else {
                        ArrowShape::ExactlyOne
                    })?
                    .line_style(LineStyle::Solid)
                    .label(label)?,
            )?;
        }
    }
    Ok(builder.into())
}

/// Returns whether the referencing columns contain a complete primary or unique key.
fn columns_are_unique<Database: DatabaseLike>(
    database: &Database,
    table: &Database::Table,
    columns: &[&Database::Column],
) -> Result<bool, LookupError> {
    let mut primary = table.primary_key_columns(database)?.peekable();
    if primary.peek().is_some() && primary.all(|column| columns.contains(&column)) {
        return Ok(true);
    }
    for unique in table.unique_indices(database)? {
        if unique.predicate().is_some() {
            continue;
        }
        let mut unique_columns = unique.columns(database)?.peekable();
        if unique_columns.peek().is_some() && unique_columns.all(|column| columns.contains(&column))
        {
            return Ok(true);
        }
    }
    Ok(false)
}

#![doc = include_str!("../README.md")]

mod modules;
mod settings;
#[cfg(feature = "svg")]
pub mod svg;
mod tint;

use std::{borrow::Cow, collections::BTreeSet, rc::Rc};

use mermaid_builder::prelude::{
    ArrowShape, DiagramBuilder, ERDiagram, ERDiagramBuilder, EREdgeBuilder, ERNodeBuilder,
    EdgeBuilder, EntityRelationshipAttribute, EntityRelationshipKey, LineStyle, NodeBuilder,
    StyleClass, StyleClassBuilder, StyleProperty, Unit, entity_relationship_node::ERNode,
};
pub use modules::{Module, Modules, modules};
pub use settings::{Columns, Comments, Labels, OutsideReferences, Settings, SettingsBuilder};
use sql_traits::{
    errors::LookupError,
    prelude::{
        ColumnDefinition, ColumnLike, ColumnScope, DataStatementLike, DataTypeLike, DatabaseLike,
        ForeignKeyLike, QueryOutput, Relation, TableLike, ViewLike,
    },
    traits::{IndexLike, TableIndexLike},
};
use sqlparser::ast::Expr;
pub use tint::Tint;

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
    /// A view's or a tint's style class cannot be represented by Mermaid.
    #[error(transparent)]
    StyleClass(#[from] mermaid_builder::StyleClassError),
    /// The diagram builder rejected a node, an edge or the configuration.
    #[error(transparent)]
    Diagram(#[from] mermaid_builder::Error),
    /// The relation graph handed to Leiden could not be built.
    #[error(transparent)]
    Graph(#[from] geometric_traits::errors::builder::edges::EdgesBuilderError<modules::Graph>),
    /// Leiden refused the configuration, such as a resolution that is not
    /// finite and strictly positive.
    #[error(transparent)]
    Modules(#[from] geometric_traits::prelude::ModularityError),
}

/// Returns every table of `database`, then its views, then its materialized
/// views: the selection a whole-schema diagram draws.
pub fn relations<Database: DatabaseLike>(
    database: &Database,
) -> impl Iterator<Item = Relation<'_, Database>> {
    database
        .tables()
        .map(Relation::Table)
        .chain(database.views().map(Relation::View))
        .chain(database.materialized_views().map(Relation::MaterializedView))
}

/// Returns the entity label `relation` is drawn with: its name, schema
/// qualified when it declares a schema, and `(view)` or `(materialized view)`
/// after a view's. A sequence has none, since it is never drawn.
#[must_use]
pub fn label<Database: DatabaseLike>(relation: &Relation<'_, Database>) -> Option<String> {
    Entity::of(*relation).as_ref().map(Entity::label)
}

/// Builds an entity diagram of `relations` in the order given, drawn as
/// `settings` choose, each entity carrying the class of every one of `tints`
/// that names its label. Sequences in `relations` are left out.
///
/// # Errors
///
/// Returns [`Error`] for failed schema lookups, names Mermaid cannot read, a
/// relation given twice, or a tint class Mermaid cannot write or whose name
/// another class already holds.
pub fn diagram<'db, Database: DatabaseLike>(
    database: &'db Database,
    relations: impl IntoIterator<Item = Relation<'db, Database>>,
    settings: Settings,
    tints: &[Tint],
) -> Result<ERDiagram, Error> {
    let mut entities: Vec<Entity<'db, Database>> =
        relations.into_iter().filter_map(Entity::of).collect();
    let selected = entities.len();
    if settings.outside() == OutsideReferences::Stubs {
        for position in 0..selected {
            for referenced in entities[position].references(database)? {
                if !entities.iter().any(|entity| entity.is(&referenced)) {
                    entities.push(referenced);
                }
            }
        }
    }
    let mut builder = ERDiagramBuilder::default().configuration(settings.configuration())?;
    let view_class = if entities.iter().any(|entity| matches!(entity, Entity::View(_))) {
        let class = StyleClassBuilder::default()
            .name("view")?
            .property(StyleProperty::StrokeDasharray(5, 5))?;
        Some(builder.style_class(class)?)
    } else {
        None
    };
    let materialized_class =
        if entities.iter().any(|entity| matches!(entity, Entity::MaterializedView(_))) {
            let class = StyleClassBuilder::default()
                .name("materialized_view")?
                .property(StyleProperty::StrokeDasharray(2, 2))?
                .property(StyleProperty::StrokeWidth(Unit::Pixel(2)))?;
            Some(builder.style_class(class)?)
        } else {
            None
        };
    let mut tint_classes: Vec<Option<Rc<StyleClass>>> = vec![None; tints.len()];
    let mut nodes = Vec::with_capacity(entities.len());
    for (position, entity) in entities.iter().enumerate() {
        let label = entity.label();
        let mut node = ERNodeBuilder::default().label(label.as_str())?;
        if position < selected {
            for attribute in entity.attributes(database, settings)? {
                node = node.attribute(attribute);
            }
        }
        let class: Option<&Rc<StyleClass>> = match entity {
            Entity::Table(_) => None,
            Entity::View(_) => view_class.as_ref(),
            Entity::MaterializedView(_) => materialized_class.as_ref(),
        };
        if let Some(class) = class {
            node = node.style_class(class.clone())?;
        }
        for (tint, class) in tints.iter().zip(&mut tint_classes) {
            if tint.tints(&label) {
                let class = match class {
                    Some(class) => class.clone(),
                    None => class.insert(builder.style_class(tint.class().clone())?).clone(),
                };
                node = node.style_class(class)?;
            }
        }
        nodes.push(builder.node(node)?);
    }
    for (source, entity) in entities[..selected].iter().enumerate() {
        let node_of = |referenced: &Entity<'db, Database>| {
            entities
                .iter()
                .position(|entity| entity.is(referenced))
                .map(|position| &nodes[position])
        };
        if let Entity::Table(table) = entity {
            for foreign_key in table.foreign_keys(database)? {
                let Some(destination) =
                    node_of(&Entity::Table(foreign_key.referenced_table(database)?))
                else {
                    continue;
                };
                builder.edge(relationship(
                    database,
                    *table,
                    foreign_key,
                    &nodes[source],
                    destination,
                    settings.labels(),
                )?)?;
            }
        } else {
            for referenced in entity.references(database)? {
                if let Some(destination) = node_of(&referenced) {
                    builder.edge(reads(&nodes[source], destination, settings.labels())?)?;
                }
            }
        }
    }
    Ok(builder.into())
}

/// A relation the diagram draws as an entity.
enum Entity<'db, Database: DatabaseLike> {
    /// A table or a foreign table.
    Table(&'db Database::Table),
    /// A plain view.
    View(&'db Database::View),
    /// A materialized view.
    MaterializedView(&'db Database::MaterializedView),
}

impl<'db, Database: DatabaseLike> Entity<'db, Database> {
    /// Returns the entity `relation` is drawn as, or `None` for a sequence.
    fn of(relation: Relation<'db, Database>) -> Option<Self> {
        match relation {
            Relation::Table(table) | Relation::ForeignTable(table) => Some(Self::Table(table)),
            Relation::View(view) => Some(Self::View(view)),
            Relation::MaterializedView(view) => Some(Self::MaterializedView(view)),
            Relation::Sequence(_) => None,
        }
    }

    /// Tells whether `other` is this same relation.
    fn is(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Table(this), Self::Table(that)) => core::ptr::eq(*this, *that),
            (Self::View(this), Self::View(that)) => core::ptr::eq(*this, *that),
            (Self::MaterializedView(this), Self::MaterializedView(that)) => {
                core::ptr::eq(*this, *that)
            }
            _ => false,
        }
    }

    /// Returns the name of the relation, schema qualified when it declares a schema.
    fn name(&self) -> String {
        match *self {
            Self::Table(table) => {
                qualified(table.stored_table_schema(), &table.stored_table_name())
            }
            Self::View(view) => qualified(view.stored_view_schema(), &view.stored_view_name()),
            Self::MaterializedView(view) => {
                qualified(view.stored_view_schema(), &view.stored_view_name())
            }
        }
    }

    /// Returns the kind of relation as one Mermaid attribute word.
    fn kind(&self) -> &'static str {
        match self {
            Self::Table(_) => "table",
            Self::View(_) => "view",
            Self::MaterializedView(_) => "materialized_view",
        }
    }

    /// Returns the label the entity is titled with.
    fn label(&self) -> String {
        match self {
            Self::Table(_) => self.name(),
            Self::View(_) => format!("{} (view)", self.name()),
            Self::MaterializedView(_) => format!("{} (materialized view)", self.name()),
        }
    }

    /// Returns the relations this entity points at: the tables a table's
    /// foreign keys reference, or the tables and views a view's query reads,
    /// each once.
    fn references(&self, database: &'db Database) -> Result<Vec<Self>, LookupError> {
        let mut references: Vec<Self> = Vec::new();
        let mut add = |referenced: Self| {
            if !references.iter().any(|known| known.is(&referenced)) {
                references.push(referenced);
            }
        };
        match *self {
            Self::Table(table) => {
                for foreign_key in table.foreign_keys(database)? {
                    add(Self::Table(foreign_key.referenced_table(database)?));
                }
            }
            Self::View(view) => {
                view.definition()
                    .referenced_relations(database)?
                    .into_iter()
                    .filter_map(Self::of)
                    .for_each(add);
            }
            Self::MaterializedView(view) => {
                view.definition()
                    .referenced_relations(database)?
                    .into_iter()
                    .filter_map(Self::of)
                    .for_each(add);
            }
        }
        Ok(references)
    }

    /// Returns the attributes this entity draws under `settings`.
    fn attributes(
        &self,
        database: &Database,
        settings: Settings,
    ) -> Result<Vec<EntityRelationshipAttribute>, Error> {
        match *self {
            Self::Table(table) => attributes(database, table, settings),
            // A view has no keys, so a keys-only diagram draws none of its columns.
            Self::View(_) | Self::MaterializedView(_) if settings.columns() == Columns::Keys => {
                Ok(Vec::new())
            }
            Self::View(view) => view_attributes(database, view),
            Self::MaterializedView(view) => view_attributes(database, view),
        }
    }
}

/// Returns `name`, qualified by `schema` when there is one.
fn qualified(schema: Option<std::borrow::Cow<'_, str>>, name: &str) -> String {
    schema.map_or_else(|| name.to_owned(), |schema| format!("{schema}.{name}"))
}

/// Returns the attributes of `view`'s output columns, in output order. A
/// column the query takes from a table has that column's type, one written
/// as a cast has the cast type, and any other is `computed`.
fn view_attributes<Database: DatabaseLike, View: ViewLike<DB = Database>>(
    database: &Database,
    view: &View,
) -> Result<Vec<EntityRelationshipAttribute>, Error> {
    let scope = ColumnScope::from_query(view.definition(), database, database.identifier_case())?;
    let outputs =
        scope.scope_for_query(view.definition()).into_iter().flat_map(|root| root.outputs());
    let declared = view.declared_column_names();
    let mut attributes = Vec::new();
    for (position, output) in outputs.enumerate() {
        let QueryOutput::Column { name, definition, .. } = output else {
            continue;
        };
        let Some(name) =
            declared.get(position).map(|(name, _)| name.as_str()).or(name.map(|(name, _)| name))
        else {
            continue;
        };
        let kind = match definition {
            ColumnDefinition::Base { column, database, .. } => {
                attribute_type(&column.data_type(database).name(database))
            }
            ColumnDefinition::Expression { expression: Expr::Cast { data_type, .. }, .. } => {
                attribute_type(&data_type.to_string())
            }
            _ => "computed".to_owned(),
        };
        attributes.push(named_attribute(kind, name, None)?);
    }
    Ok(attributes)
}

/// Returns the edge from the view drawn as `source` to a relation its query
/// reads, drawn as `destination`. A view's dependency claims no row counts,
/// so both ends are zero or more and the line is dashed.
fn reads(
    source: &Rc<ERNode>,
    destination: &Rc<ERNode>,
    labels: Labels,
) -> Result<EREdgeBuilder, Error> {
    let edge = EREdgeBuilder::default()
        .source(source.clone())?
        .destination(destination.clone())?
        .left_arrow_shape(ArrowShape::ZeroOrMore)?
        .right_arrow_shape(ArrowShape::ZeroOrMore)?
        .line_style(LineStyle::Dashed);
    Ok(if labels == Labels::Hidden { edge } else { edge.label("reads")? })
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
        let mut attribute = named_attribute(
            attribute_type(&column.data_type(database).name(database)),
            &column.stored_column_name(),
            comment(database, column, settings.comments())?,
        )?;
        for (marked, key) in keys {
            if marked {
                attribute = attribute.with_key(key);
            }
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

/// Returns the attribute `kind name` carrying `comment`. A name that is no
/// attribute word is drawn as [`attribute_word`] respells it, and its exact
/// spelling leads the comment so the drawing keeps it.
pub(crate) fn named_attribute(
    kind: impl Into<String>,
    name: &str,
    comment: Option<String>,
) -> Result<EntityRelationshipAttribute, Error> {
    let word = attribute_word(name);
    let comment = match (&word, comment) {
        (Cow::Borrowed(_), comment) => comment,
        (Cow::Owned(_), Some(comment)) => Some(format!("{name} · {comment}")),
        (Cow::Owned(_), None) => Some(name.to_owned()),
    };
    let attribute = EntityRelationshipAttribute::new(kind, word)?;
    Ok(match comment {
        Some(comment) => attribute.with_comment(comment),
        None => attribute,
    })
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

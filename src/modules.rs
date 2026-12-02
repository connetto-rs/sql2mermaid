//! Leiden modules of a selection of relations, and the overview diagram of them.

use std::collections::BTreeMap;

use geometric_traits::prelude::{
    EdgesBuilder, GenericEdgesBuilder, Leiden, LeidenConfig, ValuedCSR2D,
};
use mermaid_builder::prelude::{
    ArrowShape, DiagramBuilder, ERDiagram, ERDiagramBuilder, EREdgeBuilder, ERNodeBuilder,
    EdgeBuilder, EntityRelationshipAttribute, LineStyle, NodeBuilder,
};
use sql_traits::prelude::{DatabaseLike, Relation};

use crate::{Entity, Error, Labels, Settings};

/// The undirected relation graph Leiden clusters, weighted by link count.
pub(crate) type Graph = ValuedCSR2D<usize, usize, usize, f64>;

/// Relations Leiden clustered together, or the relations without links.
pub struct Module<'db, Database: DatabaseLike> {
    name: String,
    relations: Vec<Relation<'db, Database>>,
    unlinked: bool,
}

impl<'db, Database: DatabaseLike> Module<'db, Database> {
    /// The name of the module that pools the relations without links.
    pub const UNLINKED: &'static str = "Unlinked";

    /// Returns the label of the member with the most links, which names the
    /// module, or [`Self::UNLINKED`] for the relations without links.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the members, in the order the selection gave them.
    #[must_use]
    pub fn relations(&self) -> &[Relation<'db, Database>] {
        &self.relations
    }

    /// Returns whether the module pools the relations that neither reference
    /// nor are referenced by another relation of the selection.
    #[must_use]
    pub fn is_unlinked(&self) -> bool {
        self.unlinked
    }
}

/// A selection split into modules, largest first, then the relations without
/// links pooled into one last module.
pub struct Modules<'db, Database: DatabaseLike> {
    modules: Vec<Module<'db, Database>>,
    /// Link counts between two modules, keyed by their positions, lower first.
    links: BTreeMap<(usize, usize), u32>,
}

impl<'db, Database: DatabaseLike> Modules<'db, Database> {
    /// Returns the modules, largest first, equal sizes in order of their first
    /// member, then the module of the relations without links, if any.
    #[must_use]
    pub fn as_slice(&self) -> &[Module<'db, Database>] {
        &self.modules
    }

    /// Builds a diagram with one entity per module, listing its members, and
    /// one dashed edge per pair of linked modules, labelled with the number of
    /// foreign keys and view reads between them.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] when a module name cannot be written in Mermaid.
    pub fn overview(&self, settings: Settings) -> Result<ERDiagram, Error> {
        let mut builder = ERDiagramBuilder::default().configuration(settings.configuration())?;
        let mut nodes = Vec::with_capacity(self.modules.len());
        for module in &self.modules {
            let mut node = ERNodeBuilder::default().label(module.name.clone())?;
            for entity in module.relations.iter().copied().filter_map(Entity::of) {
                let name = entity.name();
                let attribute =
                    match EntityRelationshipAttribute::new(entity.kind(), name.as_str()) {
                        Ok(attribute) => attribute,
                        Err(_) => EntityRelationshipAttribute::new(entity.kind(), "name")?
                            .with_comment(name),
                    };
                node = node.attribute(attribute);
            }
            nodes.push(builder.node(node)?);
        }
        for (&(left, right), &count) in &self.links {
            let edge = EREdgeBuilder::default()
                .source(nodes[left].clone())?
                .destination(nodes[right].clone())?
                .left_arrow_shape(ArrowShape::ZeroOrMore)?
                .right_arrow_shape(ArrowShape::ZeroOrMore)?
                .line_style(LineStyle::Dashed);
            let edge = match (settings.labels(), count) {
                (Labels::Hidden, _) => edge,
                (_, 1) => edge.label("1 link")?,
                (_, count) => edge.label(format!("{count} links"))?,
            };
            builder.edge(edge)?;
        }
        Ok(builder.into())
    }
}

/// Splits `relations` into Leiden modules of the graph their foreign keys and
/// view reads form. A larger `resolution` gives more, smaller modules.
/// Relations without links to another relation of the selection are pooled
/// into one last module rather than becoming a module each.
/// Sequences in `relations` are left out, and the split is the same on every run.
///
/// # Errors
///
/// Returns [`Error`] for failed schema lookups, or when `resolution` is not
/// finite and strictly positive.
pub fn modules<'db, Database: DatabaseLike>(
    database: &'db Database,
    relations: impl IntoIterator<Item = Relation<'db, Database>>,
    resolution: f64,
) -> Result<Modules<'db, Database>, Error> {
    let members: Vec<(Relation<'db, Database>, Entity<'db, Database>)> = relations
        .into_iter()
        .filter_map(|relation| Entity::of(relation).map(|entity| (relation, entity)))
        .collect();
    let mut pairs: BTreeMap<(usize, usize), u32> = BTreeMap::new();
    for (source, (_, entity)) in members.iter().enumerate() {
        for referenced in entity.references(database)? {
            let Some(destination) = members.iter().position(|(_, member)| member.is(referenced))
            else {
                continue;
            };
            if destination != source {
                *pairs.entry((source.min(destination), source.max(destination))).or_default() += 1;
            }
        }
    }
    let mut degrees = vec![0_u32; members.len()];
    let mut arcs = Vec::with_capacity(pairs.len() * 2);
    for (&(left, right), &count) in &pairs {
        degrees[left] += count;
        degrees[right] += count;
        arcs.push((left, right, f64::from(count)));
        arcs.push((right, left, f64::from(count)));
    }
    arcs.sort_unstable_by_key(|&(source, destination, _)| (source, destination));
    let graph = GenericEdgesBuilder::<_, Graph>::default()
        .expected_number_of_edges(arcs.len())
        .expected_shape((members.len(), members.len()))
        .edges(arcs.into_iter())
        .build()?;
    let result =
        Leiden::<usize>::leiden(&graph, &LeidenConfig { resolution, ..LeidenConfig::default() })?;

    let mut communities: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut unlinked = Vec::new();
    for (position, &community) in result.final_partition().iter().enumerate() {
        if degrees[position] == 0 {
            unlinked.push(position);
            continue;
        }
        match communities.iter_mut().find(|(known, _)| *known == community) {
            Some((_, positions)) => positions.push(position),
            None => communities.push((community, vec![position])),
        }
    }
    // A stable sort keeps equal sizes in order of their first member.
    communities.sort_by_key(|(_, positions)| core::cmp::Reverse(positions.len()));

    let mut module_of = vec![0; members.len()];
    let mut modules = Vec::with_capacity(communities.len() + 1);
    for (index, (_, positions)) in communities.into_iter().enumerate() {
        let hub = positions
            .iter()
            .copied()
            .min_by_key(|&position| (core::cmp::Reverse(degrees[position]), position))
            .unwrap_or_default();
        for &position in &positions {
            module_of[position] = index;
        }
        modules.push(Module {
            name: members[hub].1.label(),
            relations: positions.into_iter().map(|position| members[position].0).collect(),
            unlinked: false,
        });
    }
    if !unlinked.is_empty() {
        modules.push(Module {
            name: Module::<Database>::UNLINKED.to_owned(),
            relations: unlinked.into_iter().map(|position| members[position].0).collect(),
            unlinked: true,
        });
    }
    let mut links: BTreeMap<(usize, usize), u32> = BTreeMap::new();
    for (&(left, right), &count) in &pairs {
        let (left, right) = (module_of[left], module_of[right]);
        if left != right {
            *links.entry((left.min(right), left.max(right))).or_default() += count;
        }
    }
    Ok(Modules { modules, links })
}

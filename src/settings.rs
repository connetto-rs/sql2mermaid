//! What a diagram draws, each choice with the default that suits a whole schema.

use mermaid_builder::prelude::{
    ConfigurationBuilder, Direction, ERDiagramConfigurationBuilder, Look, Theme,
};

/// Which columns a table draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Columns {
    /// Every column, in declaration order.
    #[default]
    All,
    /// Only the columns marked `PK`, `FK` or `UK`, in declaration order.
    Keys,
}

/// What a column carries as its attribute comment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Comments {
    /// The `COMMENT ON COLUMN` text when the column has one, else the members
    /// of its enum type.
    #[default]
    Automatic,
    /// Only the `COMMENT ON COLUMN` text.
    Documentation,
    /// Only the members of the column's enum type, comma separated.
    Enumerations,
    /// No comment.
    Hidden,
}

/// How a foreign key to a table outside the selection is drawn.
///
/// Its columns keep the `FK` marker either way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum OutsideReferences {
    /// The referenced table is drawn without attributes after the selected
    /// tables, in order of first reference, and the edge reaches it.
    #[default]
    Stubs,
    /// Neither the referenced table nor the edge is drawn.
    Hidden,
}

/// What labels a relationship.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Labels {
    /// The `COMMENT ON CONSTRAINT` text, else the constraint name when the SQL
    /// declares one, else the referencing columns.
    #[default]
    Automatic,
    /// The referencing columns, comma separated.
    Columns,
    /// No label.
    Hidden,
}

/// The choices [`diagram`](crate::diagram) draws with, made through
/// [`SettingsBuilder`].
///
/// # Examples
///
/// ```rust
/// use sql2mermaid::{Columns, Labels, Settings, SettingsBuilder};
///
/// let settings = SettingsBuilder::default().columns(Columns::Keys).build();
/// assert_eq!(settings.columns(), Columns::Keys);
/// assert_eq!(settings.labels(), Labels::Automatic);
///
/// let changed = SettingsBuilder::from(settings).labels(Labels::Hidden).build();
/// assert_eq!(changed.columns(), Columns::Keys);
/// assert_eq!(changed.labels(), Labels::Hidden);
/// assert_eq!(Settings::default(), SettingsBuilder::default().build());
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Settings {
    /// Which columns a table draws.
    columns: Columns,
    /// What a column carries as its comment.
    comments: Comments,
    /// How foreign keys leaving the selection are drawn.
    outside: OutsideReferences,
    /// What labels a relationship.
    labels: Labels,
    /// The direction the diagram is laid out in.
    direction: Direction,
    /// The Mermaid theme, written only when set.
    theme: Option<Theme>,
    /// The Mermaid look, written only when set.
    look: Option<Look>,
}

impl Settings {
    /// Returns which columns a table draws.
    #[must_use]
    pub const fn columns(&self) -> Columns {
        self.columns
    }

    /// Returns what a column carries as its comment.
    #[must_use]
    pub const fn comments(&self) -> Comments {
        self.comments
    }

    /// Returns how foreign keys leaving the selection are drawn.
    #[must_use]
    pub const fn outside(&self) -> OutsideReferences {
        self.outside
    }

    /// Returns what labels a relationship.
    #[must_use]
    pub const fn labels(&self) -> Labels {
        self.labels
    }

    /// Returns the direction the diagram is laid out in.
    #[must_use]
    pub const fn direction(&self) -> Direction {
        self.direction
    }

    /// Returns the Mermaid theme, or `None` when the diagram leaves it to the renderer.
    #[must_use]
    pub const fn theme(&self) -> Option<Theme> {
        self.theme
    }

    /// Returns the Mermaid look, or `None` when the diagram leaves it to the renderer.
    #[must_use]
    pub const fn look(&self) -> Option<Look> {
        self.look
    }

    /// Returns the diagram configuration these settings write.
    pub(crate) fn configuration(self) -> ERDiagramConfigurationBuilder {
        let builder = ERDiagramConfigurationBuilder::default().direction(self.direction);
        let builder = match self.theme {
            Some(theme) => builder.theme(theme),
            None => builder,
        };
        match self.look {
            Some(look) => builder.look(look),
            None => builder,
        }
    }
}

/// Builds [`Settings`], starting from the defaults or from existing settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SettingsBuilder {
    /// The settings being built.
    settings: Settings,
}

impl From<Settings> for SettingsBuilder {
    fn from(settings: Settings) -> Self {
        Self { settings }
    }
}

impl SettingsBuilder {
    /// Sets which columns a table draws.
    #[must_use]
    pub const fn columns(mut self, columns: Columns) -> Self {
        self.settings.columns = columns;
        self
    }

    /// Sets what a column carries as its comment.
    #[must_use]
    pub const fn comments(mut self, comments: Comments) -> Self {
        self.settings.comments = comments;
        self
    }

    /// Sets how foreign keys leaving the selection are drawn.
    #[must_use]
    pub const fn outside(mut self, outside: OutsideReferences) -> Self {
        self.settings.outside = outside;
        self
    }

    /// Sets what labels a relationship.
    #[must_use]
    pub const fn labels(mut self, labels: Labels) -> Self {
        self.settings.labels = labels;
        self
    }

    /// Sets the direction the diagram is laid out in.
    #[must_use]
    pub const fn direction(mut self, direction: Direction) -> Self {
        self.settings.direction = direction;
        self
    }

    /// Sets the Mermaid theme the diagram is written in.
    #[must_use]
    pub const fn theme(mut self, theme: Theme) -> Self {
        self.settings.theme = Some(theme);
        self
    }

    /// Sets the Mermaid look the diagram is written in.
    #[must_use]
    pub const fn look(mut self, look: Look) -> Self {
        self.settings.look = Some(look);
        self
    }

    /// Returns the settings.
    #[must_use]
    pub const fn build(self) -> Settings {
        self.settings
    }
}

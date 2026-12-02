//! Contracts for splitting a schema into Leiden modules and drawing their overview.

use mermaid_builder::prelude::Theme;
use sql_traits::prelude::ParserDB;
use sql2mermaid::{Labels, Settings, SettingsBuilder};
use sqlparser::dialect::PostgreSqlDialect;

#[derive(Debug, thiserror::Error)]
enum TestError {
    #[error(transparent)]
    Parse(#[from] sql_traits::errors::Error),
    #[error(transparent)]
    Diagram(#[from] sql2mermaid::Error),
}

/// Two stars, around `users` and around `orders`, joined by one foreign key.
const TWO_STARS: &str = "CREATE TABLE users (id INT PRIMARY KEY);
    CREATE TABLE sessions (id INT PRIMARY KEY, user_id INT REFERENCES users);
    CREATE TABLE tokens (id INT PRIMARY KEY, user_id INT REFERENCES users);
    CREATE TABLE profiles (id INT PRIMARY KEY, user_id INT REFERENCES users);
    CREATE TABLE orders (id INT PRIMARY KEY, user_id INT REFERENCES users);
    CREATE TABLE order_lines (id INT PRIMARY KEY, order_id INT REFERENCES orders);
    CREATE TABLE payments (id INT PRIMARY KEY, order_id INT REFERENCES orders);
    CREATE TABLE shipments (id INT PRIMARY KEY, order_id INT REFERENCES orders);";

/// [`TWO_STARS`] with two tables that reference nothing and nothing references.
const TWO_STARS_AND_LONERS: &str = "CREATE TABLE users (id INT PRIMARY KEY);
    CREATE TABLE sessions (id INT PRIMARY KEY, user_id INT REFERENCES users);
    CREATE TABLE tokens (id INT PRIMARY KEY, user_id INT REFERENCES users);
    CREATE TABLE profiles (id INT PRIMARY KEY, user_id INT REFERENCES users);
    CREATE TABLE orders (id INT PRIMARY KEY, user_id INT REFERENCES users);
    CREATE TABLE order_lines (id INT PRIMARY KEY, order_id INT REFERENCES orders);
    CREATE TABLE payments (id INT PRIMARY KEY, order_id INT REFERENCES orders);
    CREATE TABLE shipments (id INT PRIMARY KEY, order_id INT REFERENCES orders);
    CREATE TABLE audit_log (id INT PRIMARY KEY, parent_id INT REFERENCES audit_log);
    CREATE TABLE settings (name TEXT PRIMARY KEY, value TEXT);";

/// [`TWO_STARS`] with a second link between the stars and a view reading a
/// materialized view.
const TWO_STARS_AND_VIEWS: &str = "CREATE TABLE users (id INT PRIMARY KEY);
    CREATE TABLE sessions (id INT PRIMARY KEY, user_id INT REFERENCES users);
    CREATE TABLE tokens (id INT PRIMARY KEY, user_id INT REFERENCES users);
    CREATE TABLE profiles (id INT PRIMARY KEY, user_id INT REFERENCES users);
    CREATE TABLE orders (id INT PRIMARY KEY, user_id INT REFERENCES users);
    CREATE TABLE order_lines (id INT PRIMARY KEY, order_id INT REFERENCES orders);
    CREATE TABLE payments (id INT PRIMARY KEY, order_id INT REFERENCES orders, payer_id INT REFERENCES users);
    CREATE TABLE shipments (id INT PRIMARY KEY, order_id INT REFERENCES orders);
    CREATE MATERIALIZED VIEW order_totals AS SELECT order_id FROM order_lines;
    CREATE VIEW big_orders AS SELECT order_id FROM order_totals;";

/// Returns each module of `schema` as its name and the labels of its relations.
fn split(schema: &str, resolution: f64) -> Result<Vec<(String, Vec<String>)>, TestError> {
    let database = ParserDB::parse::<PostgreSqlDialect>(schema)?;
    let modules = sql2mermaid::modules(&database, sql2mermaid::relations(&database), resolution)?;
    Ok(modules
        .as_slice()
        .iter()
        .map(|module| {
            let labels = module.relations().iter().filter_map(sql2mermaid::label).collect();
            (module.name().to_owned(), labels)
        })
        .collect())
}

/// Draws the overview of the modules of `schema`.
fn overview(schema: &str, settings: Settings) -> Result<String, TestError> {
    let database = ParserDB::parse::<PostgreSqlDialect>(schema)?;
    let modules = sql2mermaid::modules(&database, sql2mermaid::relations(&database), 1.0)?;
    Ok(modules.overview(settings)?.to_string())
}

/// Returns `labels` as owned strings.
fn owned(labels: &[&str]) -> Vec<String> {
    labels.iter().map(|label| (*label).to_owned()).collect()
}

#[test]
fn loosely_joined_clusters_become_modules_named_after_their_hubs() -> Result<(), TestError> {
    assert_eq!(
        split(TWO_STARS, 1.0)?,
        [
            ("orders".to_owned(), owned(&["order_lines", "orders", "payments", "shipments"])),
            ("users".to_owned(), owned(&["profiles", "sessions", "tokens", "users"])),
        ]
    );
    Ok(())
}

#[test]
fn the_overview_lists_each_module_and_counts_the_links_between_them() -> Result<(), TestError> {
    assert_eq!(
        overview(TWO_STARS, Settings::default())?,
        "erDiagram\n  direction LR\n  v0[\"orders\"] {\n      table order_lines\n      table orders\n      table payments\n      table shipments\n  }\n  v1[\"users\"] {\n      table profiles\n      table sessions\n      table tokens\n      table users\n  }\n  v0 }o..o{ v1 : \"1 link\"\n"
    );
    Ok(())
}

#[test]
fn the_overview_names_each_member_kind_and_sums_parallel_links() -> Result<(), TestError> {
    assert_eq!(
        overview(TWO_STARS_AND_VIEWS, Settings::default())?,
        "erDiagram\n  direction LR\n  v0[\"users\"] {\n      table profiles\n      table sessions\n      table tokens\n      table users\n  }\n  v1[\"order_lines\"] {\n      table order_lines\n      view big_orders\n      materialized_view order_totals\n  }\n  v2[\"orders\"] {\n      table orders\n      table payments\n      table shipments\n  }\n  v0 }o..o{ v2 : \"2 links\"\n  v1 }o..o{ v2 : \"1 link\"\n"
    );
    Ok(())
}

#[test]
fn links_leaving_the_selection_are_left_out() -> Result<(), TestError> {
    let database = ParserDB::parse::<PostgreSqlDialect>(TWO_STARS)?;
    let selection = sql2mermaid::relations(&database)
        .filter(|relation| sql2mermaid::label(relation).as_deref() != Some("users"));
    let modules = sql2mermaid::modules(&database, selection, 1.0)?;
    assert_eq!(
        modules.overview(Settings::default())?.to_string(),
        "erDiagram\n  direction LR\n  v0[\"orders\"] {\n      table order_lines\n      table orders\n      table payments\n      table shipments\n  }\n  v1[\"Unlinked\"] {\n      table profiles\n      table sessions\n      table tokens\n  }\n"
    );
    Ok(())
}

#[test]
fn hidden_labels_leave_the_overview_links_unlabelled() -> Result<(), TestError> {
    let settings = SettingsBuilder::default().labels(Labels::Hidden).build();
    assert!(overview(TWO_STARS, settings)?.ends_with("  v0 }o..o{ v1 : \"\"\n"));
    Ok(())
}

#[test]
fn the_overview_is_written_in_the_chosen_theme() -> Result<(), TestError> {
    let settings = SettingsBuilder::default().theme(Theme::Forest).build();
    let drawn = overview(TWO_STARS, settings)?;
    assert!(drawn.starts_with("---\nconfig:\n  theme: forest\n---\nerDiagram\n"), "{drawn}");
    Ok(())
}

#[test]
fn the_overview_lists_a_member_whose_name_is_no_mermaid_word() -> Result<(), TestError> {
    let schema = format!(
        "{TWO_STARS}\n    CREATE TABLE \"order items\" (id INT PRIMARY KEY, order_id INT REFERENCES orders);"
    );
    let drawn = overview(&schema, Settings::default())?;
    assert!(drawn.contains("\n      table order_items \"order items\"\n"), "{drawn}");
    Ok(())
}

#[test]
fn views_join_the_module_of_what_they_read() -> Result<(), TestError> {
    let schema = format!("{TWO_STARS} CREATE VIEW recent_payments AS SELECT id FROM payments;");
    let modules = split(&schema, 1.0)?;
    let view = "recent_payments (view)".to_owned();
    let Some((_, members)) = modules.iter().find(|(_, members)| members.contains(&view)) else {
        panic!("the view is in no module of {modules:?}");
    };
    assert!(members.contains(&"payments".to_owned()), "{modules:?}");
    Ok(())
}

#[test]
fn relations_without_links_pool_into_one_last_module() -> Result<(), TestError> {
    assert_eq!(
        split(TWO_STARS_AND_LONERS, 1.0)?,
        [
            ("orders".to_owned(), owned(&["order_lines", "orders", "payments", "shipments"])),
            ("users".to_owned(), owned(&["profiles", "sessions", "tokens", "users"])),
            ("Unlinked".to_owned(), owned(&["audit_log", "settings"])),
        ]
    );
    let database = ParserDB::parse::<PostgreSqlDialect>(TWO_STARS_AND_LONERS)?;
    let modules = sql2mermaid::modules(&database, sql2mermaid::relations(&database), 1.0)?;
    let pooled: Vec<bool> =
        modules.as_slice().iter().map(sql2mermaid::Module::is_unlinked).collect();
    assert_eq!(pooled, [false, false, true]);
    Ok(())
}

#[test]
fn the_unlinked_module_has_no_links_in_the_overview() -> Result<(), TestError> {
    let drawn = overview(TWO_STARS_AND_LONERS, Settings::default())?;
    assert!(
        drawn.contains("  v2[\"Unlinked\"] {\n      table audit_log\n      table settings\n  }\n"),
        "{drawn}"
    );
    assert!(drawn.ends_with("  }\n  v0 }o..o{ v1 : \"1 link\"\n"), "{drawn}");
    Ok(())
}

#[test]
fn a_schema_without_links_is_one_unlinked_module() -> Result<(), TestError> {
    let modules = split("CREATE TABLE a (id INT); CREATE TABLE b (id INT);", 1.0)?;
    assert_eq!(modules, [("Unlinked".to_owned(), owned(&["a", "b"]))]);
    Ok(())
}

#[test]
fn a_resolution_that_is_not_positive_is_an_error() {
    let result = split(TWO_STARS, 0.0);
    assert!(
        matches!(result, Err(TestError::Diagram(sql2mermaid::Error::Modules(_)))),
        "{result:?}"
    );
}

//! Schemas shown as pills, each loading one kind of diagram in one click.

use crate::render::Dialect;

/// Which Font Awesome glyph a pill shows. The concrete `Icon` is resolved in
/// `main.rs`, which owns the `dioxus-free-icons` dependency.
#[derive(Clone, Copy)]
pub enum ExampleIcon {
    /// A blog.
    Blog,
    /// A shop.
    Shop,
    /// An organisation chart.
    Organisation,
    /// Several schemas.
    Schemas,
    /// SQLite.
    Sqlite,
    /// MySQL.
    MySql,
    /// Views reading tables and one another.
    Views,
}

/// A named example schema.
pub struct Example {
    /// Pill label.
    pub label: &'static str,
    /// Tooltip describing what the example shows.
    pub description: &'static str,
    /// Pill glyph.
    pub icon: ExampleIcon,
    /// The dialect the SQL is written in.
    pub dialect: Dialect,
    /// The SQL loaded into the editor.
    pub sql: &'static str,
}

const BLOG: &str = "CREATE TABLE users (id INT PRIMARY KEY, email TEXT NOT NULL UNIQUE);
CREATE TABLE posts (id INT PRIMARY KEY, author_id INT NOT NULL REFERENCES users, title TEXT);
CREATE TABLE likes (post_id INT REFERENCES posts, user_id INT REFERENCES users,
                    PRIMARY KEY (post_id, user_id));
";

const SHOP: &str = "-- Enum members and COMMENT ON text become attribute comments.
CREATE TYPE order_status AS ENUM ('pending', 'paid', 'shipped');

CREATE TABLE customers (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    email TEXT NOT NULL UNIQUE
);
COMMENT ON COLUMN customers.email IS 'Where receipts are sent';

CREATE TABLE products (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name TEXT NOT NULL,
    price_cents INTEGER NOT NULL
);

CREATE TABLE orders (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    customer_id BIGINT NOT NULL REFERENCES customers (id),
    status order_status NOT NULL DEFAULT 'pending'
);

CREATE TABLE order_lines (
    order_id BIGINT REFERENCES orders (id),
    product_id BIGINT REFERENCES products (id),
    quantity INTEGER NOT NULL,
    PRIMARY KEY (order_id, product_id)
);
";

const ORGANISATION: &str = "-- A table may reference itself, and a key may span several columns.
CREATE TABLE departments (
    company_id INT,
    code TEXT,
    name TEXT NOT NULL,
    PRIMARY KEY (company_id, code)
);

CREATE TABLE employees (
    id INT PRIMARY KEY,
    manager_id INT REFERENCES employees (id),
    company_id INT NOT NULL,
    department_code TEXT NOT NULL,
    FOREIGN KEY (company_id, department_code) REFERENCES departments (company_id, code)
);
";

const SCHEMAS: &str = "-- Tables keep their schema in the diagram.
CREATE SCHEMA auth;
CREATE SCHEMA billing;

CREATE TABLE auth.users (
    id UUID PRIMARY KEY,
    email TEXT NOT NULL UNIQUE
);

CREATE TABLE auth.sessions (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES auth.users (id),
    expires_at TIMESTAMPTZ NOT NULL
);

CREATE TABLE billing.invoices (
    id BIGINT PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES auth.users (id),
    total NUMERIC(12, 2) NOT NULL
);
";

const SQLITE: &str = "CREATE TABLE artists (
    ArtistId INTEGER PRIMARY KEY AUTOINCREMENT,
    Name TEXT NOT NULL
);

CREATE TABLE albums (
    AlbumId INTEGER PRIMARY KEY AUTOINCREMENT,
    Title TEXT NOT NULL,
    ArtistId INTEGER NOT NULL,
    FOREIGN KEY (ArtistId) REFERENCES artists (ArtistId) ON DELETE CASCADE
);

CREATE TABLE tracks (
    TrackId INTEGER PRIMARY KEY,
    AlbumId INTEGER REFERENCES albums (AlbumId),
    Name TEXT NOT NULL,
    Milliseconds INTEGER NOT NULL
);
";

const MYSQL: &str = "CREATE TABLE `authors` (
    `id` INT UNSIGNED NOT NULL AUTO_INCREMENT,
    -- Shown on the cover
    `name` VARCHAR(120) NOT NULL,
    PRIMARY KEY (`id`)
) ENGINE=InnoDB;

CREATE TABLE `books` (
    `id` INT UNSIGNED NOT NULL AUTO_INCREMENT,
    `author_id` INT UNSIGNED NOT NULL,
    `format` ENUM('hardcover', 'paperback', 'ebook') NOT NULL,
    PRIMARY KEY (`id`),
    CONSTRAINT `books_author` FOREIGN KEY (`author_id`) REFERENCES `authors` (`id`)
) ENGINE=InnoDB;
";

const VIEWS: &str = "-- Views show their output columns and the relations their query reads.
CREATE TABLE customers (
    id INT PRIMARY KEY,
    name TEXT NOT NULL,
    country TEXT NOT NULL
);

CREATE TABLE orders (
    id INT PRIMARY KEY,
    customer_id INT NOT NULL REFERENCES customers (id),
    total NUMERIC(10, 2) NOT NULL,
    placed_at TIMESTAMPTZ NOT NULL
);

CREATE VIEW customer_totals AS
    SELECT c.id, c.name, sum(o.total) AS spent, count(*) AS order_count
    FROM customers c JOIN orders o ON o.customer_id = c.id
    GROUP BY c.id, c.name;

CREATE VIEW big_spenders AS
    SELECT name, spent FROM customer_totals WHERE spent > 1000;

CREATE MATERIALIZED VIEW daily_sales AS
    SELECT placed_at::date AS day, sum(total) AS revenue
    FROM orders GROUP BY 1;
";

/// Every example, in the order the pills show them. The first loads on open.
pub const EXAMPLES: &[Example] = &[
    Example {
        label: "Blog",
        description: "Users, posts and likes, with a composite primary key.",
        icon: ExampleIcon::Blog,
        dialect: Dialect::PostgreSql,
        sql: BLOG,
    },
    Example {
        label: "Shop",
        description: "An enum and a COMMENT ON, drawn as attribute comments.",
        icon: ExampleIcon::Shop,
        dialect: Dialect::PostgreSql,
        sql: SHOP,
    },
    Example {
        label: "Org chart",
        description: "A self-referencing table and a foreign key over two columns.",
        icon: ExampleIcon::Organisation,
        dialect: Dialect::PostgreSql,
        sql: ORGANISATION,
    },
    Example {
        label: "Schemas",
        description: "Tables in two schemas, referencing across them.",
        icon: ExampleIcon::Schemas,
        dialect: Dialect::PostgreSql,
        sql: SCHEMAS,
    },
    Example {
        label: "SQLite",
        description: "A music catalogue in SQLite.",
        icon: ExampleIcon::Sqlite,
        dialect: Dialect::Sqlite,
        sql: SQLITE,
    },
    Example {
        label: "MySQL",
        description: "Backquoted names, a column comment and an inline enum, in MySQL.",
        icon: ExampleIcon::MySql,
        dialect: Dialect::MySql,
        sql: MYSQL,
    },
    Example {
        label: "Views",
        description: "Views and a materialized view, reading tables and one another.",
        icon: ExampleIcon::Views,
        dialect: Dialect::PostgreSql,
        sql: VIEWS,
    },
];

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use sql2mermaid::Settings;

    use super::EXAMPLES;
    use crate::render::{Drawing, Painter, Views, draw};

    /// Draws the example labelled `label` with the default settings.
    fn drawing(label: &str, painter: &Painter) -> Drawing {
        let Some(example) = EXAMPLES.iter().find(|example| example.label == label) else {
            panic!("no example is labelled {label}");
        };
        match draw(
            example.sql,
            example.dialect,
            Settings::default(),
            Views::Drawn,
            &BTreeSet::new(),
            painter,
        ) {
            Ok(drawing) => drawing,
            Err(error) => panic!("the {label} example does not draw: {error}"),
        }
    }

    #[test]
    fn every_example_draws_each_of_its_relations() {
        let Ok(painter) = Painter::new() else { panic!("the bundled font does not load") };
        for (label, relations) in [
            ("Blog", &["likes", "posts", "users"][..]),
            ("Shop", &["customers", "order_lines", "orders", "products"]),
            ("Org chart", &["departments", "employees"]),
            ("Schemas", &["auth.sessions", "auth.users", "billing.invoices"]),
            ("SQLite", &["albums", "artists", "tracks"]),
            ("MySQL", &["authors", "books"]),
            (
                "Views",
                &[
                    "big_spenders (view)",
                    "customer_totals (view)",
                    "customers",
                    "daily_sales (materialized view)",
                    "orders",
                ],
            ),
        ] {
            let mut drawn = drawing(label, &painter).relations;
            drawn.sort();
            assert_eq!(drawn, relations, "{label}");
        }
        assert_eq!(EXAMPLES.len(), 7);
    }

    #[test]
    fn the_comment_examples_draw_their_comments() {
        let Ok(painter) = Painter::new() else { panic!("the bundled font does not load") };
        let shop = drawing("Shop", &painter).mermaid;
        assert!(shop.contains("Where receipts are sent"), "{shop}");
        assert!(shop.contains("pending"), "{shop}");
        let mysql = drawing("MySQL", &painter).mermaid;
        assert!(mysql.contains("Shown on the cover"), "{mysql}");
    }
}

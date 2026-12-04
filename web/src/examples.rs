//! Schemas shown as pills, each loading one kind of diagram in one click.

/// Which Font Awesome glyph a pill shows. The concrete `Icon` is resolved in
/// `main.rs`, which owns the `dioxus-free-icons` dependency.
#[derive(Clone, Copy)]
pub enum ExampleIcon {
    /// A shop.
    Shop,
    /// An organisation chart.
    Organisation,
    /// SQLite.
    Sqlite,
    /// MySQL.
    MySql,
    /// A schema large enough to open split into modules.
    Large,
}

/// A named example schema.
pub struct Example {
    /// Pill label.
    pub label: &'static str,
    /// Tooltip describing what the example shows.
    pub description: &'static str,
    /// Pill glyph.
    pub icon: ExampleIcon,
    /// The SQL loaded into the editor.
    pub sql: &'static str,
}

const SHOP: &str =
    "-- Two schemas, an enum, COMMENT ON, a self-referencing table and views reading one another.
CREATE SCHEMA auth;
CREATE SCHEMA shop;

CREATE TYPE shop.order_status AS ENUM ('pending', 'paid', 'shipped', 'cancelled');

CREATE TABLE auth.users (
    id UUID PRIMARY KEY,
    email TEXT NOT NULL UNIQUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
COMMENT ON COLUMN auth.users.email IS 'Where receipts are sent';

CREATE TABLE auth.sessions (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES auth.users (id),
    expires_at TIMESTAMPTZ NOT NULL
);

CREATE TABLE shop.categories (
    id INT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    parent_id INT REFERENCES shop.categories (id),
    name TEXT NOT NULL
);

CREATE TABLE shop.products (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    category_id INT NOT NULL REFERENCES shop.categories (id),
    name TEXT NOT NULL,
    price_cents INTEGER NOT NULL CHECK (price_cents >= 0)
);

CREATE TABLE shop.addresses (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES auth.users (id),
    city TEXT NOT NULL,
    postcode TEXT NOT NULL
);

CREATE TABLE shop.orders (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES auth.users (id),
    address_id BIGINT REFERENCES shop.addresses (id),
    status shop.order_status NOT NULL DEFAULT 'pending',
    placed_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE shop.order_lines (
    order_id BIGINT REFERENCES shop.orders (id),
    product_id BIGINT REFERENCES shop.products (id),
    quantity INTEGER NOT NULL,
    price_cents INTEGER NOT NULL,
    PRIMARY KEY (order_id, product_id)
);

CREATE TABLE shop.reviews (
    product_id BIGINT REFERENCES shop.products (id),
    user_id UUID REFERENCES auth.users (id),
    stars SMALLINT NOT NULL CHECK (stars BETWEEN 1 AND 5),
    body TEXT,
    PRIMARY KEY (product_id, user_id)
);

CREATE VIEW shop.order_totals AS
    SELECT o.id, o.user_id, sum(l.quantity * l.price_cents) AS total_cents
    FROM shop.orders o JOIN shop.order_lines l ON l.order_id = o.id
    GROUP BY o.id, o.user_id;

CREATE MATERIALIZED VIEW shop.daily_sales AS
    SELECT o.placed_at::date AS day, sum(t.total_cents) AS revenue_cents
    FROM shop.order_totals t JOIN shop.orders o ON o.id = t.id
    GROUP BY 1;
";

const ORGANISATION: &str = "-- Managers reference their own table, and keys span two columns.
CREATE TABLE companies (id INT PRIMARY KEY, name TEXT NOT NULL);

CREATE TABLE offices (
    company_id INT REFERENCES companies (id),
    code TEXT,
    city TEXT NOT NULL,
    PRIMARY KEY (company_id, code)
);

CREATE TABLE departments (
    company_id INT REFERENCES companies (id),
    code TEXT,
    parent_code TEXT,
    name TEXT NOT NULL,
    PRIMARY KEY (company_id, code),
    FOREIGN KEY (company_id, parent_code) REFERENCES departments (company_id, code)
);

CREATE TABLE employees (
    id INT PRIMARY KEY,
    manager_id INT REFERENCES employees (id),
    company_id INT NOT NULL,
    department_code TEXT NOT NULL,
    office_code TEXT,
    full_name TEXT NOT NULL,
    hired_on DATE NOT NULL,
    FOREIGN KEY (company_id, department_code) REFERENCES departments (company_id, code),
    FOREIGN KEY (company_id, office_code) REFERENCES offices (company_id, code)
);

CREATE TABLE positions (
    id INT PRIMARY KEY,
    title TEXT NOT NULL UNIQUE,
    grade SMALLINT NOT NULL
);

CREATE TABLE position_history (
    employee_id INT REFERENCES employees (id),
    started_on DATE,
    position_id INT NOT NULL REFERENCES positions (id),
    ended_on DATE,
    salary NUMERIC(10, 2) NOT NULL,
    PRIMARY KEY (employee_id, started_on)
);

CREATE TABLE projects (
    id INT PRIMARY KEY,
    company_id INT NOT NULL,
    department_code TEXT NOT NULL,
    lead_id INT REFERENCES employees (id),
    name TEXT NOT NULL,
    FOREIGN KEY (company_id, department_code) REFERENCES departments (company_id, code)
);

CREATE TABLE assignments (
    project_id INT REFERENCES projects (id),
    employee_id INT REFERENCES employees (id),
    responsibility TEXT NOT NULL,
    PRIMARY KEY (project_id, employee_id)
);
";

const SQLITE: &str = "-- A music store in SQLite, with AUTOINCREMENT keys and ON DELETE actions.
CREATE TABLE artists (
    ArtistId INTEGER PRIMARY KEY AUTOINCREMENT,
    Name TEXT NOT NULL
);

CREATE TABLE albums (
    AlbumId INTEGER PRIMARY KEY AUTOINCREMENT,
    Title TEXT NOT NULL,
    ArtistId INTEGER NOT NULL,
    FOREIGN KEY (ArtistId) REFERENCES artists (ArtistId) ON DELETE CASCADE
);

CREATE TABLE genres (GenreId INTEGER PRIMARY KEY, Name TEXT NOT NULL);
CREATE TABLE media_types (MediaTypeId INTEGER PRIMARY KEY, Name TEXT NOT NULL);

CREATE TABLE tracks (
    TrackId INTEGER PRIMARY KEY,
    AlbumId INTEGER REFERENCES albums (AlbumId) ON DELETE SET NULL,
    GenreId INTEGER REFERENCES genres (GenreId),
    MediaTypeId INTEGER NOT NULL REFERENCES media_types (MediaTypeId),
    Name TEXT NOT NULL,
    Milliseconds INTEGER NOT NULL,
    UnitPrice NUMERIC(10, 2) NOT NULL
);

CREATE TABLE playlists (PlaylistId INTEGER PRIMARY KEY, Name TEXT);

CREATE TABLE playlist_track (
    PlaylistId INTEGER NOT NULL REFERENCES playlists (PlaylistId),
    TrackId INTEGER NOT NULL REFERENCES tracks (TrackId),
    PRIMARY KEY (PlaylistId, TrackId)
) WITHOUT ROWID;

CREATE TABLE employees (
    EmployeeId INTEGER PRIMARY KEY,
    ReportsTo INTEGER REFERENCES employees (EmployeeId),
    LastName TEXT NOT NULL,
    FirstName TEXT NOT NULL,
    Title TEXT
);

CREATE TABLE customers (
    CustomerId INTEGER PRIMARY KEY,
    SupportRepId INTEGER REFERENCES employees (EmployeeId),
    Email TEXT NOT NULL UNIQUE COLLATE NOCASE,
    Country TEXT
);

CREATE TABLE invoices (
    InvoiceId INTEGER PRIMARY KEY,
    CustomerId INTEGER NOT NULL REFERENCES customers (CustomerId),
    InvoiceDate TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    Total NUMERIC(10, 2) NOT NULL
);

CREATE TABLE invoice_lines (
    InvoiceLineId INTEGER PRIMARY KEY,
    InvoiceId INTEGER NOT NULL REFERENCES invoices (InvoiceId) ON DELETE CASCADE,
    TrackId INTEGER NOT NULL REFERENCES tracks (TrackId),
    UnitPrice NUMERIC(10, 2) NOT NULL,
    Quantity INTEGER NOT NULL
);
";

const MYSQL: &str = "-- A library in MySQL, with backquoted names, inline enums and column comments.
CREATE TABLE `publishers` (
    `id` INT UNSIGNED NOT NULL AUTO_INCREMENT,
    `name` VARCHAR(120) NOT NULL,
    `country` CHAR(2) NOT NULL COMMENT 'ISO 3166 code',
    PRIMARY KEY (`id`)
) ENGINE=InnoDB;

CREATE TABLE `authors` (
    `id` INT UNSIGNED NOT NULL AUTO_INCREMENT,
    -- Shown on the cover
    `name` VARCHAR(120) NOT NULL,
    PRIMARY KEY (`id`)
) ENGINE=InnoDB;

CREATE TABLE `books` (
    `id` INT UNSIGNED NOT NULL AUTO_INCREMENT,
    `publisher_id` INT UNSIGNED NOT NULL,
    `isbn` CHAR(13) NOT NULL,
    `title` VARCHAR(255) NOT NULL,
    `format` ENUM('hardcover', 'paperback', 'ebook') NOT NULL,
    PRIMARY KEY (`id`),
    UNIQUE KEY `books_isbn` (`isbn`),
    CONSTRAINT `books_publisher` FOREIGN KEY (`publisher_id`) REFERENCES `publishers` (`id`)
) ENGINE=InnoDB;

CREATE TABLE `book_authors` (
    `book_id` INT UNSIGNED NOT NULL,
    `author_id` INT UNSIGNED NOT NULL,
    `position` TINYINT UNSIGNED NOT NULL DEFAULT 1,
    PRIMARY KEY (`book_id`, `author_id`),
    CONSTRAINT `book_authors_book` FOREIGN KEY (`book_id`) REFERENCES `books` (`id`) ON DELETE CASCADE,
    CONSTRAINT `book_authors_author` FOREIGN KEY (`author_id`) REFERENCES `authors` (`id`)
) ENGINE=InnoDB;

CREATE TABLE `copies` (
    `id` INT UNSIGNED NOT NULL AUTO_INCREMENT,
    `book_id` INT UNSIGNED NOT NULL,
    `shelf` VARCHAR(16) NOT NULL,
    `condition` ENUM('new', 'good', 'worn', 'damaged') NOT NULL DEFAULT 'new',
    PRIMARY KEY (`id`),
    CONSTRAINT `copies_book` FOREIGN KEY (`book_id`) REFERENCES `books` (`id`)
) ENGINE=InnoDB;

CREATE TABLE `members` (
    `id` INT UNSIGNED NOT NULL AUTO_INCREMENT,
    `email` VARCHAR(255) NOT NULL,
    `joined_on` DATE NOT NULL,
    PRIMARY KEY (`id`),
    UNIQUE KEY `members_email` (`email`)
) ENGINE=InnoDB;

CREATE TABLE `loans` (
    `id` INT UNSIGNED NOT NULL AUTO_INCREMENT,
    `copy_id` INT UNSIGNED NOT NULL,
    `member_id` INT UNSIGNED NOT NULL,
    `borrowed_at` DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    `due_on` DATE NOT NULL,
    `returned_at` DATETIME NULL,
    PRIMARY KEY (`id`),
    CONSTRAINT `loans_copy` FOREIGN KEY (`copy_id`) REFERENCES `copies` (`id`),
    CONSTRAINT `loans_member` FOREIGN KEY (`member_id`) REFERENCES `members` (`id`)
) ENGINE=InnoDB;

CREATE TABLE `reservations` (
    `book_id` INT UNSIGNED NOT NULL,
    `member_id` INT UNSIGNED NOT NULL,
    `placed_at` DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (`book_id`, `member_id`),
    CONSTRAINT `reservations_book` FOREIGN KEY (`book_id`) REFERENCES `books` (`id`),
    CONSTRAINT `reservations_member` FOREIGN KEY (`member_id`) REFERENCES `members` (`id`)
) ENGINE=InnoDB;
";

const LARGE: &str = "-- Above 25 relations the diagram opens on the overview of its Leiden modules.
CREATE TABLE users (id INT PRIMARY KEY, email TEXT NOT NULL UNIQUE);
CREATE TABLE roles (id INT PRIMARY KEY, name TEXT NOT NULL UNIQUE);
CREATE TABLE user_roles (
    user_id INT REFERENCES users,
    role_id INT REFERENCES roles,
    PRIMARY KEY (user_id, role_id)
);
CREATE TABLE sessions (id INT PRIMARY KEY, user_id INT NOT NULL REFERENCES users);
CREATE TABLE api_tokens (id INT PRIMARY KEY, user_id INT NOT NULL REFERENCES users);
CREATE TABLE audit_log (id INT PRIMARY KEY, user_id INT REFERENCES users, action TEXT);

CREATE TABLE categories (id INT PRIMARY KEY, parent_id INT REFERENCES categories);
CREATE TABLE suppliers (id INT PRIMARY KEY, name TEXT NOT NULL);
CREATE TABLE products (id INT PRIMARY KEY, supplier_id INT REFERENCES suppliers, name TEXT);
CREATE TABLE product_categories (
    product_id INT REFERENCES products,
    category_id INT REFERENCES categories,
    PRIMARY KEY (product_id, category_id)
);
CREATE TABLE product_images (id INT PRIMARY KEY, product_id INT NOT NULL REFERENCES products);
CREATE TABLE warehouses (id INT PRIMARY KEY, city TEXT NOT NULL);
CREATE TABLE inventory (
    product_id INT REFERENCES products,
    warehouse_id INT REFERENCES warehouses,
    quantity INT NOT NULL,
    PRIMARY KEY (product_id, warehouse_id)
);

CREATE TABLE customers (id INT PRIMARY KEY, user_id INT UNIQUE REFERENCES users);
CREATE TABLE addresses (id INT PRIMARY KEY, customer_id INT NOT NULL REFERENCES customers);
CREATE TABLE orders (
    id INT PRIMARY KEY,
    customer_id INT NOT NULL REFERENCES customers,
    address_id INT REFERENCES addresses
);
CREATE TABLE order_lines (
    order_id INT REFERENCES orders,
    product_id INT REFERENCES products,
    quantity INT NOT NULL,
    PRIMARY KEY (order_id, product_id)
);
CREATE TABLE payments (id INT PRIMARY KEY, order_id INT NOT NULL REFERENCES orders);
CREATE TABLE shipments (id INT PRIMARY KEY, order_id INT NOT NULL REFERENCES orders);
CREATE TABLE refunds (id INT PRIMARY KEY, payment_id INT NOT NULL REFERENCES payments);

CREATE TABLE agents (id INT PRIMARY KEY, user_id INT NOT NULL REFERENCES users);
CREATE TABLE tickets (
    id INT PRIMARY KEY,
    customer_id INT NOT NULL REFERENCES customers,
    agent_id INT REFERENCES agents
);
CREATE TABLE ticket_messages (id INT PRIMARY KEY, ticket_id INT NOT NULL REFERENCES tickets);
CREATE TABLE tags (id INT PRIMARY KEY, name TEXT NOT NULL UNIQUE);
CREATE TABLE ticket_tags (
    ticket_id INT REFERENCES tickets,
    tag_id INT REFERENCES tags,
    PRIMARY KEY (ticket_id, tag_id)
);

CREATE TABLE posts (id INT PRIMARY KEY, author_id INT NOT NULL REFERENCES users, title TEXT);
CREATE TABLE comments (id INT PRIMARY KEY, post_id INT NOT NULL REFERENCES posts, body TEXT);
CREATE TABLE media (id INT PRIMARY KEY, post_id INT REFERENCES posts, url TEXT NOT NULL);
CREATE TABLE newsletters (id INT PRIMARY KEY, title TEXT NOT NULL);
CREATE TABLE subscriptions (
    newsletter_id INT REFERENCES newsletters,
    customer_id INT REFERENCES customers,
    PRIMARY KEY (newsletter_id, customer_id)
);
";

/// Every example, in the order the pills show them. The first loads on open.
pub const EXAMPLES: &[Example] = &[
    Example {
        label: "Shop",
        description: "Two PostgreSQL schemas, an enum, COMMENT ON, a category tree and views reading one another.",
        icon: ExampleIcon::Shop,
        sql: SHOP,
    },
    Example {
        label: "Org chart",
        description: "Companies, departments and employees, with managers and keys over two columns.",
        icon: ExampleIcon::Organisation,
        sql: ORGANISATION,
    },
    Example {
        label: "SQLite",
        description: "A music store in SQLite.",
        icon: ExampleIcon::Sqlite,
        sql: SQLITE,
    },
    Example {
        label: "MySQL",
        description: "A library in MySQL, with backquoted names, inline enums and column comments.",
        icon: ExampleIcon::MySql,
        sql: MYSQL,
    },
    Example {
        label: "Large",
        description: "Thirty tables in five areas, opening on the overview of their Leiden modules.",
        icon: ExampleIcon::Large,
        sql: LARGE,
    },
];

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use sql2mermaid::svg::Painter;

    use super::EXAMPLES;
    use crate::render::{Choices, Dialect, Drawing, draw};

    /// Draws the example labelled `label` with the default settings.
    fn drawing(label: &str, painter: &Painter) -> Drawing {
        let Some(example) = EXAMPLES.iter().find(|example| example.label == label) else {
            panic!("no example is labelled {label}");
        };
        match draw(example.sql, Choices::default(), &BTreeSet::new(), painter) {
            Ok(drawing) => drawing,
            Err(error) => panic!("the {label} example does not draw: {error}"),
        }
    }

    #[test]
    fn backquoted_names_are_read_as_mysql_and_schemas_as_postgresql() {
        let Ok(painter) = Painter::new() else { panic!("the bundled font does not load") };
        assert_eq!(drawing("MySQL", &painter).dialect, Dialect::MySql);
        assert_eq!(drawing("Shop", &painter).dialect, Dialect::PostgreSql);
    }

    #[test]
    fn every_example_draws_each_of_its_relations() {
        let Ok(painter) = Painter::new() else { panic!("the bundled font does not load") };
        for (label, relations) in [
            (
                "Shop",
                &[
                    "auth.sessions",
                    "auth.users",
                    "shop.addresses",
                    "shop.categories",
                    "shop.daily_sales (materialized view)",
                    "shop.order_lines",
                    "shop.order_totals (view)",
                    "shop.orders",
                    "shop.products",
                    "shop.reviews",
                ][..],
            ),
            (
                "Org chart",
                &[
                    "assignments",
                    "companies",
                    "departments",
                    "employees",
                    "offices",
                    "position_history",
                    "positions",
                    "projects",
                ],
            ),
            (
                "SQLite",
                &[
                    "albums",
                    "artists",
                    "customers",
                    "employees",
                    "genres",
                    "invoice_lines",
                    "invoices",
                    "media_types",
                    "playlist_track",
                    "playlists",
                    "tracks",
                ],
            ),
            (
                "MySQL",
                &[
                    "authors",
                    "book_authors",
                    "books",
                    "copies",
                    "loans",
                    "members",
                    "publishers",
                    "reservations",
                ],
            ),
        ] {
            let drawing = drawing(label, &painter);
            let mut drawn = drawing.relations;
            drawn.sort();
            assert_eq!(drawn, relations, "{label}");
            assert!(drawing.modules.is_empty(), "{label} is split: {:?}", drawing.modules);
        }
        assert_eq!(EXAMPLES.len(), 5);
    }

    #[test]
    fn the_comment_examples_draw_their_comments() {
        let Ok(painter) = Painter::new() else { panic!("the bundled font does not load") };
        let shop = drawing("Shop", &painter).mermaid;
        assert!(shop.contains("Where receipts are sent"), "{shop}");
        assert!(shop.contains("pending"), "{shop}");
        let mysql = drawing("MySQL", &painter).mermaid;
        assert!(mysql.contains("Shown on the cover"), "{mysql}");
        assert!(mysql.contains("ISO 3166 code"), "{mysql}");
        assert!(mysql.contains("damaged"), "{mysql}");
    }

    #[test]
    fn the_large_example_opens_on_the_overview_of_its_modules() {
        let Ok(painter) = Painter::new() else { panic!("the bundled font does not load") };
        let large = drawing("Large", &painter);
        assert_eq!(large.relations.len(), 30);
        assert!(large.modules.len() >= 3, "{:?}", large.modules);
        assert!(large.mermaid.contains("table order_lines"), "{}", large.mermaid);
    }
}

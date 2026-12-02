//! Joining uploaded SQL files into the one script the editor holds.

use std::path::Path;

/// Returns whether a file found in an uploaded folder belongs in the schema.
/// It must be SQL and no `down` migration, such as `down.sql` or
/// `0001_name.down.sql`, which would drop what the migration before it made.
pub fn is_schema_file(path: &Path) -> bool {
    let is_sql = path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("sql"));
    let Some(stem) = path.file_stem().map(Path::new) else {
        return false;
    };
    let is_down = stem.as_os_str().eq_ignore_ascii_case("down")
        || stem.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("down"));
    is_sql && !is_down
}

/// Joins the texts of `files`, ordered by their keys, into one script.
pub fn joined(mut files: Vec<(String, String)>) -> String {
    files.sort_by(|left, right| left.0.cmp(&right.0));
    let texts: Vec<String> = files.into_iter().map(|(_, text)| text).collect();
    texts.join("\n")
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{is_schema_file, joined};

    #[test]
    fn a_folder_keeps_up_migrations_and_plain_sql_only() {
        for kept in [
            "migrations/2024-01-01-000000_users/up.sql",
            "migrations/0001_users.up.sql",
            "schema/Tables.SQL",
            "schema.sql",
        ] {
            assert!(is_schema_file(Path::new(kept)), "{kept}");
        }
        for skipped in [
            "migrations/2024-01-01-000000_users/down.sql",
            "migrations/0001_users.down.sql",
            "migrations/README.md",
            "migrations/.keep",
            "schema.sql.bak",
        ] {
            assert!(!is_schema_file(Path::new(skipped)), "{skipped}");
        }
    }

    #[test]
    fn files_are_joined_in_key_order() {
        let files = vec![
            ("m/2/up.sql".to_owned(), "CREATE TABLE b (a_id INT REFERENCES a);".to_owned()),
            ("m/1/up.sql".to_owned(), "CREATE TABLE a (id INT PRIMARY KEY);".to_owned()),
        ];
        assert_eq!(
            joined(files),
            "CREATE TABLE a (id INT PRIMARY KEY);\nCREATE TABLE b (a_id INT REFERENCES a);"
        );
    }
}

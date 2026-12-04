//! Drawing contracts of the `svg` feature.
#![cfg(feature = "svg")]

use mermaid_builder::prelude::{Color, ERDiagram, StyleClassBuilder, StyleProperty};
use sql_traits::prelude::ParserDB;
use sql2mermaid::svg::{Layout, Painter, font_faces};
use sql2mermaid::{Settings, Tint};
use sqlparser::dialect::PostgreSqlDialect;

#[derive(Debug, thiserror::Error)]
enum TestError {
    #[error(transparent)]
    Parse(#[from] sql_traits::errors::Error),
    #[error(transparent)]
    Diagram(#[from] sql2mermaid::Error),
    #[error(transparent)]
    Class(#[from] mermaid_builder::StyleClassError),
    #[error(transparent)]
    Paint(#[from] sql2mermaid::svg::Error),
}

const BLOG: &str = "CREATE TABLE users (id INT PRIMARY KEY, email TEXT NOT NULL UNIQUE);
    CREATE TABLE posts (id INT PRIMARY KEY, author_id INT NOT NULL REFERENCES users, title TEXT);
    CREATE TABLE likes (post_id INT REFERENCES posts, user_id INT REFERENCES users,
                        PRIMARY KEY (post_id, user_id));";

/// Returns the diagram of every relation of `sql` under `tints`.
fn diagram(sql: &str, tints: &[Tint]) -> Result<ERDiagram, TestError> {
    let database = ParserDB::parse::<PostgreSqlDialect>(sql)?;
    Ok(sql2mermaid::diagram(
        &database,
        sql2mermaid::relations(&database),
        Settings::default(),
        tints,
    )?)
}

/// Returns the width and height of the `viewBox` of `svg`.
fn extent(svg: &str) -> (f64, f64) {
    let view_box = svg.split("viewBox=\"").nth(1).and_then(|rest| rest.split('"').next());
    let numbers: Vec<f64> = view_box
        .into_iter()
        .flat_map(str::split_whitespace)
        .filter_map(|number| number.parse().ok())
        .collect();
    let [_, _, width, height] = numbers[..] else { panic!("no viewBox in {svg}") };
    (width, height)
}

#[test]
fn every_table_is_drawn_in_the_served_font() -> Result<(), TestError> {
    let svg = Painter::new()?.svg(&diagram(BLOG, &[])?.to_string(), Layout::Layered, "blog")?;
    for name in ["users", "posts", "likes", "author_id", "email"] {
        assert!(svg.contains(name), "{name} missing from the SVG");
    }
    assert!(svg.contains("Cousine"));
    Ok(())
}

#[test]
fn a_tint_fills_and_strokes_its_relations() -> Result<(), TestError> {
    let class = StyleClassBuilder::default()
        .name("added")?
        .property(StyleProperty::Fill(Color::from((220, 252, 231))))?
        .property(StyleProperty::Stroke(Color::from((22, 163, 74))))?;
    let mermaid = diagram(BLOG, &[Tint::new(class, ["likes"])])?.to_string();
    let svg = Painter::new()?.svg(&mermaid, Layout::Layered, "blog")?.to_lowercase();
    assert!(svg.contains("#dcfce7"), "no fill in {svg}");
    assert!(svg.contains("#16a34a"), "no stroke in {svg}");
    Ok(())
}

#[test]
fn a_diagram_without_links_fits_a_grid_and_one_with_links_is_layered() -> Result<(), TestError> {
    let loners = (0..30).fold(String::new(), |sql, loner| {
        sql + &format!("CREATE TABLE loner_{loner} (id INT PRIMARY KEY, name TEXT);")
    });
    let unlinked = diagram(&loners, &[])?;
    assert_eq!(Layout::fitting(&unlinked), Layout::Grid);
    let (width, height) =
        extent(&Painter::new()?.svg(&unlinked.to_string(), Layout::Grid, "loners")?);
    assert!(height < 3.0 * width, "{width} wide and {height} tall");
    assert_eq!(Layout::fitting(&diagram(BLOG, &[])?), Layout::Layered);
    Ok(())
}

#[test]
fn every_layout_draws_every_table() -> Result<(), TestError> {
    let painter = Painter::new()?;
    let mermaid = diagram(BLOG, &[])?.to_string();
    for layout in [Layout::Grid, Layout::Tree, Layout::Layered] {
        assert!(painter.svg(&mermaid, layout, "blog")?.contains("likes"), "{layout:?}");
    }
    Ok(())
}

#[test]
fn drawings_with_distinct_ids_share_no_id_on_one_page() -> Result<(), TestError> {
    let painter = Painter::new()?;
    let mermaid = diagram(BLOG, &[])?.to_string();
    let alpha = painter.svg(&mermaid, Layout::Layered, "alpha")?;
    let omega = painter.svg(&mermaid, Layout::Layered, "omega")?;
    for (svg, own, other) in [(&alpha, "alpha", "omega"), (&omega, "omega", "alpha")] {
        assert!(svg.starts_with(&format!("<svg id=\"{own}\"")), "{svg}");
        assert!(svg.contains(&format!("url(#{own}")), "no marker of {own} in {svg}");
        assert!(!svg.contains(other), "{other} in {svg}");
        assert!(!svg.contains("merman"), "merman in {svg}");
    }
    Ok(())
}

#[test]
fn broken_or_empty_text_is_refused() -> Result<(), TestError> {
    let painter = Painter::new()?;
    for text in ["erDiagram\n  a ||--o{", ""] {
        let refused = painter.svg(text, Layout::Layered, "broken");
        assert!(matches!(refused, Err(sql2mermaid::svg::Error::Draw(_))), "{refused:?}");
        #[cfg(feature = "png")]
        {
            let refused = painter.png(text, Layout::Layered, "white");
            assert!(matches!(refused, Err(sql2mermaid::svg::Error::Draw(_))), "{refused:?}");
        }
    }
    Ok(())
}

#[test]
fn the_page_serves_every_measured_face() {
    let faces = font_faces();
    assert_eq!(faces.matches("@font-face").count(), 3);
    assert!(faces.contains("font-family:\"Cousine\""));
    assert!(faces.contains("font-weight:bold"));
    assert!(faces.contains("font-style:italic"));
}

#[cfg(feature = "png")]
#[test]
fn a_drawing_rasterizes_as_a_png() -> Result<(), TestError> {
    let png = Painter::new()?.png(&diagram(BLOG, &[])?.to_string(), Layout::Layered, "white")?;
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"), "{:?}", &png[..png.len().min(8)]);
    let dimension = |at: usize| {
        png.get(at..at + 4)
            .map(|bytes| bytes.iter().fold(0_u32, |value, &byte| value << 8 | u32::from(byte)))
    };
    assert!(dimension(16).is_some_and(|width| width > 0), "width");
    assert!(dimension(20).is_some_and(|height| height > 0), "height");
    Ok(())
}

//! Mermaid text drawn as SVG by merman, its text measured with a bundled font
//! that [`font_faces`] serves to the page showing the drawing.

use base64::Engine;
use mermaid_builder::prelude::{Diagram, ERDiagram};
use merman::{
    MermaidConfig, OperationControl, RenderOutput, RenderRequest, Renderer, SemanticParser,
    SvgEnvironment, SvgRequest,
};
use merman_export::{NativeFontContext, NativeFontError, NativeFontLimits, bundled_font_data};

/// Must be the family of the faces `bundled_font_data` returns.
const FONT_FAMILY: &str = "Cousine";

/// Why Mermaid text has no drawing.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The font the diagram is measured with does not load.
    #[error("the diagram font does not load: {0}")]
    Font(#[from] NativeFontError),
    /// merman cannot draw the Mermaid text.
    #[error("the diagram cannot be drawn: {0}")]
    Draw(#[from] merman::RenderError),
    /// merman read the Mermaid text as no diagram at all.
    #[error("the diagram drew nothing")]
    Empty,
}

/// How merman places the boxes of a diagram.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Layout {
    /// Ranked along the links, by Dagre.
    Layered,
    /// Packed in rows by ELK's box layout, links drawn straight across.
    Grid,
    /// Each connected group drawn as a tree by ELK's mrtree layout, the groups
    /// packed in rows.
    Tree,
}

impl Layout {
    /// Returns [`Self::Grid`] for a diagram without links, which Dagre would
    /// stack in one column, else [`Self::Layered`].
    #[must_use]
    pub fn fitting(diagram: &ERDiagram) -> Self {
        if diagram.edges().next().is_none() { Self::Grid } else { Self::Layered }
    }

    /// Returns the Mermaid name of the layout.
    const fn name(self) -> &'static str {
        match self {
            Self::Layered => "dagre",
            Self::Grid => "elk.box",
            Self::Tree => "elk.mrtree",
        }
    }
}

/// Draws Mermaid text as SVG, measuring its text with the font [`font_faces`]
/// serves, so every drawing of one painter shares its type and scale.
pub struct Painter {
    /// Carries the loaded font, so each drawing reuses it.
    environment: SvgEnvironment,
}

impl Painter {
    /// Loads the font the diagram text is measured with.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Font`] when the bundled font does not load.
    pub fn new() -> Result<Self, Error> {
        let fonts = NativeFontContext::from_font_bytes(
            bundled_font_data(),
            NativeFontLimits::default(),
            &OperationControl::new(),
        )?;
        Ok(Self { environment: SvgEnvironment::deterministic().with_native_font_context(fonts)? })
    }

    /// Draws `mermaid` as SVG, laid out as `layout` unless its front matter
    /// picks another layout.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Draw`] when merman rejects the text and [`Error::Empty`]
    /// when it reads no diagram in it.
    pub fn svg(&self, mermaid: &str, layout: Layout) -> Result<String, Error> {
        match renderer(layout).render(RenderRequest::svg(
            mermaid,
            OperationControl::new(),
            self.svg_request(),
        ))? {
            RenderOutput::Svg(Some(svg)) => Ok(svg.svg().to_owned()),
            _ => Err(Error::Empty),
        }
    }

    /// Draws `mermaid`, laid out as `layout`, as a PNG at twice its SVG size on
    /// `matte`, its text set in the font the SVG is measured with.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Draw`] when merman rejects the text or cannot rasterize
    /// it and [`Error::Empty`] when it reads no diagram in it.
    #[cfg(feature = "png")]
    pub fn png(&self, mermaid: &str, layout: Layout, matte: &str) -> Result<Vec<u8>, Error> {
        let request = merman::PngRequest {
            svg: self.svg_request(),
            options: merman::svg::export::RasterOptions::default()
                .with_scale(2.0)
                .with_matte(matte),
        };
        match renderer(layout).render(RenderRequest::png(
            mermaid,
            OperationControl::new(),
            request,
        ))? {
            RenderOutput::Png(Some(png)) => Ok(png.into_bytes()),
            _ => Err(Error::Empty),
        }
    }

    /// Returns the SVG request carrying the loaded font.
    fn svg_request(&self) -> SvgRequest {
        SvgRequest { environment: self.environment.clone(), ..SvgRequest::default() }
    }
}

/// Returns a renderer whose site configuration sets the font [`Painter`]
/// measures with and `layout`, which the diagram's front matter may override
/// as it would in Mermaid.
fn renderer(layout: Layout) -> Renderer {
    let site = MermaidConfig::from_value(serde_json::json!({
        "fontFamily": FONT_FAMILY,
        "layout": layout.name(),
    }));
    Renderer::new().with_semantic_parser(SemanticParser::new().with_site_config(site))
}

/// Returns the `@font-face` rules serving the bytes [`Painter`] measures with,
/// so a page draws the text in the font it was measured in.
#[must_use]
pub fn font_faces() -> String {
    let mut faces = String::new();
    for (bytes, (weight, style)) in
        bundled_font_data().zip([("normal", "normal"), ("bold", "normal"), ("normal", "italic")])
    {
        faces.push_str("@font-face{font-family:\"");
        faces.push_str(FONT_FAMILY);
        faces.push_str("\";font-weight:");
        faces.push_str(weight);
        faces.push_str(";font-style:");
        faces.push_str(style);
        faces.push_str(";src:url(data:font/ttf;base64,");
        base64::engine::general_purpose::STANDARD.encode_string(bytes, &mut faces);
        faces.push_str(")}");
    }
    faces
}

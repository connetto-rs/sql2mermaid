//! Zoom and pan of the drawn diagram.

/// How far the diagram is zoomed and moved inside its frame, applied as a CSS
/// transform with its origin at the frame's top left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// Magnification, `1.0` being the diagram fitted to the frame's width.
    scale: f64,
    /// Horizontal offset in CSS pixels.
    x: f64,
    /// Vertical offset in CSS pixels.
    y: f64,
}

impl Default for View {
    fn default() -> Self {
        Self { scale: 1.0, x: 0.0, y: 0.0 }
    }
}

impl View {
    /// The furthest the diagram zooms out.
    pub const MIN_SCALE: f64 = 0.1;
    /// The furthest the diagram zooms in.
    pub const MAX_SCALE: f64 = 10.0;

    /// Zooms by `factor`, clamped to the scale bounds, keeping the frame
    /// point `(x, y)` over the same spot of the diagram.
    #[must_use]
    pub fn zoom_at(self, factor: f64, x: f64, y: f64) -> Self {
        if !factor.is_finite() || factor <= 0.0 {
            return self;
        }
        let scale = (self.scale * factor).clamp(Self::MIN_SCALE, Self::MAX_SCALE);
        let ratio = scale / self.scale;
        Self { scale, x: x - (x - self.x) * ratio, y: y - (y - self.y) * ratio }
    }

    /// Zooms by the factor one wheel step of `pixels` asks for, around `(x, y)`.
    /// Scrolling down zooms out.
    #[must_use]
    pub fn wheel(self, pixels: f64, x: f64, y: f64) -> Self {
        self.zoom_at((-pixels * 0.002).exp(), x, y)
    }

    /// Moves the diagram `horizontal` CSS pixels right and `vertical` CSS pixels down.
    #[must_use]
    pub fn pan(self, horizontal: f64, vertical: f64) -> Self {
        Self { x: self.x + horizontal, y: self.y + vertical, ..self }
    }

    /// Returns the CSS transform that draws the diagram at this view.
    #[must_use]
    pub fn transform(self) -> String {
        format!("translate({}px, {}px) scale({})", self.x, self.y, self.scale)
    }
}

#[cfg(test)]
mod tests {
    use super::View;

    /// Returns the frame point the diagram point `(x, y)` is drawn at.
    fn drawn_at(view: View, x: f64, y: f64) -> (f64, f64) {
        (view.x + x * view.scale, view.y + y * view.scale)
    }

    #[test]
    fn zooming_keeps_the_point_under_the_pointer_still() {
        let view = View::default().pan(30.0, -12.0).zoom_at(1.5, 10.0, 10.0);
        let zoomed = view.zoom_at(2.0, 200.0, 120.0);
        let under = ((200.0 - view.x) / view.scale, (120.0 - view.y) / view.scale);
        let (x, y) = drawn_at(zoomed, under.0, under.1);
        assert!((x - 200.0).abs() < 1e-9 && (y - 120.0).abs() < 1e-9, "{zoomed:?}");
        assert!((zoomed.scale - 3.0).abs() < 1e-9);
    }

    #[test]
    fn zoom_stops_at_its_bounds_without_drifting() {
        let view = View::default().zoom_at(1000.0, 50.0, 50.0);
        assert!((view.scale - View::MAX_SCALE).abs() < 1e-9);
        assert_eq!(view.zoom_at(2.0, 80.0, 20.0), view);
        let view = View::default().zoom_at(0.0001, 50.0, 50.0);
        assert!((view.scale - View::MIN_SCALE).abs() < 1e-9);
    }

    #[test]
    fn a_factor_that_is_not_positive_leaves_the_view() {
        let view = View::default().pan(5.0, 5.0);
        for factor in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(view.zoom_at(factor, 1.0, 1.0), view);
        }
    }

    #[test]
    fn scrolling_down_zooms_out_and_up_zooms_in() {
        assert!(View::default().wheel(100.0, 0.0, 0.0).scale < 1.0);
        assert!(View::default().wheel(-100.0, 0.0, 0.0).scale > 1.0);
        let there_and_back = View::default().wheel(120.0, 40.0, 40.0).wheel(-120.0, 40.0, 40.0);
        assert!((there_and_back.scale - 1.0).abs() < 1e-9);
    }

    #[test]
    fn the_transform_translates_then_scales() {
        let view = View::default().pan(12.5, -4.0).zoom_at(2.0, 12.5, -4.0);
        assert_eq!(view.transform(), "translate(12.5px, -4px) scale(2)");
    }
}

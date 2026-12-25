//! Everything Toplark puts on screen is drawn through this crate.
//!
//! It is a small CPU renderer: [`Canvas`] works in *logical* pixels (96 dpi) and knows its own
//! scale, so scenes never think about DPI. It has no OS dependencies, which is what lets the
//! whole UI be rendered to PNGs in tests on any platform.
mod canvas;
mod color;
mod effects;
mod geom;
mod icon;
mod icon_data;
mod image_data;
mod spring;
mod text;

pub use canvas::{Canvas, Paint};
pub use color::Color;
pub use effects::{blur_image, box_blur_premul, Backdrop, Glass};
pub use geom::{pt, rect, Path, PathBuilder, Point, Radii, Rect, Size};
pub use icon::icon_path;
pub use icon_data::Icon;
pub use image_data::Image;
pub use spring::{ease_in_out, ease_out, lerp, Spring, SpringCfg, Tween};
pub use text::{layout_text, measure, register_font_file, with_font, Align, Font, TextLayout, TextStyle};
pub use tiny_skia::Transform;

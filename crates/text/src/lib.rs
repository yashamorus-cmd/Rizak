//! Текст у криві: шрифт TTF/OTF/TTC + рядок → замкнені контури в міліметрах, готові до різання.
//!
//! ```no_run
//! let fonts = rizak_text::system_fonts();
//! let font = rizak_text::Font::load(&fonts[0])?;
//! let size = font.size_for_cap_height(20.0)?; // великі літери рівно 20 мм
//! let text = rizak_text::text_to_shapes(&font, "Їжак", &rizak_text::TextOptions { size, ..Default::default() })?;
//! # Ok::<(), String>(())
//! ```
pub mod en;
mod font;
mod glyph;
mod layout;

pub use font::{Font, FontInfo, system_fonts};
pub use layout::{Align, TextOptions, TextShapes, text_to_shapes};

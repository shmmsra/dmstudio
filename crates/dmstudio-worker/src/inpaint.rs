//! Geometry for "around mask" inpainting (ADR-037): the context area around the
//! painted pixels and the resolution it is generated at. The app computes it
//! when queueing a job; the worker only checks that the area is consistent.

use serde::{Deserialize, Serialize};

/// Minimum context, in source pixels, kept on each side of the painted area.
pub const MIN_CONTEXT_PADDING: u32 = 96;
/// The generated area's aspect ratio is limited to 1:2 through 2:1.
const MAX_GENERATION_ASPECT: f64 = 2.0;

/// Which part of the source an inpainting job regenerates.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InpaintArea {
    /// The whole source is center-cropped and resized to the output size.
    #[default]
    WholeImage,
    /// Only a context area around the mask is generated and pasted back into
    /// the full-resolution source.
    AroundMask,
}

/// The context area, in pixels of a source that is `source_width` × `source_height`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InpaintRegion {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub source_width: u32,
    pub source_height: u32,
}

impl InpaintRegion {
    /// True when the area is nonempty and lies inside its source.
    pub fn is_within_source(&self) -> bool {
        self.width > 0
            && self.height > 0
            && u64::from(self.x) + u64::from(self.width) <= u64::from(self.source_width)
            && u64::from(self.y) + u64::from(self.height) <= u64::from(self.source_height)
    }

    /// True when `bounds` lies entirely inside the area.
    pub fn contains(&self, bounds: &PaintedBounds) -> bool {
        bounds.x >= self.x
            && bounds.y >= self.y
            && u64::from(bounds.x) + u64::from(bounds.width)
                <= u64::from(self.x) + u64::from(self.width)
            && u64::from(bounds.y) + u64::from(bounds.height)
                <= u64::from(self.y) + u64::from(self.height)
    }
}

/// The smallest rectangle containing every painted pixel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaintedBounds {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl PaintedBounds {
    /// Bounds of the nonzero values of a row-major `width` × `height` mask.
    pub fn of_mask(mask: &[u8], width: u32, height: u32) -> Option<Self> {
        if width == 0 || mask.len() as u64 != u64::from(width) * u64::from(height) {
            return None;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
        for (row, line) in mask.chunks_exact(width as usize).enumerate() {
            let Some(first) = line.iter().position(|value| *value != 0) else {
                continue;
            };
            let last = line.iter().rposition(|value| *value != 0).unwrap_or(first);
            x0 = x0.min(first as u32);
            x1 = x1.max(last as u32 + 1);
            y0 = y0.min(row as u32);
            y1 = row as u32 + 1;
        }
        if x0 == u32::MAX {
            return None;
        }
        Some(Self {
            x: x0,
            y: y0,
            width: x1 - x0,
            height: y1 - y0,
        })
    }
}

/// The generation size limits of the selected model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GenerationSizeRules {
    /// The model's native width and height; their product is the target area.
    pub native_width: u32,
    pub native_height: u32,
    pub multiple: u32,
    pub min_width: u32,
    pub max_width: u32,
    pub min_height: u32,
    pub max_height: u32,
}

/// A computed context area and the size it is generated at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AroundMaskContext {
    pub region: InpaintRegion,
    pub width: u32,
    pub height: u32,
}

fn round_to_multiple(value: f64, multiple: u32, minimum: u32, maximum: u32) -> u32 {
    let multiple = multiple.max(1);
    let rounded = ((value / f64::from(multiple)).round() as u32).max(1) * multiple;
    let low = minimum.div_ceil(multiple) * multiple;
    let high = (maximum / multiple) * multiple;
    rounded.clamp(low.min(high), high.max(low))
}

/// Grows `[start, start + length)` to `target` pixels around its center,
/// shifted to stay inside `[0, limit)`.
fn grow_span(start: u32, length: u32, target: u32, limit: u32) -> (u32, u32) {
    let target = target.clamp(length, limit);
    let extra = target - length;
    let start = start.saturating_sub(extra / 2).min(limit - target);
    (start, target)
}

/// Computes the context area for painted `bounds` in a source image, or `None`
/// when the inputs are inconsistent. The area pads the painted pixels by at
/// least [`MIN_CONTEXT_PADDING`] or their longer side, clamps to the source, and
/// grows to the aspect ratio of the generation size, which keeps the model's
/// native pixel count.
pub fn around_mask_context(
    source_width: u32,
    source_height: u32,
    bounds: PaintedBounds,
    rules: GenerationSizeRules,
) -> Option<AroundMaskContext> {
    if source_width == 0
        || source_height == 0
        || bounds.width == 0
        || bounds.height == 0
        || u64::from(bounds.x) + u64::from(bounds.width) > u64::from(source_width)
        || u64::from(bounds.y) + u64::from(bounds.height) > u64::from(source_height)
        || rules.native_width == 0
        || rules.native_height == 0
        || rules.multiple == 0
        || rules.min_width > rules.max_width
        || rules.min_height > rules.max_height
        || rules.max_width < rules.multiple
        || rules.max_height < rules.multiple
    {
        return None;
    }
    let padding = MIN_CONTEXT_PADDING.max(bounds.width.max(bounds.height));
    let x0 = bounds.x.saturating_sub(padding);
    let y0 = bounds.y.saturating_sub(padding);
    let x1 = (bounds.x + bounds.width)
        .saturating_add(padding)
        .min(source_width);
    let y1 = (bounds.y + bounds.height)
        .saturating_add(padding)
        .min(source_height);
    let (box_width, box_height) = (x1 - x0, y1 - y0);
    let aspect = (f64::from(box_width) / f64::from(box_height))
        .clamp(1.0 / MAX_GENERATION_ASPECT, MAX_GENERATION_ASPECT);
    let area = f64::from(rules.native_width) * f64::from(rules.native_height);
    let width = round_to_multiple(
        (area * aspect).sqrt(),
        rules.multiple,
        rules.min_width,
        rules.max_width,
    );
    let height = round_to_multiple(
        (area / aspect).sqrt(),
        rules.multiple,
        rules.min_height,
        rules.max_height,
    );
    let target_width =
        (f64::from(box_height) * f64::from(width) / f64::from(height)).round() as u32;
    let target_height =
        (f64::from(box_width) * f64::from(height) / f64::from(width)).round() as u32;
    let ((x, region_width), (y, region_height)) = if target_width > box_width {
        (
            grow_span(x0, box_width, target_width, source_width),
            (y0, box_height),
        )
    } else {
        (
            (x0, box_width),
            grow_span(y0, box_height, target_height, source_height),
        )
    };
    Some(AroundMaskContext {
        region: InpaintRegion {
            x,
            y,
            width: region_width,
            height: region_height,
            source_width,
            source_height,
        },
        width,
        height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SD15: GenerationSizeRules = GenerationSizeRules {
        native_width: 512,
        native_height: 512,
        multiple: 64,
        min_width: 256,
        max_width: 2048,
        min_height: 256,
        max_height: 2048,
    };
    const SDXL: GenerationSizeRules = GenerationSizeRules {
        native_width: 1024,
        native_height: 1024,
        ..SD15
    };

    fn bounds(x: u32, y: u32, width: u32, height: u32) -> PaintedBounds {
        PaintedBounds {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn painted_bounds_cover_every_nonzero_pixel() {
        let mut mask = vec![0; 6 * 4];
        mask[6 + 2] = 255;
        mask[2 * 6 + 4] = 255;
        assert_eq!(
            PaintedBounds::of_mask(&mask, 6, 4),
            Some(bounds(2, 1, 3, 2))
        );
        assert_eq!(PaintedBounds::of_mask(&[0; 24], 6, 4), None);
        assert_eq!(PaintedBounds::of_mask(&[0; 23], 6, 4), None);
    }

    #[test]
    fn small_mask_gets_padded_square_context_at_native_size() {
        // The owner's parrot eye: 135 × 132 painted pixels in a 1080 × 1920 drawing.
        let context = around_mask_context(1080, 1920, bounds(718, 192, 135, 132), SD15).unwrap();
        assert_eq!((context.width, context.height), (512, 512));
        let region = context.region;
        assert!(region.contains(&bounds(718, 192, 135, 132)));
        assert!(region.is_within_source());
        assert_eq!(region.width, region.height);
        // Padded by the longer painted side on each side, then shifted inside the image.
        assert_eq!(
            (region.x, region.y, region.width, region.height),
            (583, 56, 405, 405)
        );
    }

    #[test]
    fn tiny_mask_uses_the_minimum_padding() {
        let context = around_mask_context(4000, 3000, bounds(2000, 1500, 4, 4), SD15).unwrap();
        assert_eq!(context.region.width, 4 + 2 * MIN_CONTEXT_PADDING);
        assert_eq!(context.region.height, 4 + 2 * MIN_CONTEXT_PADDING);
    }

    #[test]
    fn wide_mask_keeps_native_pixel_count_and_matching_aspect() {
        let context = around_mask_context(4000, 3000, bounds(1000, 1400, 900, 100), SDXL).unwrap();
        assert_eq!((context.width, context.height), (1216, 832));
        let region = context.region;
        let generated = f64::from(context.width) / f64::from(context.height);
        let area = f64::from(region.width) / f64::from(region.height);
        assert!((generated - area).abs() < 0.01, "{generated} vs {area}");
        assert!(region.contains(&bounds(1000, 1400, 900, 100)));
    }

    #[test]
    fn mask_at_an_edge_is_clamped_and_shifted_inside_the_source() {
        let context = around_mask_context(800, 600, bounds(0, 0, 50, 50), SD15).unwrap();
        let region = context.region;
        assert_eq!((region.x, region.y), (0, 0));
        assert!(region.is_within_source());
        assert!(region.contains(&bounds(0, 0, 50, 50)));
        assert_eq!(region.width, region.height);
    }

    #[test]
    fn large_mask_grows_to_the_whole_source() {
        let context = around_mask_context(1080, 1920, bounds(10, 10, 1000, 1800), SD15).unwrap();
        let region = context.region;
        assert_eq!(
            (region.x, region.y, region.width, region.height),
            (0, 0, 1080, 1920)
        );
        // 1080:1920 is narrower than the 1:2 limit allows exactly; the size stays near native.
        assert_eq!((context.width, context.height), (384, 704));
    }

    #[test]
    fn inconsistent_inputs_are_rejected() {
        assert!(around_mask_context(100, 100, bounds(90, 90, 20, 20), SD15).is_none());
        assert!(around_mask_context(0, 100, bounds(0, 0, 1, 1), SD15).is_none());
        assert!(around_mask_context(100, 100, bounds(0, 0, 0, 1), SD15).is_none());
    }

    #[test]
    fn regions_validate_their_source_and_contents() {
        let region = InpaintRegion {
            x: 10,
            y: 10,
            width: 20,
            height: 20,
            source_width: 30,
            source_height: 30,
        };
        assert!(region.is_within_source());
        assert!(region.contains(&bounds(10, 10, 20, 20)));
        assert!(!region.contains(&bounds(9, 10, 2, 2)));
        assert!(!InpaintRegion {
            width: 21,
            ..region
        }
        .is_within_source());
        let json = serde_json::to_value(region).unwrap();
        assert_eq!(json["sourceWidth"], 30);
        assert_eq!(
            serde_json::to_value(InpaintArea::AroundMask).unwrap(),
            "around_mask"
        );
    }
}

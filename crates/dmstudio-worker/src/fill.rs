//! Replaces painted pixels with colors spread from the unpainted surroundings,
//! so object removal starts from background-like content instead of the
//! object that is being removed.

/// Fills every pixel whose `mask` value is non-zero in an RGB image.
/// Unpainted pixels are unchanged. Returns `false` (and leaves the image
/// unchanged) when nothing is painted or nothing is left to sample from.
pub fn fill_from_surroundings(pixels: &mut [u8], mask: &[u8], width: u32, height: u32) -> bool {
    let (width, height) = (width as usize, height as usize);
    let count = width * height;
    if count == 0
        || pixels.len() != count * 3
        || mask.len() != count
        || !mask.iter().any(|value| *value != 0)
        || mask.iter().all(|value| *value != 0)
    {
        return false;
    }
    // Push: a pyramid of premultiplied color sums and known-pixel weights.
    let mut levels = vec![Level {
        width,
        height,
        sum: (0..count)
            .map(|index| {
                if mask[index] == 0 {
                    let pixel = &pixels[index * 3..index * 3 + 3];
                    [
                        f32::from(pixel[0]),
                        f32::from(pixel[1]),
                        f32::from(pixel[2]),
                    ]
                } else {
                    [0.0; 3]
                }
            })
            .collect(),
        weight: mask
            .iter()
            .map(|value| if *value == 0 { 1.0 } else { 0.0 })
            .collect(),
    }];
    while levels
        .last()
        .is_some_and(|level| level.width > 1 || level.height > 1)
    {
        let fine = levels.last().expect("pyramid has a level");
        let (next_width, next_height) = (fine.width.div_ceil(2), fine.height.div_ceil(2));
        let mut sum = vec![[0.0f32; 3]; next_width * next_height];
        let mut weight = vec![0.0f32; next_width * next_height];
        for y in 0..fine.height {
            for x in 0..fine.width {
                let (from, to) = (y * fine.width + x, (y / 2) * next_width + x / 2);
                weight[to] += fine.weight[from];
                for (total, value) in sum[to].iter_mut().zip(fine.sum[from]) {
                    *total += value;
                }
            }
        }
        levels.push(Level {
            width: next_width,
            height: next_height,
            sum,
            weight,
        });
    }
    // Pull: known averages where a level has samples, otherwise a bilinear
    // sample of the coarser level, so holes get smooth surrounding colors.
    let top = levels.last().expect("pyramid has a level");
    let mut colors = vec![normalized(top.sum[0], top.weight[0])];
    let (mut coarse_width, mut coarse_height) = (1usize, 1usize);
    for level in levels.iter().rev().skip(1) {
        let mut next = Vec::with_capacity(level.width * level.height);
        for y in 0..level.height {
            for x in 0..level.width {
                let index = y * level.width + x;
                next.push(if level.weight[index] > 0.0 {
                    normalized(level.sum[index], level.weight[index])
                } else {
                    bilinear(
                        &colors,
                        coarse_width,
                        coarse_height,
                        (x as f32 + 0.5) / 2.0 - 0.5,
                        (y as f32 + 0.5) / 2.0 - 0.5,
                    )
                });
            }
        }
        colors = next;
        (coarse_width, coarse_height) = (level.width, level.height);
    }
    for (index, painted) in mask.iter().enumerate() {
        if *painted != 0 {
            for channel in 0..3 {
                pixels[index * 3 + channel] =
                    colors[index][channel].round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    true
}

struct Level {
    width: usize,
    height: usize,
    sum: Vec<[f32; 3]>,
    weight: Vec<f32>,
}

fn normalized(sum: [f32; 3], weight: f32) -> [f32; 3] {
    if weight > 0.0 {
        sum.map(|value| value / weight)
    } else {
        [0.0; 3]
    }
}

fn bilinear(colors: &[[f32; 3]], width: usize, height: usize, x: f32, y: f32) -> [f32; 3] {
    let x = x.clamp(0.0, (width - 1) as f32);
    let y = y.clamp(0.0, (height - 1) as f32);
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(width - 1), (y0 + 1).min(height - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let at = |x: usize, y: usize| colors[y * width + x];
    let mut output = [0.0; 3];
    for (channel, value) in output.iter_mut().enumerate() {
        let top = at(x0, y0)[channel] * (1.0 - fx) + at(x1, y0)[channel] * fx;
        let bottom = at(x0, y1)[channel] * (1.0 - fx) + at(x1, y1)[channel] * fx;
        *value = top * (1.0 - fy) + bottom * fy;
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(width: u32, height: u32, color: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
        (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .flat_map(|(x, y)| color(x, y))
            .collect()
    }

    fn square_mask(width: u32, height: u32, x0: u32, y0: u32, size: u32) -> Vec<u8> {
        (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .map(|(x, y)| {
                if (x0..x0 + size).contains(&x) && (y0..y0 + size).contains(&y) {
                    255
                } else {
                    0
                }
            })
            .collect()
    }

    #[test]
    fn a_painted_object_takes_the_uniform_background_color() {
        let (width, height) = (64, 48);
        let mask = square_mask(width, height, 20, 10, 16);
        let mut pixels = image(width, height, |x, y| {
            if (20..36).contains(&x) && (10..26).contains(&y) {
                [220, 20, 20]
            } else {
                [30, 90, 200]
            }
        });
        assert!(fill_from_surroundings(&mut pixels, &mask, width, height));
        assert!(pixels.chunks(3).all(|pixel| pixel == [30, 90, 200]));
    }

    #[test]
    fn unpainted_pixels_are_unchanged_and_fill_follows_nearby_colors() {
        let (width, height) = (64, 32);
        // Left half dark, right half light; the hole straddles the edge.
        let original = image(
            width,
            height,
            |x, _| if x < 32 { [10; 3] } else { [240; 3] },
        );
        let mask = square_mask(width, height, 16, 8, 32);
        let mut pixels = original.clone();
        // Paint an object color into the hole that must disappear.
        for (index, painted) in mask.iter().enumerate() {
            if *painted != 0 {
                pixels[index * 3..index * 3 + 3].copy_from_slice(&[255, 0, 255]);
            }
        }
        assert!(fill_from_surroundings(&mut pixels, &mask, width, height));
        for (index, painted) in mask.iter().enumerate() {
            let pixel = &pixels[index * 3..index * 3 + 3];
            if *painted == 0 {
                assert_eq!(pixel, &original[index * 3..index * 3 + 3]);
            } else {
                assert!(
                    pixel[0] == pixel[1] && pixel[1] == pixel[2],
                    "no object tint"
                );
            }
        }
        let at = |x: u32, y: u32| pixels[((y * width + x) * 3) as usize];
        assert!(at(17, 16) < 80, "left edge of the hole stays dark");
        assert!(at(46, 16) > 170, "right edge of the hole stays light");
        assert!(at(17, 16) < at(32, 16) && at(32, 16) < at(46, 16));
    }

    #[test]
    fn nothing_painted_or_everything_painted_leaves_the_image_unchanged() {
        let (width, height) = (8, 8);
        let original = image(width, height, |x, y| [x as u8 * 20, y as u8 * 20, 7]);
        let mut pixels = original.clone();
        assert!(!fill_from_surroundings(
            &mut pixels,
            &[0; 64],
            width,
            height
        ));
        assert!(!fill_from_surroundings(
            &mut pixels,
            &[255; 64],
            width,
            height
        ));
        assert_eq!(pixels, original);
    }

    #[test]
    fn non_square_and_odd_sizes_fill_every_painted_pixel() {
        let (width, height) = (37, 5);
        let mask = (0..37 * 5)
            .map(|index| if index % 37 == 36 { 0 } else { 255 })
            .collect::<Vec<u8>>();
        let mut pixels = image(
            width,
            height,
            |x, _| if x == 36 { [1, 2, 3] } else { [99; 3] },
        );
        assert!(fill_from_surroundings(&mut pixels, &mask, width, height));
        assert!(pixels.chunks(3).all(|pixel| pixel == [1, 2, 3]));
    }
}

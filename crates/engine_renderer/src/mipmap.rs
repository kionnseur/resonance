/// Returns the number of levels in a complete 2D mip chain.
pub(crate) fn mip_level_count(width: u32, height: u32) -> u32 {
    width.max(height).ilog2() + 1
}

/// Returns the dimensions of the next mip level.
pub(crate) fn next_mip_dimensions(width: u32, height: u32) -> (u32, u32) {
    ((width / 2).max(1), (height / 2).max(1))
}

/// Converts an encoded sRGB component to linear space.
fn srgb_to_linear(value: f64) -> f64 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

/// Converts a linear component to encoded sRGB.
fn linear_to_srgb(value: f64) -> f64 {
    if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

/// Encodes a normalized component as an unsigned byte.
fn encode_component(value: f64) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Generates the next RGBA8 mip level using area filtering.
///
/// Source dimensions and data length must have already
/// been validated by the caller.
pub(crate) fn downsample_rgba8(source: &[u8], width: u32, height: u32, srgb: bool) -> Vec<u8> {
    let (next_width, next_height) = next_mip_dimensions(width, height);

    let capacity = next_width as usize * next_height as usize * 4;

    let mut result = Vec::with_capacity(capacity);

    let scale_x = f64::from(width) / f64::from(next_width);

    let scale_y = f64::from(height) / f64::from(next_height);

    for dst_y in 0..next_height {
        let start_y = f64::from(dst_y) * scale_y;

        let end_y = (f64::from(dst_y + 1) * scale_y).min(f64::from(height));

        for dst_x in 0..next_width {
            let start_x = f64::from(dst_x) * scale_x;

            let end_x = (f64::from(dst_x + 1) * scale_x).min(f64::from(width));

            let first_x = start_x.floor() as u32;
            let first_y = start_y.floor() as u32;

            let last_x = (end_x.ceil() as u32).min(width);

            let last_y = (end_y.ceil() as u32).min(height);

            let mut accumulated = [0.0_f64; 4];
            let mut total_weight = 0.0_f64;

            for src_y in first_y..last_y {
                let overlap_y =
                    (end_y.min(f64::from(src_y + 1)) - start_y.max(f64::from(src_y))).max(0.0);

                for src_x in first_x..last_x {
                    let overlap_x =
                        (end_x.min(f64::from(src_x + 1)) - start_x.max(f64::from(src_x))).max(0.0);

                    let weight = overlap_x * overlap_y;

                    let offset = (src_y as usize * width as usize + src_x as usize) * 4;

                    let pixel = &source[offset..offset + 4];

                    for (channel, (sum, &byte)) in accumulated.iter_mut().zip(pixel).enumerate() {
                        let mut value = f64::from(byte) / 255.0;

                        // Alpha is always treated as linear data.
                        if srgb && channel < 3 {
                            value = srgb_to_linear(value);
                        }

                        *sum += value * weight;
                    }

                    total_weight += weight;
                }
            }

            for (channel, sum) in accumulated.into_iter().enumerate() {
                let mut value = sum / total_weight;

                if srgb && channel < 3 {
                    value = linear_to_srgb(value);
                }

                result.push(encode_component(value));
            }
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: [u8; 4] = [0, 0, 0, 255];
    const WHITE: [u8; 4] = [255, 255, 255, 255];

    #[test]
    fn mip_level_count_handles_various_dimensions() {
        let cases = [
            (1, 1, 1),
            (2, 2, 2),
            (3, 3, 2),
            (4, 4, 3),
            (60, 60, 6),
            (256, 256, 9),
            (1024, 1024, 11),
            (16, 4, 5),
            (1, 512, 10),
            (512, 1, 10),
        ];

        for (width, height, expected) in cases {
            assert_eq!(
                mip_level_count(width, height),
                expected,
                "Invalid mip count for {width}x{height}",
            );
        }
    }

    #[test]
    fn next_mip_dimensions_never_reach_zero() {
        let cases = [
            ((1, 1), (1, 1)),
            ((2, 2), (1, 1)),
            ((3, 3), (1, 1)),
            ((15, 15), (7, 7)),
            ((16, 4), (8, 2)),
            ((8, 1), (4, 1)),
            ((1, 8), (1, 4)),
        ];

        for ((width, height), expected) in cases {
            assert_eq!(next_mip_dimensions(width, height), expected,);
        }
    }

    #[test]
    fn non_power_of_two_chain_reaches_one_by_one() {
        let expected = [(60, 60), (30, 30), (15, 15), (7, 7), (3, 3), (1, 1)];

        let mut dimensions = (60, 60);

        for expected_dimensions in expected {
            assert_eq!(dimensions, expected_dimensions);

            dimensions = next_mip_dimensions(dimensions.0, dimensions.1);
        }

        assert_eq!(dimensions, (1, 1));
    }

    #[test]
    fn uniform_texture_preserves_its_color() {
        let color = [32, 96, 192, 255];

        let source = color.repeat(16);

        for srgb in [false, true] {
            let result = downsample_rgba8(&source, 4, 4, srgb);

            assert_eq!(result, color.repeat(4));
        }
    }

    #[test]
    fn linear_checkerboard_produces_gray_128() {
        let source = [BLACK, WHITE, WHITE, BLACK].concat();

        let result = downsample_rgba8(&source, 2, 2, false);

        assert_eq!(result, [128, 128, 128, 255]);
    }

    #[test]
    fn srgb_checkerboard_produces_gray_188() {
        let source = [BLACK, WHITE, WHITE, BLACK].concat();

        let result = downsample_rgba8(&source, 2, 2, true);

        assert_eq!(result, [188, 188, 188, 255]);
    }

    #[test]
    fn alpha_is_not_srgb_encoded() {
        let source = [
            [255, 255, 255, 0],
            [255, 255, 255, 255],
            [255, 255, 255, 255],
            [255, 255, 255, 0],
        ]
        .concat();

        let result = downsample_rgba8(&source, 2, 2, true);

        assert_eq!(result, [255, 255, 255, 128]);
    }

    #[test]
    fn odd_dimensions_preserve_the_last_column() {
        let source = [BLACK, BLACK, WHITE].concat();

        let result = downsample_rgba8(&source, 3, 1, false);

        assert_eq!(result, [85, 85, 85, 255]);
    }

    #[test]
    fn odd_dimensions_preserve_the_last_row() {
        let source = [BLACK, BLACK, WHITE].concat();

        let result = downsample_rgba8(&source, 1, 3, false);

        assert_eq!(result, [85, 85, 85, 255]);
    }

    #[test]
    fn odd_dimensions_use_weighted_coverage() {
        let source = [BLACK, BLACK, WHITE, BLACK, BLACK].concat();

        let result = downsample_rgba8(&source, 5, 1, false);

        assert_eq!(result, [51, 51, 51, 255, 51, 51, 51, 255,],);
    }

    #[test]
    fn every_generated_level_has_expected_size() {
        let mut width = 60;
        let mut height = 60;

        let mut pixels = WHITE.repeat(60 * 60);

        let count = mip_level_count(width, height);

        let mut total_bytes = pixels.len();

        for _ in 1..count {
            pixels = downsample_rgba8(&pixels, width, height, true);

            (width, height) = next_mip_dimensions(width, height);

            assert_eq!(pixels.len(), width as usize * height as usize * 4,);

            total_bytes += pixels.len();
        }

        assert_eq!((width, height), (1, 1));
        assert_eq!(pixels, WHITE);
        assert_eq!(total_bytes, 19_136);
    }
}

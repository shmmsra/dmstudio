use image::{ImageReader, RgbImage};
use std::error::Error;
use std::path::Path;

pub fn validate_output(path: &Path, width: u32, height: u32) -> Result<(), Box<dyn Error>> {
    let result = (|| -> Result<(), Box<dyn Error>> {
        let image = ImageReader::open(path)?
            .with_guessed_format()?
            .decode()?
            .to_rgb8();
        validate_pixels(&image, width, height).map_err(Into::into)
    })();
    result.map_err(|error| format!("invalid generated image {}: {error}", path.display()).into())
}

fn validate_pixels(image: &RgbImage, width: u32, height: u32) -> Result<(), &'static str> {
    if width == 0 || height == 0 || image.dimensions() != (width, height) {
        return Err("image dimensions do not match the generation request");
    }
    let first = image.get_pixel(0, 0);
    if image.pixels().all(|pixel| pixel == first) {
        return Err("image is a uniform color; generation failed image-content validation");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{validate_output, validate_pixels};
    use image::{ImageFormat, Rgb, RgbImage};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_FILE: AtomicU64 = AtomicU64::new(0);

    struct Fixture(PathBuf);

    impl Fixture {
        fn new(image: &RgbImage, format: ImageFormat) -> Self {
            let id = NEXT_FILE.fetch_add(1, Ordering::Relaxed);
            let directory =
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp/dms021-validation");
            std::fs::create_dir_all(&directory).expect("create local test artifact directory");
            let path = directory.join(format!(
                "dms021-validation-{}-{id}.{}",
                std::process::id(),
                format.extensions_str()[0]
            ));
            image.save_with_format(&path, format).unwrap();
            Self(path)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            std::fs::remove_file(&self.0).expect("remove test image");
        }
    }

    #[test]
    fn rejects_uniform_white_png_and_ppm_outputs() {
        let white = RgbImage::from_pixel(2, 2, Rgb([255, 255, 255]));
        for format in [ImageFormat::Png, ImageFormat::Pnm] {
            let fixture = Fixture::new(&white, format);
            let error = validate_output(&fixture.0, 2, 2).unwrap_err();
            assert!(error.to_string().contains("uniform color"), "{error}");
        }
    }

    #[test]
    fn rejects_other_uniform_colors_including_black() {
        for color in [[0, 0, 0], [255, 0, 0], [127, 127, 127]] {
            let image = RgbImage::from_pixel(2, 2, Rgb(color));
            assert!(validate_pixels(&image, 2, 2).is_err());
        }
    }

    #[test]
    fn accepts_nonuniform_png_and_ppm_outputs() {
        let mut image = RgbImage::from_pixel(2, 2, Rgb([255, 255, 255]));
        image.put_pixel(1, 1, Rgb([10, 20, 30]));
        for format in [ImageFormat::Png, ImageFormat::Pnm] {
            let fixture = Fixture::new(&image, format);
            validate_output(&fixture.0, 2, 2).unwrap();
        }
    }

    #[test]
    fn rejects_dimensions_that_do_not_match_the_request() {
        let mut image = RgbImage::new(2, 2);
        image.put_pixel(1, 1, Rgb([1, 2, 3]));
        let fixture = Fixture::new(&image, ImageFormat::Png);
        let error = validate_output(&fixture.0, 512, 512).unwrap_err();
        assert!(error.to_string().contains("dimensions"), "{error}");
    }

    #[test]
    fn rejects_corrupt_image_files() {
        let fixture = Fixture::new(&RgbImage::new(2, 2), ImageFormat::Png);
        std::fs::write(&fixture.0, b"not an image").unwrap();
        assert!(validate_output(&fixture.0, 2, 2).is_err());
    }

    #[test]
    fn reports_missing_output_with_its_path() {
        let fixture = Fixture::new(&RgbImage::new(2, 2), ImageFormat::Png);
        let path = fixture.0.clone();
        drop(fixture);
        let error = validate_output(&path, 2, 2).unwrap_err();
        assert!(error.to_string().contains(path.to_str().unwrap()));
    }
}

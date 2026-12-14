use flameshot_pixels::{ImageBuffer, Rgb};

fn solid(w: u32, h: u32, c: Rgb) -> ImageBuffer {
    ImageBuffer::filled(w, h, c)
}

const RED: Rgb = Rgb::new(255, 0, 0);
const WHITE: Rgb = Rgb::new(255, 255, 255);
const BLACK: Rgb = Rgb::new(0, 0, 0);

#[test]
fn pencil_stroke_paints_path() {
    let mut img = solid(20, 20, WHITE);
    img.draw_path(&[(2, 10), (10, 10), (17, 10)], RED, 1);
    assert_eq!(img.pixel(5, 10), RED);
    assert_eq!(img.pixel(17, 10), RED);
    assert_eq!(img.pixel(5, 5), WHITE);
}

#[test]
fn thick_stroke_covers_width() {
    let mut img = solid(30, 30, WHITE);
    img.draw_line((2, 15), (27, 15), RED, 5);
    assert_eq!(img.pixel(15, 13), RED);
    assert_eq!(img.pixel(15, 17), RED);
    assert_eq!(img.pixel(15, 11), WHITE);
}

#[test]
fn rectangle_is_outline_only() {
    let mut img = solid(30, 30, WHITE);
    img.draw_rectangle(5, 5, 20, 15, RED, 1);
    assert_eq!(img.pixel(5, 5), RED);
    assert_eq!(img.pixel(25, 20), RED); // inclusive far corner
    assert_eq!(img.pixel(15, 12), WHITE);
}

#[test]
fn circle_outline_centres_stay_background() {
    let mut img = solid(40, 40, WHITE);
    img.draw_circle(20, 20, 12, RED, 1);
    assert_eq!(img.pixel(20, 20), WHITE);
    assert_eq!(img.pixel(32, 20), RED);
    assert_eq!(img.pixel(20, 8), RED);
}

#[test]
fn arrow_has_shaft_and_head() {
    let mut img = solid(40, 24, WHITE);
    img.draw_arrow((4, 12), (34, 12), RED, 2);
    assert_eq!(img.pixel(20, 12), RED);
    // Head wings near the tip, off-axis.
    let wing = img.pixel(30, 8);
    assert_eq!(wing, RED);
    assert_eq!(img.pixel(4, 2), WHITE);
}

#[test]
fn marker_blends_alpha_over_background() {
    let mut img = solid(30, 20, WHITE);
    img.draw_line((2, 10), (27, 10), Rgb::new(255, 0, 0), 5);
    // Marker semantics are exercised through blend_line in the editor;
    // here the dedicated marker entry point with 50% colour must land
    // strictly between the background and the pure colour.
    let mut img2 = solid(30, 20, WHITE);
    img2.draw_marker_line((2, 10), (27, 10), RED, 5, 128);
    let p = img2.pixel(15, 10);
    assert!(p.r > 200, "r={p:?}");
    assert!(p.g > 90 && p.g < 190, "g={p:?}");
    assert!(p.b > 90 && p.b < 190, "b={p:?}");
    let _ = img.pixel(15, 10);
}

#[test]
fn pixelate_makes_block_uniform() {
    let mut img = solid(8, 8, WHITE);
    img.set_pixel(1, 1, BLACK);
    img.set_pixel(2, 2, BLACK);
    img.pixelate(0, 0, 8, 8, 4);
    let a = img.pixel(0, 0);
    assert_eq!(a, img.pixel(3, 3));
    assert_eq!(a, img.pixel(1, 2));
    // Average of 14 white + 2 black = 223 per channel (approx, rounding ok).
    assert!(a.r >= 200 && a.r <= 240, "{a:?}");
}

#[test]
fn invert_flips_rgb_keeps_alpha() {
    let mut img = solid(4, 2, Rgb::new(10, 20, 30));
    img.set_pixel(0, 0, Rgb::new(250, 128, 0));
    img.invert_region(0, 0, 4, 2);
    assert_eq!(img.pixel(0, 0), Rgb::new(5, 127, 255));
    assert_eq!(img.pixel(3, 1), Rgb::new(245, 235, 225));
}

#[test]
fn circle_count_draws_disc_and_digit() {
    let mut img = solid(40, 40, WHITE);
    img.draw_circle_count(20, 20, 10, 3, RED, WHITE);
    // Centre disc is filled with the tool colour...
    assert_eq!(img.pixel(16, 20), RED);
    // ...and the digit glyph paints contrast pixels inside the disc.
    let mut contrast = 0;
    for y in 14..26 {
        for x in 14..26 {
            if img.pixel(x, y) == WHITE {
                contrast += 1;
            }
        }
    }
    assert!(contrast > 3, "digit pixels: {contrast}");
}

#[test]
fn text_renders_ascii_glyphs() {
    let mut img = solid(60, 20, WHITE);
    img.draw_text(2, 2, "HI", RED, 2);
    let mut painted = 0;
    for y in 0..20 {
        for x in 0..60 {
            if img.pixel(x, y) == RED {
                painted += 1;
            }
        }
    }
    assert!(painted > 20, "painted {painted}");
    // Lowercase maps onto the same glyphs (mini font is uppercase-only).
    let mut img2 = solid(60, 20, WHITE);
    img2.draw_text(2, 2, "hi", RED, 2);
    assert_eq!(img.to_png_bytes().unwrap(), img2.to_png_bytes().unwrap());
}

#[test]
fn crop_bounds_and_png_round_trip() {
    let mut img = solid(10, 10, WHITE);
    img.set_pixel(7, 8, RED);
    let cropped = img.crop(5, 5, 100, 100).unwrap();
    assert_eq!((cropped.width(), cropped.height()), (5, 5));
    assert_eq!(cropped.pixel(2, 3), RED);

    let png = img.to_png_bytes().unwrap();
    assert_eq!(&png[0..4], b"\x89PNG");
    let decoded = ImageBuffer::from_png_bytes(&png).unwrap();
    assert_eq!(decoded.pixel(7, 8), RED);
    assert_eq!(decoded.pixel(0, 0), WHITE);
}

#[test]
fn huge_thickness_is_bounded_by_canvas() {
    // A hostile/huge config thickness must not hang the editor: the
    // stamp loop is clamped to the canvas.
    let mut img = solid(20, 20, WHITE);
    img.draw_line((2, 10), (17, 10), RED, 1_000_000);
    assert_eq!(img.pixel(10, 10), RED);
}

#[test]
fn ellipse_outline_wider_than_tall() {
    let mut img = solid(44, 24, WHITE);
    img.draw_ellipse(2, 2, 40, 20, RED, 1);
    assert_eq!(img.pixel(2, 12), RED);
    assert_eq!(img.pixel(42, 12), RED);
    assert_eq!(img.pixel(22, 2), RED);
    assert_eq!(img.pixel(22, 12), WHITE);
    assert_eq!(img.pixel(3, 3), WHITE);
}

#[test]
fn encodes_named_formats() {
    let img = solid(4, 4, RED);
    let gif = img.to_bytes_for_extension("gif", 75).unwrap();
    assert!(gif.starts_with(b"GIF8"), "{gif:?}");
    let webp = img.to_bytes_for_extension("webp", 75).unwrap();
    assert!(webp.starts_with(b"RIFF"), "{webp:?}");
    let bmp = img.to_bytes_for_extension("bmp", 75).unwrap();
    assert!(bmp.starts_with(b"BM"), "{bmp:?}");
    let jpg = img.to_bytes_for_extension("jpg", 75).unwrap();
    assert!(jpg.starts_with(&[0xFF, 0xD8]), "{jpg:?}");
    let png = img.to_bytes_for_extension("unknown-ext", 75).unwrap();
    assert!(png.starts_with(b"\x89PNG"));
}

#[test]
fn out_of_bounds_pixels_are_ignored_not_panics() {
    let mut img = solid(5, 5, WHITE);
    img.draw_line((-10, -10), (20, 20), RED, 3);
    img.set_pixel(100, 100, RED);
    // Out-of-bounds reads return black (documented sentinel); writes are dropped.
    assert_eq!(img.pixel(100, 100), BLACK);
}

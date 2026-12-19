//! Small, deterministic moonrise for the dashboard. Generated once on the CPU,
//! kept in a single texture and drawn as one quad. No image codec or timer.
use crate::paint::*;

const W: usize = 840;
const H: usize = 280;

fn noise(mut n: u32) -> f32 {
    n ^= n >> 16;
    n = n.wrapping_mul(0x7feb352d);
    n ^= n >> 15;
    n = n.wrapping_mul(0x846ca68b);
    (n ^ (n >> 16)) as f32 / u32::MAX as f32 - 0.5
}

fn terrain(x: f32, layer: u32) -> f32 {
    let mut height = 0.;
    let mut scale = 82.;
    for level in 0..7 {
        let t = x / scale;
        let seed = (layer * 20 + level) * 1024 + t as u32;
        height += scale * lerp(noise(seed)..=noise(seed + 1), t.fract());
        scale *= 0.5;
    }
    height
}

pub fn create(ctx: &Context) -> TextureHandle {
    let mut sky = ColorImage::new([W, H], BG);
    let moon = C::from_rgb(204, 255, 232);
    let water = C::from_rgb(86, 194, 169);
    let mut ridge = [0.; 5];
    let mut tree = 0_f32;
    for x in 0..W {
        let dx = x as f32 - 511.;
        let falloff = (1. - (dx / if dx < 0. { 510. } else { 335. }).powi(2)).max(0.);
        for (i, y) in ridge.iter_mut().enumerate() {
            let slope = if i % 2 == 0 { dx } else { -dx };
            *y = 149. + i as f32 * 15. + terrain(x as f32, i as u32) * 0.72
                - (slope - 28.).max(0.) * (0.32 - i as f32 * 0.011);
        }
        let base = 276. - (dx.abs() - 100.).max(0.) * 0.30 + terrain(x as f32, 7) * 0.45;
        let growth = noise(729 + (x as u32 / 6)) + 0.5;
        tree = (tree - 7.).max(growth * (dx.abs() * 0.13) * (1. + noise(x as u32)));
        for y in 0..H {
            let p = y as f32;
            let dy = p - 104.;
            let distance = (dx * dx + dy * dy).sqrt();
            let glow = (1. - distance / 255.).max(0.);
            let mut color = tint(water, BG, 0.63 * glow * glow + 0.15 * p / H as f32);
            if distance < 49. {
                color = tint(moon, color, (49. - distance).min(1.) * (0.88 - dy * 0.0025));
            }
            if y < 190 {
                for (i, &height) in ridge.iter().enumerate() {
                    if p >= height {
                        // Alternating headlands fade towards the waterline.
                        let fog = 0.27 * glow + (p - height).min(50.) * 0.0017;
                        color = tint(water, SIDE, (0.44 + fog) * (1. - 0.173 * i as f32));
                    }
                }
            } else {
                let shimmer = noise(y as u32 + 321);
                let width = 60. + shimmer * 48.;
                let light = (1. - dx.abs() / width).max(0.) * (0.52 + shimmer);
                let ripple = noise((y * W + x / 11) as u32);
                color = tint(
                    water,
                    SIDE,
                    (0.32 + light + ripple * 0.06) * (280. - p) / 90.,
                );
            }
            if p > base - tree {
                color = SIDE;
            }
            let grain = noise((x * H + y) as u32) * 0.035;
            let fade = (p / 58.).min(1.) * ((280. - p) / 53.).min(1.);
            sky[(x, y)] = tint(tint(TEXT, color, grain), BG, fade * falloff * falloff);
        }
    }
    ctx.load_texture("moonrise", sky, TextureOptions::LINEAR)
}

pub fn draw(ui: &Ui, scene: &TextureHandle, r: Rect) {
    let w = r.width().min(r.height() * 3.);
    let dest = Rect::from_center_size(r.right_center() - vec2(w / 2., 0.), vec2(w, w / 3.));
    ui.painter()
        .image(scene.id(), dest, rect(0.005, 0.01, 0.99, 0.98), C::WHITE);
}

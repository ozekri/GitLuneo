pub fn pixels(n: usize) -> Vec<u8> {
    let mut image = Vec::with_capacity(n * n * 4);
    for y in 0..n {
        for x in 0..n {
            let mut sum = [0_u32; 4];
            for i in 0..4 {
                for j in 0..4 {
                    let u = (x as f32 + (i as f32 + 0.5) / 4.) / n as f32 * 2. - 1.;
                    let v = (y as f32 + (j as f32 + 0.5) / 4.) / n as f32 * 2. - 1.;
                    let r = u.hypot(v);
                    let moon = r < 0.88 && (u - 0.39).hypot(v + 0.42) > 0.78;
                    let glint = ((u - 0.46).abs().sqrt() + (v + 0.44).abs().sqrt()) < 0.58;
                    let col = if glint {
                        Some([190, 255, 236])
                    } else if moon {
                        Some([
                            (114. - v * 50.) as u32,
                            (224. - v * 48.) as u32,
                            (200. - v * 16.) as u32,
                        ])
                    } else {
                        None
                    };
                    if let Some(rgb) = col {
                        for k in 0..3 {
                            sum[k] += rgb[k];
                        }
                        sum[3] += 1;
                    }
                }
            }
            for c in &sum[..3] {
                image.push((c / sum[3].max(1)) as u8);
            }
            image.push((sum[3] * 255 / 16) as u8);
        }
    }
    image
}

/// One 32-bit Windows icon resource, shared by the .exe and the tray.
pub fn icon(n: usize, unread: bool) -> Vec<u8> {
    let len = 40 + n * n * 4 + n.div_ceil(32) * 4 * n;
    let mut image = Vec::with_capacity(len);
    for x in [40, n as u32, 2 * n as u32, 0x200001, 0, 0, 0, 0, 0, 0] {
        image.extend(x.to_le_bytes());
    }
    for line in pixels(n).chunks_exact(n * 4).rev() {
        for p in line.as_chunks::<4>().0 {
            if unread {
                image.extend([p[0] / 2, p[1].saturating_sub(32), 255, p[3]]);
            } else {
                image.extend([p[2], p[1], p[0], p[3]]);
            }
        }
    }
    image.resize(len, 0);
    image
}

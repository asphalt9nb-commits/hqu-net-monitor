use crate::models::AlertLevel;
use std::f32::consts::{FRAC_PI_2, TAU};

/// Render a crisp 32x32 RGBA system tray icon showing a circular progress gauge
/// colored by traffic alert level.
pub fn render_tray_icon_rgba(progress: Option<f64>, level: AlertLevel) -> (Vec<u8>, u32, u32) {
    let size: u32 = 32;
    let mut buf = vec![0u8; (size * size * 4) as usize];

    let accent: [u8; 3] = match level {
        AlertLevel::Normal => [22, 119, 255],   // #1677ff Petal Blue
        AlertLevel::Warning => [245, 158, 11],  // amber-500
        AlertLevel::Critical => [239, 68, 68],  // red-500
        AlertLevel::Inactive => [148, 163, 184], // slate-400
    };

    let bg: [u8; 3] = [27, 33, 48];
    let track: [u8; 3] = [60, 68, 82];

    let cx = (size as f32 - 1.0) / 2.0;
    let cy = (size as f32 - 1.0) / 2.0;
    let outer_r = 14.5_f32;
    let ring_outer = 12.2_f32;
    let ring_inner = 8.4_f32;
    let dot_r = 3.4_f32;

    let frac = progress.unwrap_or(0.0).clamp(0.0, 1.0) as f32;

    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let dist = (dx * dx + dy * dy).sqrt();

            // Outer badge disk alpha (anti-aliased edge)
            let disk_alpha = (outer_r + 0.5 - dist).clamp(0.0, 1.0);
            if disk_alpha <= 0.0 {
                continue;
            }

            let mut r = bg[0] as f32;
            let mut g = bg[1] as f32;
            let mut b = bg[2] as f32;

            // Progress ring region
            let ring_outer_a = (ring_outer + 0.5 - dist).clamp(0.0, 1.0);
            let ring_inner_a = (dist - (ring_inner - 0.5)).clamp(0.0, 1.0);
            let ring_a = ring_outer_a.min(ring_inner_a);

            if ring_a > 0.0 {
                // Angle starting from 12 o'clock going clockwise: [0, TAU)
                let mut angle = dy.atan2(dx) + FRAC_PI_2;
                if angle < 0.0 {
                    angle += TAU;
                }
                let filled = progress.is_some() && angle <= frac * TAU;
                let col = if filled { accent } else { track };
                r = r * (1.0 - ring_a) + col[0] as f32 * ring_a;
                g = g * (1.0 - ring_a) + col[1] as f32 * ring_a;
                b = b * (1.0 - ring_a) + col[2] as f32 * ring_a;
            }

            // Center status indicator dot
            let dot_a = (dot_r + 0.5 - dist).clamp(0.0, 1.0);
            if dot_a > 0.0 {
                r = r * (1.0 - dot_a) + accent[0] as f32 * dot_a;
                g = g * (1.0 - dot_a) + accent[1] as f32 * dot_a;
                b = b * (1.0 - dot_a) + accent[2] as f32 * dot_a;
            }

            let idx = ((y * size + x) * 4) as usize;
            buf[idx] = r.round().clamp(0.0, 255.0) as u8;
            buf[idx + 1] = g.round().clamp(0.0, 255.0) as u8;
            buf[idx + 2] = b.round().clamp(0.0, 255.0) as u8;
            buf[idx + 3] = (disk_alpha * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }

    (buf, size, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tray_icon_dimensions_and_pixels() {
        let (rgba, w, h) = render_tray_icon_rgba(Some(0.65), AlertLevel::Normal);
        assert_eq!(w, 32);
        assert_eq!(h, 32);
        assert_eq!(rgba.len(), 32 * 32 * 4);
        // Corner pixel should be transparent
        assert_eq!(rgba[3], 0);
        // Center pixel should be opaque Petal Blue accent
        let center_idx = ((16 * 32 + 16) * 4) as usize;
        assert_eq!(rgba[center_idx + 3], 255);
        assert_eq!(rgba[center_idx + 2], 255);
    }
}

//! Projected 3D "top-down" geometry for the 88-key piano view.
//!
//! The keyboard is laid out in world space (x across the 52 white keys, y from
//! the near/front edge to the far/back edge, z up) and projected through a
//! pitched perspective camera that looks down from the player's side. Faces are
//! drawn with egui meshes/polygons so the view works with both the Glow and the
//! wgpu renderer (DX12 on Windows, Vulkan/GL on Linux).

use super::*;

const WHITE_T: f32 = 0.55;
const BLACK_H: f32 = 0.78;
const BLACK_LEN: f32 = 4.09;
const DEPTH: f32 = 6.6;
const WHITE_GAP: f32 = 0.055;
const BLACK_HALF_W: f32 = 0.265;

/// Camera setup: position (0, -CAM_Y, CAM_Z), looking at (0, LOOK_Y, 0).
/// This is the same downward pitch as a normal perspective camera, but placed
/// very far away (long telephoto lens): the projected key columns are
/// essentially orthographic (far/near width ratio ≈ 1.004), so their edges stay
/// parallel to the straight strip/card lines above, while the front faces and
/// raised black keys still get their 3D shading.
const CAM_Y: f32 = 192.0;
const CAM_Z: f32 = 640.0;
const LOOK_Y: f32 = 96.0;

#[derive(Clone, Debug)]
pub(super) struct Piano3dKey {
    pub note: u8,
    pub black: bool,
    /// Quad corners: back-left, back-right, front-right, front-left.
    pub top: [Pos2; 4],
    /// Near/front vertical face of the key.
    pub front: [Pos2; 4],
    /// Visible inner side face of a raised black key.
    pub side: Option<[Pos2; 4]>,
    pub y_far: f32,
    pub y_near: f32,
}

impl Piano3dKey {
    pub fn contains(&self, p: Pos2) -> bool {
        quad_contains(p, &self.top)
            || quad_contains(p, &self.front)
            || self.side.as_ref().is_some_and(|q| quad_contains(p, q))
    }

    /// 0 at the back/top of the key, 1 at the front/bottom (velocity).
    pub fn velocity_frac(&self, y: f32) -> f32 {
        let span = (self.y_near - self.y_far).max(1.0);
        ((y - self.y_far) / span).clamp(0.0, 1.0)
    }
}

fn quad_contains(p: Pos2, q: &[Pos2; 4]) -> bool {
    let mut pos = false;
    let mut neg = false;
    for i in 0..4 {
        let a = q[i];
        let b = q[(i + 1) % 4];
        let cross = (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
        if cross > 0.0001 {
            pos = true;
        } else if cross < -0.0001 {
            neg = true;
        }
        if pos && neg {
            return false;
        }
    }
    true
}

/// Project a world point with the fixed camera (perspective divide).
fn project_cam(x: f32, y: f32, z: f32) -> (f32, f32) {
    let fy0 = LOOK_Y + CAM_Y;
    let fz0 = -CAM_Z;
    let n = (fy0 * fy0 + fz0 * fz0).sqrt();
    let fy = fy0 / n;
    let fz = fz0 / n;
    // Camera "up" = right × forward = (0, -fz, fy).
    let uy = -fz;
    let uz = fy;
    let ry = y + CAM_Y;
    let rz = z - CAM_Z;
    let xc = x;
    let yc = ry * uy + rz * uz;
    let zc = ry * fy + rz * fz;
    if zc.abs() < 1.0e-5 {
        (0.0, 0.0)
    } else {
        (xc / zc, -yc / zc)
    }
}

/// Build the projected key faces for the current frame (white keys first, then
/// black keys, matching the paint order).
pub(super) fn build_piano_3d(area: Rect, s: f32, out: &mut Vec<Piano3dKey>) {
    out.clear();
    if area.width() < 50.0 || area.height() < 30.0 {
        return;
    }

    // Fit the projected keyboard bounding box into `area` (uniform scale).
    let mut min_u = f32::INFINITY;
    let mut max_u = f32::NEG_INFINITY;
    let mut min_v = f32::INFINITY;
    let mut max_v = f32::NEG_INFINITY;
    for x in [-26.0f32, 26.0] {
        for y in [0.0f32, DEPTH] {
            for z in [-WHITE_T, BLACK_H] {
                let (u, v) = project_cam(x, y, z);
                min_u = min_u.min(u);
                max_u = max_u.max(u);
                min_v = min_v.min(v);
                max_v = max_v.max(v);
            }
        }
    }
    let pw = (max_u - min_u).max(1.0e-4);
    let ph = (max_v - min_v).max(1.0e-4);
    // 4.7s makes the side rail match the top/bottom rail (~6px at s=1)
    // for the current 7.67 projection aspect and 1180x162 keyboard cell.
    let pad = Vec2::new(5.25 * s, 2.0 * s);
    let fit = if area.width() > pad.x * 2.0 + 20.0 && area.height() > pad.y * 2.0 + 20.0 {
        area.shrink2(pad)
    } else {
        area
    };
    let scale = (fit.width() / pw).min(fit.height() / ph);
    let center = fit.center();
    let mid_u = (min_u + max_u) * 0.5;
    let mid_v = (min_v + max_v) * 0.5;
    let to_screen = |x: f32, y: f32, z: f32| -> Pos2 {
        let (u, v) = project_cam(x, y, z);
        Pos2::new(
            center.x + (u - mid_u) * scale,
            center.y + (v - mid_v) * scale,
        )
    };

    // White keys.
    let mut wi = 0usize;
    for note in NOTE_MIN..=NOTE_MAX {
        if !is_white(note) {
            continue;
        }
        let x0 = -26.0 + wi as f32 + WHITE_GAP;
        let x1 = -26.0 + wi as f32 + 1.0 - WHITE_GAP;
        let top = [
            to_screen(x0, DEPTH, 0.0),
            to_screen(x1, DEPTH, 0.0),
            to_screen(x1, 0.0, 0.0),
            to_screen(x0, 0.0, 0.0),
        ];
        let front = [
            top[3],
            top[2],
            to_screen(x1, 0.0, -WHITE_T),
            to_screen(x0, 0.0, -WHITE_T),
        ];
        out.push(Piano3dKey {
            note,
            black: false,
            top,
            front,
            side: None,
            y_far: top[0].y,
            y_near: top[3].y,
        });
        wi += 1;
    }

    // Black keys (drawn/hit-tested on top of the white keys).
    let mut whites_before = 0usize;
    for note in NOTE_MIN..=NOTE_MAX {
        if is_white(note) {
            whites_before += 1;
            continue;
        }
        let cx = -26.0 + whites_before as f32;
        let x0 = cx - BLACK_HALF_W;
        let x1 = cx + BLACK_HALF_W;
        let d0 = DEPTH - BLACK_LEN;
        let top = [
            to_screen(x0, DEPTH, BLACK_H),
            to_screen(x1, DEPTH, BLACK_H),
            to_screen(x1, d0, BLACK_H),
            to_screen(x0, d0, BLACK_H),
        ];
        let front = [
            top[3],
            top[2],
            to_screen(x1, d0, 0.0),
            to_screen(x0, d0, 0.0),
        ];
        // A single inner side face is visible from the centred camera.
        let sx = if cx < 0.0 { x1 } else { x0 };
        let side = [
            to_screen(sx, d0, 0.0),
            to_screen(sx, d0, BLACK_H),
            to_screen(sx, DEPTH, BLACK_H),
            to_screen(sx, DEPTH, 0.0),
        ];
        out.push(Piano3dKey {
            note,
            black: true,
            top,
            front,
            side: Some(side),
            y_far: top[0].y,
            y_near: top[3].y,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_88_projectable_keys_with_working_hit_test() {
        let area = Rect::from_min_size(Pos2::new(20.0, 30.0), Vec2::new(1100.0, 140.0));
        let mut keys = Vec::new();
        build_piano_3d(area, 1.0, &mut keys);
        assert_eq!(keys.len(), 88);
        assert_eq!(keys.iter().filter(|k| k.black).count(), 36);
        assert_eq!(keys.iter().filter(|k| !k.black).count(), 52);
        for k in &keys {
            for p in k.top.iter().chain(k.front.iter()) {
                assert!(p.x.is_finite() && p.y.is_finite());
                assert!(p.x >= area.left() - 2.0 && p.x <= area.right() + 2.0);
                assert!(p.y >= area.top() - 2.0 && p.y <= area.bottom() + 2.0);
            }
        }

        // A black key's top face takes priority over the white keys underneath.
        let black = keys.iter().find(|k| k.black).unwrap();
        let center = Pos2::new(
            (black.top[0].x + black.top[2].x) * 0.5,
            (black.top[0].y + black.top[2].y) * 0.5,
        );
        let hit_black = keys.iter().filter(|k| k.black).find(|k| k.contains(center));
        assert_eq!(hit_black.map(|k| k.note), Some(black.note));

        // White key hit test (use its top-face centre).
        let white = keys.iter().find(|k| !k.black).unwrap();
        let wc = Pos2::new(
            (white.top[0].x + white.top[2].x) * 0.5,
            (white.top[0].y + white.top[2].y) * 0.5,
        );
        let hit_white = keys.iter().filter(|k| !k.black).find(|k| k.contains(wc));
        assert_eq!(hit_white.map(|k| k.note), Some(white.note));
        // Behind the keyboard is outside every key.
        assert!(
            !keys
                .iter()
                .any(|k| k.contains(Pos2::new(area.center().x, area.top() - 4.0)))
        );
    }
}

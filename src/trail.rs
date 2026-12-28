//! Vệt con trỏ: cái đuôi đuổi theo đầu và tan dần.
use std::time::Instant;

pub struct Trail {
    tail: [f32; 4],
    last: Instant,
}

impl Trail {
    pub fn new(at: [f32; 4]) -> Self {
        Self { tail: at, last: Instant::now() }
    }

    /// Kéo đuôi về phía con trỏ (x, y, rộng, cao). Trả về đuôi khi còn đủ xa.
    pub fn follow(&mut self, head: [f32; 4], shortest: f32) -> Option<[f32; 4]> {
        // Lâu không vẽ thì vẫn chỉ tính một khung, kẻo cú nhảy đầu mất vệt.
        let dt = self.last.elapsed().as_secs_f32().min(1.0 / 60.0);
        self.last = Instant::now();
        let k = 1.0 - (-dt / 0.07).exp();
        for (t, h) in self.tail.iter_mut().zip(head) {
            *t += (h - *t) * k;
        }
        let far = (head[0] - self.tail[0]).hypot(head[1] - self.tail[1]) > shortest;
        if !far {
            // Gõ chữ bình thường thì không để lại gì.
            self.tail = head;
        }
        far.then_some(self.tail)
    }
}

/// Bao lồi của hai hình chữ nhật, mỗi đỉnh kèm độ đậm (đuôi 0, đầu 1).
pub fn outline(tail: [f32; 4], head: [f32; 4]) -> Vec<(f32, f32, f32)> {
    let (dx, dy) = (head[0] - tail[0], head[1] - tail[1]);
    let length = (dx * dx + dy * dy).max(1.0);
    let mut points = Vec::with_capacity(8);
    for ([x, y, w, h], weight) in [(tail, 0.0), (head, 1.0)] {
        points.extend([(x, y, weight), (x + w, y, weight), (x + w, y + h, weight), (x, y + h, weight)]);
    }
    points.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let cross = |o: (f32, f32, f32), a: (f32, f32, f32), b: (f32, f32, f32)| {
        (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
    };
    let mut hull: Vec<(f32, f32, f32)> = Vec::with_capacity(16);
    for pass in 0..2 {
        let start = hull.len();
        for i in 0..points.len() {
            let p = points[if pass == 0 { i } else { points.len() - 1 - i }];
            while hull.len() >= start + 2 && cross(hull[hull.len() - 2], hull[hull.len() - 1], p) <= 0.0 {
                hull.pop();
            }
            hull.push(p);
        }
        hull.pop();
    }
    // Độ đậm theo vị trí dọc đường đi, để mờ đều.
    for p in &mut hull {
        let along = ((p.0 - tail[0]) * dx + (p.1 - tail[1]) * dy) / length;
        p.2 = along.clamp(0.0, 1.0);
    }
    hull
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_long_jumps_only() {
        let mut t = Trail::new([0.0, 0.0, 10.0, 20.0]);
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert!(t.follow([10.0, 0.0, 10.0, 20.0], 15.0).is_none());
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert!(t.follow([400.0, 200.0, 10.0, 20.0], 15.0).is_some());
        assert_eq!(outline([0.0, 0.0, 10.0, 20.0], [400.0, 200.0, 10.0, 20.0]).len(), 6);
    }
}

//! Cây chia ô trong một tab.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

pub enum Node {
    Leaf(u64),
    /// `side_by_side`: true = trái/phải, false = trên/dưới.
    /// `ratio`: phần dành cho `a`, từ 0 tới 1.
    Split { side_by_side: bool, ratio: f32, a: Box<Node>, b: Box<Node> },
}

/// Một đường chia kéo được.
pub struct Divider {
    /// Đường đi từ gốc tới nút chia: false = nhánh `a`, true = nhánh `b`.
    pub path: Vec<bool>,
    pub side_by_side: bool,
    /// Vùng mà nút này chia đôi.
    pub area: Rect,
    pub line: Rect,
}

/// Cắt `r` làm hai theo tỉ lệ, chừa lại một khe `GAP`.
fn cut(r: Rect, side_by_side: bool, ratio: f32) -> (Rect, Rect) {
    if side_by_side {
        let w = ((r.w - GAP) * ratio).floor();
        (Rect { w, ..r }, Rect { x: r.x + w + GAP, w: r.w - w - GAP, ..r })
    } else {
        let h = ((r.h - GAP) * ratio).floor();
        (Rect { h, ..r }, Rect { y: r.y + h + GAP, h: r.h - h - GAP, ..r })
    }
}

pub const GAP: f32 = 1.0;

impl Node {
    pub fn layout(&self, r: Rect, out: &mut Vec<(u64, Rect)>) {
        match self {
            Node::Leaf(id) => out.push((*id, r)),
            Node::Split { side_by_side, ratio, a, b } => {
                let (first, second) = cut(r, *side_by_side, *ratio);
                a.layout(first, out);
                b.layout(second, out);
            }
        }
    }

    pub fn dividers(&self, r: Rect) -> Vec<Divider> {
        let mut out = Vec::new();
        self.collect_dividers(r, &mut Vec::new(), &mut out);
        out
    }

    fn collect_dividers(&self, r: Rect, path: &mut Vec<bool>, out: &mut Vec<Divider>) {
        let Node::Split { side_by_side, ratio, a, b } = self else { return };
        let (first, second) = cut(r, *side_by_side, *ratio);
        let line = if *side_by_side {
            Rect { x: first.x + first.w, w: GAP, ..r }
        } else {
            Rect { y: first.y + first.h, h: GAP, ..r }
        };
        out.push(Divider { path: path.clone(), side_by_side: *side_by_side, area: r, line });
        for (child, rect, branch) in [(a, first, false), (b, second, true)] {
            path.push(branch);
            child.collect_dividers(rect, path, out);
            path.pop();
        }
    }

    pub fn set_ratio(&mut self, path: &[bool], value: f32) {
        if let Node::Split { ratio, a, b, .. } = self {
            match path.split_first() {
                None => *ratio = value,
                Some((false, rest)) => a.set_ratio(rest, value),
                Some((true, rest)) => b.set_ratio(rest, value),
            }
        }
    }

    pub fn split(&mut self, target: u64, new: u64, side_by_side: bool) -> bool {
        match self {
            Node::Leaf(id) if *id == target => {
                let (a, b) = (Box::new(Node::Leaf(target)), Box::new(Node::Leaf(new)));
                *self = Node::Split { side_by_side, ratio: 0.5, a, b };
                true
            }
            Node::Leaf(_) => false,
            Node::Split { a, b, .. } => a.split(target, new, side_by_side) || b.split(target, new, side_by_side),
        }
    }

    /// Bỏ một ô; trả về None nếu cây không còn gì.
    pub fn remove(self, target: u64) -> Option<Node> {
        match self {
            Node::Leaf(id) => (id != target).then_some(Node::Leaf(id)),
            Node::Split { side_by_side, ratio, a, b } => match (a.remove(target), b.remove(target)) {
                (Some(a), Some(b)) => Some(Node::Split { side_by_side, ratio, a: Box::new(a), b: Box::new(b) }),
                (a, b) => a.or(b),
            },
        }
    }

    pub fn leaves(&self) -> Vec<u64> {
        let mut out = Vec::new();
        self.layout(Rect::default(), &mut out);
        out.into_iter().map(|(id, _)| id).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_and_remove() {
        let mut tree = Node::Leaf(1);
        assert!(tree.split(1, 2, true));
        assert!(tree.split(2, 3, false));
        let mut out = Vec::new();
        tree.layout(Rect { x: 0.0, y: 0.0, w: 101.0, h: 101.0 }, &mut out);
        assert_eq!(out[0], (1, Rect { x: 0.0, y: 0.0, w: 50.0, h: 101.0 }));
        assert_eq!(out[2], (3, Rect { x: 51.0, y: 51.0, w: 50.0, h: 50.0 }));
        let tree = tree.remove(2).unwrap();
        assert_eq!(tree.leaves(), vec![1, 3]);
        assert!(tree.remove(1).unwrap().remove(3).is_none());
    }

    #[test]
    fn dividers_can_be_dragged() {
        let area = Rect { x: 0.0, y: 0.0, w: 101.0, h: 101.0 };
        let mut tree = Node::Leaf(1);
        tree.split(1, 2, true);
        tree.split(2, 3, false);
        let dividers = tree.dividers(area);
        assert_eq!(dividers.len(), 2);
        assert_eq!(dividers[1].path, vec![true]);
        assert_eq!(dividers[1].line, Rect { x: 51.0, y: 50.0, w: 50.0, h: 1.0 });
        tree.set_ratio(&dividers[0].path, 0.25);
        let mut out = Vec::new();
        tree.layout(area, &mut out);
        assert_eq!(out[0].1.w, 25.0);
        assert_eq!(out[1].1, Rect { x: 26.0, y: 0.0, w: 75.0, h: 50.0 });
    }
}

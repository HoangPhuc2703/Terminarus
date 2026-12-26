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
    Split { side_by_side: bool, a: Box<Node>, b: Box<Node> },
}

pub const GAP: f32 = 1.0;

impl Node {
    pub fn layout(&self, r: Rect, out: &mut Vec<(u64, Rect)>) {
        match self {
            Node::Leaf(id) => out.push((*id, r)),
            Node::Split { side_by_side: true, a, b } => {
                let w = ((r.w - GAP) / 2.0).floor();
                a.layout(Rect { w, ..r }, out);
                b.layout(Rect { x: r.x + w + GAP, w: r.w - w - GAP, ..r }, out);
            }
            Node::Split { a, b, .. } => {
                let h = ((r.h - GAP) / 2.0).floor();
                a.layout(Rect { h, ..r }, out);
                b.layout(Rect { y: r.y + h + GAP, h: r.h - h - GAP, ..r }, out);
            }
        }
    }

    pub fn split(&mut self, target: u64, new: u64, side_by_side: bool) -> bool {
        match self {
            Node::Leaf(id) if *id == target => {
                *self = Node::Split { side_by_side, a: Box::new(Node::Leaf(target)), b: Box::new(Node::Leaf(new)) };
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
            Node::Split { side_by_side, a, b } => match (a.remove(target), b.remove(target)) {
                (Some(a), Some(b)) => Some(Node::Split { side_by_side, a: Box::new(a), b: Box::new(b) }),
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
}

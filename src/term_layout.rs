//! Árvore binária de painéis de terminal: folhas são ids de shell, nós internos são divisores.
//! `ratio` (0..1) é a posição do divisor, preservada ao mover.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitDir { Right, Down }

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Leaf(i32),
    Split { dir: SplitDir, ratio: f32, a: Box<Node>, b: Box<Node> },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub root: Node,
    pub next_id: i32,
}

impl Default for Layout { fn default() -> Self { Layout::new() } }

fn contains(n: &Node, id: i32) -> bool {
    match n { Node::Leaf(i) => *i == id, Node::Split { a, b, .. } => contains(a, id) || contains(b, id) }
}

fn leaves(n: &Node, out: &mut Vec<i32>) {
    match n { Node::Leaf(i) => out.push(*i), Node::Split { a, b, .. } => { leaves(a, out); leaves(b, out); } }
}

/// Troca a folha `id` por `f(folha)`.
fn replace_leaf(n: &mut Node, id: i32, f: &mut dyn FnMut(Node) -> Node) -> bool {
    match n {
        Node::Leaf(i) if *i == id => { let old = std::mem::replace(n, Node::Leaf(-1)); *n = f(old); true }
        Node::Leaf(_) => false,
        Node::Split { a, b, .. } => replace_leaf(a, id, f) || replace_leaf(b, id, f),
    }
}

/// Remove a folha `id`, recolhendo o pai (o irmão assume o lugar). Falso se `id` é a única folha.
fn detach(n: &mut Node, id: i32) -> bool {
    let Node::Split { a, b, .. } = n else { return false };
    if matches!(**a, Node::Leaf(i) if i == id) { let sib = std::mem::replace(&mut **b, Node::Leaf(-1)); *n = sib; return true; }
    if matches!(**b, Node::Leaf(i) if i == id) { let sib = std::mem::replace(&mut **a, Node::Leaf(-1)); *n = sib; return true; }
    detach(a, id) || detach(b, id)
}

impl Layout {
    pub fn new() -> Layout { Layout { root: Node::Leaf(1), next_id: 2 } }

    pub fn has(&self, id: i32) -> bool { contains(&self.root, id) }
    pub fn count(&self) -> usize { self.leaves().len() }
    pub fn leaves(&self) -> Vec<i32> { let mut v = Vec::new(); leaves(&self.root, &mut v); v }

    /// Divide a folha `id`, criando uma nova à direita/abaixo. Retorna o id novo.
    pub fn split(&mut self, id: i32, dir: SplitDir) -> Option<i32> {
        if !self.has(id) { return None; }
        let nid = self.next_id;
        let ok = replace_leaf(&mut self.root, id, &mut |old| Node::Split { dir, ratio: 0.5, a: Box::new(old), b: Box::new(Node::Leaf(nid)) });
        if ok { self.next_id += 1; Some(nid) } else { None }
    }

    /// Remove uma folha, recolhendo o pai. Falso quando é a última folha.
    pub fn remove(&mut self, id: i32) -> bool { self.has(id) && detach(&mut self.root, id) }

    /// Move `src` para junto de `dst`: `before` coloca antes/à esquerda/acima.
    pub fn move_pane(&mut self, src: i32, dst: i32, dir: SplitDir, before: bool) -> bool {
        if src == dst || !self.has(src) || !self.has(dst) { return false; }
        if !detach(&mut self.root, src) { return false; }
        replace_leaf(&mut self.root, dst, &mut |d| {
            let (a, b) = if before { (Node::Leaf(src), d) } else { (d, Node::Leaf(src)) };
            Node::Split { dir, ratio: 0.5, a: Box::new(a), b: Box::new(b) }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_with_one_leaf() {
        let l = Layout::new();
        assert_eq!(l.leaves(), vec![1]);
        assert!(l.has(1) && !l.has(2));
        assert_eq!(l.count(), 1);
    }

    #[test]
    fn split_creates_ids_and_order() {
        let mut l = Layout::new();
        assert_eq!(l.split(1, SplitDir::Right), Some(2));
        assert_eq!(l.split(2, SplitDir::Down), Some(3));
        assert_eq!(l.leaves(), vec![1, 2, 3]);
        assert_eq!(l.split(99, SplitDir::Right), None);
        assert_eq!(l.next_id, 4);
    }

    #[test]
    fn remove_collapses_parent() {
        let mut l = Layout::new();
        l.split(1, SplitDir::Right);
        l.split(2, SplitDir::Down);
        assert!(l.remove(2));
        assert_eq!(l.leaves(), vec![1, 3]);
        assert!(l.remove(1));
        assert_eq!(l.root, Node::Leaf(3));
        assert!(!l.remove(3), "a última folha fica");
        assert!(!l.remove(42));
    }

    #[test]
    fn move_pane_before_and_after() {
        let mut l = Layout::new();
        l.split(1, SplitDir::Right);
        l.split(2, SplitDir::Right); // 1 | (2 | 3)
        assert!(l.move_pane(3, 1, SplitDir::Right, true));
        assert_eq!(l.leaves(), vec![3, 1, 2]);
        assert!(l.move_pane(3, 2, SplitDir::Down, false));
        assert_eq!(l.leaves(), vec![1, 2, 3]);
        assert_eq!(l.count(), 3);
    }

    #[test]
    fn move_rejects_bad_requests() {
        let mut l = Layout::new();
        assert!(!l.move_pane(1, 1, SplitDir::Right, true));
        assert!(!l.move_pane(1, 2, SplitDir::Right, true));
        l.split(1, SplitDir::Right);
        assert!(!l.move_pane(1, 7, SplitDir::Right, true));
        assert_eq!(l.leaves(), vec![1, 2], "falha não altera a árvore");
    }

    #[test]
    fn move_in_two_panes_swaps_sides() {
        let mut l = Layout::new();
        l.split(1, SplitDir::Right);
        assert!(l.move_pane(2, 1, SplitDir::Down, true));
        assert_eq!(l.leaves(), vec![2, 1]);
        match &l.root { Node::Split { dir, .. } => assert_eq!(*dir, SplitDir::Down), _ => panic!() }
    }
}

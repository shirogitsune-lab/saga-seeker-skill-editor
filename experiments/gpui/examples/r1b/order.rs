pub(super) struct Order([&'static str; 3]);

impl Default for Order {
    fn default() -> Self {
        Self(["森の道", "港町", "森の泉"])
    }
}

impl Order {
    pub(super) fn visible(&self, query: &str) -> Vec<&'static str> {
        self.0
            .iter()
            .copied()
            .filter(|name| name.contains(query))
            .collect()
    }

    pub(super) fn move_to(&mut self, query: &str, from: &str, to: &str) {
        let mut items = self.visible(query);
        let (Some(a), Some(b)) = (
            items.iter().position(|&n| n == from),
            items.iter().position(|&n| n == to),
        ) else {
            return;
        };
        let moved = items.remove(a);
        items.insert(b, moved);
        for (slot, name) in self
            .0
            .iter_mut()
            .filter(|name| name.contains(query))
            .zip(items)
        {
            *slot = name;
        }
    }
}

#[test]
fn reorder_only_visible_items_and_keep_hidden_slots() {
    let mut order = Order::default();
    assert_eq!(order.visible("森"), ["森の道", "森の泉"]);
    order.move_to("森", "森の泉", "森の道");
    assert_eq!(order.visible(""), ["森の泉", "港町", "森の道"]);
    order.move_to("森", "港町", "森の道");
    assert_eq!(order.visible(""), ["森の泉", "港町", "森の道"]);
    assert!(order.visible("空").is_empty());
}

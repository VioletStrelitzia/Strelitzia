// This file is staged inside Ropey's rope_builder module in release builds.
// Cache lifetime is one builder input, never a process, tab or file.
fn violet_leaf(cache: &mut [Option<Arc<Node>>], text: &str) -> Arc<Node> {
    use std::convert::TryInto;
    let make = || Arc::new(Node::Leaf(NodeText::from_str(text)));
    if cache.is_empty() || text.len() < 512 {
        return make();
    }
    let bytes = text.as_bytes();
    let word = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
    let sample = word(0) ^ (word(bytes.len() / 2) << 17) ^ (word(bytes.len() - 8) << 39);
    let slot = &mut cache[(sample.wrapping_mul(0x9e3779b97f4a7c15) >> 58) as usize];
    // Samples only choose a candidate. Even equal-length collisions must
    // compare every byte. Ropey's normal Arc::make_mut handles later edits.
    if let Some(node) = slot.as_ref() {
        if node.leaf_text() == text {
            return node.clone();
        }
    }
    let leaf = make();
    *slot = Some(leaf.clone());
    leaf
}

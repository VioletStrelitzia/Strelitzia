use criterion::{Criterion, criterion_group, criterion_main};
use violet_core::{Buffer, Rope, Selection};
fn edit(c: &mut Criterion) {
    let mut buffer = Buffer::new(Rope::from_str(&"0123456789abcdef\n".repeat(616810)));
    let mut selections = vec![Selection::at(0)];
    c.bench_function("10 MiB insert and undo", |b| {
        b.iter(|| {
            buffer.replace(&mut selections, "改");
            buffer.history(&mut selections, false);
        })
    });
}
criterion_group!(benches, edit);
criterion_main!(benches);

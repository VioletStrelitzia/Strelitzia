//! Fast syntax-only comparison and independent stdin smoke test.
use std::io::{self, BufRead};
use violet_markdown::Event;

fn main() {
    for line in io::stdin().lock().lines() {
        let s: String = serde_json::from_str(&line.unwrap()).expect("JSON string");
        let mut events = Vec::new();
        let mut literal = String::new();
        let mut q = 0..0;
        for (e, r) in violet_markdown_native::events(&s) {
            if !literal.is_empty() && (q.end != r.start || !matches!(e, Event::Text(_))) {
                events.push(format!("{q:?} Text({literal:?})"));
                literal.clear()
            }
            if let Event::Text(t) = e {
                if literal.is_empty() {
                    q.start = r.start
                }
                q.end = r.end;
                literal.push_str(&t)
            } else {
                events.push(format!("{r:?} {e:?}"))
            }
        }
        if !literal.is_empty() {
            events.push(format!("{q:?} Text({literal:?})"))
        }
        println!("{}", serde_json::to_string(&events).unwrap())
    }
}

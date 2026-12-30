fn main() {}

sundae::routes! {
    "/images/img-{id}.png" params { id: u32 } => images::Page,
}

fn main() {}

sundae::routes! {
    "/images/img-{id}.png" (id: u32) => images::Page,
}

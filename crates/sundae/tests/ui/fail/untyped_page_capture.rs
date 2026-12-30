fn main() {}

sundae::routes! {
    "/posts/{slug}" => posts::Page,
}

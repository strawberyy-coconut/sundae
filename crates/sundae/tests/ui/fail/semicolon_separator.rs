fn main() {}

sundae::routes! {
    "/" => home::Page;
    "/about" => about::Page,
}

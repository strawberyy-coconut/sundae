fn main() {}

sundae::routes! {
    "/" [layout = foo::Foo] => home::Page,
}

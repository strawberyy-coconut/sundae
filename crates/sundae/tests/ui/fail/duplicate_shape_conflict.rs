fn main() {}

sundae::routes! {
    "/users" {
        "/{id}" (id: UserId) => users::ById,
        "/{name}" (name: UserName) => users::ByName,
    }
}

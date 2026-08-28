/// A variety represents whether something is a single type `T` or multiple type `Vec<U>`. 
#[derive(Debug, Clone)]
pub enum Variety<T, U> {
    /// The single variant of type `T`.
    Single(T),
    /// The multiple variant of type `Vec<U>`.
    Multiple(Vec<U>),
}
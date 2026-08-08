#[derive(Debug)]
/// The variety represents if there is a single or multiple variation of something.
/// This indication is imporant for many specific interpretation use-cases where
/// something only applies to either variant. 
pub enum Variety {
    Single,
    Multiple,
}
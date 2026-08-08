#[derive(Debug)]
/// The modality represents whether anything is local, remote, or both.
/// This is used in identifying queries, tables, etc... and serves as the
/// entry point to distilling.
pub enum Modality {
    Local,
    Remote,
    Hybrid,
    Unknown,
}
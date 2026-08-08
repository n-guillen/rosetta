use std::{fs::File, io::Read};
pub mod interpret;
pub mod distill;
use crate::distill::{chunk_and_distill};

fn main() {
    let mut file = File::open("C:/Users/nguillen/development/enrsd/rosetta/sql/4.ignore.sql").expect("Unable to open file.");
    let mut contents = String::new();
    file.read_to_string(&mut contents).expect("Unable to read from file.");

    let interpreted = chunk_and_distill(contents);
    println!("");
    println!("{}", interpreted);
    println!("");
}

use std::{fs::File, io::Read};
pub mod interpret;
use crate::interpret::{chunk_and_interpret};

fn main() {
    let mut file = File::open("C:/Users/nguillen/development/wcu/software/software-rosetta-interpreter/sql/4.sql").expect("Unable to open file.");
    let mut contents = String::new();
    file.read_to_string(&mut contents).expect("Unable to read from file.");

    let interpreted = chunk_and_interpret(contents);
    println!("");
    println!("{}", interpreted);
    println!("");
}

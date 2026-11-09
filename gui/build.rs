fn main() {
    // The pages and the generated combine output are embedded at compile time;
    // make Cargo notice page edits and new files when the editor is rebuilt.
    println!("cargo:rerun-if-changed=assets/pages");
    println!("cargo:rerun-if-changed=assets/pages.txt");
}

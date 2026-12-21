fn main() {
    println!("cargo::rerun-if-changed=resources/views");
    println!("cargo::rerun-if-changed=resources/assets");
    println!("cargo::rerun-if-changed=database/migrations");
}

fn main() {
    let target = std::env::var("TARGET").expect("Cargo build target");
    println!("cargo:rustc-env=SHINKI_EMU_BUILD_TARGET={target}");
}

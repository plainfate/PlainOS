// 内核的链接脚本通过 build.rs 传：用户程序（同一 target）用另一份链接脚本。
fn main() {
    let dir = env!("CARGO_MANIFEST_DIR");
    println!("cargo:rustc-link-arg=-T{dir}/linker.ld");
    println!("cargo:rerun-if-changed=linker.ld");
}

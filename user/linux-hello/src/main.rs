//! G10：一个未经修改的静态 Linux 程序（用 aarch64-unknown-linux-musl 目标编）。
//! 它只会用 Linux 的系统调用——plainkernel 的 Linux 兼容层要让它跑起来。

fn main() {
    println!("hello from linux");
}

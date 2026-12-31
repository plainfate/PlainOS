//! G11：网络测试程序（未经修改的标准 Linux 程序，aarch64 musl 静态链接）。
//!
//! 用 std::net::TcpStream 走一遍：socket → connect → write → read → close。
//! 目标地址写死为 QEMU `-netdev user` 里的宿主机网关 10.0.2.2:18080
//! （测试时在宿主机上起一个 HTTP 服务）。

use std::io::{Read, Write};
use std::net::TcpStream;

fn main() {
    println!("net-hello: connecting to 10.0.2.2:18080");
    let mut s = match TcpStream::connect("10.0.2.2:18080") {
        Ok(s) => s,
        Err(e) => {
            println!("net-hello: connect failed: {}", e);
            std::process::exit(1);
        }
    };
    println!("net-hello: connected");
    let req = b"GET /hello.txt HTTP/1.0\r\nHost: 10.0.2.2\r\n\r\n";
    if let Err(e) = s.write_all(req) {
        println!("net-hello: write failed: {}", e);
        std::process::exit(1);
    }
    println!("net-hello: request sent");
    let mut buf = [0u8; 1024];
    let mut total = 0usize;
    loop {
        match s.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let text = String::from_utf8_lossy(&buf[..n]);
                for line in text.lines() {
                    println!("net-hello: got: {}", line);
                }
                total += n;
                if total > 2048 {
                    break;
                }
            }
            Err(e) => {
                println!("net-hello: read failed: {}", e);
                std::process::exit(1);
            }
        }
    }
    println!("net-hello: done, {} bytes", total);
    println!("net-hello: ok");
}

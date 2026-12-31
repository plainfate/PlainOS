# 第三方组件与许可证声明

本项目（PlainOS / plainkernel）以 **Apache License 2.0** 发布（见 [LICENSE](LICENSE)）。

本文件列出仓库中**随附的第三方组件**（二进制、数据文件与 Rust 依赖），以及它们各自的
许可证与出处。这些组件**不是本项目的作品**，各自遵循自己的许可证，**不适用本项目的
Apache-2.0**。我们未对它们做任何修改，只是原样收录（vendoring），以便离线构建镜像。

---

## 一、`vendor/` 下的二进制与数据文件

| 文件 | 来源 | 版本 | 许可证 |
|---|---|---|---|
| `vendor/busybox.static` | Alpine Linux `main/aarch64` 的 `busybox-static` 包 | 1.37.0-r31 | **GPL-2.0-only** |
| `vendor/busybox.dynamic` | Alpine Linux `main/aarch64` 的 `busybox` 包 | 1.37.0-r31 | **GPL-2.0-only** |
| `vendor/ld-musl-aarch64.so.1` | Alpine Linux `main/aarch64` 的 `musl` 包（`/lib/ld-musl-aarch64.so.1`） | 1.2.6-r5 | **MIT** |
| `vendor/apk.static` | Alpine Linux `main/aarch64` 的 `apk-tools-static` 包（`/sbin/apk.static`） | 3.0.15-r0 | **GPL-2.0-only** |
| `vendor/ca-certificates.crt` | Alpine Linux `main/aarch64` 的 `ca-certificates-bundle` 包 | 20261020-r0 | **MPL-2.0 AND MIT** |
| `vendor/apk-keys/*.rsa.pub` | Alpine Linux `main/aarch64` 的 `alpine-keys` 包（`/usr/share/apk/keys/`） | 2.6-r0 | **MIT** |

以上包均来自 Alpine Linux 官方 aarch64 仓库（`main` 组件），通过清华大学开源软件镜像站
（`https://mirrors.tuna.tsinghua.edu.cn/alpine/v3.24/main/aarch64/`）下载。

### 1.1 busybox（GPL-2.0-only）

- 项目：<https://busybox.net/>
- 许可证全文：<https://www.gnu.org/licenses/old-licenses/gpl-2.0.txt>
- 说明：我们以**未修改**的二进制形式随附，并仅在验收脚本/镜像里使用它。
  按 GPL-2.0 的要求，此处给出其许可证与出处；如再分发，请自行遵守 GPL-2.0 的条款。

### 1.2 musl（MIT）

- 项目：<https://musl.libc.org/>
- 许可证全文：<https://git.musl-libc.org/cgit/musl/tree/COPYRIGHT>
- 说明：`ld-musl-aarch64.so.1` 既是动态链接器也是 libc，Alpine 的 busybox 依赖它。

### 1.3 apk-tools（GPL-2.0-only）

- 项目：<https://gitlab.alpinelinux.org/alpine/apk-tools>
- 许可证全文：<https://www.gnu.org/licenses/old-licenses/gpl-2.0.txt>
- 说明：`apk.static` 是 Alpine 官方静态编译的 apk 工具（自带 OpenSSL 3.5）。

### 1.4 ca-certificates（MPL-2.0 AND MIT）

- 项目：<https://www.mozilla.org/en-US/about/governance/policies/security-group/certs/>
- 许可证：Mozilla Public License 2.0（<https://mozilla.org/MPL/2.0/>）与 MIT
- 说明：`ca-certificates.crt` 是 Mozilla 根证书库打包，供 TLS 校验使用。

### 1.5 alpine-keys（MIT）

- 项目：<https://gitlab.alpinelinux.org/alpine/aports>
- 说明：`alpine-devel@lists.alpinelinux.org-*.rsa.pub` 是 Alpine 官方的包签名公钥，
  用于 `apk` 的签名校验。

---

## 二、Rust 依赖（crates.io）

Rust 依赖通过 `Cargo.toml` 引入，编译时从 crates.io 镜像（清华 TUNA）下载，不随仓库分发源码。
主要依赖及其许可证如下（以各 crate 的 `Cargo.toml` 为准）：

| crate | 版本 | 许可证 |
|---|---|---|
| `smoltcp` | 0.13.x | 0BSD |
| `managed` | 0.8.0 | 0BSD |
| `heapless` | — | MIT OR Apache-2.0 |
| `bitflags` | — | MIT OR Apache-2.0 |
| `byteorder` | — | Unlicense OR MIT |
| `cfg-if` | — | MIT OR Apache-2.0 |
| `hash32` | — | MIT OR Apache-2.0 |
| `stable_deref_trait` | — | MIT OR Apache-2.0 |
| `thiserror` | — | MIT OR Apache-2.0 |
| `defmt` | — | MIT OR Apache-2.0 |
| `proc-macro2` | — | MIT OR Apache-2.0 |
| `quote` | — | MIT OR Apache-2.0 |
| `syn` | — | MIT OR Apache-2.0 |
| `unicode-ident` | — | (MIT OR Apache-2.0) AND Unicode-3.0 |

> `smoltcp` 是内核 TCP/IP 协议栈的核心（0BSD，非常宽松）；其余多为 `heapless`/`managed`
> 的传递依赖。

---

## 三、构建与运行时用到的工具（不随仓库分发）

| 工具 | 用途 | 许可证 |
|---|---|---|
| Rust / cargo / rust-lld | 编译内核与用户程序 | MIT OR Apache-2.0 |
| QEMU（`qemu-system-aarch64`） | 模拟器与 UEFI 固件 | GPL-2.0 |
| EDK2 aarch64 UEFI 固件（`edk2-aarch64-code.fd`） | 镜像启动测试 | BSD-2-Clause-Patent |
| xorriso / mtools / dosfstools / parted | 制作 ISO / ESP / 磁盘镜像 | GPL-2.0 / GPL-3.0 等 |

这些工具只在本机使用，**没有**打包进仓库。

---

## 四、说明

- 本仓库的 `vendor/` 目录是为**方便构建与验收**而收录的第三方二进制，**未修改**。
- 若你是这些组件的版权方，认为收录方式有问题，请通过仓库 issue 联系，我们会调整。
- 本项目自身的代码与文档以 Apache-2.0 发布，详见 [LICENSE](LICENSE)。

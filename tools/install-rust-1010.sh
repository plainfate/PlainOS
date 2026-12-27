#!/bin/sh
# 从中国科学技术大学镜像安装固定版本 Rust 1.101.0（极简 profile），
# 并安装 riscv64gc-unknown-none-elf 裸机目标。
# 安装完成后把中科大也设为后续 rustup 更新的默认镜像。
set -u

export RUSTUP_DIST_SERVER=https://mirrors.ustc.edu.cn/rust-static
export RUSTUP_UPDATE_ROOT=https://mirrors.ustc.edu.cn/rust-static/rustup
export PATH="/root/.cargo/bin:$PATH"

LOG=/tmp/rust1010-install.log
RESULT=/tmp/rust1010-result.txt
exec >"$LOG" 2>&1

echo "开始时间: $(date)"
echo "--- 清理不完整的 1.101.0 残留 ---"
rm -rf /root/.rustup/toolchains/1.101.0-x86_64-unknown-linux-musl
echo "--- 安装 1.101.0 ---"
timeout 480 rustup toolchain install 1.101.0 --profile minimal
rc=$?
echo "toolchain install 退出码: $rc"
if [ "$rc" -ne 0 ]; then
    echo "安装失败 rc=$rc" >"$RESULT"
    exit "$rc"
fi

echo "--- 设为默认 ---"
rustup default 1.101.0
echo "default 退出码: $?"

echo "--- 添加 RISC-V 目标 ---"
rustup target add riscv64gc-unknown-none-elf --toolchain 1.101.0
echo "target add 退出码: $?"

echo "--- 版本确认 ---"
{
    rustc --version
    cargo --version
    rustup show active-toolchain
    rustup target list --installed --toolchain 1.101.0
} | tee /root/rust-versions.txt

# 让以后 rustup 默认也走中科大镜像
cat > /etc/profile.d/rust-mirror.sh <<'EOF'
# Rust 工具链：中科大镜像（清华 TUNA 尚无 1.101.0 分发包）
export RUSTUP_DIST_SERVER=https://mirrors.ustc.edu.cn/rust-static
export RUSTUP_UPDATE_ROOT=https://mirrors.ustc.edu.cn/rust-static/rustup
EOF

echo "安装成功" >"$RESULT"
echo "结束时间: $(date)"

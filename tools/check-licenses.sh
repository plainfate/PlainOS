#!/bin/sh
# 核对第三方组件许可证（README / THIRD-PARTY-NOTICES 用）。
set -u
echo "--- alpine-keys .PKGINFO license ---"
grep -i '^license' /tmp/akeys/.PKGINFO 2>/dev/null || echo "(no .PKGINFO)"
echo "--- ca-certificates-bundle .PKGINFO license ---"
grep -i '^license' /tmp/cab/.PKGINFO 2>/dev/null || echo "(no .PKGINFO)"
echo "--- busybox static license (from apk index) ---"
awk '/^P:busybox$/{f=1} f&&/^L:/{print} f&&/^$/{exit}' /tmp/alpine-aarch64/APKINDEX 2>/dev/null | head -2
echo "--- smoltcp license ---"
ls /root/.cargo/registry/src/*/smoltcp-0.13.1/LICENSE* 2>/dev/null | head -3
head -3 /root/.cargo/registry/src/*/smoltcp-0.13.1/LICENSE* 2>/dev/null | head -6
echo "--- musl license file present? ---"
ls /mnt/d/plain/vendor | head

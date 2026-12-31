#!/bin/sh
# 收集第三方组件版本与许可证（写 THIRD-PARTY-NOTICES 用）。
set -u
echo "--- vendor binaries: version strings ---"
strings /mnt/d/plain/vendor/busybox.dynamic 2>/dev/null | grep -m1 -E '^BusyBox v[0-9]' || true
strings /mnt/d/plain/vendor/ld-musl-aarch64.so.1 2>/dev/null | grep -m1 -E '^Version [0-9]' || true
strings /mnt/d/plain/vendor/apk.static 2>/dev/null | grep -m1 -E '^apk-tools [0-9]' || true
echo "--- crate licenses from registry ---"
for c in smoltcp managed heapless bitflags byteorder cfg-if hash32 stable_deref_trait thiserror defmt proc-macro2 quote syn unicode-ident; do
    d=$(ls -d /root/.cargo/registry/src/*/$c-* 2>/dev/null | head -1)
    if [ -n "$d" ]; then
        lic=$(grep -m1 '^license' "$d/Cargo.toml" 2>/dev/null | head -1)
        echo "$c: $lic"
    fi
done

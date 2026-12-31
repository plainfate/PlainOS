#!/bin/sh
# 找 apk.static 里 TLS 相关提示与可能的调试开关。
set -u
F=/mnt/d/plain/vendor/apk.static
echo "--- cert error strings ---"
strings "$F" | grep -i -E 'certificate|untrusted|not trusted|verify' | sort -u | head -20
echo "--- env vars ---"
strings "$F" | grep -E '^APK_[A-Z_]+$' | sort -u | head -20
echo "--- ssl config strings ---"
strings "$F" | grep -E '/etc/ssl|SSL_CERT|cert\.pem|ca-certificates' | sort -u | head -20

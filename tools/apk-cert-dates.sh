#!/bin/sh
# 看 mirrors.tuna.tsinghua.edu.cn 的证书有效期，以及 apk 的 TLS 错误细节。
set -u
echo "--- host date ---"
date -u
echo "--- server cert ---"
( echo | timeout 10 openssl s_client -connect mirrors.tuna.tsinghua.edu.cn:443 -servername mirrors.tuna.tsinghua.edu.cn 2>/dev/null ) | openssl x509 -noout -dates -subject 2>/dev/null
echo "--- verify against bundle ---"
( echo | timeout 10 openssl s_client -connect mirrors.tuna.tsinghua.edu.cn:443 -servername mirrors.tuna.tsinghua.edu.cn -CAfile /mnt/d/plain/vendor/ca-certificates.crt 2>&1 ) | grep -E 'Verify return code|verify error' | head -3

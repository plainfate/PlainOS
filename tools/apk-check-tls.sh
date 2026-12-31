#!/bin/sh
# 看 apk.static 是否内置 TLS（OpenSSL）支持。
set -u
F=/mnt/d/plain/vendor/apk.static
echo "--- TLS-related strings ---"
strings "$F" | grep -i -E 'libssl|openssl|SSL_CTX|tls_client|https://' | sort -u | head -20
echo "--- version banner ---"
strings "$F" | grep -i -E 'OpenSSL [0-9]|LibreSSL' | head -5
echo "--- keys / sig strings ---"
strings "$F" | grep -i -E 'allow-untrusted|verif|rsa\.pub|/etc/apk/keys' | sort -u | head -12

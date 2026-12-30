#!/bin/sh
# 检查从 WSL 能不能访问用户的 git 仓库地址。
set -u
echo "--- DNS ---"
nslookup nas.plainfate.top 2>&1 | tail -4
echo "--- TCP 443 ---"
(printf '' | timeout 10 nc -v nas.plainfate.top 443) 2>&1 | tail -3
echo "--- curl ---"
curl -sS -I --max-time 15 https://nas.plainfate.top/admin/plain.git 2>&1 | head -8

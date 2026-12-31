#!/bin/sh
# 检查从 WSL 能不能访问 github.com（推送前先确认网络）。
set -u
echo "--- DNS ---"
nslookup github.com 2>&1 | tail -4
echo "--- curl https ---"
curl -sS -I --max-time 15 https://github.com 2>&1 | head -3
echo "--- git ls-remote ---"
cd /mnt/d/plain
GIT_TERMINAL_PROMPT=0 timeout 25 git ls-remote https://github.com/plainfate/PlainOS.git 2>&1 | head -5
echo "exit=$?"

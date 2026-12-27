#!/bin/sh
# 把 Alpine 的 apk 仓库地址从官方 CDN 换成清华 TUNA 镜像。
# 原文件备份为 /etc/apk/repositories.bak.official，只替换官方域名，保留版本号。
set -e

REPO=/etc/apk/repositories
MIRROR=mirrors.tuna.tsinghua.edu.cn
OFFICIAL=dl-cdn.alpinelinux.org

if [ ! -f "$REPO.bak.official" ]; then
    cp "$REPO" "$REPO.bak.official"
    echo "已备份原仓库配置到 $REPO.bak.official"
fi

sed -i "s|https://$OFFICIAL/|https://$MIRROR/|g" "$REPO"
echo "--- 替换后的仓库配置 ---"
cat "$REPO"

echo "--- apk update ---"
apk update

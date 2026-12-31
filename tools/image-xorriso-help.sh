#!/bin/sh
# 看 xorriso -as mkisofs 的 El Torito 平台相关参数。
set -u
xorriso -as mkisofs -help 2>&1 | grep -i -E 'platform|eltorito' | head -20

#!/usr/bin/env python3
"""给 run-g6.sh / run-g7.sh 补 notify-bad 标记与缺失的过期文件清单项。"""
for name in ('run-g6.sh', 'run-g7.sh'):
    p = '/mnt/d/plain/tools/' + name
    s = open(p, 'rb').read().decode('utf-8')

    # 补过期清单：plainmm/src/paging.rs 与 plainmm/Cargo.toml
    if 'plainmm/src/paging.rs' not in s:
        s = s.replace(
            '/mnt/d/plain/plainmm/src/lib.rs /mnt/d/plain/libuser/src/lib.rs \\\n',
            '/mnt/d/plain/plainmm/src/lib.rs /mnt/d/plain/plainmm/src/paging.rs \\\n'
            '         /mnt/d/plain/plainmm/Cargo.toml /mnt/d/plain/libuser/src/lib.rs \\\n'
            '         /mnt/d/plain/user/notify-bad/src/main.rs \\\n'
            '         /mnt/d/plain/user/notify-bad/Cargo.toml /mnt/d/plain/user/notify-bad/build.rs \\\n',
        )

    # 补 G6 错误路径标记
    if 'notify-bad: invalid handle signal ok' not in s:
        anchor = '            "notify-waiter: exit" "notify ok" \\\n'
        assert anchor in s, name
        s = s.replace(anchor,
                      '            "notify-waiter: exit" "notify ok" \\\n'
                      '            "notify-bad: invalid handle signal ok" "notify-bad: invalid handle wait ok" \\\n'
                      '            "notify-bad: permission denied ok" "notify-bad: rights enlarge denied ok" \\\n'
                      '            "notify-bad: bad priority rejected ok" "notify-bad: bad policy rejected ok" \\\n'
                      '            "notify-bad: default priority ok" "notify-bad: closed handle rejected ok" \\\n'
                      '            "notify-bad: exit" \\\n')

    # 补 memfs list 新失败标记
    if 'list FAILED (bad entries)' not in s:
        s = s.replace('"FAILED" "user panic"', '"FAILED" "list FAILED (bad entries)" "user panic"')
    open(p, 'wb').write(s.encode('utf-8'))
    print('patched', name)

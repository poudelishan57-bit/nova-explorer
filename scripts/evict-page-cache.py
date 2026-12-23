#!/usr/bin/env python3
"""Evict page cache for the build trees without root.

The sandbox cgroup (1.86 GiB) charges clean file-backed pages of the
target/registry trees against the same budget rustc needs for anon
memory while compiling the `windows` mega-crate. posix_fadvise(DONTNEED)
drops those pages from our own files, no privileges required.
"""
import os
import sys

ROOTS = [
    "/home/user/nova-explorer/target",
    os.path.expanduser("~/.cargo/registry"),
]


def evict(path: str) -> int:
    total = 0
    try:
        fd = os.open(path, os.O_RDONLY)
    except OSError:
        return 0
    try:
        st = os.fstat(fd)
        if not os.path.isfile(path) or st.st_size == 0:
            return 0
        os.posix_fadvise(fd, 0, st.st_size, os.POSIX_FADV_DONTNEED)
        total += st.st_size
    finally:
        os.close(fd)
    return total


def main() -> None:
    bytes_evicted = 0
    files = 0
    for root in ROOTS:
        for dirpath, _dirnames, filenames in os.walk(root):
            for name in filenames:
                p = os.path.join(dirpath, name)
                b = evict(p)
                if b:
                    bytes_evicted += b
                    files += 1
    print(f"advised DONTNEED on {files} files ({bytes_evicted // (1<<20)} MiB)")


if __name__ == "__main__":
    sys.exit(main())

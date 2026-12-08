"""Numbered archives for a rotating log file: path.1 is the newest."""
import os


def archive_path(path, index):
    return "%s.%d" % (path, index)


def archives(path):
    """Existing archive paths, newest first."""
    found, i = [], 1
    while os.path.exists(archive_path(path, i)):
        found.append(archive_path(path, i))
        i += 1
    return found


def shift_archives(path, keep):
    """Make room for a new .1 by moving each archive one slot up; the oldest falls off."""
    for i in range(1, keep):
        src = archive_path(path, i)
        if os.path.exists(src):
            os.replace(src, archive_path(path, i + 1))


def rotate(path, keep):
    """Archive `path` as .1 after shifting the older archives."""
    shift_archives(path, keep)
    os.replace(path, archive_path(path, 1))
